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

/// An English word is common from this (ln of 5 per million words, what tests/english_extra.txt
/// gives a work word at least): its keys were meant, where a rarer list entry ("barr", "ddd",
/// "ww") proves nothing.
const COMMON_ENGLISH: f32 = 1.6;

/// A Vietnamese word this much commoner (ln) than the English word of the same keys is the
/// one meant even where the keys look like code: "có/không", "xong rồi.có gì".
const FAR_COMMONER: f32 = 3.5;

/// The capitals of a word autocorrect may fix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Caps {
    None,
    First,
    All,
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
    /// The word just finished came out Vietnamese only because Vietnamese comes first
    /// (english_keys): Backspace twice gives the English keys.
    vi_first: std::cell::Cell<bool>,
    /// The word before, if the next word could still change its language: "These" came out
    /// "Thế" until "are" comes; "this" stays until "nghiệm" makes it "thí".
    revisable: Option<Revisable>,
    /// The word just fixed by autocorrect or keep-English: Backspace twice puts back what
    /// Telex made of it (the first takes the space).
    undo: Option<Undo>,
    /// The word was put back by that undo: it stays exactly as it is.
    pinned: bool,
    /// ...and no key was typed since: its own tone key now is the tone wanted, not taken off
    /// ("nix " ⌫⌫ gives nĩ; x typed as if the second ⌫ had taken the x is still nĩ).
    just_put_back: bool,
    /// The word was reached with Backspace: no autocorrect or keep-English for it ("ai ⌫ r" is ải).
    edited: bool,
    /// Backspace cut the word to plain letters ("this⌫⌫his[" leaves t): what follows is typed
    /// as if in one go, so the English and code rules still see it (this[, not thí[); not back
    /// onto a whole word ("ai ⌫r" was put there on purpose: ải)
    cut_plain: bool,
    /// The word was reached with Backspace (or the cursor put after it) and had marks: its
    /// first so many keys were worked out from the screen, not typed.
    rebuilt: Option<usize>,
    /// The first letter of the current word was made a capital by the engine (sentence start).
    auto_capital: bool,
    /// Where the sentence-start capital was last used: Backspace back to there arms it again
    /// ("tôi. H⌫ăn" is Ăn).
    armed_at: Option<usize>,
    /// Where the last finished word starts, if a mark was taken back in it by hand ("UX" from
    /// UXX): Backspace into it leaves it plain letters ("UX ⌫⌫X" is UX again, not Ũ).
    plain_at: Option<usize>,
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
    /// the word was left as Telex made it, and Backspace twice gives the keys: nothing is
    /// learned from that (most often it was Backspace to delete: "thành nĩ ⌫⌫" is no "nix" wanted)
    left_alone: bool,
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
    /// what came after the word: a space, or . - : with the next word stuck to it ("docs.rs",
    /// "max-width", "os.path")
    sep: char,
    /// a capital mid-sentence: the English name if the next word is an English name too
    name: bool,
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
            vi_first: std::cell::Cell::new(false),
            revisable: None,
            undo: None,
            pinned: false,
            just_put_back: false,
            edited: false,
            cut_plain: false,
            rebuilt: None,
            auto_capital: false,
            armed_at: None,
            plain_at: None,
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
        // a click, a shortcut, another app: the next letter is not the start of a sentence here
        self.upper = Upper::Off;
        self.armed_at = None;
        self.plain_at = None;
        self.new_word();
    }

    /// The text is about to be left (a click, ⌘↩ sending it): a fix still waiting for the end
    /// of the sentence ("giẵ." becomes "giữa." on the next space) is made now. Pass if none.
    pub fn flush(&mut self) -> Output {
        let Some(p) = self.pending.take() else { return Output::pass() };
        let end = p.start + p.shown.len();
        let ok = self.word_len == 0
            && self.line.len() > end
            && self.line[p.start..end] == p.shown[..]
            && self.line[end..].iter().all(|&c| c == '.');
        if !ok {
            return Output::pass();
        }
        let mut fixed = p.fix.clone();
        fixed.extend_from_slice(&self.line[end..]);
        self.replace_tail(p.start, fixed)
    }

    /// The cursor was put right after `before`, text already on screen (read by the app, e.g.
    /// through Accessibility, after a click or an arrow key): carry on with the word that ends
    /// it, so a tone or mark key changes that word ("giua" then x: "giũa") instead of
    /// starting a new one.
    pub fn resume(&mut self, before: &str) {
        self.reset();
        let chars: Vec<char> = before.chars().collect();
        self.line = chars[chars.len().saturating_sub(64)..].to_vec();
        let mut start = self.line.iter().rposition(|&ch| !is_word_char(ch)).map(|i| i + 1).unwrap_or(0);
        // digits first: no word starts with them when typed ("1khoangr" is 1khoảng), so the word
        // starts after them ("[Image #1]" chips read as text, "lúc 10"); "v1" stays one word
        while self.line.get(start).is_some_and(|c| c.is_ascii_digit()) {
            start += 1;
        }
        let text: Vec<char> = self.line[start..].to_vec();
        if text.is_empty() {
            return;
        }
        let (word, keys) = word_from_text(&text, &self.word_opts());
        // a word that can take no more Telex ("Deserts", an English word or code): what is typed
        // next starts a word of its own. Some fields put the cursor right after a word that
        // looks apart on screen (Orca: the closing ` of a code span, "Deserts|`"), and "suwr"
        // stuck to it stayed suwr, never sử. Typing on at the end of such a word is plain
        // letters either way.
        if text.iter().all(|c| c.is_alphabetic())
            && (word.frozen || !syllable::check(&word.letters, word.tone, self.opts.rules(), syllable::Check::Loose))
        {
            return;
        }
        self.word = word;
        self.keys = keys;
        self.word_len = text.len();
        // not typed here: nothing to learn from it, nothing to autocorrect; but plain letters
        // carried on are still checked for English ("thi" + s is this, not thí)
        self.edited = !text.iter().all(|c| c.is_ascii_alphanumeric());
        self.cut_plain = false;
        self.rebuilt = self.edited.then_some(self.keys.len());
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
        self.just_put_back = false;
        self.edited = false;
        self.cut_plain = false;
        self.rebuilt = None;
        self.auto_capital = false;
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
            // ⌘Z right after a fix: the app takes it back, learned as Backspace twice is
            if key == Key::Char('z') && !mods.shift {
                self.learn_from_command_z();
            }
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
                        left_alone: false,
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
        let just_put_back = std::mem::take(&mut self.just_put_back);
        match key {
            Key::Char(c) => {
                let c = c.to_ascii_lowercase();
                let letter = c.is_ascii_lowercase()
                    || (matches!(c, '[' | ']') && self.opts.method == Method::Telex && !mods.shift);
                let digit_in_word = c.is_ascii_digit() && !mods.shift && self.word_len > 0;
                if letter || digit_in_word {
                    // (Caps Lock also makes the ơ and ư of [ and ] capitals: "T]" is TƯ)
                    let caps = if c.is_ascii_lowercase() { mods.shift ^ mods.caps_lock } else { matches!(c, '[' | ']') && mods.caps_lock };
                    let typed = if caps { c.to_ascii_uppercase() } else { c };
                    // (not in capitals: "UX ⌫⌫" is Ũ, and X then takes the mark back by hand, as
                    // an abbreviation is typed; a capital first letter is a sentence start)
                    let tone_again = just_put_back
                        && self.pinned
                        && !(caps && self.keys.iter().any(|&(_, k)| k))
                        && !self.temp_off_engine
                        && !self.opts.english_mode
                        && crate::syllable::Tone::from_key(c).is_some_and(|t| t != crate::syllable::Tone::None && t == self.word.tone);
                    if tone_again {
                        // swallowed: the screen already shows what the key was typed for
                        return Output { action: Action::Replace, backspaces: 0, text: Vec::new() };
                    }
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
        let opts = self.word_opts();
        let mut old = self.word.render(&opts);
        if self.upper == Upper::Armed && self.word_len == 0 {
            self.armed_at = Some(self.line.len());
            if c.is_ascii_lowercase() {
                self.auto_capital = !caps;
                caps = true;
            }
        } else if self.auto_capital && caps && c.is_ascii_lowercase() {
            // iPhone, eBay, macOS: a capital typed inside the word says the small first letter
            // was meant
            self.auto_capital = false;
            if let (Some(l), Some(k)) = (self.word.letters.first_mut(), self.keys.first_mut()) {
                l.caps = false;
                k.1 = false;
            }
        }
        self.upper = Upper::Off;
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
        if opts.english_mode {
            self.word.letters.push(Letter::plain(c, caps));
            if !c.is_ascii_lowercase() {
                self.word.frozen = true;
            }
        } else if self.temp_off_engine || !c.is_ascii_lowercase() && !matches!(c, '[' | ']') {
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
                // (Enter ends a word as '\n': the last word of a chat message is fixed too)
                let finished = self.finish_word(&opts, printable.or((key == Key::Enter).then_some('\n')), revisable.as_ref(), &mut fix, &mut unsure);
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
                    let plain = shown.clone();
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
            // a word left as the person undid it by hand: still plain letters after Backspace
            self.plain_at = (!opts.english_mode && text == old && self.hand_undo(&opts).is_some()).then_some(start);
            let lang = if opts.english_mode { Context::English } else { self.language_of(&text) };
            let mut word_lang = lang;
            let mut from = start;
            let mut tail = text.clone();
            let mut revised_plain: Option<Vec<char>> = None;
            // "These" came out "Thế": "are" now says it was English (and "this" + "nghiệm": thí)
            // (never at an arrow key, Esc or an unknown key: those must not change the text)
            let moved = matches!(key, Key::Navigation | Key::Esc | Key::Other);
            if !opts.english_mode {
                if let Some(r) = revisable.filter(|_| !moved) {
                    let joined = r.start + r.len + 1 == start && self.line[r.start + r.len] == r.sep;
                    let lower = |t: &[char]| t.iter().flat_map(|c| c.to_lowercase()).collect::<String>();
                    let says = if r.to == Context::Vietnamese {
                        // (only a pair of the table, never just any Vietnamese word after it; nor an
                        // English word: the table goes by keys, where "this is" is the pair thí í)
                        let pair = crate::correct::pair_lean_vi(&lower(&r.other), &lower(&text));
                        lang != Context::English && pair > 0.0 && r.gap < pair
                    } else if r.sep == ' ' {
                        lang == r.to
                            && (r.name && text[0].is_uppercase() && text[1..].iter().all(|c| c.is_ascii_lowercase()) || r.gap < crate::correct::next_word_lean() + crate::correct::pair_lean(&r.other.iter().flat_map(|c| c.to_lowercase()).collect::<String>(), &text.iter().flat_map(|c| c.to_lowercase()).collect::<String>()))
                    } else {
                        // "dóc.rs", "mã-width", "ó.path": stuck to plain lowercase letters that are
                        // no Vietnamese word, it was a name in code ("docs.rs"; not "dóc.con")
                        lang != Context::Vietnamese && text.iter().all(|c| c.is_ascii_lowercase())
                    };
                    if joined && says {
                        revised_plain = Some(self.line[r.start..start].iter().chain(old.iter()).copied().collect());
                        from = r.start;
                        tail = r.other.clone();
                        tail.push(r.sep);
                        tail.extend_from_slice(&text);
                        self.context[0] = r.to;
                        smart = false;
                    }
                }
            }
            // the word before was a slip of two words or more: this one chooses ("tooid nay"),
            // where autocorrect itself would act (a space or , ? !, never Enter, Tab, an arrow
            // key, a full stop or / : @ of a URL or a path), if it was typed here in one go, in
            // lowercase (a capital after a space is a name)
            let mut regional = None;
            if !opts.english_mode {
                if let Some(u) = unsure_before {
                    let end = u.start + u.shown.len();
                    let may = matches!(printable, Some(' ' | ',' | '?' | '!'))
                        && !self.temp_off_engine
                        && !self.temp_off_spelling
                        && !self.pinned
                        && !self.edited
                        && text.iter().all(|c| c.is_lowercase());
                    if may && from == start && lang == Context::Vietnamese && end + 1 == start && self.line[u.start..end] == u.shown[..] && self.line[end] == ' ' {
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
                    left_alone: false,
                });
            } else if let Some(plain) = revised_plain.filter(|_| printable.is_some()) {
                self.undo = Some(Undo {
                    start: from,
                    fixed: tail.clone(),
                    plain,
                    word: self.word.clone(),
                    keys: self.keys.clone(),
                    space_gone: false,
                    before: self.before.clone(),
                    regional: None,
                    left_alone: false,
                });
            } else if smart && printable.is_some() && text != old {
                self.undo = Some(Undo {
                    start,
                    fixed: text.clone(),
                    plain: old.clone(),
                    word: self.word.clone(),
                    keys: self.keys.clone(),
                    space_gone: false,
                    before: self.before.clone(),
                    regional: None,
                    left_alone: false,
                });
            } else if deferred.is_some() || opts.english_mode {
                // (Backspace twice undoes the fix once it is made)
            } else if let Some(typed) = (self.vi_first.get() && matches!(printable, Some(' ' | ',' | '?' | '!')) && text == old)
                .then(|| self.typed_keys())
                .filter(|t| *t != text)
                .or_else(|| self.rare_telex_word(&opts, printable, &text))
            {
                // "1/2 too" came out tô as Vietnamese comes first, or "kaya" kây, a syllable hardly
                // anyone writes: Backspace twice gives the keys back, and teaches nothing (a word
                // left alone, Backspace is as often to delete it: "thành nĩ ⌫⌫" is no "nix" wanted)
                self.undo = Some(Undo {
                    start,
                    fixed: text.clone(),
                    plain: typed,
                    word: self.word.clone(),
                    keys: self.keys.clone(),
                    space_gone: false,
                    before: self.before.clone(),
                    regional: None,
                    left_alone: true,
                });
            }
            if self.line[from..] != tail[..] {
                let o = self.replace_tail(from, tail);
                out = Output { action: Action::ReplaceThenKey, ..o };
            }
            if !opts.english_mode && matches!(printable, Some('.' | '-' | ':')) && !self.temp_off_engine && deferred.is_none() && from == start {
                self.revisable = self.stuck_revisable(&opts, start, &text, printable.unwrap_or(' '));
            }
            if !opts.english_mode && printable == Some(' ') && !self.temp_off_engine {
                self.revisable = self.revisable_word(&opts, start, &text);
                // Vietnamese only for now at the start ("this" as thí): says nothing of the next word
                if lang == Context::Vietnamese && self.context[0] == Context::None
                    && self.revisable.as_ref().is_some_and(|r| r.start == start && r.to == Context::English && r.sep == ' ' && !r.name && r.gap == 0.0)
                {
                    word_lang = Context::None;
                }
                if let (Some(fixes), true) = (unsure, from == start) {
                    self.unsure = Some(Unsure { start, shown: text.clone(), keys: self.keys.iter().map(|&(c, _)| c).collect(), fixes, first_caps: self.keys[0].1 });
                }
            }
            self.learn_from_word(&opts, printable, start, &old, &text, smart);
            self.context = [word_lang, self.context[0]];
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
                // "vd. ", "tp. ", "e.g. ", "v1.2. ": the full stop of an abbreviation ends no sentence
                (_, Some('.')) if abbreviation(&self.line) => Upper::Off,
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
                self.armed_at = None;
                self.plain_at = None;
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

    /// ⌘Z with the fix just made still on screen (and the key after it, or not: the first
    /// Backspace taken): that fix was not wanted. Not for a word left alone (see `left_alone`).
    fn learn_from_command_z(&mut self) {
        let Some(u) = self.undo.take() else { return };
        let end = u.start + u.fixed.len();
        let on_screen = self.line.get(u.start..end) == Some(&u.fixed[..]) && (self.line.len() == end || self.line.len() == end + 1);
        if !self.opts.learn || u.left_alone || !on_screen || !(2..=11).contains(&u.keys.len()) || !u.keys.iter().all(|&(c, _)| c.is_ascii_lowercase()) {
            return;
        }
        let undone = Undone {
            start: u.start,
            keys: u.keys.iter().map(|&(c, _)| c).collect(),
            plain: u.plain.iter().flat_map(|c| c.to_lowercase()).collect::<String>().trim_end_matches('.').to_string(),
            fixed: u.fixed.iter().flat_map(|c| c.to_lowercase()).collect::<String>().trim_end_matches('.').to_string(),
            before: u.before.clone(),
            regional: u.regional.clone(),
        };
        let opts = self.opts;
        self.learn_from_undo(&opts, &undone);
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
            // and English kept against what they typed is put back once: from now on these
            // keys are the Vietnamese word everywhere ("too" undone to tô is tô next time too);
            // undoing that again (Backspace twice on tô) teaches the keys back
            // ...when that Vietnamese word is a real one (≥ 1/million: tô, bên, sên; not tét: "test" takes more)
            if u.plain != *keys && !u.plain.is_ascii()
                && crate::correct::vietnamese_score(&u.plain.chars().collect::<Vec<_>>(), opts).is_some_and(|v| v >= 0.0)
            {
                self.learned.add(keys, Habit::Plain, learn::ACTIVE);
            }
        } else if self.learned.has_word_fix(&u.before, keys) {
            // a fix learned after this word, for keys that make a real word: wrong here
            self.learned.add_word_fix(&u.before, keys, &u.fixed, false, learn::CORRECTED);
        } else {
            self.learned.add(keys, Habit::Plain, learn::UNDO);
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
        if opts.english_mode {
            return match habit? {
                Habit::Plain | Habit::Keys => Some(None),
                Habit::Fix(w) if ends && crate::correct::is_english(w) => Some(Some(with_caps(w))),
                Habit::Fix(_) => None,
            };
        }
        // keys that make a real word themselves ("vij" is vị) are fixed only after a word they
        // were repaired after, never everywhere: a word the person meant must not become another
        if !matches!(habit, Some(Habit::Plain | Habit::Keys)) && self.keys_make_a_word(opts, &keys) {
            return match self.learned.word_fix(&self.before, &keys) {
                Some(w) if ends => Some(Some(with_caps(w))),
                _ => None,
            };
        }
        match habit? {
            Habit::Plain => {
                // a two-language word put back to Vietnamese once must not override clear English context
                let open = self.word.open_uo();
                let telex: String = open.as_ref().unwrap_or(&self.word).render(opts).iter().flat_map(|c| c.to_lowercase()).collect();
                if self.two_language(&keys, &telex, opts)
                    && (self.context[0] == Context::English || crate::correct::english_pair(&self.before, &keys) > 0.0)
                {
                    return None;
                }
                Some(None)
            }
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
        // kept English: stays whatever language the next word is ("cái test này" is common),
        // unless the next word goes with its Vietnamese reading far more than chance: "its
        // nhất" is ít nhất, "been kia" bên kia, "max nguồn" mã nguồn, "this nghiệm" thí nghiệm
        if typed == text {
            let mut telex = self.word.render(opts);
            let mut lower: Vec<char> = telex.iter().flat_map(|c| c.to_lowercase()).collect();
            // one d where đ was meant ("down" for đơn: dơn is hardly a word, đơn is): the đ word,
            // which the next word must go with more than English wins over it, and by a slip more
            let mut slip_gap = None;
            if telex != typed && self.keys[0].0 == 'd' && self.keys[1].0 != 'd' {
                let mut w = self.word.clone();
                if let Some(l) = w.letters.first_mut().filter(|l| l.base == 'd') {
                    l.stroke = true;
                    let stroked = w.render(opts);
                    let stroked_lower: Vec<char> = stroked.iter().flat_map(|c| c.to_lowercase()).collect();
                    let score = |t: &[char]| crate::correct::listed(t, opts).then(|| crate::correct::vietnamese_score(t, opts)).flatten();
                    if score(&stroked_lower).is_some_and(|v| score(&lower).is_none_or(|d| v > d + 2.0)) {
                        slip_gap = Some(crate::correct::english_margin(&raw, &stroked_lower, lean, opts, &self.learned.style).unwrap_or(0.0).max(0.0) + 1.0);
                        telex = stroked;
                        lower = stroked_lower;
                    }
                }
            }
            if telex == typed || self.edited || self.pinned || !crate::correct::listed(&lower, opts) || self.learned_word(opts, Some(' ')).is_some() {
                return None;
            }
            // (kept on the score alone: not a name, code, or a word this person taught)
            if let Some(gap) = slip_gap.filter(|g| g.is_finite()) {
                return Some(Revisable { start, len: text.len(), other: telex, to: Context::Vietnamese, gap, sep: ' ', name: false });
            }
            let margin = crate::correct::english_margin(&raw, &lower, lean, opts, &self.learned.style)?;
            return (margin > 0.0 && margin.is_finite()).then_some(Revisable { start, len: text.len(), other: telex, to: Context::Vietnamese, gap: margin, sep: ' ', name: false });
        }
        let lower: Vec<char> = text.iter().flat_map(|c| c.to_lowercase()).collect();
        // only at the start of a sentence or after English: "quên enable" stays
        let margin = crate::correct::english_margin(&raw, &lower, lean, opts, &self.learned.style)?;
        if margin <= 0.0 && lean >= 0.0 {
            return Some(Revisable { start, len: text.len(), other: typed, to: Context::English, gap: -margin, sep: ' ', name: false });
        }
        // the English reading was ahead and only the Vietnamese word before made it Vietnamese
        // ("cái last" is cái lát): an English word next takes it back ("cái last commit")
        if margin > 0.0 && margin.is_finite() && self.context[0] != Context::English {
            return Some(Revisable { start, len: text.len(), other: typed, to: Context::English, gap: 0.0, sep: ' ', name: false });
        }
        // a capital mid-sentence that came out Vietnamese ("anh Sơn", "Thái Lan") is the English
        // name after all when the next word is an English word with a capital too, or goes
        // with it in English ("Sex Education", "Teen Wolf"; not "anh Sơn review": any English
        // word is not enough)
        let name = self.keys[0].1 && self.keys[1..].iter().all(|&(_, caps)| !caps);
        name.then_some(Revisable { start, len: text.len(), other: typed, to: Context::English, gap: crate::correct::next_word_lean(), sep: ' ', name: true })
    }

    /// The word just finished at `start` as `text`, ended by `sep` (. - or :), if a word stuck
    /// right after it could still make it the English word of its keys: "docs.rs", "os.path",
    /// "max-width". Not when the Vietnamese word is far the commoner one ("có.", "là-").
    fn stuck_revisable(&self, opts: &Options, start: usize, text: &[char], sep: char) -> Option<Revisable> {
        if !opts.keep_english || !opts.spell_check || self.word.frozen || self.temp_off_spelling || self.edited || self.pinned {
            return None;
        }
        if self.keys.len() < 2 || self.keys.iter().any(|&(c, _)| !c.is_ascii_lowercase()) {
            return None;
        }
        let typed = self.typed_keys();
        if typed == text || text != self.word.render(opts) {
            return None;
        }
        let raw: String = self.keys.iter().map(|&(c, _)| c).collect();
        let lower: Vec<char> = text.iter().flat_map(|c| c.to_lowercase()).collect();
        let en = crate::correct::english_score(&raw)?;
        let vi = crate::correct::vietnamese_score(&lower, opts)?;
        (vi - en <= FAR_COMMONER).then_some(Revisable { start, len: text.len(), other: typed, to: Context::English, gap: 0.0, sep, name: false })
    }

    /// The text between the last space and the current word: what the word is stuck to.
    fn token_before(&self) -> &[char] {
        let start = self.line.len() - self.word_len;
        let from = self.line[..start].iter().rposition(|c| c.is_whitespace()).map_or(0, |i| i + 1);
        &self.line[from..start]
    }

    /// The current word is part of a URL, an email address or @name, a path, a command-line
    /// flag or code in backticks: "https://docs.rs/max", "support@docs.rs", "/var/log",
    /// "~/docs", "C:\\max", "--max-old-space-size", "`os.path`". Its keys are what was meant.
    fn in_literal(&self) -> bool {
        let t = self.token_before();
        if t.is_empty() {
            return false;
        }
        let starts = |p: &str| t.len() >= p.len() && t.iter().zip(p.chars()).all(|(a, b)| *a == b);
        starts("/")
            || starts("./")
            || starts("~/")
            || starts("../")
            || starts("www.")
            || starts("--")
            || t.iter().any(|c| matches!(c, '@' | '\\'))
            || t.windows(3).any(|w| w == [':', '/', '/'])
            // in backticks only English and code: people quote Vietnamese that way too
            // ("`tooi or`" is `tôi ỏ`, "`max`" stays max)
            || (t.iter().filter(|c| **c == '`').count() % 2 == 1 && {
                let raw: String = self.keys.iter().map(|&(c, _)| c.to_ascii_lowercase()).collect();
                crate::correct::is_english(&raw)
            })
    }

    /// What the word should become at a word break, if anything, and whether that was a
    /// guess (autocorrect, keep English) that Backspace may undo.
    /// At a full stop, a fix autocorrect would make at a space goes in `deferred` instead, and
    /// the rest is what the word becomes if it is not made.
    /// A slip of two or more words about as likely goes in `unsure` (the next word may choose).
    fn finish_word(&self, opts: &Options, printable: Option<char>, revisable: Option<&Revisable>, deferred: &mut Option<Vec<char>>, unsure: &mut Option<Vec<(Vec<char>, f32)>>) -> Option<(Vec<char>, bool)> {
        self.vi_first.set(false);
        if opts.english_mode {
            if self.in_literal() {
                return None;
            }
            match self.learned_word(opts, printable) {
                Some(None) => return None,
                Some(Some(w)) => return Some((w, true)),
                None => {}
            }
            let shown = self.word.render(opts);
            return self.english_autocorrect(opts, &shown, printable).map(|w| (w, true));
        }
        let rules = opts.rules();
        // inside a URL, a path, an email address or backticks nothing is Vietnamese: the keys
        // as typed, no autocorrect (Backspace twice gives back what Telex made)
        if self.in_literal() {
            // but a mark undone by hand stays undone: "/ddd" + "l" shows /ddl and is /ddl, not
            // the keys /dddl ("/usr/issue" is still the keys: issue is a word)
            if self.undone_by_hand(opts, printable) {
                return None;
            }
            let typed = self.typed_keys();
            return (typed != self.word.render(opts)).then_some((typed, true));
        }
        if let Some(w) = crate::loanwords::lookup(&self.keys) {
            return Some((w, false));
        }
        // what this person taught: these keys left alone, or fixed their way
        match self.learned_word(opts, printable) {
            Some(None) => return None,
            Some(Some(w)) => return Some((w, true)),
            None => {}
        }
        // a tone key bounced at the end of the word ("nghixx": nghix is no word, nghĩ a common one)
        if let Some(w) = self.bounced_tone(opts, printable) {
            return Some((w, true));
        }
        // "đc", "đk", "đt", "đg": đ and consonants is shorthand typed on purpose (được, điều
        // kiện, điện thoại, đang), never "ddc" (but DDR, DDC in capitals are the keys)
        if self.d_shorthand() {
            return None;
        }
        // "hix": chat shorthand whose keys Telex made into a syllable no one writes (hĩ)
        if opts.keep_english && opts.spell_check && !self.edited && !self.word.frozen && self.word.has_marks() {
            if self.plain_keys().is_some_and(|k| k.len() <= 3 && crate::correct::is_shorthand(&k)) {
                let shown: Vec<char> = self.word.render(opts).iter().flat_map(|c| c.to_lowercase()).collect();
                // (rarer than one in a million words; the longer "chowif", "zaayj" are chời, zậy)
                if crate::correct::vietnamese_score(&shown, opts).is_none_or(|v| v < 0.0) {
                    return Some((self.typed_keys(), true));
                }
            }
        }
        let open = self.word.open_uo();
        let shown = open.as_ref().unwrap_or(&self.word);
        if let Some(keys) = self.english_keys(opts, &shown.render(opts), printable, revisable) {
            return Some((keys, true));
        }
        let valid = syllable::check(&self.word.letters, self.word.tone, rules, syllable::Check::Final);
        // not Vietnamese, or marked like no real word ("nguòi", "nguờ"): maybe a slip
        // a tripled key ("khooong" is khoong, as xoong) that made a syllable no one writes
        let unknown = !crate::correct::known_syllable(&shown.render(opts).iter().flat_map(|c| c.to_lowercase()).collect::<Vec<_>>());
        // or marks that made a syllable no one writes ("muốm", "sầng")
        let slip = !valid
            || (shown.has_marks() && !syllable::check(&shown.letters, shown.tone, rules, syllable::Check::Exact))
            || (unknown && (shown.has_marks() || self.word.frozen));
        // (never a word the person undid a mark in by hand: "tooo" is too, not tôi)
        if slip && !self.kept_by_hand(opts) {
            if let Some(w) = self.without_repeated_mark(opts, printable) {
                return Some((w, true));
            }
            match self.autocorrect(opts, printable) {
                crate::correct::Fix::Sure(w) => return Some((w, true)),
                crate::correct::Fix::Unsure(fixes) => *unsure = Some(fixes),
                crate::correct::Fix::None => {}
            }
            if printable == Some('.') {
                *deferred = self.autocorrect(opts, Some(' ')).sure();
            }
        }
        // no Vietnamese word it was a slip of: maybe an English typo (1-edit or tripled letter)
        if unsure.is_none() && !self.kept_by_hand(opts) {
            if let Some(fix) = self.english_autocorrect(opts, &shown.render(opts), printable) {
                return Some((fix, true));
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
        // (not a word with marks the person went back into and changed: "việt ⌫⌫s" shows viế,
        // their own edit, and the keys "vieejs" were never typed)
        let own_edit = self.rebuilt.is_some_and(|n| self.keys.len() > n) && self.word.has_marks();
        if opts.restore_invalid && opts.spell_check && (self.word.has_marks() || used_up) && !own_edit && !self.undone_by_hand(opts, printable) {
            if !valid && !self.elongated(opts) {
                return Some((self.keys.iter().map(|&(c, caps)| if caps { c.to_ascii_uppercase() } else { c }).collect(), false));
            }
        }
        None
    }

    /// "điii", "ơiii", "yêuuu", "khônggg": a real word with its last letter held down (three or
    /// more of it) is chat, not a word that is not Vietnamese: it stays as Telex shows it.
    fn elongated(&self, opts: &Options) -> bool {
        let l = &self.word.letters;
        let Some(last) = l.last() else { return false };
        let run = l.iter().rev().take_while(|x| x.base == last.base && x.circ == last.circ && x.horn == last.horn && !x.stroke).count();
        if run < 3 || run == l.len() {
            return false;
        }
        let base = &l[..l.len() - run + 1];
        if !syllable::check(base, self.word.tone, opts.rules(), syllable::Check::Exact) {
            return false;
        }
        let mut w = self.word.clone();
        w.letters.truncate(l.len() - run + 1);
        w.tone_at = syllable::tone_position(&w.letters, opts.modern_tone, opts.rules());
        crate::correct::known_syllable(&w.render(opts).iter().flat_map(|c| c.to_lowercase()).collect::<Vec<_>>())
    }

    /// The word was frozen by a key typed twice in a row, in the same case, which took its mark
    /// back and left plain letters ("UXX" shows UX, "tooo" too, "didd" did): how many keys came
    /// after that key. None for anything else: the two s of "useState" and "isSet" are no
    /// doubled key, and a word that still shows a mark was not undone.
    fn hand_undo(&self, opts: &Options) -> Option<usize> {
        if !self.word.frozen || self.word.has_marks() || self.word.letters.len() >= self.keys.len() {
            return None;
        }
        // the key that froze the word: type the keys again until it does
        let mut w = Word::default();
        let mut at = None;
        for (i, &(c, caps)) in self.keys.iter().enumerate() {
            if !c.is_ascii_lowercase() && !matches!(c, '[' | ']') {
                return None;
            }
            w.apply(c, caps, opts);
            if w.frozen {
                at = Some(i);
                break;
            }
        }
        let at = at.filter(|&i| i > 0 && self.keys[i - 1] == self.keys[i])?;
        self.word.render(opts).iter().all(|c| c.is_ascii()).then_some(self.keys.len() - at - 1)
    }

    /// A w typed once more later in the word, not right after a w, took the horns back and
    /// froze the word ("thuwowngwf" shows thuongwf, "muwowiwf" muoiwf): no one takes a horn
    /// back that way. The word without that key, if it is a real one (thường, mười) and
    /// autocorrect may touch the word at all. (Only w: a tone key or a vowel typed again later
    /// is as often a slip for another key: "masys" is mấy, not máy.)
    fn without_repeated_mark(&self, opts: &Options, printable: Option<char>) -> Option<Vec<char>> {
        if !self.word.frozen {
            return None;
        }
        let mut w = Word::default();
        let at = self.keys.iter().position(|&(c, caps)| {
            w.apply(c, caps, opts);
            w.frozen
        })?;
        if at == 0 || self.keys[at].0 != 'w' || self.keys[at - 1].0 == 'w' {
            return None;
        }
        self.slip_keys(opts, printable)?;
        let mut w = Word::default();
        for (i, &(c, caps)) in self.keys.iter().enumerate() {
            if i != at {
                w.apply(c, caps, opts);
            }
        }
        let w = w.open_uo().unwrap_or(w);
        let text = w.render(opts);
        let real = !w.frozen
            && syllable::check(&w.letters, w.tone, opts.rules(), syllable::Check::Exact)
            && crate::correct::known_syllable(&text.iter().flat_map(|c| c.to_lowercase()).collect::<Vec<_>>());
        real.then_some(text)
    }

    /// A mark taken back with its key typed again ("UXX" shows UX, "uxx" ux, "`off`" of),
    /// leaving plain letters: the key that took it back is not part of the word, and what the
    /// screen shows stays. Not when that is no word while all the keys make an English one
    /// ("issue" shows isue, "terraform" teraform, "isset" iset), nor when the word is stuck to
    /// code ("arr[i]", "curr_id", "ss=1").
    fn undone_by_hand(&self, opts: &Options, printable: Option<char>) -> bool {
        if self.hand_undo(opts).is_none() || matches!(printable, Some('_' | '(' | '[' | '=')) {
            return false;
        }
        let raw: String = self.keys.iter().map(|&(c, _)| c.to_ascii_lowercase()).collect();
        // ddd, aaa, AAA: one letter over and over is what the screen shows, not a word
        if raw.chars().all(|c| raw.starts_with(c)) {
            return true;
        }
        // code: camelCase ("errorMessage", "offsetX", "IssueTracker"; not "uXX")
        let lower_run = self.keys[1..].iter().take_while(|&&(_, caps)| !caps).count();
        if lower_run >= 3 && self.keys.len() > lower_run + 1 {
            return false;
        }
        let word = |s: &str| crate::correct::english_score(s).is_some_and(|e| e >= COMMON_ENGLISH);
        // two English words run together ("sessionid", "issuetracker"), or one held at its end
        // ("sorryyy")
        // (each part a common word, 20 per million: "lamff" is no lam + ff)
        let part = |s: &str| crate::correct::english_score(s).is_some_and(|e| e >= 3.0);
        let compound = (3..raw.len().saturating_sub(1)).any(|i| part(&raw[..i]) && part(&raw[i..]));
        let trimmed = raw.trim_end_matches(raw.chars().last().unwrap_or(' '));
        let shown: String = self.word.render(opts).iter().flat_map(|c| c.to_lowercase()).collect();
        // (held: the screen shows the letter three times too; "nooo" shows noo, the third o
        // only took the ô back, it is not "no" held)
        let held = |s: &str| s.chars().rev().take_while(|&c| Some(c) == s.chars().last()).count() >= 3;
        if compound || (raw.len() - trimmed.len() >= 3 && held(&shown) && word(&format!("{trimmed}{}", &raw[raw.len() - 1..]))) {
            return false;
        }
        let Some(en) = crate::correct::english_score(&raw) else { return true };
        // all the keys make an English word too: the commoner of the two with the word before
        // ("list off" is list of, "turn off" stays turn off; "pass", "miss" stay; "offf" gives off)
        crate::correct::english_score(&shown)
            .is_some_and(|s| s + crate::correct::pair_lean(&self.before, &shown) > en + crate::correct::pair_lean(&self.before, &raw))
    }

    /// A word undone by hand that autocorrect must leave: "tooo" is too, "loww" low, "COOO" COO,
    /// "dddl" ddl. A key held too long inside a Vietnamese word ("toooi", "khooong", "treeen")
    /// is still a slip.
    fn kept_by_hand(&self, opts: &Options) -> bool {
        let Some(after) = self.hand_undo(opts) else { return false };
        let shown: String = self.word.render(opts).iter().flat_map(|c| c.to_lowercase()).collect();
        // the doubled key ended the word ("tooo", "/ddd"), or what is left has no vowel, so it
        // is no Vietnamese word a held key spoiled ("dddl" is ddl, "dddng"), or it is a common
        // English word ("mooon", "beeen"; "cooos" is cố, not the rare "coos")
        after == 0
            || !shown.chars().any(|c| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y'))
            || crate::correct::english_score(&shown).is_some_and(|e| e >= COMMON_ENGLISH)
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
        // two or three letters right after a Vietnamese word: Vietnamese ("tôi or" is tôi ỏ, "gõ
        // nix" gõ nĩ; an English word far commoner was kept before this, "cần fix")
        if raw.len() <= 3 && self.context[0] == Context::Vietnamese {
            return None;
        }
        // a w that made ư, ơ or ă, in keys that are no English word: Telex was meant ("cuiws" is
        // cứi), unlike a tone key in "nginx" or "fos"
        if self.word.letters.iter().any(|l| l.horn) && !crate::correct::is_english(&raw) {
            return None;
        }
        Some(self.keys.iter().map(|&(c, caps)| if caps { c.to_ascii_uppercase() } else { c }).collect())
    }

    /// The word is đ and one to three consonants, no vowel, no tone, in lowercase after the first
    /// letter: chat shorthand ("đc" is được).
    fn d_shorthand(&self) -> bool {
        let l = &self.word.letters;
        (2..=4).contains(&l.len())
            && l[0].stroke
            && self.word.tone == Tone::None
            && !self.word.frozen
            && l[1..].iter().all(|x| x.base.is_ascii_lowercase() && !matches!(x.base, 'a' | 'e' | 'i' | 'o' | 'u' | 'y') && !x.stroke && !x.caps)
            && self.keys.len() == l.len() + 1
            && self.keys[1..].iter().all(|&(_, caps)| !caps)
    }

    /// The keys as typed, if they are an English word that should stay ("test", not "tét").
    fn english_keys(&self, opts: &Options, shown: &[char], printable: Option<char>, revisable: Option<&Revisable>) -> Option<Vec<char>> {
        // (a word frozen by a doubled tone key still counts: "off" came out "of")
        // after Backspace into the word only the Telex rules apply
        if !opts.keep_english || !opts.spell_check || self.temp_off_spelling || self.edited && !self.cut_plain {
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
        // UXX shows UX, /ddd + l shows /ddl: the mark was taken back by hand and the screen is
        // what was meant, wherever the word is
        if self.undone_by_hand(opts, printable) {
            return None;
        }
        // stuck to what comes before it, the word is part of a name in code:
        let start = self.line.len() - self.word_len;
        let before = |n: usize| start.checked_sub(n).map(|i| self.line[i]);
        match before(1) {
            // max_retries, user_id: after an underscore, always
            Some('_') => return Some(typed),
            // file.max, os.sep, index.es: an English word after a dot with no space, unless the
            // Vietnamese word is far the commoner one ("xong rồi.có gì")
            Some('.') if before(2).is_some_and(is_word_char) && crate::correct::is_english(&raw) => {
                let lower: Vec<char> = shown.iter().flat_map(|c| c.to_lowercase()).collect();
                let far_commoner = match (crate::correct::vietnamese_score(&lower, opts), crate::correct::english_score(&raw)) {
                    (Some(v), Some(e)) => v - e > FAR_COMMONER,
                    _ => false,
                };
                if !far_commoner {
                    return Some(typed);
                }
            }
            // fix(cors), print(max), args[max]: an English word in brackets stuck to an
            // English word (not "anh(có)")
            Some('(' | '[' | '{') if crate::correct::is_english(&raw) => {
                let end = start - 1;
                let from = self.line[..end].iter().rposition(|&c| !is_word_char(c)).map_or(0, |i| i + 1);
                let name: String = self.line[from..end].iter().collect();
                if name.len() >= 2 && name.chars().all(|c| c.is_ascii_lowercase()) && crate::correct::is_english(&name) && self.language_of(&self.line[from..end]) != Context::Vietnamese {
                    return Some(typed);
                }
            }
            _ => {}
        }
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
        // CORS, not CÓ: capitals with a key that Telex swallowed (the s took the place of the
        // r's tone) are an abbreviation; no one corrects a tone mid-word in capitals
        if self.keys.iter().all(|&(_, caps)| caps) && !self.word.frozen && !crate::correct::keys_all_used(&self.word, &raw) {
            return Some(typed);
        }
        // max_retries, print(x), args[0], key=value, docs: update: an English word stuck to code punctuation
        if matches!(printable, Some('_' | '(' | '[' | '{' | '=' | '/' | '\\' | '@' | ':')) && crate::correct::is_english(&raw) {
            // "có/không", "bố/mẹ", "nói:": a Vietnamese word before / or : is Vietnamese
            let keep_vi = match printable {
                Some('/') => {
                    let l: Vec<char> = shown.iter().flat_map(|c| c.to_lowercase()).collect();
                    match (crate::correct::vietnamese_score(&l, opts), crate::correct::english_score(&raw)) {
                        (Some(v), Some(e)) => v - e > FAR_COMMONER,
                        _ => false,
                    }
                }
                Some(':') => {
                    let l: Vec<char> = shown.iter().flat_map(|c| c.to_lowercase()).collect();
                    match (crate::correct::vietnamese_score(&l, opts), crate::correct::english_score(&raw)) {
                        (Some(v), Some(e)) => e - v < 2.0,
                        _ => false,
                    }
                }
                _ => false,
            };
            if !keep_vi {
                return Some(typed);
            }
        }
        // Rust, Swift, Go mid-sentence: a capital that does not start a sentence on an English
        // word is a name (of a language, a product…), not "Rút"
        // (after a colon, a dash or an opening quote or bracket a capital starts a sentence:
        // "anh nói: Có gì đâu", "- Có rồi")
        if self.keys[0].1 && self.keys[1..].iter().all(|&(_, caps)| !caps) && crate::correct::is_english(&raw) {
            let sentence_start = matches!(self.line[..start].iter().rev().find(|c| !matches!(**c, ' ' | '"' | '\'' | '(' | ')')), None | Some('.' | '?' | '!' | '\n' | ':' | '-'));
            // "anh Sơn", "chị Thái", "Hồ Tây": a Vietnamese word far commoner than the English
            // one (or an English one hardly anyone writes) is no English name
            let l: Vec<char> = shown.iter().flat_map(|c| c.to_lowercase()).collect();
            let far_commoner = match (crate::correct::vietnamese_score(&l, opts), crate::correct::english_score(&raw)) {
                (Some(v), Some(e)) => e < 1.0 || v - e > FAR_COMMONER,
                _ => false,
            };
            if !sentence_start && !far_commoner {
                return Some(typed);
            }
        }
        // doesn't, didn't, it's, there's: an apostrophe after an English word
        if printable == Some('\'') && (crate::correct::is_english(&raw) || crate::correct::is_english(&format!("{raw}t"))) {
            return Some(typed);
        }
        let lower: Vec<char> = shown.iter().flat_map(|c| c.to_lowercase()).collect();
        // OS, GIF, MAX, URI: an English word in capitals after a word that is not in capitals
        // is an abbreviation ("cài OS mới", "file GIF"), not a shouted syllable ("CÁI GÌ": the
        // word before is in capitals too, and a line may start with a shout). A Vietnamese
        // word far commoner is still that word, unless English came before ("cái GÌ", "tôi CÓ")
        if self.keys.iter().all(|&(_, caps)| caps) && crate::correct::is_english(&raw) && !self.word.frozen {
            let prev: Vec<char> = self.line[..start].iter().rev().skip_while(|c| !c.is_alphabetic()).take_while(|c| c.is_alphabetic()).copied().collect();
            let shouting = prev.len() >= 2 && prev.iter().all(|c| c.is_uppercase());
            let far_commoner = match (crate::correct::vietnamese_score(&lower, opts), crate::correct::english_score(&raw)) {
                (Some(v), Some(e)) => v - e > FAR_COMMONER,
                _ => false,
            };
            if !prev.is_empty() && !shouting && (!far_commoner || self.context[0] == Context::English) {
                return Some(typed);
            }
        }
        // UX, CORS, ROAS: capitals that only make a rare syllable are an abbreviation
        if self.keys.iter().all(|&(_, caps)| caps) && crate::correct::vietnamese_score(&lower, opts).is_some_and(|v| v < 0.0) {
            return Some(typed);
        }
        // Sapa, Momo, kaya: no English word, but clearly foreign, and Telex made no common syllable
        if !crate::correct::is_english(&raw) && crate::correct::keep_foreign(&raw, &lower, opts) {
            return Some(typed);
        }
        // typing Vietnamese, Vietnamese comes first: any real Vietnamese syllable (>= 1/million,
        // typed in normal Telex order) stays Vietnamese unless English came before it (or this
        // word pairs with a revisable English word right before it, e.g. "this is", "now is").
        // An English word next still takes it back via revisable_word ("too bad", "seen it",
        // "dùng this function").
        let real_vi = || crate::correct::vietnamese_score(&lower, opts).is_some_and(|v| v >= 0.0);
        let not_far_behind = || match (crate::correct::vietnamese_score(&lower, opts), crate::correct::english_score(&raw)) {
            (Some(v), Some(e)) => e - v <= FAR_COMMONER,
            (Some(_), None) => true,
            _ => false,
        };
        let lower_s: String = lower.iter().collect();
        let vi_pair = !self.before.is_empty() && crate::correct::vietnamese_pair(&self.before, &lower_s) > 0.0;
        let rev_pair = revisable
            .filter(|r| r.to == Context::English && r.sep == ' ')
            .map(|r| crate::correct::pair_lean(&r.other.iter().flat_map(|c| c.to_lowercase()).collect::<String>(), &raw))
            .unwrap_or(0.0);
        let after_vi = self.context[0] == Context::Vietnamese && (raw.len() <= 2 || real_vi() || not_far_behind() || vi_pair);
        let at_start = self.context[0] == Context::None && self.context[1] != Context::English && real_vi() && rev_pair == 0.0;
        let lean = crate::correct::context_lean(&self.context)
            + self.personal_lean(opts, &raw)
            + crate::correct::pair_lean(&self.before, &raw).max(rev_pair)
            - crate::correct::pair_lean_vi(&self.before, &lower_s);
        // two tone keys in a row may be a tone put right (cả, no, cá), but after an English word
        // they are more likely the English word's letters: "the cars"
        let lean = lean + if self.context[0] == Context::English { crate::correct::tone_put_right(&raw) } else { 0.0 };
        let english = crate::correct::english_margin(&raw, &lower, lean, opts, &self.learned.style)? > 0.0;
        if (after_vi || at_start) && !lower.iter().all(|c| c.is_ascii())
            && crate::correct::unusual_order(&raw, &lower, &self.learned.style) == 0.0
            && self.personal_lean(opts, &raw) <= 0.0
        {
            // (English would have been kept: Backspace twice gives the keys)
            self.vi_first.set(english);
            return None;
        }
        english.then_some(typed)
    }

    /// Fix an English typo one slip away from a common English word ("reutrn" -> "return",
    /// "funtion" -> "function", "probllem" -> "problem", "autocorrrect" -> "autocorrect").
    /// In Vietnamese mode this runs only after Vietnamese autocorrect found nothing, and only
    /// when the keys don't read as Vietnamese.
    fn english_autocorrect(&self, opts: &Options, shown: &[char], printable: Option<char>) -> Option<Vec<char>> {
        if !opts.autocorrect || self.edited || self.pinned || self.temp_off_engine || self.in_literal() {
            return None;
        }
        if !opts.english_mode && (!opts.keep_english || !opts.spell_check || self.temp_off_spelling) {
            return None;
        }
        if !matches!(printable, Some(' ' | ',' | '?' | '!' | ';' | ')')) || !self.token_before().is_empty() {
            return None;
        }
        let n = self.keys.len();
        if !(3..=20).contains(&n) || self.keys.iter().any(|&(c, _)| !c.is_ascii_lowercase()) || self.keys[1..].iter().any(|&(_, caps)| caps) {
            return None;
        }
        // a capital mid-sentence is a name (Nguyen, Hieu, Tokio), not a typo
        let start = self.line.len() - self.word_len;
        if self.keys[0].1 {
            let sentence_start = matches!(
                self.line[..start].iter().rev().find(|c| !matches!(**c, ' ' | '"' | '\'' | '(' | ')')),
                None | Some('.' | '?' | '!' | '\n' | ':' | '-')
            );
            if !sentence_start {
                return None;
            }
        }
        let raw: String = self.keys.iter().map(|&(c, _)| c).collect();
        if !opts.english_mode {
            let lower: Vec<char> = shown.iter().flat_map(|c| c.to_lowercase()).collect();
            if crate::correct::vietnamese_score(&lower, opts).is_some_and(|v| v >= 0.0) {
                return None;
            }
            let vi_score = crate::correct::vietnamese_keys_score(&raw);
            if vi_score >= 0.0 || (self.context[0] == Context::Vietnamese && n < 5 && vi_score >= -1.0) {
                return None;
            }
        }
        let mut fix: Vec<char> = crate::correct::fix_english(&raw, &self.before, opts.english_mode)?.chars().collect();
        if self.keys[0].1 {
            fix[0] = fix[0].to_ascii_uppercase();
        }
        Some(fix)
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
        // "ko", "dc", "mn", "hix": chat shorthand is Vietnamese being written, whatever the
        // English list says of those letters
        if crate::correct::is_shorthand(&lower) {
            return Context::Vietnamese;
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
            // (a word typed without marks is left when it is as likely a word with them:
            // "gio tôi" may be giờ tôi, "dang có" is đang có)
            let by_next = by_next.filter(|(w, other)| !crate::correct::unmarked_rather(&l.shown, w, other, true));
            let by_before = || by_before().filter(|(w, other)| !crate::correct::unmarked_rather(&l.shown, w, other, false));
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
                    if !vietnamese(&keys, &lower_chars, &l.shown) || crate::correct::unmarked_rather(&lower, &w, &l.shown, false) {
                        return None;
                    }
                    return Some((start, recase(text, &w)?, keys));
                }
            }
        }
        if !vietnamese(&keys, &lower_chars, "") {
            return None;
        }
        let w = crate::correct::regional_single(&lower).filter(|w| !crate::correct::unmarked_rather(&lower, w, "", false))?;
        Some((start, recase(text, w)?, keys))
    }

    /// A tone key typed twice in a row took the tone back ("lamff" is lamf, "hoaff" hoaf): on
    /// purpose. Any other key that took its mark back and froze the word ("treeen", "khooong",
    /// "ddduowcj", "cowwm") is a slip far more often than "aa" meant. So is a tone key typed
    /// early and twice with letters after it, when what is left is no word ("qussa": qusa, for
    /// quá), and one that left marks behind ("nguowff": ngươf).
    fn tone_taken_back(&self, opts: &Options) -> bool {
        if !self.word.frozen {
            return false;
        }
        let Some(at) = self.keys.windows(2).position(|w| w[0].0 == w[1].0 && matches!(w[0].0, 's' | 'f' | 'r' | 'x' | 'j')) else { return false };
        let left: String = self.word.render(opts).iter().flat_map(|c| c.to_lowercase()).collect();
        if at + 2 == self.keys.len() {
            return left.is_ascii();
        }
        crate::correct::is_english(&left) || crate::correct::known_syllable(&left.chars().collect::<Vec<_>>())
    }

    /// The last key a tone key typed again right after itself, taking the tone back ("nghixx"
    /// shows nghix), in lowercase (a capital first letter allowed), at the end of a word: the
    /// word with that tone, when it is a common Vietnamese word and what is left is no word in
    /// either language (nghĩ, làm, học), and the keys are no English word ("kiss", "boss"). The
    /// key bounced; "uxx" (ux), "offf", "carr" and capitals ("UXX") are a tone taken back on
    /// purpose and stay.
    fn bounced_tone(&self, opts: &Options, printable: Option<char>) -> Option<Vec<char>> {
        if !opts.autocorrect || !opts.spell_check || self.temp_off_engine || self.temp_off_spelling || self.edited || self.pinned {
            return None;
        }
        // (not at a full stop: "arr.length", file names)
        if !matches!(printable, Some(' ' | ',' | '?' | '!' | '\n')) || !self.word.frozen {
            return None;
        }
        let n = self.keys.len();
        if n < 3 || self.keys[1..].iter().any(|&(_, caps)| caps) || self.keys.iter().any(|&(c, _)| !c.is_ascii_lowercase()) {
            return None;
        }
        let (a, b) = (self.keys[n - 2].0, self.keys[n - 1].0);
        if a != b || !matches!(a, 's' | 'f' | 'r' | 'x' | 'j') {
            return None;
        }
        // the word before the second key, which must not have been frozen yet
        let mut w = Word::default();
        for &(c, caps) in &self.keys[..n - 1] {
            w.apply(c, caps, opts);
        }
        if w.frozen || w.tone == Tone::None {
            return None;
        }
        let lower = |t: &[char]| t.iter().flat_map(|c| c.to_lowercase()).collect::<Vec<char>>();
        let marked = w.render(opts);
        let left = lower(&self.word.render(opts));
        let left_s: String = left.iter().collect();
        // (as letters: "lamf" read as a syllable would be làm itself)
        let (lw, _) = word_from_text(&left, opts);
        let syllable = !lw.frozen && syllable::check(&lw.letters, lw.tone, opts.rules(), syllable::Check::Exact) && crate::correct::seen_syllable(&left);
        let raw: String = self.keys.iter().map(|&(c, _)| c).collect();
        if crate::correct::is_english(&left_s) || crate::correct::is_english(&raw) || syllable {
            return None;
        }
        // (20 per million: a neighbour key slipped onto the tone key makes rare words, "kess"
        // meant kế is no ké, "truwownff" no trườn)
        let common = crate::correct::listed(&lower(&marked), opts) && crate::correct::vietnamese_score(&lower(&marked), opts).is_some_and(|v| v >= 20f32.ln());
        common.then_some(marked)
    }

    /// The lowercase keys of the current word, and its capitals, if the word may be
    /// autocorrected at all: typed here in one go as letters, after a space, ended by a space
    /// or , ? ! (or Enter ) " ; when Vietnamese is clearly being written). Capitals: none; the first letter only, at the start of a sentence; or the whole
    /// word (Shift or Caps Lock may be let go a key or two early: "QUSSa"), four keys or more.
    fn slip_keys(&self, opts: &Options, printable: Option<char>) -> Option<(Vec<char>, Caps)> {
        // a word frozen by a tone key typed again is left as typed
        if !opts.autocorrect || !opts.spell_check || self.tone_taken_back(opts) || self.temp_off_spelling || self.temp_off_engine || self.edited {
            return None;
        }
        // only a space or , ? ! ends the word: not . / - _ : @ (file.txt, URLs, names in code);
        // a full stop waits for the key after it (see `Pending`)
        // Enter (sent, with no way back), ) " and ; end a word too, but only one that is clearly
        // Vietnamese being written: after a Vietnamese word, or with marks on screen ("tôi
        // nguờ⏎", "(nguờ)"), so a command or code is never touched ("git psuh⏎", "htop⏎")
        let soft = matches!(printable, Some('\n' | ';' | ')' | '"'));
        if soft && self.context[0] != Context::Vietnamese && !self.word.has_marks() {
            return None;
        }
        if !soft && !matches!(printable, Some(' ' | ',' | '?' | '!')) {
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
        // a capital as the first letter only at the start of a sentence (not names: Nguyen, Hieu)
        let n = self.keys.len();
        let upper = self.keys.iter().take_while(|&&(_, caps)| caps).count();
        let caps = if self.keys[upper..].iter().any(|&(_, caps)| caps) {
            return None;
        } else if upper == 0 {
            Caps::None
        } else if upper == 1 {
            let mut t = before.iter().rev().skip_while(|c| **c == ' ');
            if !matches!(t.next(), None | Some('.' | '?' | '!')) {
                return None;
            }
            Caps::First
        } else if n >= 4 && upper + 2 >= n {
            // (three capitals are an abbreviation far more often: "VFA", "TTL")
            Caps::All
        } else {
            return None;
        };
        let raw: Vec<char> = self.keys.iter().map(|&(c, _)| c).collect();
        let raw_s: String = raw.iter().collect();
        // an English word, or shorthand people type on purpose: no slip
        if crate::correct::is_english(&raw_s) || crate::correct::is_shorthand(&raw_s) {
            return None;
        }
        Some((raw, caps))
    }

    /// Autocorrect at the end of a word that is not Vietnamese (see `correct`).
    fn autocorrect(&self, opts: &Options, printable: Option<char>) -> crate::correct::Fix {
        use crate::correct::Fix;
        let Some((raw, caps)) = self.slip_keys(opts, printable) else { return Fix::None };
        let style = if opts.learn { self.learned.style } else { crate::learn::Style::default() };
        // (a word in capitals has no word before it to go by: titles, shouting)
        let fix = if caps == Caps::All { crate::correct::fix_capitals(&raw, opts, &style) } else { crate::correct::fix(&raw, opts, &style, &self.before) };
        match (fix, caps) {
            (Fix::Sure(w), Caps::All) => Fix::Sure(w.iter().flat_map(|c| c.to_uppercase()).collect()),
            // capitals: only a fix that is sure by itself (the next word does not choose)
            (_, Caps::All) => Fix::None,
            (Fix::Sure(w), _) => Fix::Sure(with_capital(w, caps == Caps::First)),
            (other, _) => other,
        }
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
                if self.opts.learn && !u.left_alone && (2..=11).contains(&u.keys.len()) && u.keys.iter().all(|&(c, _)| c.is_ascii_lowercase()) {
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
                self.just_put_back = true;
                return out;
            }
        }
        self.pinned = false;
        if self.line.is_empty() {
            // (back onto the line before: no new sentence here)
            self.upper = Upper::Off;
            self.armed_at = None;
            self.new_word();
            return Output::pass();
        }
        let gone = self.line.pop();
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
        // a word deleted whole and typed again is a new word ("fi⌫⌫fix" is fix); so is an
        // abbreviation in capitals a letter is added to ("CEO ⌫s" is CEOs, as typed in one go)
        let capitals = text.len() >= 2 && text.iter().all(|c| c.is_ascii_uppercase());
        self.edited = self.word_len > 0 && !capitals;
        self.cut_plain = self.edited && gone.is_some_and(is_word_char) && text.iter().all(|c| c.is_ascii_alphanumeric());
        self.rebuilt = (self.word_len > 0 && !text.iter().all(|c| c.is_ascii())).then_some(self.keys.len());
        // back in a word a mark was undone in by hand: its letters stay plain
        match self.plain_at {
            Some(p) if p == start && self.word_len > 0 => self.word.frozen = true,
            Some(p) if p >= start => self.plain_at = None,
            _ => {}
        }
        // back where a sentence starts, its capital is due again ("tôi. H⌫ăn": Ăn); anywhere
        // else Backspace takes it off ("chào. ⌫ban" is chào.ban)
        // (right after the full stop again, a space arms it as it did the first time)
        let after_stop = self.opts.upper_first
            && match self.line.split_last() {
                Some(('.', rest)) => !abbreviation(rest),
                Some(('?' | '!', _)) => true,
                _ => false,
            };
        self.upper = if after_stop { Upper::AfterDot } else { Upper::Off };
        match self.armed_at {
            Some(a) if a == self.line.len() && self.word_len == 0 && self.opts.upper_first => self.upper = Upper::Armed,
            Some(a) if a > self.line.len() => self.armed_at = None,
            _ => {}
        }
        Output::pass()
    }
}

/// `line` ends in an abbreviation written with a full stop: one of a short list ("vd", "tp",
/// "ths", "mr"), a single letter ("q. 1", "A. Nguyễn"), or letters with a full stop inside
/// ("e.g", "i.e", "v1.2").
fn abbreviation(line: &[char]) -> bool {
    const LIST: [&str; 22] = ["vd", "tp", "tx", "ths", "ts", "pgs", "gs", "bs", "ks", "ds", "mr", "mrs", "ms", "dr", "vs", "st", "tr", "đc", "đt", "sđt", "stk", "etc"];
    let from = line.iter().rposition(|c| c.is_whitespace()).map_or(0, |i| i + 1);
    let t = &line[from..];
    if t.len() == 1 {
        // (not "ừ.", "ờ.", "à.": those are whole sentences in chat)
        return t[0].is_ascii_alphabetic();
    }
    if t.windows(2).any(|w| w[0] == '.' && w[1].is_alphanumeric()) {
        return true;
    }
    let lower: String = t.iter().flat_map(|c| c.to_lowercase()).collect();
    LIST.contains(&lower.as_str())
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
