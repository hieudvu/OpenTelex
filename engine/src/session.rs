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
    /// A fix waiting on what follows a full stop (see `Pending`).
    pending: Option<Pending>,
    /// The word before, a slip of two or more words about as likely: the next word may tell.
    unsure: Option<Unsure>,
}

/// A word left as typed because autocorrect could not choose between fixes ("tooid": tôi, tối).
/// The word after it chooses, if it goes with one of them ("nay": tối nay); Backspace twice
/// then puts both back as they were.
#[derive(Clone, Debug)]
struct Unsure {
    start: usize,
    /// as left on screen
    shown: Vec<char>,
    /// lowercase keys
    keys: String,
    fixes: Vec<(Vec<char>, f32)>,
    first_caps: bool,
}

/// A word autocorrect would fix, ended by a full stop: file.txt, example.com, v1.2 or the end
/// of a sentence? It stays as Telex made it until the next key says: a space, Enter or Tab
/// fixes it (Backspace twice undoes that, as any fix); anything else leaves it as it would have
/// been without autocorrect.
#[derive(Clone, Debug)]
struct Pending {
    start: usize,
    /// as Telex made it, on screen
    shown: Vec<char>,
    fix: Vec<char>,
    /// what it becomes if the full stop was not the end of a sentence (the keys put back), if
    /// not `shown`
    fallback: Option<Vec<char>>,
    /// what Backspace twice puts back
    plain: Vec<char>,
    word: Word,
    keys: Vec<(char, bool)>,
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
    /// a regional spelling fix: the keys of the word it changed
    regional: Option<String>,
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
    /// left exactly as put back by Backspace twice
    pinned: bool,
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
    /// a fix of the word before by this one (regional spelling, or a slip the next word
    /// settled): the keys of the word it changed (`plain` may be two words)
    regional: Option<String>,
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
            pending: None,
            unsure: None,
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
        self.pending = None;
        self.unsure = None;
        self.new_word();
    }

    /// The cursor was put right after `before`, text already on screen (read by the app, e.g.
    /// through Accessibility, after a click or an arrow key): carry on with the word that ends
    /// it, so a tone or mark key changes that word ("giua" then x: "giũa") instead of
    /// starting a new one.
    pub fn resume(&mut self, before: &str) {
        self.reset();
        self.upper = Upper::Off;
        let chars: Vec<char> = before.chars().collect();
        self.line = chars[chars.len().saturating_sub(64)..].to_vec();
        let start = self.line.iter().rposition(|&ch| !is_word_char(ch)).map(|i| i + 1).unwrap_or(0);
        let text: Vec<char> = self.line[start..].to_vec();
        if text.is_empty() {
            return;
        }
        let (word, keys) = word_from_text(&text, &self.word_opts());
        self.word = word;
        self.keys = keys;
        self.word_len = text.len();
        // not typed here: nothing to learn from it, nothing to autocorrect
        self.edited = true;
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
        if let Some(p) = self.pending.take() {
            return self.after_full_stop(p, key, mods);
        }
        self.key_now(key, mods)
    }

    /// The key after a word that autocorrect would fix and a full stop (or more: "...").
    fn after_full_stop(&mut self, p: Pending, key: Key, mods: Modifiers) -> Output {
        let end = p.start + p.shown.len();
        let ok = self.word_len == 0
            && self.line.len() > end
            && self.line[p.start..end] == p.shown[..]
            && self.line[end..].iter().all(|&c| c == '.');
        if !ok {
            return self.key_now(key, mods);
        }
        let dots: Vec<char> = self.line[end..].to_vec();
        match key {
            Key::Char(c) if shifted(c, mods.shift) == '.' => {
                self.pending = Some(p);
                self.key_now(key, mods)
            }
            // the end of a sentence: fix it now ("giẵ. " is giữa. )
            Key::Char(' ') | Key::Enter | Key::Tab => {
                let mut fixed = p.fix.clone();
                fixed.extend_from_slice(&dots);
                let first = self.replace_tail(p.start, fixed.clone());
                if let Some(l) = self.last.as_mut().filter(|l| l.start == p.start) {
                    l.shown = p.fix.iter().flat_map(|c| c.to_lowercase()).collect();
                }
                let second = self.key_now(key, mods);
                if key == Key::Char(' ') {
                    let mut plain = p.plain;
                    plain.extend_from_slice(&dots);
                    self.undo = Some(Undo {
                        start: p.start,
                        fixed,
                        plain,
                        word: p.word,
                        keys: p.keys,
                        space_gone: false,
                        before: p.before,
                        regional: None,
                    });
                }
                chain(first, second)
            }
            // file.txt, giawx.com: as it would have been at once without autocorrect
            Key::Char(_) => match p.fallback {
                Some(mut f) => {
                    f.extend_from_slice(&dots);
                    let first = self.replace_tail(p.start, f);
                    let second = self.key_now(key, mods);
                    chain(first, second)
                }
                None => self.key_now(key, mods),
            },
            _ => self.key_now(key, mods),
        }
    }

    fn key_now(&mut self, key: Key, mods: Modifiers) -> Output {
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
        let unsure_before = self.unsure.take();
        self.undo = None;
        let mut finished_text: Option<String> = None;
        if self.word_len > 0 {
            let mut start = self.line.len() - self.word_len;
            let old = self.word.render(&opts);
            let mut text = old.clone();
            let mut smart = false;
            let mut deferred: Option<Pending> = None;
            let mut unsure = None;
            if !self.temp_off_engine && !self.pinned {
                let mut fix = None;
                let finished = self.finish_word(&opts, printable, &mut fix, &mut unsure);
                if let Some(fix) = fix {
                    // a full stop: the fix waits for the next key; the word is left as it would
                    // be without autocorrect, but keys put back only once it is no sentence end
                    let mut shown = old.clone();
                    let mut fallback = None;
                    match finished {
                        Some((w, _)) if w == self.typed_keys() => fallback = Some(w),
                        Some((w, _)) => shown = w,
                        None => {}
                    }
                    text = shown.clone();
                    let plain = self.before_fix(&opts, &shown);
                    deferred = Some(Pending {
                        start,
                        shown,
                        fix,
                        fallback,
                        plain,
                        word: self.word.clone(),
                        keys: self.keys.clone(),
                        before: self.before.clone(),
                    });
                } else if let Some((new, s)) = finished {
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
            // the word before was a slip of two words or more: this one chooses ("tooid nay")
            let mut regional = None;
            if let Some(u) = unsure_before {
                let end = u.start + u.shown.len();
                if from == start && lang == Context::Vietnamese && end + 1 == start && self.line[u.start..end] == u.shown[..] && self.line[end] == ' ' {
                    let next: String = text.iter().flat_map(|c| c.to_lowercase()).collect();
                    if let Some(w) = crate::correct::resolve(&u.fixes, &next) {
                        let plain: Vec<char> = self.line[u.start..start].iter().chain(old.iter()).copied().collect();
                        let mut t = with_capital(w, u.first_caps);
                        t.push(' ');
                        start = u.start + t.len();
                        t.extend_from_slice(&text);
                        from = u.start;
                        tail = t;
                        self.context[0] = Context::Vietnamese;
                        regional = Some((u.keys, plain));
                    }
                }
            }
            // regional spelling: "nàm việc" -> làm việc, by the word next to it
            if from == start && text == old {
                if let Some((f, t, keys)) = self.regional_fix(&opts, printable, start, &text) {
                    let plain = self.line[f..start].iter().chain(old.iter()).copied().collect::<Vec<char>>();
                    if f == start {
                        text = t.clone();
                    } else {
                        // the word before changed ("gì" for "dì" may be longer): this one moves
                        start = f + t.len() - text.len();
                    }
                    from = f;
                    tail = t;
                    regional = Some((keys, plain));
                }
            }
            if let Some((keys, plain)) = regional {
                self.undo = Some(Undo {
                    start: from,
                    fixed: tail.clone(),
                    plain,
                    word: self.word.clone(),
                    keys: self.keys.clone(),
                    space_gone: false,
                    before: self.before.clone(),
                    regional: Some(keys),
                });
            } else if smart && printable.is_some() && text != old {
                self.undo = Some(Undo {
                    start,
                    fixed: text.clone(),
                    plain: self.before_fix(&opts, &old),
                    word: self.word.clone(),
                    keys: self.keys.clone(),
                    space_gone: false,
                    before: self.before.clone(),
                    regional: None,
                });
            } else if deferred.is_some() {
                // (Backspace twice undoes the fix once it is made)
            } else if let Some(typed) = self.quick_telex_keys(&opts, printable, &text) {
                // "kkoong" came out không by Quick Telex: Backspace twice gives the keys back
                // (and twice that, they stay as typed)
                self.undo = Some(Undo {
                    start,
                    fixed: text.clone(),
                    plain: typed,
                    word: self.word.clone(),
                    keys: self.keys.clone(),
                    space_gone: false,
                    before: self.before.clone(),
                    regional: None,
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
                    regional: None,
                });
            }
            if self.line[from..] != tail[..] {
                let o = self.replace_tail(from, tail);
                out = Output { action: Action::ReplaceThenKey, ..o };
            }
            if printable == Some(' ') && !self.temp_off_engine {
                self.revisable = self.revisable_word(&opts, start, &text);
                if let (Some(fixes), true) = (unsure, from == start) {
                    self.unsure = Some(Unsure { start, shown: text.clone(), keys: self.keys.iter().map(|&(c, _)| c).collect(), fixes, first_caps: self.keys[0].1 });
                }
            }
            self.learn_from_word(&opts, printable, start, &old, &text, smart);
            self.context = [lang, self.context[0]];
            finished_text = Some(text.iter().flat_map(|c| c.to_lowercase()).collect());
            self.pending = deferred;
        } else if let Some(u) = self.undone.take() {
            // a fix undone back to "giẵ." and left so
            let end = self.line.len();
            self.settle_undone(&opts, u, end);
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
            self.settle_undone(opts, u, start);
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
        self.last = Some(Finished { start, keys, shown, telex: old_l, two_language, made_a_word, before: self.before.clone(), pinned: self.pinned });
    }

    /// A word is finished at `start` after a fix was undone: learned from if what was put back
    /// is still there (a full stop after it allowed).
    fn settle_undone(&mut self, opts: &Options, u: Undone, start: usize) {
        // (from where the fix started: a regional fix may have changed the word before)
        let shown: String = self.line.get(u.start..).unwrap_or_default().iter().flat_map(|c| c.to_lowercase()).collect();
        if opts.learn && u.start <= start && shown.trim_end_matches('.') == u.plain {
            self.learn_from_undo(opts, &u);
        }
    }

    /// A fix was undone and the word left as it was put back.
    fn learn_from_undo(&mut self, opts: &Options, u: &Undone) {
        let keys = &u.keys;
        if let Some(k) = &u.regional {
            // a fix of the word before undone: those keys are the word meant (as Telex makes
            // them; as typed when that is what was put back: "tooid nay")
            let as_typed = u.plain.split(' ').next() == Some(k.as_str());
            self.learned.add(k, if as_typed { Habit::Keys } else { Habit::Plain }, learn::UNDO);
        } else if u.plain == *keys {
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

    /// The keys as typed, if Quick Telex changed them ("kkoong" is không) and they are on screen
    /// as it made them.
    fn quick_telex_keys(&self, opts: &Options, printable: Option<char>, text: &[char]) -> Option<Vec<char>> {
        if self.temp_off_engine || self.pinned || printable.is_none() || !self.quick_expanded(opts) || self.word.render(opts) != text {
            return None;
        }
        Some(self.typed_keys())
    }

    /// Quick Telex doubled the first key into two letters ("kk" is kh).
    fn quick_expanded(&self, opts: &Options) -> bool {
        opts.quick_telex
            && !self.temp_off_engine
            && self.keys.len() >= 2
            && self.keys[0].0 == self.keys[1].0
            && "cgknqpt".contains(self.keys[0].0)
            && self.word.letters.get(1).is_some_and(|l| l.base != self.keys[0].0)
    }

    /// What Backspace twice puts back for a fixed word that Telex had made `shown`: that, but
    /// the keys when Quick Telex made of them something that is no word ("ttreen": thrên), as
    /// that is no more what was typed. A word it made stays ("ccos" fixed to có: back to chó).
    fn before_fix(&self, opts: &Options, shown: &[char]) -> Vec<char> {
        let lower: Vec<char> = shown.iter().flat_map(|c| c.to_lowercase()).collect();
        if self.quick_expanded(opts) && !crate::correct::known_syllable(&lower) {
            self.typed_keys()
        } else {
            shown.to_vec()
        }
    }

    /// The keys as typed, with their capitals.
    fn typed_keys(&self) -> Vec<char> {
        self.keys.iter().map(|&(c, caps)| if caps { c.to_ascii_uppercase() } else { c }).collect()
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
    /// At a full stop, a fix autocorrect would make at a space goes in `deferred` instead, and
    /// the rest is what the word becomes if it is not made.
    /// A slip of two or more words about as likely goes in `unsure` (the next word may choose).
    fn finish_word(&self, opts: &Options, printable: Option<char>, deferred: &mut Option<Vec<char>>, unsure: &mut Option<Vec<(Vec<char>, f32)>>) -> Option<(Vec<char>, bool)> {
        let rules = opts.rules();
        if let Some(w) = crate::loanwords::lookup(&self.keys) {
            return Some((w, false));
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
        // "ccos" came out chó by Quick Telex: có with the first key pressed twice, when that
        // is far the commoner word
        if let Some(w) = self.doubled_first_key(opts, printable, &shown.render(opts)) {
            return Some((w, true));
        }
        let valid = syllable::check(&self.word.letters, self.word.tone, rules, syllable::Check::Final);
        // not Vietnamese, or marked like no real word ("nguòi", "nguờ"): maybe a slip
        // a doubled first key (Quick Telex: "nnhaf" is nghà, "ggif" giì) or a tripled one
        // ("khooong" is khoong, as xoong) that made a syllable no one writes
        let unknown = !crate::correct::known_syllable(&shown.render(opts).iter().flat_map(|c| c.to_lowercase()).collect::<Vec<_>>());
        // or marks that made a syllable no one writes ("muốm", "sầng")
        let slip = !valid
            || (shown.has_marks() && !syllable::check(&shown.letters, shown.tone, rules, syllable::Check::Exact))
            || (unknown && (shown.has_marks() || self.quick_expanded(opts) || self.word.frozen));
        if slip {
            match self.autocorrect(opts, printable) {
                crate::correct::Fix::Sure(w) => return Some((w, true)),
                crate::correct::Fix::Unsure(fixes) => *unsure = Some(fixes),
                crate::correct::Fix::None => {}
            }
            if printable == Some('.') {
                *deferred = self.autocorrect(opts, Some(' ')).sure();
            }
        }
        if let Some(w) = open {
            return Some((w.render(opts), false));
        }
        // marks that make a syllable no one writes, from keys that don't read clearly as
        // Vietnamese: the keys were meant ("nginx" is no ngĩn; "fos" no fó)
        if let Some(keys) = self.unknown_syllable_keys(opts, valid) {
            return Some((keys, true));
        }
        // marks, or keys used up (a doubled tone key: "issue" -> "isue"), and not Vietnamese;
        // but a doubled tone key that gives an English word was meant ("tesst" -> "test")
        let used_up = self.word.letters.len() < self.keys.len() && {
            let shown: String = self.word.render(opts).iter().flat_map(|c| c.to_lowercase()).collect();
            !crate::correct::is_english(&shown)
        };
        // (Quick Telex counts as a mark: "TTL" is no "THL")
        if opts.restore_invalid && opts.spell_check && (self.word.has_marks() || used_up || self.quick_expanded(opts)) {
            if !valid {
                return Some((self.keys.iter().map(|&(c, caps)| if caps { c.to_ascii_uppercase() } else { c }).collect(), false));
            }
        }
        None
    }

    /// The keys as typed, if Telex marked them into a syllable that is in no list.
    fn unknown_syllable_keys(&self, opts: &Options, valid: bool) -> Option<Vec<char>> {
        if !opts.restore_invalid || !opts.spell_check || !valid || self.word.frozen || !self.word.has_marks() || self.temp_off_spelling || self.edited {
            return None;
        }
        if self.keys.iter().any(|&(c, _)| !c.is_ascii_lowercase()) {
            return None;
        }
        let shown: Vec<char> = self.word.render(opts).iter().flat_map(|c| c.to_lowercase()).collect();
        let raw: String = self.keys.iter().map(|&(c, _)| c).collect();
        if crate::correct::seen_syllable(&shown) || crate::correct::vietnamese_keys_score(&raw) >= 6.0 {
            return None;
        }
        Some(self.keys.iter().map(|&(c, caps)| if caps { c.to_ascii_uppercase() } else { c }).collect())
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
        // max_retries, print(x), args[0], key=value: an English word stuck to what follows it is code
        if matches!(printable, Some('_' | '(' | '[' | '{' | '=' | '/' | '\\' | '@')) && crate::correct::is_english(&raw) {
            return Some(typed);
        }
        // Rust, Swift, Go mid-sentence: a capital that does not start a sentence on an English
        // word is a name (of a language, a product…), not "Rút"
        if self.keys[0].1 && self.keys[1..].iter().all(|&(_, caps)| !caps) && crate::correct::is_english(&raw) {
            let start = self.line.len().saturating_sub(self.word_len);
            let sentence_start = matches!(self.line[..start].iter().rev().find(|c| **c != ' '), None | Some('.' | '?' | '!' | '\n'));
            if !sentence_start {
                return Some(typed);
            }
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
        match (crate::correct::english_score(&lower), crate::correct::vietnamese_score(&chars, &self.opts).filter(|_| crate::correct::listed(&chars, &self.opts))) {
            (Some(_), None) => Context::English,
            (None, Some(_)) => Context::Vietnamese,
            // a word of both ("em", "con", "cho"): of the one where it is far commoner
            (Some(en), Some(vi)) if vi - en >= 1.4 => Context::Vietnamese,
            _ => Context::None,
        }
    }

    /// A regional spelling fix at the end of the current word (shown as `text`, from `start`):
    /// where the change starts, the text from there, and the keys of the word changed.
    fn regional_fix(&self, opts: &Options, printable: Option<char>, start: usize, text: &[char]) -> Option<(usize, Vec<char>, String)> {
        if !opts.regional || !opts.spell_check || self.word.frozen || self.temp_off_spelling || self.temp_off_engine || self.pinned || self.edited {
            return None;
        }
        if !matches!(printable, Some(' ' | ',' | '?' | '!')) {
            return None;
        }
        let keys = self.plain_keys()?;
        let lower: String = text.iter().flat_map(|c| c.to_lowercase()).collect();
        // keys that make no Vietnamese word as typed, English or foreign keys, and keys this
        // person put back before: not ours
        let lower_chars: Vec<char> = lower.chars().collect();
        let left_alone = |k: &str| opts.learn && matches!(self.learned.get(k), Some(Habit::Plain | Habit::Keys));
        // keys that are also an English word ("chung", "lam") only next to a word with marks
        let vietnamese = |k: &str, w: &[char], other: &str| {
            crate::correct::vietnamese_score(w, opts).is_some()
                && !crate::correct::looks_foreign(k)
                && (!crate::correct::is_english(k) || !other.is_ascii())
        };
        if crate::correct::vietnamese_score(&lower_chars, opts).is_none() || crate::correct::looks_foreign(&keys) || left_alone(&keys) {
            return None;
        }
        // a capital only for the first word of a sentence, and kept
        let sentence_start = |at: usize| matches!(self.line[..at].iter().rev().find(|c| **c != ' '), None | Some('.' | '?' | '!'));
        let recase = |shown: &[char], w: &str| -> Option<Vec<char>> {
            let mut out: Vec<char> = w.chars().collect();
            if shown[1..].iter().any(|c| c.is_uppercase()) {
                return None;
            }
            if shown[0].is_uppercase() {
                out.splice(0..1, out[0].to_uppercase().collect::<Vec<_>>());
            }
            Some(out)
        };
        let starts_ok = |at: usize| matches!(at.checked_sub(1).map(|i| self.line[i]), None | Some(' ' | '\t' | '(' | '"' | '\''));
        if !starts_ok(start) || (text[0].is_uppercase() && !sentence_start(start)) {
            return None;
        }
        // the word before, if it was typed just before with a space between, and left as Telex made it
        let before = self.last.as_ref().filter(|l| {
            let n = l.shown.chars().count();
            l.start + n + 1 == start
                && self.line[l.start + n] == ' '
                && l.shown == l.telex
                && !l.pinned
                && !l.two_language
                && starts_ok(l.start)
        });
        if let Some(l) = before {
            let n = l.shown.chars().count();
            let prev: Vec<char> = self.line[l.start..l.start + n].to_vec();
            let prev_chars: Vec<char> = l.shown.chars().collect();
            // the word before, by this one ("nàm việc"), or by the one before it when this one
            // doesn't go with it either ("miền lam bắc"; not "đẹp xinh xắn")
            // (and, after a word, only to a word that also goes with that one: "của sếp vào" stays)
            let by_next = crate::correct::regional_pair(&l.shown, &lower, false)
                .filter(|r| l.before.is_empty() || crate::correct::regional_known(&l.before, &r.1))
                .map(|r| (r.1, lower.clone()));
            let by_before = || {
                let ok = !l.before.is_empty() && !crate::correct::regional_known(&l.shown, &lower);
                ok.then(|| crate::correct::regional_pair(&l.before, &l.shown, true).map(|r| (r.1, l.before.clone()))).flatten()
            };
            if let Some((w, other)) = by_next.or_else(by_before) {
                if vietnamese(&l.keys, &prev_chars, &other) && !left_alone(&l.keys) && (prev[0].is_lowercase() || sentence_start(l.start)) {
                    let mut t = recase(&prev, &w)?;
                    t.push(' ');
                    t.extend_from_slice(text);
                    return Some((l.start, t, l.keys.clone()));
                }
                return None;
            }
            // this word by the one before: only where the phrase ends ("miền lam,"), as the
            // next word may still say otherwise ("đẹp xinh" may go on "xinh xắn"; "sinh" "sinh thái")
            if matches!(printable, Some(',' | '?' | '!')) {
                if let Some((_, w)) = crate::correct::regional_pair(&l.shown, &lower, true) {
                    if !vietnamese(&keys, &lower_chars, &l.shown) {
                        return None;
                    }
                    return Some((start, recase(text, &w)?, keys));
                }
            }
        }
        if !vietnamese(&keys, &lower_chars, "") {
            return None;
        }
        let w = crate::correct::regional_single(&lower)?;
        Some((start, recase(text, w)?, keys))
    }

    /// A tone key typed twice in a row took the tone back ("lamff" is lamf, "hoaff" hoaf): on
    /// purpose. Any other key that took its mark back and froze the word ("treeen", "khooong",
    /// "ddduowcj", "cowwm") is a slip far more often than "aa" meant.
    fn tone_taken_back(&self) -> bool {
        self.word.frozen && self.keys.windows(2).any(|w| w[0].0 == w[1].0 && matches!(w[0].0, 's' | 'f' | 'r' | 'x' | 'j'))
    }

    /// The lowercase keys of the current word, and whether its first letter is a capital, if
    /// the word may be autocorrected at all: typed here in one go as lowercase letters (a
    /// capital first letter only at the start of a sentence), after a space, ended by a space
    /// or , ? !
    fn slip_keys(&self, opts: &Options, printable: Option<char>) -> Option<(Vec<char>, bool)> {
        // a word frozen by a tone key typed again is left as typed
        if !opts.autocorrect || !opts.spell_check || self.tone_taken_back() || self.temp_off_spelling || self.temp_off_engine || self.edited {
            return None;
        }
        // only a space or , ? ! ends the word: not . / - _ : @ (file.txt, URLs, names in code);
        // a full stop waits for the key after it (see `Pending`)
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
        // an English word, or shorthand people type on purpose: no slip
        if crate::correct::is_english(&raw_s) || crate::correct::is_shorthand(&raw_s) {
            return None;
        }
        Some((raw, first_caps))
    }

    /// Autocorrect at the end of a word that is not Vietnamese (see `correct`).
    fn autocorrect(&self, opts: &Options, printable: Option<char>) -> crate::correct::Fix {
        use crate::correct::Fix;
        let Some((raw, first_caps)) = self.slip_keys(opts, printable) else { return Fix::None };
        let style = if opts.learn { self.learned.style } else { crate::learn::Style::default() };
        match crate::correct::fix(&raw, opts, &style, &self.before) {
            Fix::Sure(w) => Fix::Sure(with_capital(w, first_caps)),
            other => other,
        }
    }

    /// The word without its doubled first key, if Quick Telex made a far rarer word of it
    /// (see `correct::doubled_first_key`).
    fn doubled_first_key(&self, opts: &Options, printable: Option<char>, shown: &[char]) -> Option<Vec<char>> {
        if !self.quick_expanded(opts) || self.word.frozen {
            return None;
        }
        let (raw, first_caps) = self.slip_keys(opts, printable)?;
        let lower: Vec<char> = shown.iter().flat_map(|c| c.to_lowercase()).collect();
        // (what is no word goes to autocorrect, with every other slip: "ccas" is các)
        if !crate::correct::known_syllable(&lower) {
            return None;
        }
        let fixed = crate::correct::doubled_first_key(&raw, &lower, opts, &self.before)?;
        Some(with_capital(fixed, first_caps))
    }

    fn backspace(&mut self) -> Output {
        self.revisable = None;
        self.unsure = None;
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
                        // (without the full stop of a fix made after one)
                        plain: u.plain.iter().flat_map(|c| c.to_lowercase()).collect::<String>().trim_end_matches('.').to_string(),
                        fixed: u.fixed.iter().flat_map(|c| c.to_lowercase()).collect::<String>().trim_end_matches('.').to_string(),
                        before: u.before.clone(),
                        regional: u.regional.clone(),
                    });
                }
                self.last = None;
                let out = self.replace_tail(u.start, u.plain.clone());
                if u.plain.last() == Some(&'.') {
                    // "giẵ." put back: the cursor is after the full stop, no word
                    self.new_word();
                    self.pinned = false;
                    return out;
                }
                // (two words put back for a regional fix: the word is the last one)
                let at = u.plain.iter().rposition(|&c| c == ' ').map_or(0, |i| i + 1);
                let (word, keys) = word_from_text(&u.plain[at..], &self.word_opts());
                self.word = word;
                self.keys = keys;
                self.word_len = u.plain.len() - at;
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

/// `first`, then `second` on the text it left.
fn chain(first: Output, second: Output) -> Output {
    let mut text = first.text;
    let mut backspaces = first.backspaces;
    for _ in 0..second.backspaces {
        if text.pop().is_none() {
            backspaces += 1;
        }
    }
    text.extend_from_slice(&second.text);
    let action = if second.action == Action::Replace { Action::Replace } else { Action::ReplaceThenKey };
    Output { action, backspaces, text }
}

/// `word` with its first letter a capital, if `caps`.
fn with_capital(mut word: Vec<char>, caps: bool) -> Vec<char> {
    if caps {
        let up: Vec<char> = word[0].to_uppercase().collect();
        word.splice(0..1, up);
    }
    word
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
