//! The engine the app talks to: one key in, one instruction out.
//!
//! The engine remembers what it has put on screen since the last session reset
//! (mouse click, cursor key, Enter…). For each key it re-composes the current
//! word and answers either "let the key through" or "delete N characters and
//! type this instead". Backspace is always let through; the engine then
//! rebuilds the word from what is left on screen, so backspacing into a word
//! (even across a space) and adding a tone keeps working.

use crate::correct::Context;
use crate::learn::{self, Habit, Learned};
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
    /// The language of the two words before this one on the line, the last first.
    context: [Context; 2],
    /// The word before, if the next word could still change its language: "These" came out
    /// "Thế" until "are" comes; "this" stays until "nghiệm" makes it "thí".
    revisable: Option<Revisable>,
    /// The word just fixed by autocorrect or keep-English: Backspace twice puts back what
    /// Telex made of it (the first takes the space).
    undo: Option<Undo>,
    /// The word was put back by that undo: it stays exactly as it is.
    pinned: bool,
    /// The word was reached with Backspace: no autocorrect or keep-English for it ("ai ⌫ r" is ải).
    edited: bool,
    /// Habits learned from this person (see `learn`); the app saves and loads them.
    pub learned: Learned,
    /// The last word finished, while the next one may still be it typed again (a repair).
    last: Option<Finished>,
    /// A fix just undone with Backspace twice: learned from when the word is finished as it was
    /// put back.
    undone: Option<Undone>,
    /// The word before the current one (lowercase, "" if none or not just a space between).
    before: String,
}

#[derive(Clone, Debug)]
struct Undone {
    start: usize,
    keys: String,
    /// what was put back, and the fix taken off (lowercase)
    plain: String,
    fixed: String,
    before: String,
}

#[derive(Clone, Debug)]
struct Finished {
    start: usize,
    /// lowercase keys
    keys: String,
    /// lowercase, as it was left on screen
    shown: String,
    /// what Telex made of the keys (lowercase)
    telex: String,
    /// the keys are an English word and Telex made a Vietnamese one of them ("car": cả)
    two_language: bool,
    /// the keys made a real word as they were (Telex made a listed word, or they are English)
    made_a_word: bool,
    before: String,
}

#[derive(Clone, Debug)]
struct Undo {
    start: usize,
    fixed: Vec<char>,
    plain: Vec<char>,
    /// the word before the fix, to go on typing it after the first Backspace ("ata ⌫ s" is ất)
    word: Word,
    keys: Vec<(char, bool)>,
    space_gone: bool,
    /// the word before it (for what is learned when the fix is undone)
    before: String,
}

#[derive(Clone, Debug)]
struct Revisable {
    /// where the word starts in `line`, and how long it is on screen
    start: usize,
    len: usize,
    /// the other reading, and its language
    other: Vec<char>,
    to: Context,
    /// how far the word was from the other reading (always > 0)
    gap: f32,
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
            context: [Context::None; 2],
            revisable: None,
            undo: None,
            pinned: false,
            edited: false,
            learned: Learned::default(),
            last: None,
            undone: None,
            before: String::new(),
        }
    }

    /// The text the engine believes is on screen since the last reset (for tests).
    pub fn line(&self) -> &[char] {
        &self.line
    }

    /// Forget everything (mouse click, app switch, cursor moved).
    pub fn reset(&mut self) {
        self.line.clear();
        self.context = [Context::None; 2];
        self.revisable = None;
        self.undo = None;
        self.last = None;
        self.undone = None;
        self.before.clear();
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
        self.pinned = false;
        self.edited = false;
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
            Key::Backspace => self.backspace(),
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
        let mut old = self.word.render(&opts);
        // typing on after the first Backspace of a fix: on the word as it was before the fix
        if let Some(u) = self.undo.take() {
            let start = self.line.len() - self.word_len;
            if u.space_gone && start == u.start && self.line[start..] == u.fixed[..] {
                self.word = u.word;
                self.keys = u.keys;
                old = u.fixed;
            }
        }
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
        let revisable = self.revisable.take();
        self.undo = None;
        let mut finished_text: Option<String> = None;
        if self.word_len > 0 {
            let start = self.line.len() - self.word_len;
            let old = self.word.render(&opts);
            let mut text = old.clone();
            let mut smart = false;
            if !self.temp_off_engine && !self.pinned {
                if let Some((new, s)) = self.finish_word(&opts, printable) {
                    text = new;
                    smart = s;
                }
            }
            let lang = self.language_of(&text);
            let mut from = start;
            let mut tail = text.clone();
            // "These" came out "Thế": "are" now says it was English (and "this" + "nghiệm": thí)
            if let Some(r) = revisable {
                if lang == r.to
                    && r.start + r.len + 1 == start
                    && self.line[r.start + r.len] == ' '
                    && r.gap < crate::correct::next_word_lean() + crate::correct::pair_lean(&r.other.iter().flat_map(|c| c.to_lowercase()).collect::<String>(), &text.iter().flat_map(|c| c.to_lowercase()).collect::<String>())
                {
                    from = r.start;
                    tail = r.other.clone();
                    tail.push(' ');
                    tail.extend_from_slice(&text);
                    self.context[0] = r.to;
                    smart = false; // two words changed: no Backspace undo
                }
            }
            if smart && printable.is_some() && text != old {
                self.undo = Some(Undo {
                    start,
                    fixed: text.clone(),
                    plain: old.clone(),
                    word: self.word.clone(),
                    keys: self.keys.clone(),
                    space_gone: false,
                    before: self.before.clone(),
                });
            } else if let Some(typed) = self.rare_telex_word(&opts, printable, &text) {
                // "kaya" came out kây, a syllable hardly anyone writes: Backspace twice gives
                // the keys back (and twice that, they are a word of this person's)
                self.undo = Some(Undo {
                    start,
                    fixed: text.clone(),
                    plain: typed,
                    word: self.word.clone(),
                    keys: self.keys.clone(),
                    space_gone: false,
                    before: self.before.clone(),
                });
            }
            if self.line[from..] != tail[..] {
                let o = self.replace_tail(from, tail);
                out = Output { action: Action::ReplaceThenKey, ..o };
            }
            if printable == Some(' ') && !self.temp_off_engine {
                self.revisable = self.revisable_word(&opts, start, &text);
            }
            self.learn_from_word(&opts, printable, start, &old, &text, smart);
            self.context = [lang, self.context[0]];
            finished_text = Some(text.iter().flat_map(|c| c.to_lowercase()).collect());
        }
        if !matches!(printable, Some(' ' | ',' | ';' | ':' | '(' | ')' | '"' | '\'' | '-' | '.' | '?' | '!')) {
            // a new line or place: the words before say nothing
            self.context = [Context::None; 2];
        }
        self.before = match (printable, &finished_text) {
            (Some(' '), Some(t)) => t.clone(),
            _ => String::new(),
        };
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
            None => {
                self.line.clear();
                self.last = None;
                self.undone = None;
            }
        }
        out
    }

    /// The lowercase keys of the current word, if it is letters only (a capital first letter
    /// allowed) and could be one word.
    fn plain_keys(&self) -> Option<String> {
        let ok = (2..=11).contains(&self.keys.len())
            && self.keys.iter().all(|&(c, _)| c.is_ascii_lowercase())
            && self.keys[1..].iter().all(|&(_, caps)| !caps);
        ok.then(|| self.keys.iter().map(|&(c, _)| c).collect())
    }

    /// A word typed again where the last one was: what the person wanted for those keys.
    /// - a typo, now a real word close to it: the fix for those keys (and the kind of slip)
    /// - a two-language word, now the other reading: which one they mean after that word
    /// - anything else, now exactly the keys typed the first time: a word of their own
    ///
    /// Also: a Vietnamese word kept as typed says where this person puts the tone key.
    fn learn_from_word(&mut self, opts: &Options, printable: Option<char>, start: usize, old: &[char], text: &[char], smart: bool) {
        let last = self.last.take();
        if let Some(u) = self.undone.take() {
            let shown: String = text.iter().flat_map(|c| c.to_lowercase()).collect();
            if opts.learn && u.start == start && shown == u.plain {
                self.learn_from_undo(opts, &u);
            }
        }
        if !opts.learn || !matches!(printable, Some(' ' | ',' | '?' | '!' | '.')) || self.temp_off_engine {
            return;
        }
        let Some(keys) = self.plain_keys() else { return };
        let lower = |t: &[char]| -> String { t.iter().flat_map(|c| c.to_lowercase()).collect() };
        let (old_l, shown) = (lower(old), lower(text));
        let listed = |w: &str| crate::correct::listed(&w.chars().collect::<Vec<_>>(), opts);
        let real = |w: &str| listed(w) || crate::correct::is_english(w);
        // the last word stayed as Telex made it, and the person went on: if a fix was learned
        // for those keys after that word, the real word was meant there this time
        if let Some(l) = last.as_ref().filter(|l| l.start != start && l.shown == l.telex) {
            self.learned.add_word_fix(&l.before, &l.keys, &l.telex, false, 1);
        }
        if let Some(l) = last.filter(|l| l.start == start && shown != l.shown) {
            if l.two_language && (shown == l.keys || shown == l.telex) {
                // "car" came out cả and they made it "car" (or "test" stayed and they made it tét)
                self.learned.add_context(&l.before, &l.keys, shown == l.keys, learn::CORRECTED);
            } else if l.keys != keys && real(&shown) && learn::distance(&l.keys, &keys, 2) <= 2 {
                // a typo, or keys that made some other word ("naf": nà, "lad", "tots": tót) when
                // this person meant this one
                if l.made_a_word {
                    // "vij" is vị: only after this word
                    self.learned.add_word_fix(&l.before, &l.keys, &shown, true, 1);
                } else {
                    self.learned.add(&l.keys, Habit::Fix(shown.clone()), learn::RETYPE);
                }
                if let Some(kind) = learn::slip_kind(&l.keys, &keys) {
                    self.learned.add_slip(kind);
                }
            } else if l.keys == keys && shown == l.telex && l.shown != l.telex {
                // a fix after this word came out, and they typed the same keys again for the real word
                self.learned.add_word_fix(&l.before, &l.keys, &l.shown, false, learn::CORRECTED);
            } else if shown == l.keys && !real(&shown) {
                self.learned.add(&l.keys, Habit::Keys, learn::RETYPE);
            }
        }
        // where this person puts the tone key and the hat: from Vietnamese words they keep
        if !smart && !self.edited && !shown.is_ascii() && listed(&shown) && !crate::correct::is_english(&keys) {
            let (early, late) = crate::correct::typing_order(&keys, &text.iter().flat_map(|c| c.to_lowercase()).collect::<Vec<_>>());
            self.learned.add_style(early, late);
        }
        let two_language = self.two_language(&keys, &old_l, opts);
        let made_a_word = listed(&old_l) || crate::correct::is_english(&keys);
        self.last = Some(Finished { start, keys, shown, telex: old_l, two_language, made_a_word, before: self.before.clone() });
    }

    /// A fix was undone and the word left as it was put back.
    fn learn_from_undo(&mut self, opts: &Options, u: &Undone) {
        let keys = &u.keys;
        if u.plain == *keys {
            // the keys themselves: a word of their own ("kaya", not kây)
            self.learned.add(keys, Habit::Keys, learn::UNDO);
        } else if self.two_language(keys, &u.plain, opts) {
            // a two-language word: what they meant depends on the word before
            self.learned.add_context(&u.before, keys, false, learn::CORRECTED);
        } else if self.learned.has_word_fix(&u.before, keys) {
            // a fix learned after this word, for keys that make a real word: wrong here
            self.learned.add_word_fix(&u.before, keys, &u.fixed, false, learn::CORRECTED);
        } else {
            self.learned.add(keys, Habit::Plain, learn::UNDO);
        }
    }

    /// The keys as typed, if Telex made of them (`text`) a syllable rarer than one in a million
    /// words and the keys don't read clearly as Vietnamese: maybe a word of their own.
    fn rare_telex_word(&self, opts: &Options, printable: Option<char>, text: &[char]) -> Option<Vec<char>> {
        if !opts.learn || self.temp_off_engine || self.pinned || !matches!(printable, Some(' ' | ',' | '?' | '!')) {
            return None;
        }
        let keys = self.plain_keys()?;
        let typed: Vec<char> = self.keys.iter().map(|&(c, caps)| if caps { c.to_ascii_uppercase() } else { c }).collect();
        if typed == text {
            return None;
        }
        let lower: Vec<char> = text.iter().flat_map(|c| c.to_lowercase()).collect();
        let rare = crate::correct::vietnamese_score(&lower, opts).is_some_and(|v| v < 0.0);
        (rare && crate::correct::vietnamese_keys_score(&keys) < 4.0).then_some(typed)
    }

    /// The keys are an English word, and Telex made a different Vietnamese word of them.
    fn two_language(&self, keys: &str, telex: &str, opts: &Options) -> bool {
        keys != telex && crate::correct::is_english(keys) && crate::correct::listed(&telex.chars().collect::<Vec<_>>(), opts)
    }

    /// How much this person leans to English for these keys after the word before.
    fn personal_lean(&self, opts: &Options, raw: &str) -> f32 {
        if opts.learn {
            self.learned.context_lean(&self.before, raw)
        } else {
            0.0
        }
    }

    /// The current word's keys make a real word as they are: what Telex makes of them is a
    /// Vietnamese word, or they are an English one.
    fn keys_make_a_word(&self, opts: &Options, keys: &str) -> bool {
        let open = self.word.open_uo();
        let shown: Vec<char> = open.as_ref().unwrap_or(&self.word).render(opts).iter().flat_map(|c| c.to_lowercase()).collect();
        crate::correct::listed(&shown, opts) || crate::correct::is_english(keys)
    }

    /// What this person taught the engine about the current word's keys.
    fn learned_word(&self, opts: &Options, printable: Option<char>) -> Option<Option<Vec<char>>> {
        if !opts.learn || self.edited || self.temp_off_spelling {
            return None;
        }
        let keys = self.plain_keys()?;
        // (fixes also before a full stop: this person's own evidence, not a guess)
        let ends = matches!(printable, Some(' ' | ',' | '?' | '!' | '.'));
        let with_caps = |w: &str| {
            let mut fixed: Vec<char> = w.chars().collect();
            if self.keys[0].1 {
                let up: Vec<char> = fixed[0].to_uppercase().collect();
                fixed.splice(0..1, up);
            }
            fixed
        };
        let habit = self.learned.get(&keys);
        // keys that make a real word themselves ("vij" is vị) are fixed only after a word they
        // were repaired after, never everywhere: a word the person meant must not become another
        if !matches!(habit, Some(Habit::Plain | Habit::Keys)) && self.keys_make_a_word(opts, &keys) {
            return match self.learned.word_fix(&self.before, &keys) {
                Some(w) if ends => Some(Some(with_caps(w))),
                _ => None,
            };
        }
        match habit? {
            Habit::Plain => Some(None),
            Habit::Fix(w) if ends => Some(Some(with_caps(w))),
            Habit::Fix(_) => None,
            Habit::Keys => Some(Some(self.keys.iter().map(|&(c, caps)| if caps { c.to_ascii_uppercase() } else { c }).collect())),
        }
    }

    /// Replace `line[from..]` on screen with `tail`.
    fn replace_tail(&mut self, from: usize, tail: Vec<char>) -> Output {
        let old = &self.line[from..];
        let prefix = old.iter().zip(tail.iter()).take_while(|(a, b)| a == b).count();
        let out = Output { action: Action::Replace, backspaces: old.len() - prefix, text: tail[prefix..].to_vec() };
        self.line.truncate(from);
        self.line.extend_from_slice(&tail);
        self.word_len = 0;
        out
    }

    /// The word just finished at `start` as `text`, if the next word could still make it English.
    fn revisable_word(&self, opts: &Options, start: usize, text: &[char]) -> Option<Revisable> {
        if !opts.keep_english || !opts.spell_check || self.word.frozen || self.temp_off_spelling {
            return None;
        }
        if self.keys.len() < 2 || self.keys.iter().any(|&(c, _)| !c.is_ascii_lowercase()) {
            return None;
        }
        let typed: Vec<char> = self.keys.iter().map(|&(c, caps)| if caps { c.to_ascii_uppercase() } else { c }).collect();
        let raw: String = self.keys.iter().map(|&(c, _)| c).collect();
        let lean = crate::correct::context_lean(&self.context) + self.personal_lean(opts, &raw) + crate::correct::pair_lean(&self.before, &raw);
        // kept English: stays (going back to Vietnamese on the next word cost more than it fixed:
        // "cái test này" is common, "this nghiệm" is not)
        if typed == text {
            return None;
        }
        let lower: Vec<char> = text.iter().flat_map(|c| c.to_lowercase()).collect();
        // only at the start of a sentence or after English: "quên enable" stays
        let margin = crate::correct::english_margin(&raw, &lower, lean, opts, &self.learned.style)?;
        (margin <= 0.0 && lean >= 0.0).then_some(Revisable { start, len: text.len(), other: typed, to: Context::English, gap: -margin })
    }

    /// What the word should become at a word break, if anything, and whether that was a
    /// guess (autocorrect, keep English) that Backspace may undo.
    fn finish_word(&self, opts: &Options, printable: Option<char>) -> Option<(Vec<char>, bool)> {
        let rules = opts.rules();
        if let Some(w) = crate::loanwords::lookup(&self.keys) {
            return Some((w, false));
        }
        if !self.word.frozen && (opts.quick_start || opts.quick_end) {
            if let Some(w) = quick_consonants(&self.word, opts) {
                return Some((w.render(opts), false));
            }
        }
        // what this person taught: these keys left alone, or fixed their way
        match self.learned_word(opts, printable) {
            Some(None) => return None,
            Some(Some(w)) => return Some((w, true)),
            None => {}
        }
        let open = self.word.open_uo();
        let shown = open.as_ref().unwrap_or(&self.word);
        if let Some(keys) = self.english_keys(opts, &shown.render(opts), printable) {
            return Some((keys, true));
        }
        let valid = syllable::check(&self.word.letters, self.word.tone, rules, syllable::Check::Final);
        // not Vietnamese, or marked like no real word ("nguòi", "nguờ"): maybe a slip
        let slip = !valid || (shown.has_marks() && !syllable::check(&shown.letters, shown.tone, rules, syllable::Check::Exact));
        if slip {
            if let Some(w) = self.autocorrect(opts, printable) {
                return Some((w, true));
            }
        }
        if let Some(w) = open {
            return Some((w.render(opts), false));
        }
        // marks, or keys used up (a doubled tone key: "issue" -> "isue"), and not Vietnamese;
        // but a doubled tone key that gives an English word was meant ("tesst" -> "test")
        let used_up = self.word.letters.len() < self.keys.len() && {
            let shown: String = self.word.render(opts).iter().flat_map(|c| c.to_lowercase()).collect();
            !crate::correct::is_english(&shown)
        };
        if opts.restore_invalid && opts.spell_check && (self.word.has_marks() || used_up) {
            if !valid {
                return Some((self.keys.iter().map(|&(c, caps)| if caps { c.to_ascii_uppercase() } else { c }).collect(), false));
            }
        }
        None
    }

    /// The keys as typed, if they are an English word that should stay ("test", not "tét").
    fn english_keys(&self, opts: &Options, shown: &[char], printable: Option<char>) -> Option<Vec<char>> {
        // (a word frozen by a doubled tone key still counts: "off" came out "of")
        // after Backspace into the word only the Telex rules apply
        if !opts.keep_english || !opts.spell_check || self.temp_off_spelling || self.edited {
            return None;
        }
        if self.keys.len() < 2 || self.keys.iter().any(|&(c, _)| !c.is_ascii_lowercase()) {
            return None;
        }
        let typed: Vec<char> = self.keys.iter().map(|&(c, caps)| if caps { c.to_ascii_uppercase() } else { c }).collect();
        if typed == shown {
            return None;
        }
        let raw: String = self.keys.iter().map(|&(c, _)| c).collect();
        // a doubled tone key took its mark back, and that is the English word: "carr" is car
        // (not the rare name Carr), as "tesst" is test; "off" is still off
        let shown_l: String = shown.iter().flat_map(|c| c.to_lowercase()).collect();
        let telex_far_commoner = match (crate::correct::english_score(&shown_l), crate::correct::english_score(&raw)) {
            (Some(t), Some(r)) => t - r > 4.0,
            (Some(_), None) => true,
            _ => false,
        };
        if telex_far_commoner && self.word.letters.len() < self.keys.len() {
            return None;
        }
        // doesn't, didn't, it's, there's: an apostrophe after an English word
        if printable == Some('\'') && (crate::correct::is_english(&raw) || crate::correct::is_english(&format!("{raw}t"))) {
            return Some(typed);
        }
        let lower: Vec<char> = shown.iter().flat_map(|c| c.to_lowercase()).collect();
        // UX, CORS, ROAS: capitals that only make a rare syllable are an abbreviation
        if self.keys.iter().all(|&(_, caps)| caps) && crate::correct::vietnamese_score(&lower, opts).is_some_and(|v| v < 0.0) {
            return Some(typed);
        }
        // Sapa, Momo, kaya: no English word, but clearly foreign, and Telex made no common syllable
        if !crate::correct::is_english(&raw) && crate::correct::keep_foreign(&raw, &lower, opts) {
            return Some(typed);
        }
        let lean = crate::correct::context_lean(&self.context) + self.personal_lean(opts, &raw) + crate::correct::pair_lean(&self.before, &raw);
        (crate::correct::english_margin(&raw, &lower, lean, opts, &self.learned.style)? > 0.0).then_some(typed)
    }

    /// What the finished word says about the language being written.
    fn language_of(&self, text: &[char]) -> Context {
        let lower: String = text.iter().flat_map(|c| c.to_lowercase()).collect();
        if !lower.is_ascii() {
            return Context::Vietnamese;
        }
        if !lower.chars().all(|c| c.is_ascii_lowercase()) {
            return Context::None;
        }
        // "kia", "to", "me" are words in both: they say nothing
        let chars: Vec<char> = lower.chars().collect();
        match (crate::correct::is_english(&lower), crate::correct::listed(&chars, &self.opts)) {
            (true, false) => Context::English,
            (false, true) => Context::Vietnamese,
            _ => Context::None,
        }
    }

    /// Autocorrect at the end of a word that is not Vietnamese (see `correct`).
    fn autocorrect(&self, opts: &Options, printable: Option<char>) -> Option<Vec<char>> {
        if !opts.autocorrect || !opts.spell_check || self.word.frozen || self.temp_off_spelling || self.edited {
            return None;
        }
        // only a space or , ? ! ends the word: not . / - _ : @ (file.txt, URLs, names in code)
        if !matches!(printable, Some(' ' | ',' | '?' | '!')) {
            return None;
        }
        // a syllable is at most 10 keys (nghieeengs); longer is no slip of one
        if self.keys.len() < 3 || self.keys.len() > 11 || self.keys.iter().any(|&(c, _)| !c.is_ascii_lowercase()) {
            return None;
        }
        // the word starts after a space, an opening bracket or quote, or at the start of the line
        let start = self.line.len() - self.word_len;
        let before = &self.line[..start];
        if !matches!(before.last(), None | Some(' ' | '\t' | '(' | '"' | '\'')) {
            return None;
        }
        // a capital only as the first letter of a sentence (not names: Nguyen, Hieu)
        let first_caps = self.keys[0].1;
        if self.keys[1..].iter().any(|&(_, caps)| caps) {
            return None;
        }
        if first_caps {
            let mut t = before.iter().rev().skip_while(|c| **c == ' ');
            if !matches!(t.next(), None | Some('.' | '?' | '!')) {
                return None;
            }
        }
        let raw: Vec<char> = self.keys.iter().map(|&(c, _)| c).collect();
        let raw_s: String = raw.iter().collect();
        // an English word, or keys that read clearly as some other foreign word: no slip
        if crate::correct::is_english(&raw_s) || crate::correct::looks_foreign(&raw_s) {
            return None;
        }
        let style = if opts.learn { self.learned.style } else { crate::learn::Style::default() };
        let mut fixed = crate::correct::fix(&raw, opts, &style)?;
        if first_caps {
            let up: Vec<char> = fixed[0].to_uppercase().collect();
            fixed.splice(0..1, up);
        }
        Some(fixed)
    }

    fn backspace(&mut self) -> Output {
        self.revisable = None;
        if let Some(mut u) = self.undo.take() {
            let end = u.start + u.fixed.len();
            if !u.space_gone && self.line.len() == end + 1 && self.line[u.start..end] == u.fixed[..] {
                // the first Backspace takes the space; the second puts the word back
                u.space_gone = true;
                self.undo = Some(u);
            } else if u.space_gone && self.line.len() == end && self.line[u.start..] == u.fixed[..] {
                // undone: these keys are better left as Telex makes them (or the fix learned
                // for them was wrong)
                // learned only once the word is left like that (not when they go on to retype it)
                if self.opts.learn && (2..=11).contains(&u.keys.len()) && u.keys.iter().all(|&(c, _)| c.is_ascii_lowercase()) {
                    self.undone = Some(Undone {
                        start: u.start,
                        keys: u.keys.iter().map(|&(c, _)| c).collect(),
                        plain: u.plain.iter().flat_map(|c| c.to_lowercase()).collect(),
                        fixed: u.fixed.iter().flat_map(|c| c.to_lowercase()).collect(),
                        before: u.before.clone(),
                    });
                }
                self.last = None;
                let out = self.replace_tail(u.start, u.plain.clone());
                let (word, keys) = word_from_text(&u.plain, &self.word_opts());
                self.word = word;
                self.keys = keys;
                self.word_len = u.plain.len();
                self.pinned = true;
                return out;
            }
        }
        self.pinned = false;
        if self.line.is_empty() {
            self.new_word();
            return Output::pass();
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
        self.edited = true;
        Output::pass()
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
