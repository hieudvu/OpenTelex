//! What the engine learns from the person typing, on this Mac only. Everyone types differently,
//! so three kinds of things are learned.
//!
//! **Habits**, each tied to the exact keys of one word:
//! - **Fix**: a typo the person keeps making and repairing the same way. They type `khogn`,
//!   delete back to it and type `khoong` (không). After [`ACTIVE`] points the keys are fixed at
//!   the end of the word, like autocorrect (and undone the same way: Backspace twice).
//! - **Plain**: the person keeps undoing what autocorrect or keep-English did to these keys
//!   (Backspace twice). Then those keys are left as Telex makes them.
//! - **Keys**: their own words. They type `Sapa`, get "Sâp", and retype it until the screen
//!   shows "Sapa" (`Sapaa`). Then those keys stay as typed.
//!
//! Evidence for one habit takes points off another, so a mistake is unlearned the way it was
//! learned.
//!
//! **Fixes after one word**, for keys that make a real word themselves: `vij` is vị, so a person
//! who types it for bị must not have every vị turned into bị. Such a fix is learned only after
//! the word before (`đã vij` repaired to `đã bị` twice), and every time the real word is kept
//! after that word ("mùi vị", or Backspace twice on the fix) counts against it.
//!
//! **Context** for words that are a word in both languages ("car": cả, "test": tét): which one
//! the person meant after a given word ("đi car" or "cả nhà"). The word before is kept only as a
//! salted hash, never as text.
//!
//! **Style**: where they put the tone key (last, or straight after the vowel), whether they
//! double a vowel at once (`maang`) or later (`mana`), and which slips they make most (a key
//! pressed twice, one left out, a neighbour, two swapped). Autocorrect and keep-English weigh
//! their evidence by it.
//!
//! Points fade when not used for a while, and every list has a size limit. Only lowercase
//! letter keys and single words are kept: no sentences, no text with digits or symbols.
//! Password fields never reach the engine (macOS hides secure input from event taps).
use std::collections::HashMap;

/// Points at which a habit is used.
pub const ACTIVE: i32 = 3;
/// Points cap, so one undo turns a learned fix off.
const MAX: i32 = 4;
/// Points for repairing a typo by retyping it, and for undoing a fix.
pub const RETYPE: i32 = 1;
pub const UNDO: i32 = 2;
/// Context count for a word the person changed. Words left as they came out count nothing:
/// that would teach the engine its own mistakes (measured: it made the benchmark worse).
pub const CORRECTED: u16 = 4;
/// Entries kept at most; the weakest, then the oldest, go first.
const CAPACITY: usize = 2000;
const CONTEXT_CAPACITY: usize = 4000;
/// Days without a hit after which an entry loses a point (a context count, half of itself).
const FADE_DAYS: u16 = 45;
const HEADER: &str = "opentelex-learned 3";
const HEADER_OLD: [&str; 2] = ["opentelex-learned 1", "opentelex-learned 2"];
/// Repairs after one word before a fix for keys that make a real word is used, and how much
/// more each time the real word was kept after it.
const WORD_FIX_ACTIVE: u16 = 2;
const WORD_FIX_PER_KEEP: u16 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Habit {
    /// leave the keys as Telex makes them
    Plain,
    /// the word to put in place of the keys (lowercase)
    Fix(String),
    /// leave the keys exactly as typed (a word of their own: Sapa, Momo)
    Keys,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub habit: Habit,
    pub points: i32,
    /// day number (any epoch the app likes, e.g. days since 2000) of the last hit
    pub day: u16,
}

/// How often a two-language word was meant in English and in Vietnamese after one word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counts {
    en: u16,
    vi: u16,
    day: u16,
}

/// A fix for keys that make a real word, after one word: repaired that way, and kept as the
/// real word.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct WordFix {
    word: String,
    fixed: u16,
    kept: u16,
    day: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slip {
    /// a key too many (pressed twice, or a stray one)
    Extra = 0,
    /// a key next to the right one
    Neighbour = 1,
    /// two keys the wrong way round
    Swap = 2,
    /// a key left out
    Missing = 3,
}

/// How this person types (counts, halved when they grow large so recent habits weigh most).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// slips repaired, by kind
    pub slips: [u32; 4],
    /// Vietnamese words with a tone: the tone key last, or before the last key
    pub tone_last: u32,
    pub tone_early: u32,
    /// words with â/ê/ô: the vowel doubled at once ("maang"), or later ("mana")
    pub hat_now: u32,
    pub hat_late: u32,
}

/// What a typical person does, as pseudo counts (the benchmark's typing model): with nothing
/// learned yet, the style changes nothing.
const SLIP_PRIOR: [f32; 4] = [0.3, 0.45, 0.05, 0.2];
const PRIOR_WEIGHT: f32 = 20.0;

impl Style {
    /// Added to the cost of a slip of this kind (log odds against the typical person's).
    pub fn slip_bonus(&self, kind: Slip) -> f32 {
        let total: u32 = self.slips.iter().sum();
        if total == 0 {
            return 0.0;
        }
        let k = kind as usize;
        let share = (self.slips[k] as f32 + PRIOR_WEIGHT * SLIP_PRIOR[k]) / (total as f32 + PRIOR_WEIGHT);
        (share / SLIP_PRIOR[k]).ln().clamp(-1.0, 1.5)
    }

    /// How much "the tone key came early" says the word was not Vietnamese, against the
    /// typical person (1.0): more for someone who always puts it last. Never less than for
    /// the typical person: for one who types it early, "host" as hót cost more English words
    /// than it saved Vietnamese ones (examples/learnsim.rs).
    pub fn early_tone_weight(&self) -> f32 {
        let early = (self.tone_early as f32 + 4.0) / ((self.tone_last + self.tone_early) as f32 + 10.0);
        ((1.0 - early) / early / 1.5).clamp(1.0, 2.0)
    }

    /// The same for "the vowel was doubled late".
    pub fn late_hat_weight(&self) -> f32 {
        let late = (self.hat_late as f32 + 1.0) / ((self.hat_now + self.hat_late) as f32 + 10.0);
        ((1.0 - late) / late / 9.0).clamp(0.0, 2.0)
    }

    fn halve_if_large(&mut self) {
        let big = |a: u32, b: u32| a + b > 2000;
        if big(self.tone_last, self.tone_early) {
            self.tone_last /= 2;
            self.tone_early /= 2;
        }
        if big(self.hat_now, self.hat_late) {
            self.hat_now /= 2;
            self.hat_late /= 2;
        }
        if self.slips.iter().sum::<u32>() > 500 {
            self.slips.iter_mut().for_each(|s| *s /= 2);
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Learned {
    entries: HashMap<String, Entry>,
    contexts: HashMap<(u32, String), Counts>,
    word_fixes: HashMap<(u32, String), WordFix>,
    pub style: Style,
    salt: u64,
    today: u16,
    dirty: bool,
}

fn valid_keys(keys: &str) -> bool {
    (2..=11).contains(&keys.len()) && keys.bytes().all(|b| b.is_ascii_lowercase())
}

/// The kind of slip that turns `typed` into `meant` (one edit), if it is one.
pub fn slip_kind(typed: &str, meant: &str) -> Option<Slip> {
    let (a, b): (Vec<char>, Vec<char>) = (typed.chars().collect(), meant.chars().collect());
    let pre = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suf = a[pre..].iter().rev().zip(b[pre..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (da, db) = (a.len() - pre - suf, b.len() - pre - suf);
    match (da, db) {
        (1, 0) => Some(Slip::Extra),
        (0, 1) => Some(Slip::Missing),
        (1, 1) => Some(Slip::Neighbour),
        (2, 2) if a[pre] == b[pre + 1] && a[pre + 1] == b[pre] => Some(Slip::Swap),
        _ => None,
    }
}

impl Learned {
    /// The habit in force for these keys, if any.
    pub fn get(&self, keys: &str) -> Option<&Habit> {
        self.entries.get(keys).filter(|e| e.points >= ACTIVE).map(|e| &e.habit)
    }

    /// Count `points` of evidence for `habit` on `keys`.
    pub fn add(&mut self, keys: &str, habit: Habit, points: i32) {
        if !valid_keys(keys) {
            return;
        }
        if let Habit::Fix(w) = &habit {
            if w.is_empty() || w.chars().count() > 16 || w == keys {
                return;
            }
        }
        let today = self.today;
        let e = self.entries.entry(keys.to_string()).or_insert(Entry { habit: habit.clone(), points: 0, day: today });
        if e.habit == habit {
            e.points = (e.points + points).min(MAX);
        } else {
            e.points -= points;
            if e.points < 0 {
                *e = Entry { habit, points: (-e.points).min(MAX), day: today };
            }
        }
        e.day = today;
        if e.points == 0 {
            self.entries.remove(keys);
        }
        self.dirty = true;
        self.trim();
    }

    fn salt(&mut self) -> u64 {
        if self.salt == 0 {
            // any value nobody else has; it never leaves this Mac
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
            self.salt = (t ^ (self as *const _ as u64).rotate_left(32)) | 1;
            self.dirty = true;
        }
        self.salt
    }

    fn hash(salt: u64, word: &str) -> u32 {
        let mut h: u64 = 0xcbf29ce484222325 ^ salt;
        for b in word.bytes() {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
        (h ^ (h >> 32)) as u32
    }

    /// Count which language a two-language word was meant in, after the word `before`
    /// (lowercase; "" at the start of a line).
    pub fn add_context(&mut self, before: &str, keys: &str, english: bool, count: u16) {
        if !valid_keys(keys) {
            return;
        }
        let salt = self.salt();
        let today = self.today;
        let c = self.contexts.entry((Self::hash(salt, before), keys.to_string())).or_default();
        if english {
            c.en = c.en.saturating_add(count);
        } else {
            c.vi = c.vi.saturating_add(count);
        }
        c.day = today;
        self.dirty = true;
        if self.contexts.len() > CONTEXT_CAPACITY {
            let mut all: Vec<((u32, String), u32, u16)> = self.contexts.iter().map(|(k, c)| (k.clone(), (c.en + c.vi) as u32, c.day)).collect();
            all.sort_by_key(|(_, n, d)| (*d, *n));
            for (k, _, _) in all.into_iter().take(self.contexts.len() - CONTEXT_CAPACITY) {
                self.contexts.remove(&k);
            }
        }
    }

    /// How much this person leans to the English reading of `keys` after `before` (log odds,
    /// 0 when nothing was learned), with what they did after other words counting a little (at
    /// most 1: "bên" meant after "ở" must not turn "has been" into "has bên").
    pub fn context_lean(&self, before: &str, keys: &str) -> f32 {
        if self.contexts.is_empty() || self.salt == 0 {
            return 0.0;
        }
        let odds = |en: u32, vi: u32| ((en as f32 + 1.0) / (vi as f32 + 1.0)).ln();
        let here = self.contexts.get(&(Self::hash(self.salt, before), keys.to_string())).copied().unwrap_or_default();
        let (mut en, mut vi) = (0u32, 0u32);
        for ((_, k), c) in &self.contexts {
            if k == keys {
                en += c.en as u32;
                vi += c.vi as u32;
            }
        }
        (2.0 * odds(here.en as u32, here.vi as u32) + (0.3 * odds(en, vi)).clamp(-1.0, 1.0)).clamp(-6.0, 6.0)
    }

    /// Keys that make a real word were repaired to `word` after `before` (`fixed`), or the
    /// real word was kept there (`!fixed`; nothing happens if no fix was learned there).
    pub fn add_word_fix(&mut self, before: &str, keys: &str, word: &str, fixed: bool, count: u16) {
        // no word before (start of a line, after a comma): says nothing about which word is meant
        if !valid_keys(keys) || before.is_empty() || word.is_empty() || word.chars().count() > 16 || word == keys {
            return;
        }
        if !fixed && (self.salt == 0 || !self.word_fixes.contains_key(&(Self::hash(self.salt, before), keys.to_string()))) {
            return;
        }
        let salt = self.salt();
        let today = self.today;
        let f = self.word_fixes.entry((Self::hash(salt, before), keys.to_string())).or_default();
        if fixed {
            if f.word != word {
                // another word for the same keys here: starts over
                *f = WordFix { word: word.to_string(), ..Default::default() };
            }
            f.fixed = f.fixed.saturating_add(count);
        } else {
            f.kept = f.kept.saturating_add(count);
        }
        f.day = today;
        self.dirty = true;
        if self.word_fixes.len() > CONTEXT_CAPACITY {
            let mut all: Vec<((u32, String), u16, u16)> = self.word_fixes.iter().map(|(k, f)| (k.clone(), f.fixed, f.day)).collect();
            all.sort_by_key(|(_, n, d)| (*d, *n));
            for (k, _, _) in all.into_iter().take(self.word_fixes.len() - CONTEXT_CAPACITY) {
                self.word_fixes.remove(&k);
            }
        }
    }

    /// The fix learned for keys that make a real word, after `before`, if the evidence there
    /// is clear.
    pub fn word_fix(&self, before: &str, keys: &str) -> Option<&str> {
        if self.word_fixes.is_empty() || self.salt == 0 || before.is_empty() {
            return None;
        }
        let f = self.word_fixes.get(&(Self::hash(self.salt, before), keys.to_string()))?;
        (f.fixed >= WORD_FIX_ACTIVE + WORD_FIX_PER_KEEP * f.kept).then_some(f.word.as_str())
    }

    /// Whether a fix was learned for these keys after `before` (used or not).
    pub fn has_word_fix(&self, before: &str, keys: &str) -> bool {
        self.salt != 0 && self.word_fixes.contains_key(&(Self::hash(self.salt, before), keys.to_string()))
    }

    /// A Vietnamese word typed and kept: where its tone key and hat went.
    pub fn add_style(&mut self, tone_early: Option<bool>, hat_late: Option<bool>) {
        let s = &mut self.style;
        match tone_early {
            Some(true) => s.tone_early += 1,
            Some(false) => s.tone_last += 1,
            None => {}
        }
        match hat_late {
            Some(true) => s.hat_late += 1,
            Some(false) => s.hat_now += 1,
            None => {}
        }
        s.halve_if_large();
        // style counts change all the time: saved with the next real change, not each word
    }

    /// A slip the person repaired.
    pub fn add_slip(&mut self, kind: Slip) {
        self.style.slips[kind as usize] += 1;
        self.style.halve_if_large();
        self.dirty = true;
    }

    /// Forget one entry (the person removed it from the list).
    pub fn remove(&mut self, keys: &str) {
        self.dirty |= self.entries.remove(keys).is_some();
        let n = self.word_fixes.len();
        self.word_fixes.retain(|(_, k), _| k != keys);
        self.dirty |= self.word_fixes.len() != n;
    }

    /// Forget everything: habits, contexts and style.
    pub fn clear(&mut self) {
        let salt = self.salt;
        *self = Learned { today: self.today, salt, dirty: true, ..Default::default() };
    }

    /// Tell the day (the app does, at start and now and then); entries not hit for a while fade.
    pub fn set_day(&mut self, day: u16) {
        if day <= self.today {
            self.today = self.today.max(day);
            return;
        }
        self.today = day;
        let before = (self.entries.len(), self.contexts.len(), self.word_fixes.len());
        let mut changed = false;
        for e in self.entries.values_mut() {
            let idle = day.saturating_sub(e.day);
            if idle >= FADE_DAYS {
                e.points -= (idle / FADE_DAYS) as i32;
                e.day = day - idle % FADE_DAYS;
                changed = true;
            }
        }
        for c in self.contexts.values_mut() {
            let idle = day.saturating_sub(c.day);
            if idle >= FADE_DAYS {
                let shift = (idle / FADE_DAYS).min(15);
                c.en >>= shift;
                c.vi >>= shift;
                c.day = day - idle % FADE_DAYS;
                changed = true;
            }
        }
        for f in self.word_fixes.values_mut() {
            let idle = day.saturating_sub(f.day);
            if idle >= FADE_DAYS {
                let shift = (idle / FADE_DAYS).min(15);
                f.fixed >>= shift;
                f.kept >>= shift;
                f.day = day - idle % FADE_DAYS;
                changed = true;
            }
        }
        self.entries.retain(|_, e| e.points > 0);
        self.contexts.retain(|_, c| c.en + c.vi > 0);
        self.word_fixes.retain(|_, f| f.fixed > 0);
        self.dirty |= changed || (self.entries.len(), self.contexts.len(), self.word_fixes.len()) != before;
    }

    fn trim(&mut self) {
        if self.entries.len() <= CAPACITY {
            return;
        }
        let mut all: Vec<(String, i32, u16)> = self.entries.iter().map(|(k, e)| (k.clone(), e.points, e.day)).collect();
        all.sort_by_key(|(_, p, d)| (*p, *d));
        for (k, _, _) in all.into_iter().take(self.entries.len() - CAPACITY) {
            self.entries.remove(&k);
        }
    }

    /// Whether anything changed since the last call (time to save).
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// Every habit, strongest first.
    pub fn list(&self) -> Vec<(&str, &Entry)> {
        let mut v: Vec<(&str, &Entry)> = self.entries.iter().map(|(k, e)| (k.as_str(), e)).collect();
        v.sort_by(|a, b| b.1.points.cmp(&a.1.points).then(b.1.day.cmp(&a.1.day)).then(a.0.cmp(b.0)));
        v
    }

    /// How many word contexts are known (two-language words and fixes after one word).
    pub fn context_count(&self) -> usize {
        self.contexts.len() + self.word_fixes.len()
    }

    /// Text the app saves. A header line, then:
    /// - `keys \t p|f|k \t word \t points \t day` per habit (p plain, f fix, k keys)
    /// - `@ \t hash \t keys \t english \t vietnamese \t day` per context
    /// - `! \t hash \t keys \t word \t fixed \t kept \t day` per fix after one word
    /// - `= \t name \t value` for the style and the salt
    pub fn encode(&self) -> String {
        let mut s = String::from(HEADER);
        s.push('\n');
        for (k, e) in self.list() {
            let (kind, word) = match &e.habit {
                Habit::Plain => ("p", ""),
                Habit::Fix(w) => ("f", w.as_str()),
                Habit::Keys => ("k", ""),
            };
            s.push_str(&format!("{k}\t{kind}\t{word}\t{}\t{}\n", e.points, e.day));
        }
        let mut ctx: Vec<_> = self.contexts.iter().collect();
        ctx.sort_by(|a, b| a.0.cmp(b.0));
        for ((h, k), c) in ctx {
            s.push_str(&format!("@\t{h:08x}\t{k}\t{}\t{}\t{}\n", c.en, c.vi, c.day));
        }
        let mut fixes: Vec<_> = self.word_fixes.iter().collect();
        fixes.sort_by(|a, b| a.0.cmp(b.0));
        for ((h, k), f) in fixes {
            s.push_str(&format!("!\t{h:08x}\t{k}\t{}\t{}\t{}\t{}\n", f.word, f.fixed, f.kept, f.day));
        }
        let st = &self.style;
        for (name, v) in [
            ("extra", st.slips[0]),
            ("neighbour", st.slips[1]),
            ("swap", st.slips[2]),
            ("missing", st.slips[3]),
            ("tone_last", st.tone_last),
            ("tone_early", st.tone_early),
            ("hat_now", st.hat_now),
            ("hat_late", st.hat_late),
        ] {
            s.push_str(&format!("=\t{name}\t{v}\n"));
        }
        if self.salt != 0 {
            s.push_str(&format!("=\tsalt\t{:016x}\n", self.salt));
        }
        s
    }

    /// Read what [`encode`](Self::encode) wrote (or the first version); anything malformed is skipped.
    pub fn decode(data: &[u8]) -> Learned {
        let mut l = Learned::default();
        let Ok(text) = std::str::from_utf8(data) else { return l };
        let mut lines = text.lines();
        if !lines.next().is_some_and(|h| h == HEADER || HEADER_OLD.contains(&h)) {
            return l;
        }
        for line in lines {
            let f: Vec<&str> = line.split('\t').collect();
            match f[..] {
                ["=", name, v] => {
                    if name == "salt" {
                        l.salt = u64::from_str_radix(v, 16).unwrap_or(0);
                        continue;
                    }
                    let Ok(v) = v.parse::<u32>() else { continue };
                    let st = &mut l.style;
                    match name {
                        "extra" => st.slips[0] = v,
                        "neighbour" => st.slips[1] = v,
                        "swap" => st.slips[2] = v,
                        "missing" => st.slips[3] = v,
                        "tone_last" => st.tone_last = v,
                        "tone_early" => st.tone_early = v,
                        "hat_now" => st.hat_now = v,
                        "hat_late" => st.hat_late = v,
                        _ => {}
                    }
                }
                ["@", h, keys, en, vi, day] => {
                    let (Ok(h), Ok(en), Ok(vi), Ok(day)) = (u32::from_str_radix(h, 16), en.parse(), vi.parse(), day.parse::<u16>()) else { continue };
                    if valid_keys(keys) && l.contexts.len() < CONTEXT_CAPACITY {
                        l.contexts.insert((h, keys.to_string()), Counts { en, vi, day });
                        l.today = l.today.max(day);
                    }
                }
                ["!", h, keys, word, fixed, kept, day] => {
                    let (Ok(h), Ok(fixed), Ok(kept), Ok(day)) = (u32::from_str_radix(h, 16), fixed.parse(), kept.parse(), day.parse::<u16>()) else { continue };
                    let word_ok = !word.is_empty() && word.chars().count() <= 16 && word.chars().all(char::is_alphabetic);
                    if valid_keys(keys) && word_ok && l.word_fixes.len() < CONTEXT_CAPACITY {
                        l.word_fixes.insert((h, keys.to_string()), WordFix { word: word.to_lowercase(), fixed, kept, day });
                        l.today = l.today.max(day);
                    }
                }
                [keys, kind, word, points, day] => {
                    let (Ok(points), Ok(day)) = (points.parse::<i32>(), day.parse::<u16>()) else { continue };
                    let habit = match kind {
                        "p" => Habit::Plain,
                        "k" => Habit::Keys,
                        "f" if !word.is_empty() && word.chars().count() <= 16 && word.chars().all(char::is_alphabetic) => Habit::Fix(word.to_lowercase()),
                        _ => continue,
                    };
                    if valid_keys(keys) && (1..=MAX).contains(&points) && l.entries.len() < CAPACITY {
                        l.entries.insert(keys.to_string(), Entry { habit, points, day });
                        l.today = l.today.max(day);
                    }
                }
                _ => {}
            }
        }
        l.style.halve_if_large();
        l
    }
}

/// Edits (insert, delete, change, swap two neighbours) between two key strings, up to `max + 1`.
pub fn distance(a: &str, b: &str, max: usize) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()].min(max + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn habits_compete() {
        let mut l = Learned::default();
        let fix = || Habit::Fix("không".into());
        for _ in 0..2 {
            l.add("khogn", fix(), RETYPE);
        }
        assert_eq!(l.get("khogn"), None);
        l.add("khogn", fix(), RETYPE);
        assert_eq!(l.get("khogn"), Some(&fix()));
        // one undo turns it off, a second one makes the keys plain
        l.add("khogn", Habit::Plain, UNDO);
        assert_eq!(l.get("khogn"), None);
        l.add("khogn", Habit::Plain, UNDO);
        l.add("khogn", Habit::Plain, UNDO);
        assert_eq!(l.get("khogn"), Some(&Habit::Plain));
    }

    #[test]
    fn fades_and_round_trips() {
        let mut l = Learned::default();
        l.set_day(100);
        for _ in 0..4 {
            l.add("nguowfi", Habit::Fix("người".into()), RETYPE);
        }
        l.add("tesst", Habit::Plain, UNDO);
        for _ in 0..3 {
            l.add("sapa", Habit::Keys, RETYPE);
        }
        l.add_context("ddi", "car", true, CORRECTED);
        l.add_slip(Slip::Missing);
        l.add_style(Some(true), None);
        assert!(l.take_dirty());
        let back = Learned::decode(l.encode().as_bytes());
        assert_eq!(back.list().len(), 3);
        assert_eq!(back.get("nguowfi"), Some(&Habit::Fix("người".into())));
        assert_eq!(back.get("sapa"), Some(&Habit::Keys));
        assert_eq!(back.style, l.style);
        assert!(back.context_lean("ddi", "car") > 2.0);
        assert!(back.context_lean("cả", "car") > 0.0 && back.context_lean("cả", "car") < back.context_lean("ddi", "car"));
        // the first version still loads; garbage is ignored
        assert_eq!(Learned::decode(format!("{}\nab\tf\tx\t3\t1\n", HEADER_OLD[0]).as_bytes()).list().len(), 1);
        assert_eq!(Learned::decode(b"\xff\x00nonsense").list().len(), 0);
        assert_eq!(Learned::decode(format!("{HEADER}\nAB\tf\tx\t3\t1\nab\tq\t\t3\t1\nab\tf\tx\t99\t1\n@\tzz\tab\t1\t1\t1\n").as_bytes()).list().len(), 0);
        // two idle stretches take two points
        l.set_day(100 + 2 * FADE_DAYS);
        assert_eq!(l.get("nguowfi"), None);
    }

    #[test]
    fn style_weighs_evidence() {
        let mut s = Style::default();
        assert_eq!(s.slip_bonus(Slip::Missing), 0.0);
        assert!((s.early_tone_weight() - 1.0).abs() < 0.01);
        s.slips[Slip::Missing as usize] = 30;
        assert!(s.slip_bonus(Slip::Missing) > 0.5 && s.slip_bonus(Slip::Neighbour) < 0.0);
        s.tone_early = 200;
        s.tone_last = 10;
        assert!((s.early_tone_weight() - 1.0).abs() < 0.01);
        s.tone_early = 10;
        s.tone_last = 400;
        assert!(s.early_tone_weight() > 1.5);
    }

    #[test]
    fn slip_kinds() {
        assert_eq!(slip_kind("khoongg", "khoong"), Some(Slip::Extra));
        assert_eq!(slip_kind("khong", "khoong"), Some(Slip::Missing));
        assert_eq!(slip_kind("jhoong", "khoong"), Some(Slip::Neighbour));
        assert_eq!(slip_kind("khogn", "khong"), Some(Slip::Swap));
        assert_eq!(slip_kind("abc", "xyz"), None);
    }

    #[test]
    fn edit_distance() {
        assert_eq!(distance("khogn", "khoong", 3), 2);
        assert_eq!(distance("khogn", "khong", 3), 1);
        assert_eq!(distance("abc", "abcdefg", 2), 3);
    }
}
