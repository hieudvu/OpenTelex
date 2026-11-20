//! The engine the app talks to: one key in, one instruction out.
//!
//! The engine remembers what it has put on screen since the last session reset
//! (mouse click, cursor key, Enter…). For each key it re-composes the current
//! word and answers either "let the key through" or "delete N characters and
//! type this instead". Backspace is always let through; the engine then
//! rebuilds the word from what is left on screen, so backspacing into a word
//! (even across a space) and adding a tone keeps working.

use crate::syllable::{self, Letter, Tone};
use crate::telex::{Method, Options, Word};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A printable key: letters, digits, punctuation, space. Already shifted
    /// for letters is not needed: pass the lowercase character and set `shift`.
    Char(char),
    Backspace,
    /// Enter / Return
    Enter,
    Tab,
    Esc,
    /// Arrow keys, Home, End, Page Up/Down: the cursor moves.
    Navigation,
    /// Any other key the engine does not know.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub caps_lock: bool,
    /// Command, Control or Option held.
    pub command: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Let the key event through unchanged.
    Pass,
    /// Swallow the key, delete `backspaces` characters, type `text`.
    Replace,
    /// Like `Replace`, then send the pressed key itself (used when a word is
    /// restored at a word break: the space / Enter still has to happen).
    ReplaceThenKey,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub action: Action,
    pub backspaces: usize,
    pub text: Vec<char>,
}

impl Output {
    pub fn pass() -> Output {
        Output { action: Action::Pass, backspaces: 0, text: Vec::new() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Upper {
    Off,
    AfterDot,
    Armed,
}

#[derive(Clone, Debug)]
pub struct Engine {
    pub opts: Options,
    /// Characters on screen since the session started, as far as the engine knows.
    line: Vec<char>,
    word: Word,
    /// Keys typed for the current word (for "restore if not Vietnamese").
    keys: Vec<(char, bool)>,
    /// How many characters of `line` belong to the current word.
    word_len: usize,
    upper: Upper,
    temp_off_spelling: bool,
    temp_off_engine: bool,
}

impl Default for Engine {
    fn default() -> Self {
        Engine::new(Options::default())
    }
}

impl Engine {
    pub fn new(opts: Options) -> Engine {
        Engine {
            opts,
            line: Vec::new(),
            word: Word::default(),
            keys: Vec::new(),
            word_len: 0,
            upper: Upper::Off,
            temp_off_spelling: false,
            temp_off_engine: false,
        }
    }

    /// The text the engine believes is on screen since the last reset (for tests).
    pub fn line(&self) -> &[char] {
        &self.line
    }

    /// Forget everything (mouse click, app switch, cursor moved).
    pub fn reset(&mut self) {
        self.line.clear();
        self.new_word();
    }

    /// Turn spell checking off for the rest of the current word (Control tapped).
    pub fn temp_off_spelling(&mut self) {
        self.temp_off_spelling = true;
    }

    /// Type the rest of the current word without Telex (Command tapped).
    pub fn temp_off_engine(&mut self) {
        self.temp_off_engine = true;
    }

    fn new_word(&mut self) {
        self.word = Word::default();
        self.keys.clear();
        self.word_len = 0;
        self.temp_off_spelling = false;
        self.temp_off_engine = false;
    }

    fn word_opts(&self) -> Options {
        let mut o = self.opts;
        if self.temp_off_spelling {
            o.spell_check = false;
        }
        o
    }

    pub fn key(&mut self, key: Key, mods: Modifiers) -> Output {
        if mods.command {
            self.reset();
            return Output::pass();
        }
        match key {
            Key::Char(c) => {
                let c = c.to_ascii_lowercase();
                let letter = c.is_ascii_lowercase()
                    || (matches!(c, '[' | ']') && self.opts.method == Method::Telex && !mods.shift);
                let digit_in_word = c.is_ascii_digit() && !mods.shift && self.word_len > 0;
                if letter || digit_in_word {
                    let caps = if c.is_ascii_lowercase() { mods.shift ^ mods.caps_lock } else { false };
                    let typed = if caps { c.to_ascii_uppercase() } else { c };
                    self.word_key(c, caps, typed)
                } else {
                    self.break_key(Some(shifted(c, mods.shift)), key)
                }
            }
            Key::Backspace => {
                self.backspace();
                Output::pass()
            }
            Key::Enter | Key::Tab | Key::Esc | Key::Navigation | Key::Other => self.break_key(None, key),
        }
    }

    /// `typed` is what the key would put on screen by itself.
    fn word_key(&mut self, c: char, mut caps: bool, typed: char) -> Output {
        if self.upper == Upper::Armed && self.word_len == 0 && c.is_ascii_lowercase() {
            caps = true;
        }
        self.upper = Upper::Off;
        let opts = self.word_opts();
        let old = self.word.render(&opts);
        self.keys.push((c, caps));
        if self.temp_off_engine || !c.is_ascii_lowercase() && !matches!(c, '[' | ']') {
            self.word.letters.push(Letter::plain(c, caps));
            if !c.is_ascii_lowercase() && !matches!(c, '[' | ']') {
                self.word.frozen = true;
            }
        } else {
            self.word.apply(c, caps, &opts);
        }
        let new = self.word.render(&opts);
        self.show(old, new, Some(typed))
    }

    /// Put `new` on screen in place of `old` (the current word).
    fn show(&mut self, old: Vec<char>, new: Vec<char>, typed: Option<char>) -> Output {
        let keep = self.line.len() - self.word_len;
        self.line.truncate(keep);
        self.line.extend_from_slice(&new);
        self.word_len = new.len();
        if let Some(t) = typed {
            if new.len() == old.len() + 1 && new[..old.len()] == old[..] && new[old.len()] == t {
                return Output::pass();
            }
        }
        let prefix = old.iter().zip(new.iter()).take_while(|(a, b)| a == b).count();
        Output { action: Action::Replace, backspaces: old.len() - prefix, text: new[prefix..].to_vec() }
    }

    fn break_key(&mut self, printable: Option<char>, key: Key) -> Output {
        let opts = self.word_opts();
        let mut out = Output::pass();
        if self.word_len > 0 && !self.temp_off_engine {
            let old = self.word.render(&opts);
            if let Some(new) = self.finish_word(&opts) {
                if new != old {
                    let mut o = self.show(old, new, None);
                    o.action = Action::ReplaceThenKey;
                    out = o;
                }
            }
        }
        // upper case after ". " / Enter
        if self.opts.upper_first {
            self.upper = match (key, printable) {
                (Key::Enter, _) => Upper::Armed,
                (_, Some('.')) | (_, Some('?')) | (_, Some('!')) => Upper::AfterDot,
                (_, Some(' ')) if self.upper != Upper::Off => Upper::Armed,
                _ => Upper::Off,
            };
        }
        self.new_word();
        match printable {
            Some(p) => self.line.push(p),
            None => self.line.clear(),
        }
        out
    }

    /// What the word should become at a word break, if anything.
    fn finish_word(&self, opts: &Options) -> Option<Vec<char>> {
        let rules = opts.rules();
        if let Some(w) = crate::loanwords::lookup(&self.keys) {
            return Some(w);
        }
        if !self.word.frozen && (opts.quick_start || opts.quick_end) {
            if let Some(w) = quick_consonants(&self.word, opts) {
                return Some(w.render(opts));
            }
        }
        if let Some(w) = self.word.open_uo() {
            return Some(w.render(opts));
        }
        if opts.restore_invalid && opts.spell_check && self.word.has_marks() {
            let valid = syllable::check(&self.word.letters, self.word.tone, rules, syllable::Check::Final);
            if !valid {
                return Some(self.keys.iter().map(|&(c, caps)| if caps { c.to_ascii_uppercase() } else { c }).collect());
            }
        }
        None
    }

    fn backspace(&mut self) {
        if self.line.is_empty() {
            self.new_word();
            return;
        }
        self.line.pop();
        // the word is whatever letters now end the line
        let start = self
            .line
            .iter()
            .rposition(|&ch| !is_word_char(ch))
            .map(|i| i + 1)
            .unwrap_or(0);
        let text: Vec<char> = self.line[start..].to_vec();
        let (word, keys) = word_from_text(&text, &self.word_opts());
        self.word = word;
        self.keys = keys;
        self.word_len = text.len();
        self.temp_off_spelling = false;
        self.temp_off_engine = false;
    }
}

fn shifted(c: char, shift: bool) -> char {
    if !shift {
        return c;
    }
    match c {
        '1' => '!',
        '/' => '?',
        _ => c, // only the sentence enders matter to the engine
    }
}

fn is_word_char(c: char) -> bool {
    let l = c.to_lowercase().next().unwrap_or(c);
    syllable::split_tone(l).is_some() || l.is_ascii_digit()
}

/// Rebuild a word (and the keys that type it) from characters on screen.
pub fn word_from_text(text: &[char], opts: &Options) -> (Word, Vec<(char, bool)>) {
    let mut word = Word::default();
    let mut tone = Tone::None;
    let mut ok = true;
    for &ch in text {
        let lower = ch.to_lowercase().next().unwrap_or(ch);
        let caps = lower != ch;
        let Some((bare, t)) = syllable::split_tone(lower) else {
            ok = false;
            break;
        };
        if t != Tone::None {
            if tone != Tone::None {
                ok = false;
                break;
            }
            tone = t;
        }
        match syllable::letter_from_bare(bare, caps) {
            Some(l) => word.letters.push(l),
            None => {
                ok = false;
                break;
            }
        }
    }
    word.tone = tone;
    word.tone_at = syllable::tone_position(&word.letters, opts.modern_tone, opts.rules());
    if ok && word.render(opts) == text {
        let mut keys = Vec::new();
        for l in &word.letters {
            keys.push((l.base, l.caps));
            if l.circ {
                keys.push((l.base, l.caps));
            }
            if l.horn {
                keys.push(('w', l.caps));
            }
            if l.stroke {
                keys.push(('d', l.caps));
            }
        }
        if let Some(k) = tone.key() {
            keys.push((k, false));
        }
        // a word that already had marks is frozen if it can't be typed back the same way
        return (word, keys);
    }
    // text the engine cannot rebuild: keep it as is and type further keys literally
    let w = Word {
        letters: text
            .iter()
            .map(|&ch| {
                let lower = ch.to_lowercase().next().unwrap_or(ch);
                Letter::plain(lower, lower != ch)
            })
            .collect(),
        tone: Tone::None,
        frozen: true,
        tone_at: None,
    };
    (w, text.iter().map(|&c| (c, false)).collect())
}

/// f -> ph, j -> gi, w -> qu (start); g -> ng, h -> nh, k -> ch (end).
fn quick_consonants(word: &Word, opts: &Options) -> Option<Word> {
    if word.letters.len() < 2 {
        return None;
    }
    let mut w = word.clone();
    let mut changed = false;
    if opts.quick_start {
        let first = w.letters[0];
        let pair = match first.base {
            'f' => Some(('p', 'h')),
            'j' => Some(('g', 'i')),
            'w' => Some(('q', 'u')),
            _ => None,
        };
        if let (Some((a, b)), false) = (pair, first.circ || first.horn || first.stroke) {
            let caps2 = first.caps && w.letters.get(1).map(|l| l.caps).unwrap_or(false);
            w.letters[0] = Letter::plain(a, first.caps);
            w.letters.insert(1, Letter::plain(b, caps2));
            changed = true;
        }
    }
    if opts.quick_end {
        let n = w.letters.len();
        let last = w.letters[n - 1];
        let pair = match last.base {
            'g' => Some(('n', 'g')),
            'h' => Some(('n', 'h')),
            'k' => Some(('c', 'h')),
            _ => None,
        };
        if let Some((a, b)) = pair {
            if n >= 2 && w.letters[n - 2].is_vowel() {
                w.letters[n - 1] = Letter::plain(a, last.caps);
                w.letters.push(Letter::plain(b, last.caps));
                changed = true;
            }
        }
    }
    // only when that makes a Vietnamese syllable ("hag" -> "hang", not "rupiah" -> "rupianh")
    (changed && syllable::check(&w.letters, w.tone, opts.rules(), syllable::Check::Final)).then_some(w)
}
