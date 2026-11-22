//! OpenTelex input engine: Telex, Simple Telex 1 and 2, Unicode output.
//!
//! - [`syllable`]: letters, tones, syllable structure, where the tone goes.
//! - [`telex`]: how one key changes the word being typed.
//! - [`session`]: the per-key state machine the app drives.
//! - [`correct`]: autocorrect at word end ("nguwowf" -> "người").
//! - [`learn`]: habits learned from the person typing (typos they repair, fixes they undo).
//! - [`loanwords`]: known loanwords (đeca, kiôt) typed exactly at word end.
//! - [`app_memory`]: Vietnamese / English remembered per app.
//! - [`mac`]: macOS key codes.
//! - [`ffi`]: the C ABI used by the macOS app (`include/opentelex_engine.h`).

pub mod app_memory;
pub mod correct;
pub mod ffi;
pub mod learn;
pub mod loanwords;
pub mod mac;
pub mod session;
pub mod syllable;
pub mod telex;

pub use session::{Action, Engine, Key, Modifiers, Output};
pub use telex::{Method, Options};

/// Type `keys` into a fresh engine and return the resulting text, applying each
/// output the way the app does. Test notation: `<` = backspace, `|` = mouse
/// click, uppercase = shift, `\n` = Enter, `{text}` = the cursor put after text already on
/// screen (Engine::resume).
pub fn type_keys(engine: &mut Engine, keys: &str) -> String {
    let mut text: Vec<char> = Vec::new();
    let mut chars = keys.chars();
    while let Some(ch) = chars.next() {
        if ch == '{' {
            let shown: String = chars.by_ref().take_while(|&c| c != '}').collect();
            text = shown.chars().collect();
            engine.resume(&shown);
            continue;
        }
        let (key, shift) = match ch {
            '<' => (Key::Backspace, false),
            '|' => {
                engine.reset();
                continue;
            }
            '\n' => (Key::Enter, false),
            '\t' => (Key::Tab, false),
            c if c.is_ascii_uppercase() => (Key::Char(c.to_ascii_lowercase()), true),
            c => (Key::Char(c), false),
        };
        let out = engine.key(key, Modifiers { shift, ..Default::default() });
        let typed = match key {
            Key::Char(c) => Some(if shift { c.to_ascii_uppercase() } else { c }),
            Key::Enter => Some('\n'),
            Key::Tab => Some('\t'),
            _ => None,
        };
        match out.action {
            Action::Pass => match key {
                Key::Backspace => {
                    text.pop();
                }
                _ => text.extend(typed),
            },
            Action::Replace | Action::ReplaceThenKey => {
                for _ in 0..out.backspaces {
                    text.pop();
                }
                text.extend_from_slice(&out.text);
                if out.action == Action::ReplaceThenKey {
                    text.extend(typed);
                }
            }
        }
    }
    text.into_iter().collect()
}
