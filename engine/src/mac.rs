//! macOS virtual key codes (US ANSI positions, `kVK_*` in Carbon's Events.h).

use crate::ffi::{OT_KEY_BACKSPACE, OT_KEY_ENTER, OT_KEY_ESC, OT_KEY_NAVIGATION, OT_KEY_OTHER, OT_KEY_TAB};

/// The engine key (see `ot_engine_key`) for a mac key code: the unshifted
/// character for printable keys, an `OT_KEY_*` code for the rest.
pub fn key_from_keycode(code: u16) -> u32 {
    let c = match code {
        0 => 'a', 1 => 's', 2 => 'd', 3 => 'f', 4 => 'h', 5 => 'g', 6 => 'z', 7 => 'x', 8 => 'c', 9 => 'v',
        11 => 'b', 12 => 'q', 13 => 'w', 14 => 'e', 15 => 'r', 16 => 'y', 17 => 't', 18 => '1', 19 => '2',
        20 => '3', 21 => '4', 22 => '6', 23 => '5', 24 => '=', 25 => '9', 26 => '7', 27 => '-', 28 => '8',
        29 => '0', 30 => ']', 31 => 'o', 32 => 'u', 33 => '[', 34 => 'i', 35 => 'p', 37 => 'l', 38 => 'j',
        39 => '\'', 40 => 'k', 41 => ';', 42 => '\\', 43 => ',', 44 => '/', 45 => 'n', 46 => 'm', 47 => '.',
        49 => ' ', 50 => '`',
        51 => return OT_KEY_BACKSPACE,
        48 => return OT_KEY_TAB,
        36 | 76 => return OT_KEY_ENTER, // Return, keypad Enter
        53 => return OT_KEY_ESC,
        // arrows, Home, End, Page Up, Page Down
        123..=126 | 115 | 119 | 116 | 121 => return OT_KEY_NAVIGATION,
        _ => return OT_KEY_OTHER,
    };
    c as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_specials() {
        assert_eq!(key_from_keycode(0), 'a' as u32);
        assert_eq!(key_from_keycode(13), 'w' as u32);
        assert_eq!(key_from_keycode(33), '[' as u32);
        assert_eq!(key_from_keycode(49), ' ' as u32);
        assert_eq!(key_from_keycode(51), OT_KEY_BACKSPACE);
        assert_eq!(key_from_keycode(36), OT_KEY_ENTER);
        assert_eq!(key_from_keycode(123), OT_KEY_NAVIGATION);
        assert_eq!(key_from_keycode(117), OT_KEY_OTHER); // forward delete
        assert_eq!(key_from_keycode(83), OT_KEY_OTHER); // keypad 1
        let letters: String = (0u16..128).filter_map(|k| char::from_u32(key_from_keycode(k))).filter(|c| c.is_ascii_lowercase()).collect();
        assert_eq!(letters.len(), 26);
    }
}
