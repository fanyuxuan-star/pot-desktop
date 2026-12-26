use crate::plugins::{err, Res};

use std::path::PathBuf;
use windows::{
    core::{w, HSTRING, PCWSTR},
    Graphics::Imaging::BitmapDecoder,
    Media::Ocr::OcrEngine,
    Storage::{FileAccessMode, StorageFile},
    Win32::{
        Media::Speech::*,
        System::{Com::*, WinRT::*},
        UI::Accessibility::*,
    },
};

fn com<T>(f: impl FnOnce() -> windows::core::Result<T>) -> Res<T> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).map_err(err)?;
        let r = f().map_err(err);
        RoUninitialize();
        r
    }
}
pub fn ocr(path: &str, english: bool) -> Res<String> {
    com(|| {
        let path = HSTRING::from(path.trim_start_matches(r"\\?\"));
        let f = StorageFile::GetFileFromPathAsync(&path)?.get()?;
        let stream = f.OpenAsync(FileAccessMode::Read)?.get()?;
        let bitmap = BitmapDecoder::CreateAsync(&stream)?
            .get()?
            .GetSoftwareBitmapAsync()?
            .get()?;
        let engine = if english {
            let language =
                windows::Globalization::Language::CreateLanguage(&HSTRING::from("en-US"))?;
            OcrEngine::TryCreateFromLanguage(&language)
                .or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages())?
        } else {
            OcrEngine::TryCreateFromUserProfileLanguages()?
        };
        let lines = engine.RecognizeAsync(&bitmap)?.get()?.Lines()?;
        let mut text = Vec::new();
        for i in 0..lines.Size()? {
            let line = lines.GetAt(i)?.Text()?.to_string_lossy();
            let chars: Vec<char> = line.chars().collect();
            let ideograph = |ch: char| ('\u{4e00}'..='\u{9fff}').contains(&ch);
            let cleaned: String = chars
                .iter()
                .enumerate()
                .filter_map(|(i, &c)| {
                    if c == ' '
                        && i > 0
                        && i + 1 < chars.len()
                        && ideograph(chars[i - 1])
                        && ideograph(chars[i + 1])
                    {
                        None
                    } else {
                        Some(c)
                    }
                })
                .collect();
            text.push(cleaned);
        }
        Ok(text.join("\n"))
    })
    .map_err(|e| format!("Windows OCR：{e}，请检查图片和 Windows 语言包。"))
}
fn synth(voice: &ISpVoice, text: &str) -> windows::core::Result<()> {
    unsafe {
        let language = if text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)) {
            w!("Language=804")
        } else {
            w!("Language=409")
        };
        let tokens: windows::core::Result<ISpObjectTokenCategory> =
            CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL);
        if let Ok(token) = tokens.and_then(|set| {
            set.SetId(SPCAT_VOICES, false)?;
            set.EnumTokens(language, PCWSTR::null())?.Item(0)
        }) {
            let _ = voice.SetVoice(&token);
        }
        voice.Speak(&HSTRING::from(text), SPF_IS_NOT_XML.0 as u32, None)
    }
}
pub fn speak(text: &str) -> Res<String> {
    com(|| unsafe {
        let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL)?;
        synth(&voice, text)?;
        Ok("朗读完成".into())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a Windows speech voice"]
    fn windows_speech() {
        let path = std::env::temp_dir().join(format!("pot-speech-{}.wav", std::process::id()));
        com(|| unsafe {
            let file: ISpeechFileStream = CoCreateInstance(&SpFileStream, None, CLSCTX_ALL)?;
            file.Open(
                &windows::core::BSTR::from(path.to_string_lossy().as_ref()),
                SSFMCreateForWrite,
                windows::Win32::Foundation::VARIANT_FALSE,
            )?;
            let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL)?;
            voice.SetOutput(&file, true)?;
            synth(&voice, "Good morning")?;
            drop(voice);
            file.Close()
        })
        .unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(bytes.starts_with(b"RIFF") && bytes.len() > 1024);
        println!("SAPI WAV {} bytes", bytes.len());
    }
    #[test]
    #[ignore = "set POT_TEST_IMAGE to preview-0.png"]
    fn windows_ocr() {
        let path = std::env::var("POT_TEST_IMAGE").unwrap();
        let text = ocr(&path, false).unwrap();
        let en = ocr(&path, true).unwrap();
        println!("OCR: {text}\nEnglish preference: {en}");
        assert!(en.to_lowercase().replace(' ', "").contains("document"));
        assert!(text
            .to_ascii_lowercase()
            .replace(' ', "")
            .contains("document"));
    }
}
pub fn clipboard_image() -> Res<PathBuf> {
    let mut clipboard = arboard::Clipboard::new().map_err(err)?;
    let data = clipboard
        .get_image()
        .map_err(|_| "剪贴板中没有文字或图片，可点击「截图识别」框选。")?;
    save_image(data)
}

// Tiny selections often clip the margin around a glyph. Supply context to the
// detector without reading any pixels outside the user's selection.
fn prepare_word(data: arboard::ImageData<'_>) -> Res<arboard::ImageData<'_>> {
    let (w, h) = (data.width, data.height);
    if w == 0 || h == 0 {
        return Err("图片为空".into());
    }
    if h > 64 || w > 900 {
        return Ok(data);
    }
    use image::{imageops, Rgba, RgbaImage};
    let src =
        RgbaImage::from_raw(w as u32, h as u32, data.bytes.into_owned()).ok_or("图像尺寸错误")?;
    let scale = 64u32.div_ceil(h as u32).clamp(2, 4);
    let mut enlarged = imageops::resize(
        &src,
        w as u32 * scale,
        h as u32 * scale,
        imageops::FilterType::CatmullRom,
    );
    let mut corners = [
        *src.get_pixel(0, 0),
        *src.get_pixel(w as u32 - 1, 0),
        *src.get_pixel(0, h as u32 - 1),
        *src.get_pixel(w as u32 - 1, h as u32 - 1),
    ];
    corners.sort_by_key(|p| p.0[..3].iter().map(|&c| c as u16).sum::<u16>());
    let mut bg = Rgba(corners[2].0);
    if bg.0[..3].iter().map(|&c| c as u16).sum::<u16>() < 300 {
        imageops::invert(&mut enlarged);
        for c in &mut bg.0[..3] {
            *c = 255 - *c;
        }
    }
    let mut out = RgbaImage::from_pixel(enlarged.width() + 32, enlarged.height() + 32, bg);
    imageops::replace(&mut out, &enlarged, 16, 16);
    Ok(arboard::ImageData {
        width: out.width() as usize,
        height: out.height() as usize,
        bytes: out.into_raw().into(),
    })
}

pub fn save_image(data: arboard::ImageData<'_>) -> Res<PathBuf> {
    let data = prepare_word(data)?;
    let filename = format!(
        "pot-{}-{}.png",
        std::process::id(),
        std::time::UNIX_EPOCH
            .elapsed()
            .unwrap_or_default()
            .as_nanos()
    );
    let path = std::env::temp_dir().join(filename);
    let out = std::fs::File::create_new(&path).map_err(err)?;
    let encoder = image::codecs::png::PngEncoder::new(out);
    use image::ImageEncoder;
    if let Err(e) = encoder.write_image(
        &data.bytes,
        data.width as u32,
        data.height as u32,
        image::ExtendedColorType::Rgba8,
    ) {
        let _ = std::fs::remove_file(&path);
        return Err(err(e));
    }
    Ok(path)
}

pub fn selection() -> Res<String> {
    // Read only the focused control's selected range. Never synthesize Ctrl+C or replace the clipboard.
    com(|| unsafe {
        let api: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let el = api.GetFocusedElement()?;
        let pattern: IUIAutomationTextPattern = el.GetCurrentPatternAs(UIA_TextPatternId)?;
        let ranges = pattern.GetSelection()?;
        Ok(ranges.GetElement(0)?.GetText(-1)?.to_string())
    })
    .ok()
    .filter(|t| !t.trim().is_empty())
    .ok_or_else(|| "当前应用未提供选区，请复制文字后按 Ctrl + Alt + V。".to_string())
}
