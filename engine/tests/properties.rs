//! Property tests: random typing under every option combination.
//!
//! For every key the engine's idea of the screen must match what applying its
//! answers actually produced (otherwise the app would delete the wrong
//! characters), answers must fit what the app can send, and nothing may panic.
//! Also: the C ABI types what the Rust API types.
use opentelex_engine::ffi::*;
use opentelex_engine::{Action, Engine, Key, Method, Modifiers, Options};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545F4914F6CDD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn all_options() -> Vec<Options> {
    let mut out = Vec::new();
    for method in [Method::Telex, Method::SimpleTelex1, Method::SimpleTelex2] {
        for bits in 0..256u32 {
            let b = |i: u32| bits & (1 << i) != 0;
            out.push(Options {
                method,
                spell_check: !b(0),
                modern_tone: !b(1),
                quick_telex: b(2),
                restore_invalid: b(3),
                allow_zfwj: b(4),
                quick_start: b(5),
                quick_end: b(6),
                upper_first: b(7),
                autocorrect: b(0) == b(3),
                keep_english: b(1) == b(5),
                learn: b(2) == b(6),
            });
        }
    }
    out
}

// Telex-heavy alphabet: marks, vowels, consonants, word breaks, edits.
const KEYS: &[&str] = &[
    "a", "a", "e", "e", "o", "o", "u", "i", "y", "w", "w", "d", "d", "s", "f", "r", "x", "j", "z",
    "b", "c", "g", "h", "k", "l", "m", "n", "p", "q", "t", "v", "A", "E", "O", "W", "D", "S", "N",
    " ", " ", ".", ",", "<", "<", "<", "|", "[", "]", "1", "\n", "\t", "→",
];

#[test]
fn random_typing_keeps_engine_and_screen_in_step() {
    let mut rng = Rng(0x9E3779B97F4A7C15);
    let mut cases = 0;
    for opts in all_options() {
        for _ in 0..120 {
            let mut e = Engine::new(opts);
            let mut text: Vec<char> = Vec::new();
            let mut mark = 0; // where the engine's line starts in `text`
            let len = 1 + rng.below(40);
            let mut keys = String::new();
            for _ in 0..len {
                let k = KEYS[rng.below(KEYS.len())];
                keys.push_str(k);
                let ch = k.chars().next().unwrap();
                let (key, shift) = match ch {
                    '<' => (Key::Backspace, false),
                    '|' => {
                        e.reset();
                        mark = text.len();
                        continue;
                    }
                    '\n' => (Key::Enter, false),
                    '\t' => (Key::Tab, false),
                    '→' => (Key::Navigation, false),
                    c if c.is_ascii_uppercase() => (Key::Char(c.to_ascii_lowercase()), true),
                    c => (Key::Char(c), false),
                };
                let out = e.key(key, Modifiers { shift, ..Default::default() });
                assert!(out.text.len() <= OT_MAX_TEXT && out.backspaces <= OT_MAX_TEXT, "{opts:?} {keys:?}: {out:?}");
                let typed = match key {
                    Key::Char(c) => Some(if shift { c.to_ascii_uppercase() } else { c }),
                    _ => None,
                };
                let mut delete = |n: usize, text: &mut Vec<char>, mark: &mut usize| {
                    for _ in 0..n {
                        text.pop();
                    }
                    *mark = (*mark).min(text.len());
                };
                match out.action {
                    Action::Pass => match key {
                        Key::Backspace => delete(1, &mut text, &mut mark),
                        Key::Char(_) => text.extend(typed),
                        _ => mark = text.len(), // Enter, Tab, arrows: a new line as far as the engine knows
                    },
                    Action::Replace | Action::ReplaceThenKey => {
                        assert!(out.backspaces <= text.len() - mark, "{opts:?} {keys:?}: deletes past what it typed");
                        delete(out.backspaces, &mut text, &mut mark);
                        text.extend_from_slice(&out.text);
                        if out.action == Action::ReplaceThenKey {
                            match key {
                                Key::Char(_) => text.extend(typed),
                                _ => mark = text.len(),
                            }
                        }
                    }
                }
                assert_eq!(
                    e.line(),
                    &text[mark..],
                    "{opts:?}\nkeys {keys:?}\nscreen {:?}\nengine {:?}",
                    String::from_iter(&text[mark..]),
                    String::from_iter(e.line())
                );
            }
            cases += 1;
        }
    }
    assert!(cases > 90_000);
}

/// Mac key code for a character (inverse of ot_mac_key over the printable keys).
fn keycode(c: char) -> u16 {
    (0u16..128).find(|&k| ot_mac_key(k) == c as u32).unwrap_or_else(|| panic!("no key code for {c:?}"))
}

#[test]
fn c_abi_types_what_the_rust_api_types() {
    let words = ["vieejt ", "Nguwowif ", "ddaay laf tieesng Vieejt. ", "hoaf<s ", "class ", "thuowr "];
    for w in words {
        let want = opentelex_engine::type_keys(&mut Engine::new(Options::default()), w);
        let mut text: Vec<char> = Vec::new();
        unsafe {
            let e = ot_engine_new();
            let o = OTOptions { method: 1, spell_check: 1, modern_tone: 1, ..Default::default() };
            ot_engine_set_options(e, &o);
            for c in w.chars() {
                let shift = c.is_ascii_uppercase();
                let key = if c == '<' { OT_KEY_BACKSPACE } else { ot_mac_key(keycode(c.to_ascii_lowercase())) };
                let mut r = OTResult::default();
                ot_engine_key(e, key, shift, false, false, &mut r);
                let typed = if shift { c } else { c };
                match r.action {
                    0 if c == '<' => {
                        text.pop();
                    }
                    0 => text.push(typed),
                    _ => {
                        for _ in 0..r.backspaces {
                            text.pop();
                        }
                        text.extend(r.text[..r.len as usize].iter().map(|&u| char::from_u32(u).unwrap()));
                        if r.action == 2 {
                            text.push(typed);
                        }
                    }
                }
            }
            ot_engine_free(e);
        }
        assert_eq!(String::from_iter(text), want, "{w:?}");
    }
}

#[test]
fn c_abi_app_memory_round_trip() {
    unsafe {
        let m = ot_app_memory_new(std::ptr::null(), 0);
        assert_eq!(ot_app_memory_get(m, c"com.apple.Notes".as_ptr()), -1);
        ot_app_memory_set(m, c"com.apple.Notes".as_ptr(), 1);
        ot_app_memory_set(m, c"com.apple.Terminal".as_ptr(), 0);
        let n = ot_app_memory_encode(m, std::ptr::null_mut(), 0);
        let mut buf = vec![0u8; n];
        assert_eq!(ot_app_memory_encode(m, buf.as_mut_ptr(), n), n);
        let m2 = ot_app_memory_new(buf.as_ptr(), buf.len());
        assert_eq!(ot_app_memory_get(m2, c"com.apple.Notes".as_ptr()), 1);
        assert_eq!(ot_app_memory_get(m2, c"com.apple.Terminal".as_ptr()), 0);
        ot_app_memory_free(m);
        ot_app_memory_free(m2);
    }
}
