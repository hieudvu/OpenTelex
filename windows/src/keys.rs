//! Windows virtual key codes to engine keys, and what an app's exe name says about it.
//! No Win32 calls here, so it is all testable.

use opentelex_engine::telex::Options;
use opentelex_engine::Key;

use crate::settings::Settings;

/// The engine key for a virtual key code, or None for a modifier (the engine never sees those).
/// Letters follow the keyboard layout (Dvorak's VK_E is where Dvorak puts e); punctuation is the
/// US key at that place, unshifted, as on macOS.
pub fn engine_key(vk: u16) -> Option<Key> {
    let c = match vk {
        0x41..=0x5A => (vk as u8).to_ascii_lowercase() as char,
        0x30..=0x39 => vk as u8 as char,
        0x20 => ' ',
        0xBA => ';',
        0xBB => '=',
        0xBC => ',',
        0xBD => '-',
        0xBE => '.',
        0xBF => '/',
        0xC0 => '`',
        0xDB => '[',
        0xDC => '\\',
        0xDD => ']',
        0xDE => '\'',
        0x08 => return Some(Key::Backspace),
        0x09 => return Some(Key::Tab),
        0x0D => return Some(Key::Enter),
        0x1B => return Some(Key::Esc),
        // Page Up, Page Down, End, Home, arrows
        0x21..=0x28 => return Some(Key::Navigation),
        // Shift, Control, Alt, Caps Lock, Windows keys, the left / right forms
        0x10..=0x12 | 0x14 | 0x5B | 0x5C | 0xA0..=0xA5 => return None,
        _ => return Some(Key::Other),
    };
    Some(Key::Char(c))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppKind {
    Normal,
    /// Commands and tokens: never autocorrected or learned.
    Terminal,
    /// A line is code, not a sentence.
    Code,
    /// Virtual machines and remote desktops: the other computer types with its own input method.
    Remote,
}

/// `exe` is the lowercase file name of the front window's process.
pub fn app_kind(exe: &str) -> AppKind {
    match exe {
        "windowsterminal.exe" | "cmd.exe" | "conhost.exe" | "powershell.exe" | "pwsh.exe"
        | "wezterm-gui.exe" | "alacritty.exe" | "mintty.exe" => AppKind::Terminal,
        "code.exe" | "code - insiders.exe" | "cursor.exe" | "windsurf.exe" | "zed.exe"
        | "devenv.exe" | "sublime_text.exe" | "idea64.exe" | "rider64.exe" | "pycharm64.exe"
        | "webstorm64.exe" | "clion64.exe" | "goland64.exe" | "studio64.exe" => AppKind::Code,
        "mstsc.exe" | "msrdc.exe" | "vmconnect.exe" | "vmware.exe" | "vmware-vmx.exe"
        | "virtualboxvm.exe" | "teamviewer.exe" | "anydesk.exe" | "parsecd.exe" => AppKind::Remote,
        _ => AppKind::Normal,
    }
}

/// Apps whose fields select a suggested rest of the word, so the first Backspace would only
/// remove that selection.
pub fn autocompletes(exe: &str) -> bool {
    matches!(
        exe,
        "chrome.exe" | "msedge.exe" | "brave.exe" | "firefox.exe" | "opera.exe" | "vivaldi.exe"
            | "excel.exe" | "explorer.exe"
    )
}

/// What the person chose, narrowed by the app typed into (CurrentOptions in EventTap.m).
pub fn options(s: &Settings, kind: AppKind) -> Options {
    let code = matches!(kind, AppKind::Code | AppKind::Terminal);
    let vi = s.vietnamese;
    Options {
        method: s.method,
        spell_check: s.spell_check,
        modern_tone: s.modern_tone,
        restore_invalid: s.restore_invalid,
        allow_zfwj: s.allow_zfwj,
        upper_first: vi && s.upper_first && !code,
        autocorrect: s.autocorrect && kind != AppKind::Terminal,
        keep_english: s.keep_english,
        learn: s.learn && !code,
        regional: vi && s.regional && !code,
        english_mode: !vi,
    }
}

/// Ctrl+Shift pressed and let go with nothing else in between: the switch key without a letter.
#[derive(Default)]
pub struct Chord {
    ctrl: bool,
    shift: bool,
    spoiled: bool,
}

impl Chord {
    /// A key went down or up. True when the chord was just completed.
    pub fn key(&mut self, vk: u16, down: bool) -> bool {
        let is_ctrl = matches!(vk, 0x11 | 0xA2 | 0xA3);
        if !is_ctrl && !matches!(vk, 0x10 | 0xA0 | 0xA1) {
            // Ctrl+Shift+T is a shortcut, not a switch
            if down {
                self.spoil();
            }
            return false;
        }
        let complete = !down && self.ctrl && self.shift && !self.spoiled;
        if is_ctrl {
            self.ctrl = down;
        } else {
            self.shift = down;
        }
        if down {
            return false;
        }
        // the other key coming up is not a second switch
        self.spoiled = (self.spoiled || complete) && (self.ctrl || self.shift);
        complete
    }

    /// Something else happened while the keys are held (a click, another key).
    pub fn spoil(&mut self) {
        if self.ctrl || self.shift {
            self.spoiled = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentelex_engine::{Action, Engine, Modifiers};

    #[test]
    fn ctrl_shift_switches_once() {
        let mut chord = Chord::default();
        assert!(!chord.key(0xA2, true));
        assert!(!chord.key(0xA0, true));
        assert!(chord.key(0xA0, false));
        assert!(!chord.key(0xA2, false));
        // a shortcut is not a switch
        chord.key(0xA2, true);
        chord.key(0xA0, true);
        chord.key(b'T' as u16, true);
        assert!(!chord.key(0xA0, false));
        assert!(!chord.key(0xA2, false));
        // one of the two alone is not either
        chord.key(0xA0, true);
        assert!(!chord.key(0xA0, false));
        // and the next full chord still works
        chord.key(0xA2, true);
        chord.key(0xA0, true);
        assert!(chord.key(0xA2, false));
    }

    #[test]
    fn letters_and_specials() {
        assert_eq!(engine_key(b'W' as u16), Some(Key::Char('w')));
        assert_eq!(engine_key(b'1' as u16), Some(Key::Char('1')));
        assert_eq!(engine_key(0xDB), Some(Key::Char('[')));
        assert_eq!(engine_key(0x25), Some(Key::Navigation));
        assert_eq!(engine_key(0x2E), Some(Key::Other)); // Delete
        assert_eq!(engine_key(0x61), Some(Key::Other)); // keypad 1
        assert_eq!(engine_key(0xA0), None); // left Shift
    }

    #[test]
    fn virtual_keys_type_vietnamese() {
        let mut engine = Engine::new(options(&Settings::default(), AppKind::Normal));
        let mut text = String::new();
        for &vk in b"TIEENGS VIEETJ" {
            let key = engine_key(vk as u16).unwrap();
            let out = engine.key(key, Modifiers::default());
            if out.action == Action::Pass {
                if let Key::Char(c) = key {
                    text.push(c);
                }
                continue;
            }
            for _ in 0..out.backspaces {
                text.pop();
            }
            text.extend(out.text);
            if out.action == Action::ReplaceThenKey {
                text.push(' ');
            }
        }
        assert_eq!(text, "tiếng việt");
    }
}
