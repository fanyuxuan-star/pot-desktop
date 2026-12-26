//! Settings-only shortcut capture. No keyboard hooks: use events delivered to this window.
use crate::plugins::Res;
use eframe::egui::{Event, Key, Modifiers};

pub struct Recorder {
    pub slot: usize,
    pub candidate: String,
    pressed: Option<Key>,
}
impl Recorder {
    pub fn new(slot: usize) -> Self {
        Self {
            slot,
            candidate: String::new(),
            pressed: None,
        }
    }
    // Windows already has a registration for this key, so it may deliver WM_HOTKEY
    // rather than the normal key-down event to the editor.
    pub fn registered(&mut self, name: String) {
        if self.candidate.is_empty() {
            self.candidate = name;
        }
    }
    pub fn event(&mut self, event: &Event, win: bool) -> Res<()> {
        match event {
            Event::Copy | Event::Cut | Event::Paste(_) => {
                return Err("此快捷键用于剪贴板操作，请换一组".into())
            }
            Event::Key {
                key,
                physical_key,
                pressed,
                modifiers,
                repeat,
                ..
            } => {
                let code = physical_key.unwrap_or(*key);
                if !pressed {
                    if self.pressed == Some(code) {
                        self.pressed = None
                    }
                    return Ok(());
                }
                if *repeat || self.pressed == Some(code) {
                    return Ok(());
                }
                if self.pressed.is_some() {
                    return Err("一次只能录制一个主键".into());
                }
                let mut parts = modifier_names(*modifiers, win);
                parts.push(code.name());
                self.candidate = parts.join("+");
                self.pressed = Some(code);
            }
            _ => {}
        }
        Ok(())
    }
    pub fn released(&self, modifiers: Modifiers, win: bool) -> bool {
        !self.candidate.is_empty()
            && self.pressed.is_none()
            && modifier_names(modifiers, win).is_empty()
    }
    pub fn label(&self, modifiers: Modifiers, win: bool) -> String {
        if !self.candidate.is_empty() {
            return self.candidate.clone();
        }
        let held = modifier_names(modifiers, win);
        if held.is_empty() {
            "请按组合键…".into()
        } else {
            format!("{} + …", held.join("+"))
        }
    }
}
fn modifier_names(m: Modifiers, win: bool) -> Vec<&'static str> {
    [
        (m.ctrl, "Ctrl"),
        (m.alt, "Alt"),
        (m.shift, "Shift"),
        (win, "Win"),
    ]
    .into_iter()
    .filter_map(|(held, key)| held.then_some(key))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(key: Key, pressed: bool, m: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: m,
        }
    }
    #[test]
    fn alt_numbers_commit_after_release() {
        for (k, slot, want) in [
            (Key::Num1, 3, "Alt+1"),
            (Key::Num2, 1, "Alt+2"),
            (Key::Num3, 0, "Alt+3"),
        ] {
            let mut rec = Recorder::new(slot);
            rec.event(&key(k, true, Modifiers::ALT), false).unwrap();
            assert!(!rec.released(Modifiers::NONE, false));
            rec.event(&key(k, false, Modifiers::ALT), false).unwrap();
            assert!(!rec.released(Modifiers::ALT, false));
            assert!(rec.released(Modifiers::NONE, false));
            assert_eq!(rec.candidate, want);
        }
    }
    #[test]
    fn modifiers_first_and_existing_binding() {
        let mut r = Recorder::new(0);
        r.event(
            &key(Key::T, true, Modifiers::CTRL | Modifiers::SHIFT),
            false,
        )
        .unwrap();
        r.event(&key(Key::T, false, Modifiers::NONE), false)
            .unwrap();
        assert_eq!(r.candidate, "Ctrl+Shift+T");
        assert!(r.released(Modifiers::NONE, false));
        let mut r = Recorder::new(1);
        r.registered("Alt+2".into());
        assert!(!r.released(Modifiers::ALT, false));
        assert!(r.released(Modifiers::NONE, false));
    }
}
