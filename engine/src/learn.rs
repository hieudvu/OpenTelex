//! What the engine learns from the person typing, on this Mac only.
//!
//! Two habits, each tied to the exact keys of one word:
//!
//! - **Fix**: the keys are a typo the person keeps making and repairing the same way. They type
//!   `khogn`, delete back to it and type `khoong` (không). After [`ACTIVE`] points the keys are
//!   fixed at the end of the word, like autocorrect (and undone the same way: Backspace twice).
//! - **Plain**: the person keeps undoing what autocorrect or keep-English did to these keys
//!   (Backspace twice). Then those keys are left as Telex makes them.
//!
//! Evidence for one habit takes points off the other, so a mistake is unlearned the way it was
//! learned. Points fade when the keys aren't seen for a while, and the list has a size limit.
//! Only lowercase letter keys and single Vietnamese or English words are kept: no sentences,
//! no word pairs, nothing typed with digits or symbols. Password fields never reach the engine
//! (macOS hides secure input from event taps).
use std::collections::HashMap;

/// Points at which a habit is used.
pub const ACTIVE: i32 = 3;
/// Points cap, so one undo turns a learned fix off.
const MAX: i32 = 4;
/// Points for repairing a typo by retyping it, and for undoing a fix.
pub const RETYPE: i32 = 1;
pub const UNDO: i32 = 2;
/// Entries kept at most; the weakest, then the oldest, go first.
const CAPACITY: usize = 2000;
/// Days without a hit after which an entry loses a point.
const FADE_DAYS: u16 = 45;
const HEADER: &str = "opentelex-learned 1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Habit {
    /// leave the keys as Telex makes them
    Plain,
    /// the word to put in place of the keys (lowercase)
    Fix(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub habit: Habit,
    pub points: i32,
    /// day number (any epoch the app likes, e.g. days since 2000) of the last hit
    pub day: u16,
}

#[derive(Clone, Debug, Default)]
pub struct Learned {
    entries: HashMap<String, Entry>,
    today: u16,
    dirty: bool,
}

fn valid_keys(keys: &str) -> bool {
    (2..=11).contains(&keys.len()) && keys.bytes().all(|b| b.is_ascii_lowercase())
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

    /// Forget one entry (the person removed it from the list).
    pub fn remove(&mut self, keys: &str) {
        self.dirty |= self.entries.remove(keys).is_some();
    }

    pub fn clear(&mut self) {
        self.dirty |= !self.entries.is_empty();
        self.entries.clear();
    }

    /// Tell the day (the app does, at start and now and then); entries not hit for a while fade.
    pub fn set_day(&mut self, day: u16) {
        if day <= self.today {
            self.today = self.today.max(day);
            return;
        }
        self.today = day;
        let before = self.entries.len();
        let mut changed = false;
        for e in self.entries.values_mut() {
            let idle = day.saturating_sub(e.day);
            if idle >= FADE_DAYS {
                e.points -= (idle / FADE_DAYS) as i32;
                e.day = day - idle % FADE_DAYS;
                changed = true;
            }
        }
        self.entries.retain(|_, e| e.points > 0);
        self.dirty |= changed || self.entries.len() != before;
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

    /// Every entry, strongest first: (keys, habit, points, active).
    pub fn list(&self) -> Vec<(&str, &Entry)> {
        let mut v: Vec<(&str, &Entry)> = self.entries.iter().map(|(k, e)| (k.as_str(), e)).collect();
        v.sort_by(|a, b| b.1.points.cmp(&a.1.points).then(b.1.day.cmp(&a.1.day)).then(a.0.cmp(b.0)));
        v
    }

    /// Text the app saves: a header line, then `keys \t p|f \t word \t points \t day` per entry.
    pub fn encode(&self) -> String {
        let mut s = String::from(HEADER);
        s.push('\n');
        for (k, e) in self.list() {
            let (kind, word) = match &e.habit {
                Habit::Plain => ("p", ""),
                Habit::Fix(w) => ("f", w.as_str()),
            };
            s.push_str(&format!("{k}\t{kind}\t{word}\t{}\t{}\n", e.points, e.day));
        }
        s
    }

    /// Read what [`encode`](Self::encode) wrote; anything malformed is skipped.
    pub fn decode(data: &[u8]) -> Learned {
        let mut l = Learned::default();
        let Ok(text) = std::str::from_utf8(data) else { return l };
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return l;
        }
        for line in lines {
            let f: Vec<&str> = line.split('\t').collect();
            let [keys, kind, word, points, day] = f[..] else { continue };
            let (Ok(points), Ok(day)) = (points.parse::<i32>(), day.parse::<u16>()) else { continue };
            let habit = match kind {
                "p" => Habit::Plain,
                "f" if !word.is_empty() && word.chars().count() <= 16 && word.chars().all(char::is_alphabetic) => Habit::Fix(word.to_lowercase()),
                _ => continue,
            };
            if valid_keys(keys) && (1..=MAX).contains(&points) && l.entries.len() < CAPACITY {
                l.entries.insert(keys.to_string(), Entry { habit, points, day });
                l.today = l.today.max(day);
            }
        }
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
        assert!(l.take_dirty());
        let back = Learned::decode(l.encode().as_bytes());
        assert_eq!(back.list().len(), 2);
        assert_eq!(back.get("nguowfi"), Some(&Habit::Fix("người".into())));
        // garbage is ignored
        assert_eq!(Learned::decode(b"\xff\x00nonsense").list().len(), 0);
        assert_eq!(Learned::decode(format!("{HEADER}\nAB\tf\tx\t3\t1\nab\tq\t\t3\t1\nab\tf\tx\t99\t1\n").as_bytes()).list().len(), 0);
        // two idle stretches take two points
        l.set_day(100 + 2 * FADE_DAYS);
        assert_eq!(l.get("nguowfi"), None);
        assert_eq!(l.list().len(), 1);
    }

    #[test]
    fn edit_distance() {
        assert_eq!(distance("khogn", "khoong", 3), 2);
        assert_eq!(distance("khogn", "khong", 3), 1);
        assert_eq!(distance("abc", "abcdefg", 2), 3);
    }
}
