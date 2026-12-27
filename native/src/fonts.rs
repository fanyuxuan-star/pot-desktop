//! Query DirectWrite only on demand. Persist the family name, not a collection
//! index or an arbitrary file path. Only load bytes for the selected face.
use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use windows::{
    core::{w, Interface, HSTRING, PCWSTR},
    Win32::{Foundation::BOOL, Graphics::DirectWrite::*},
};

pub const LEGACY: [&str; 3] = ["微软雅黑", "宋体", "黑体"];

fn system() -> Option<IDWriteFontCollection> {
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
        let mut collection = None;
        factory
            .GetSystemFontCollection(&mut collection, false)
            .ok()?;
        collection
    }
}

fn label(names: &IDWriteLocalizedStrings, locale: PCWSTR) -> Option<String> {
    unsafe {
        let (mut index, mut found) = (0, BOOL::default());
        if !locale.is_null() {
            names.FindLocaleName(locale, &mut index, &mut found).ok()?;
            if !found.as_bool() {
                return None;
            }
        }
        let mut buf = vec![0; names.GetStringLength(index).ok()? as usize + 1];
        names.GetString(index, &mut buf).ok()?;
        String::from_utf16(&buf[..buf.len() - 1]).ok()
    }
}

pub fn list() -> Vec<(String, String)> {
    let mut choices = Vec::new();
    if let Some(collection) = system() {
        unsafe {
            for i in 0..collection.GetFontFamilyCount() {
                let Ok(names) = collection.GetFontFamily(i).and_then(|f| f.GetFamilyNames()) else {
                    continue;
                };
                let en = label(&names, w!("en-us"));
                if let Some(name) = label(&names, w!("zh-cn"))
                    .or_else(|| en.clone())
                    .or_else(|| label(&names, PCWSTR::null()))
                {
                    let search = format!("{name} {}", en.unwrap_or_default()).to_lowercase();
                    choices.push((name, search));
                }
            }
        }
    }
    choices.sort_unstable_by(|a, b| a.1.cmp(&b.1));
    choices.dedup_by(|a, b| a.0 == b.0);
    choices
}

fn load(name: &str) -> Option<FontData> {
    if let Some(i) = LEGACY.iter().position(|&n| n == name) {
        if let Some(data) = crate::desktop::font(i) {
            return Some(FontData::from_static(data));
        }
    }
    let collection = system()?;
    let (path, index) = unsafe {
        let (mut i, mut found) = (0, BOOL::default());
        collection
            .FindFamilyName(&HSTRING::from(name), &mut i, &mut found)
            .ok()?;
        if !found.as_bool() {
            return None;
        }
        let font = collection
            .GetFontFamily(i)
            .ok()?
            .GetFirstMatchingFont(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
            )
            .ok()?;
        if font.IsSymbolFont().as_bool() {
            return None;
        }
        let face = font.CreateFontFace().ok()?;
        let mut count = 0;
        face.GetFiles(&mut count, None).ok()?;
        if count != 1 {
            return None;
        }
        let mut file = None;
        face.GetFiles(&mut count, Some(&mut file)).ok()?;
        let file = file?;
        let loader: IDWriteLocalFontFileLoader = file.GetLoader().ok()?.cast().ok()?;
        let (mut key, mut size) = (std::ptr::null_mut(), 0);
        file.GetReferenceKey(&mut key, &mut size).ok()?;
        let mut path = vec![0; loader.GetFilePathLengthFromKey(key, size).ok()? as usize + 1];
        loader.GetFilePathFromKey(key, size, &mut path).ok()?;
        (
            String::from_utf16(&path[..path.len() - 1]).ok()?,
            face.GetIndex(),
        )
    };
    let bytes = std::fs::read(path).ok()?;
    ab_glyph::FontRef::try_from_slice_and_index(&bytes, index).ok()?;
    let mut data = FontData::from_owned(bytes);
    data.index = index;
    Some(data)
}

pub fn apply(ctx: &Context, name: &str) -> bool {
    let mut fonts = FontDefinitions::default();
    let selected = load(name);
    let ok = selected.is_some();
    let family = fonts.families.get_mut(&FontFamily::Proportional).unwrap();
    if !ok || name != LEGACY[0] {
        if let Some(bytes) = crate::desktop::font(0) {
            fonts
                .font_data
                .insert("zh-fallback".into(), FontData::from_static(bytes).into());
            family.insert(0, "zh-fallback".into());
        }
    }
    if let Some(data) = selected {
        fonts.font_data.insert("chosen".into(), data.into());
        family.insert(0, "chosen".into());
    }
    ctx.set_fonts(fonts);
    ok
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_font_list_and_fallback() {
        let names = list();
        eprintln!("DirectWrite: {} families", names.len());
        assert!(names.iter().any(|(_, q)| q.contains("segoe ui")));
        let ctx = Context::default();
        assert!(apply(&ctx, "Segoe UI"));
        let _ = ctx.run(Default::default(), |ctx| {
            ctx.fonts(|fonts| {
                let id = eframe::egui::FontId::proportional(16.);
                assert!(fonts.has_glyph(&id, 'A') && fonts.has_glyph(&id, '译'));
            })
        });
        assert!(!apply(&ctx, "Klang missing test family"));
    }
}
