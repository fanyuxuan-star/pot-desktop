use crate::plugins::{err, Res};
use eframe::egui::Context;
use std::{path::PathBuf, sync::mpsc::Sender, thread};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Graphics::Imaging::BitmapDecoder,
    Media::Ocr::OcrEngine,
    Storage::{FileAccessMode, StorageFile},
    Win32::{
        Media::Speech::*,
        System::{Com::*, WinRT::*},
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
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
        assert!(ocr(&path, true)
            .unwrap()
            .to_lowercase()
            .contains("document"));
        println!("OCR: {text}");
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
        .map_err(|_| "剪贴板中没有图片，请先用 Win + Shift + S 截图。")?;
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
    encoder
        .write_image(
            &data.bytes,
            data.width as u32,
            data.height as u32,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(err)?;
    Ok(path)
}

fn selection() -> Res<String> {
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
pub enum Key {
    Input,
    Text(Res<String>),
    Image,
    Warning(String),
}
pub fn activate() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(PCWSTR::null(), w!("Pot Native")) {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
    }
}
pub fn hotkeys(ctx: Context, tx: Sender<Key>) {
    thread::spawn(move || unsafe {
        let mut unavailable = String::new();
        for k in b"QWVO" {
            if RegisterHotKey(
                None,
                *k as i32,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                *k as u32,
            )
            .is_err()
            {
                unavailable.push(*k as char);
            }
        }
        if !unavailable.is_empty() {
            let _ = tx.send(Key::Warning(format!(
                "快捷键已被占用：Ctrl + Alt + {unavailable}"
            )));
            ctx.request_repaint();
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message != WM_HOTKEY {
                continue;
            }
            let k = match msg.wParam.0 as u8 {
                b'Q' => Key::Text(selection()),
                b'V' => Key::Text(
                    arboard::Clipboard::new()
                        .and_then(|mut c| c.get_text())
                        .map_err(|_| "剪贴板中没有文字".to_string()),
                ),
                b'O' => Key::Image,
                _ => Key::Input,
            };
            if tx.send(k).is_err() {
                break;
            }
            activate();
            ctx.request_repaint();
        }
    });
}
