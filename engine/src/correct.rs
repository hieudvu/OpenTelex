//! Autocorrect: a word that came out as no Vietnamese word is replaced, at a space, by the
//! likeliest real syllable one slip away ("nguwowf" -> "người", "nfha" -> "nhà").
//!
//! A slip is one extra key (pressed twice, hit with the key next to it, or a stray one), a
//! neighbouring key for the right one, two keys swapped, a key left out, or a tone key or w
//! typed before the letters it goes with. Every slip is typed out by the Telex rules of
//! `telex`, and counts only if it uses every key for a real syllable (slips whose keys are the
//! keys of no syllable are dropped first, by their bag of keys: `target_bags`). With regional
//! spelling on, n/l, s/x, tr/ch, d/gi/r, r/g written for each other count as slips too.
//!
//! Each fix is scored, in natural logs: how common the syllable is (FrequencyWords vi_50k), how
//! likely the slip, and how well it follows the word before (data/vi_pairs.bin). The best fix
//! is used when it beats the next one by a margin and scores above a floor that rises the less
//! the keys read as Vietnamese (a model of key n-grams, two vowel groups, f/j/z first). Fixes
//! too close to call wait for the next word, which may choose ([`resolve`]: "tooid nay" -> tối nay).
//!
//! What is never changed (checked by the caller, `session`): a word of the dictionary or common
//! in the subtitles, an English word (data/english.tsv), chat shorthand (data/vi_shorthand.txt),
//! plain letters that read as Vietnamese without marks ("khong", "hieu"), words of fewer than
//! three keys or without a vowel ("mng"), words with capitals other than the first letter of a
//! sentence, words after `. _ - /` or inside other text. The fix is always a syllable of the
//! dictionary or common in the subtitles, never a made-up one.
//!
//! English words typed in Vietnamese mode ([`prefer_english`]): when the keys spell an English
//! word and the Vietnamese reading is rare or no word ("test" -> "tét", "issue" -> "isue"), the
//! keys are put back for that word. The input mode never changes.

use crate::session::word_from_text;
use crate::syllable;
use crate::telex::{Options, Word};
use crate::learn::{Slip, Style};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::OnceLock;

const SYLLABLES: &str = include_str!("data/vi_syllables.tsv");
const ENGLISH: &str = include_str!("data/english.tsv");
/// tests/gen_dictionary_syllables.py: every syllable of the dictionary
const DICTIONARY: &str = include_str!("data/vi_dictionary.txt");
/// tests/train_lang_model.py: "OTLM", u32 buckets, f32 scale, f32 bias, i8 weights
const SHORTHAND: &str = include_str!("data/vi_shorthand.txt");
const CHAT: &str = include_str!("data/vi_chat.txt");
const LANG_MODEL: &[u8] = include_bytes!("data/lang_model.bin");
/// tests/gen_pairs.py: "OTPR", u32 count, sorted u32 hashes of "a b", then u8 PMI * 16 each
const EN_PAIRS: &[u8] = include_bytes!("data/en_pairs.bin");
/// tests/gen_vi_pairs.py: "OTVP", the same layout, for syllables written as `canon` does
const VI_PAIRS: &[u8] = include_bytes!("data/vi_pairs.bin");

/// Scores are natural logs of words per million. Tuned on the chat benchmark (tests/bench),
/// checked on the synthetic one. Values in hundredths.
static PARAMS: [AtomicI32; 34] = [
    AtomicI32::new(150),  // MARGIN: the best fix must beat the next one by this
    AtomicI32::new(100),  // FLOOR: and score at least this
    AtomicI32::new(100),  // EN_OVER: English kept when its score beats the Vietnamese one by this
    AtomicI32::new(200),  // EN_CONTEXT: added for English after an English word, taken off after a Vietnamese one
    AtomicI32::new(200),  // EN_NEXT: added for a word kept Vietnamese when the next one is English
    AtomicI32::new(300),  // EN_SHORT: more needed for two keys (as = á, aw = ă, is = í)
    AtomicI32::new(0),    // EN_FLOOR: English rarer than this (log per million) never beats Vietnamese
    AtomicI32::new(200),  // EN_ORDER: taken off a Vietnamese reading whose tone key came before the last letter ("list" = lít)
    AtomicI32::new(200),  // EN_LATE: and one whose â/ê/ô was marked a letter later ("meme" = mêm, "manga" = mâng)
    AtomicI32::new(100),  // EN_VI_CONTEXT: share of EN_CONTEXT taken off after a Vietnamese word
    AtomicI32::new(-900), // FOREIGN_AC: keys the language model scores below this are no slip to fix ("infra", "jira")
    AtomicI32::new(-500), // FOREIGN_KEEP: and below this they stay as typed when they make no common syllable ("Sapa")
    AtomicI32::new(200),  // EN_PAIR: times how much the two words go together in English ("has been", "did you")
    AtomicI32::new(400),  // SHORT_FLOOR: a fix for three keys or fewer must score at least this ("tak" is no tạ)
    AtomicI32::new(-120), // SLIP_DOUBLED: a key pressed twice
    AtomicI32::new(-260), // SLIP_STRAY_NEAR: an extra key next to the one before or after it
    AtomicI32::new(-500), // SLIP_STRAY: an extra key from elsewhere on the keyboard
    AtomicI32::new(-120), // SLIP_NEAR: the key beside the right one
    AtomicI32::new(-240), // SLIP_NEAR_ROW: the key above or below the right one
    AtomicI32::new(-200), // SLIP_SWAP: two keys the wrong way round
    AtomicI32::new(-150), // SLIP_EARLY: a tone key or w before the letters it goes with
    AtomicI32::new(-200), // SLIP_MISSING_MARK: a mark key left out
    AtomicI32::new(-300), // SLIP_MISSING: any other key left out
    AtomicI32::new(-300), // FOREIGN_FROM: keys the language model scores below this need a commoner fix,
    AtomicI32::new(50),   // FOREIGN_SLOPE: by this much for each point below
    AtomicI32::new(200),  // TWO_GROUPS: and so do keys with two vowel groups
    AtomicI32::new(80),   // VI_PAIR: times how much a fix goes with the word before it ("tối nay"),
    AtomicI32::new(500),  // VI_PAIR_MAX: up to this much
    AtomicI32::new(-150), // SLIP_REGIONAL: n/l, s/x, tr/ch, d/gi/r written for each other (regional spelling on)
    AtomicI32::new(450),  // FOREIGN_INITIAL: keys that start with f, j or z need a fix this much commoner
    AtomicI32::new(400),  // UNSURE_WITHIN: fixes this close to the best one wait for the next word to choose
    AtomicI32::new(300),  // UNMARKED_COMMON: a word this common may be what a word typed without marks was meant to be (regional spelling leaves it)
    AtomicI32::new(50),   // RESOLVE_OVER: the next word must go with the fix it picks this much more than with any other
    AtomicI32::new(200),  // CAPS_FLOOR: a fix for keys in capitals must score this much more (abbreviations, names)
];
const MARGIN: usize = 0;
const FLOOR: usize = 1;
const EN_OVER: usize = 2;
const EN_CONTEXT: usize = 3;
const EN_NEXT: usize = 4;
const EN_SHORT: usize = 5;
const EN_FLOOR: usize = 6;
const EN_ORDER: usize = 7;
const EN_LATE: usize = 8;
const EN_VI_CONTEXT: usize = 9;
const FOREIGN_AC: usize = 10;
const FOREIGN_KEEP: usize = 11;
const EN_PAIR: usize = 12;
const SHORT_FLOOR: usize = 13;
const SLIP_DOUBLED: usize = 14;
const SLIP_STRAY_NEAR: usize = 15;
const SLIP_STRAY: usize = 16;
const SLIP_NEAR: usize = 17;
const SLIP_NEAR_ROW: usize = 18;
const SLIP_SWAP: usize = 19;
const SLIP_EARLY: usize = 20;
const SLIP_MISSING_MARK: usize = 21;
const SLIP_MISSING: usize = 22;
const FOREIGN_FROM: usize = 23;
const FOREIGN_SLOPE: usize = 24;
const TWO_GROUPS: usize = 25;
const VI_PAIR: usize = 26;
const VI_PAIR_MAX: usize = 27;
const SLIP_REGIONAL: usize = 28;
const FOREIGN_INITIAL: usize = 29;
const UNSURE_WITHIN: usize = 30;
const UNMARKED_COMMON: usize = 31;
const RESOLVE_OVER: usize = 32;
const CAPS_FLOOR: usize = 33;

fn param(i: usize) -> f32 {
    PARAMS[i].load(Ordering::Relaxed) as f32 / 100.0
}

/// For the benchmark only: set tuning value `i` (hundredths).
#[doc(hidden)]
pub fn set_param(i: usize, v: i32) {
    PARAMS[i].store(v, Ordering::Relaxed);
}

/// The same key for "hóa" and "hoá": the letters without the tone, then the tone.
fn canon(text: &[char]) -> Option<String> {
    let mut s = String::new();
    let mut tone = syllable::Tone::None;
    for &ch in text {
        let (bare, t) = syllable::split_tone(ch.to_lowercase().next()?)?;
        if t != syllable::Tone::None {
            tone = t;
        }
        s.push(bare);
    }
    if let Some(k) = tone.key() {
        s.push(k);
    }
    Some(s)
}

/// What the lists say of one syllable (written as `canon` does).
#[derive(Clone, Copy, Default)]
struct Entry {
    /// how common it is (ln per million), if autocorrect may produce it
    target: Option<f32>,
    /// a word someone writes: of the dictionary, or common in the subtitles
    known: bool,
    /// of the dictionary and found in the subtitles, however seldom
    written: bool,
}

/// A syllable only the subtitles have is a word from this many per million ("ừm", "dùm";
/// under it: "chủa", "kông", misspellings and noise), and a fix autocorrect may make from this.
const KNOWN_FROM: f32 = 3.0;
const TARGET_FROM: f32 = 20.0;

/// The Vietnamese word lists (the dictionary, and the counts of the subtitles), by syllable.
fn lists() -> &'static HashMap<String, Entry> {
    static S: OnceLock<HashMap<String, Entry>> = OnceLock::new();
    S.get_or_init(|| {
        let key = |w: &str| canon(&w.chars().collect::<Vec<_>>());
        let mut out: HashMap<String, Entry> = HashMap::new();
        for k in DICTIONARY.lines().filter(|l| !l.starts_with('#')).filter_map(key) {
            out.insert(k, Entry { known: true, ..Entry::default() });
        }
        for k in CHAT.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(key) {
            out.entry(k).or_default().known = true;
        }
        let mut counts: HashMap<String, f32> = HashMap::new();
        for l in SYLLABLES.lines().filter(|l| !l.starts_with('#')) {
            let Some((w, c)) = l.split_once('\t') else { continue };
            let (Some(k), Ok(c)) = (key(w), c.parse::<f32>()) else { continue };
            // subtitles have some English in them ("that", "team"), and English has some
            // Vietnamese ("pho"): a word of both lists is of the one where it is commoner
            if w.is_ascii() && english().get(w).is_some_and(|&e| e > c.ln() || !out.contains_key(&k)) {
                continue;
            }
            *counts.entry(k).or_insert(0.0) += c;
        }
        for (k, c) in counts {
            let e = out.entry(k).or_default();
            // (`known` so far: of the dictionary)
            e.written = e.known;
            e.target = (e.known || c >= TARGET_FROM).then_some(c.ln());
            e.known |= c >= KNOWN_FROM;
        }
        out
    })
}

/// Load every list now (a few milliseconds), so the first word typed does not wait for them.
pub fn warm_up() {
    lists();
    english();
    regional();
    target_bags();
    is_shorthand("");
}

/// Chat shorthand typed on purpose (data/vi_shorthand.txt), as lowercase keys.
pub fn is_shorthand(keys: &str) -> bool {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| SHORTHAND.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect()).contains(keys)
}

fn english() -> &'static HashMap<&'static str, f32> {
    static S: OnceLock<HashMap<&'static str, f32>> = OnceLock::new();
    S.get_or_init(|| {
        ENGLISH
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let (w, c) = l.split_once('\t')?;
                Some((w, c.parse::<f32>().ok()?.ln()))
            })
            .collect()
    })
}

/// How common the English word `raw` (lowercase letters) is (log per million), also for a
/// known word with a usual ending (tests, reviewed).
pub fn english_score(raw: &str) -> Option<f32> {
    let en = english();
    if let Some(&s) = en.get(raw) {
        return Some(s);
    }
    // not -s: the list has the plurals people use, and "toos" is tố, not too + s
    for suffix in ["es", "ed", "ing", "er", "ers", "ly", "est"] {
        if let Some(stem) = raw.strip_suffix(suffix) {
            // a short stem is too easy to hit: "theer" is not the + er
            if stem.len() >= 4 {
                let s = en.get(stem).or_else(|| if suffix.len() > 1 { en.get(format!("{stem}e").as_str()) } else { None });
                if let Some(&s) = s {
                    return Some(s - 1.0);
                }
            }
        }
    }
    None
}

pub fn is_english(raw: &str) -> bool {
    english_score(raw).is_some()
}

/// A syllable of the dictionary, or common in the subtitles (lowercase): a word someone writes.
pub fn known_syllable(text: &[char]) -> bool {
    canon(text).is_some_and(|k| lists().get(&k).is_some_and(|e| e.known))
}

/// A syllable found in either list, however seldom ("líc" of "xi-líc": rare, yet written).
pub fn seen_syllable(text: &[char]) -> bool {
    canon(text).is_some_and(|k| lists().contains_key(&k))
}

/// A syllable in the frequency list (a Vietnamese word people use).
pub fn listed(text: &[char], opts: &Options) -> bool {
    real(text, opts).is_some()
}

/// How common the Vietnamese syllable `text` is (log per million), if it is one. A syllable
/// too rare for the list ("â" alone, "bôm") counts as 0.05 per million.
pub fn vietnamese_score(text: &[char], opts: &Options) -> Option<f32> {
    real(text, opts).or_else(|| {
        let (w, _) = word_from_text(text, opts);
        (!w.frozen && syllable::check(&w.letters, w.tone, opts.rules(), syllable::Check::Exact)).then_some(-3.0)
    })
}

/// Previous word on the line, for [`prefer_english`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    None,
    Vietnamese,
    English,
}

impl Context {
    fn weight(self) -> f32 {
        match self {
            Context::English => 1.0,
            Context::Vietnamese => -param(EN_VI_CONTEXT),
            Context::None => 0.0,
        }
    }
}

/// How much the words before (the last one first) lean to English.
pub fn context_lean(before: &[Context; 2]) -> f32 {
    (before[0].weight() + 0.5 * before[1].weight()) * param(EN_CONTEXT)
}

/// What the next word, once it is clearly English, adds for the word before it.
pub fn next_word_lean() -> f32 {
    param(EN_NEXT)
}

/// Keys `raw` (lowercase) came out as `shown`: how much better they read as English, with
/// `lean` from the words around. Above 0: keep the keys. None: not an English word.
pub fn english_margin(raw: &str, shown: &[char], lean: f32, opts: &Options, style: &Style) -> Option<f32> {
    let en = english_score(raw)?;
    // no Vietnamese word: keep the English one. Otherwise the commoner reading wins.
    let Some(vi) = vietnamese_score(shown, opts) else { return Some(f32::INFINITY) };
    // a rare English word ("ata", "bama") beats a Vietnamese reading only among English
    // words, or when the keys are in an order Vietnamese typists don't use ("meme")
    let order = unusual_order(raw, shown, style);
    if en < param(EN_FLOOR) && lean <= 0.0 && order == 0.0 {
        return Some(f32::MIN);
    }
    let short = if raw.len() <= 2 { param(EN_SHORT) } else { 0.0 };
    Some(en + lean - vi - param(EN_OVER) - short + order)
}

/// How unlikely a Vietnamese typist is to have typed `shown` as `raw`. Most put the tone key
/// last ("lits", not "list") and double a vowel straight away ("maang", not "manga"); an
/// English word just happens to have those letters there.
pub fn unusual_order(raw: &str, shown: &[char], style: &Style) -> f32 {
    let (early, late) = typing_order(raw, shown);
    let mut cost = 0.0;
    if early == Some(true) {
        cost += param(EN_ORDER) * style.early_tone_weight();
    }
    if late == Some(true) {
        cost += param(EN_LATE) * style.late_hat_weight();
    }
    // a tone key, a letter or more, then another tone key that replaced it: no one types "víu"
    // as v-i-r-u-s, "rể" as r-e-f-e-r (right after each other it may be a tone put right: "cars")
    if early != Some(true) && tone_replaced_later(raw) {
        cost += param(EN_ORDER) * style.early_tone_weight();
    }
    cost
}

/// Two different tone keys after the first vowel of `raw`, with a key or more between them.
fn tone_replaced_later(raw: &str) -> bool {
    let k = raw.as_bytes();
    let Some(v) = k.iter().position(|c| b"aeiouy".contains(c)) else { return false };
    let tones: Vec<usize> = (v + 1..k.len()).filter(|&i| b"sfrxj".contains(&k[i])).collect();
    tones.windows(2).any(|w| w[1] > w[0] + 1 && k[w[0]] != k[w[1]])
}

/// What two different tone keys ending `raw` ("cars": cả, then cá) say for the English word.
pub fn tone_put_right(raw: &str) -> f32 {
    match raw.as_bytes() {
        [.., a, b] if a != b && b"sfrxj".contains(a) && b"sfrxj".contains(b) => param(EN_ORDER),
        _ => 0.0,
    }
}

/// For keys `raw` that came out `shown`: whether the tone key came before the last key, and
/// whether â/ê/ô was doubled a letter later (None: no tone, no hat).
pub fn typing_order(raw: &str, shown: &[char]) -> (Option<bool>, Option<bool>) {
    let keys: Vec<char> = raw.chars().collect();
    let split: Vec<_> = shown.iter().filter_map(|&c| syllable::split_tone(c)).collect();
    let toned = split.iter().any(|&(_, t)| t != syllable::Tone::None);
    let early = toned.then(|| keys.last().is_some_and(|c| !"sfrxj".contains(*c)));
    let hatted = split.iter().any(|&(b, _)| "âêô".contains(b));
    let late = hatted.then(|| {
        (2..keys.len()).any(|i| {
            "aeo".contains(keys[i]) && (0..i - 1).rev().take_while(|&j| !"aeiouy".contains(keys[j]) || keys[j] == keys[i]).any(|j| keys[j] == keys[i])
        })
    });
    (early, late)
}

/// Keys next to each other on a US keyboard.
fn neighbours(a: char, b: char) -> bool {
    const ROWS: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
    let pos = |c: char| ROWS.iter().enumerate().find_map(|(r, row)| row.find(c).map(|i| (r as i32, i as i32)));
    match (pos(a), pos(b)) {
        // same row next to each other, or the row above/below slightly shifted
        (Some((r1, c1)), Some((r2, c2))) => (r1 == r2 && (c1 - c2).abs() == 1) || ((r1 - r2).abs() == 1 && (c2 - c1 == 0 || c2 - c1 == if r2 > r1 { -1 } else { 1 })),
        _ => false,
    }
}

const TELEX_MARK_KEYS: &str = "wsfrxjdaeo";

fn same_row(a: char, b: char) -> bool {
    ["qwertyuiop", "asdfghjkl", "zxcvbnm"].iter().any(|r| r.contains(a) && r.contains(b))
}

/// Every key sequence one slip away from `raw`, as (keys kept from the start, the keys after
/// them, log likelihood of that slip).
fn slips(raw: &[char], style: &Style) -> Vec<(usize, Vec<char>, f32)> {
    let extra = style.slip_bonus(Slip::Extra);
    let near = style.slip_bonus(Slip::Neighbour);
    let swap = style.slip_bonus(Slip::Swap);
    let missing = style.slip_bonus(Slip::Missing);
    let mut out = Vec::new();
    let n = raw.len();
    for i in 0..n {
        // an extra key: pressed twice (cos -> coos is a mark, so only the other way), hit
        // together with the key next to it, or a stray one from elsewhere (rare)
        let doubled = (i > 0 && raw[i - 1] == raw[i]) || (i + 1 < n && raw[i + 1] == raw[i]);
        let with_next_key = (i > 0 && neighbours(raw[i - 1], raw[i])) || (i + 1 < n && neighbours(raw[i + 1], raw[i]));
        let cost = if doubled { param(SLIP_DOUBLED) } else if with_next_key { param(SLIP_STRAY_NEAR) } else { param(SLIP_STRAY) };
        out.push((i, raw[i + 1..].to_vec(), extra + cost));
        // a neighbouring key: the one beside it far more often than the one above or below
        for c in 'a'..='z' {
            if c != raw[i] && neighbours(raw[i], c) {
                let mut w = vec![c];
                w.extend_from_slice(&raw[i + 1..]);
                out.push((i, w, near + if same_row(raw[i], c) { param(SLIP_NEAR) } else { param(SLIP_NEAR_ROW) }));
            }
        }
        // two keys swapped
        if i + 1 < n && raw[i] != raw[i + 1] {
            let mut w = vec![raw[i + 1], raw[i]];
            w.extend_from_slice(&raw[i + 2..]);
            out.push((i, w, swap + param(SLIP_SWAP)));
        }
        // a tone key or w typed too early, before the letters it goes with ("nfha" is nhà,
        // "tshee" thế): Telex takes it anywhere after them, so it is put last
        if i + 2 < n && matches!(raw[i], 's' | 'f' | 'r' | 'x' | 'j' | 'w') {
            let mut w = raw[i + 1..].to_vec();
            w.push(raw[i]);
            out.push((i, w, swap + param(SLIP_EARLY)));
        }
        // and pressed twice there ("qussa" is quá: after qu the s is no tone yet, and twice
        // anywhere else it takes itself back)
        if i + 2 < n && raw[i] == raw[i + 1] && matches!(raw[i], 's' | 'f' | 'r' | 'x' | 'j') {
            let mut w = raw[i + 2..].to_vec();
            w.push(raw[i]);
            out.push((i, w, swap + param(SLIP_EARLY) + param(SLIP_DOUBLED)));
        }
    }
    // a key left out: a mark key (w, a tone, the second a of aa) is the usual one
    for i in 0..=n {
        for c in 'a'..='z' {
            let mut w = vec![c];
            w.extend_from_slice(&raw[i..]);
            out.push((i, w, missing + if TELEX_MARK_KEYS.contains(c) { param(SLIP_MISSING_MARK) } else { param(SLIP_MISSING) }));
        }
    }
    out
}

fn compose_opts(opts: &Options) -> Options {
    Options { autocorrect: false, keep_english: false, restore_invalid: false, ..*opts }
}

/// What the word is after `keys`, typed on their own; None once it can no longer become a
/// syllable (frozen, or not Vietnamese before the last key).
fn type_on(mut w: Word, keys: &[char], opts: &Options) -> Option<Word> {
    for &c in keys {
        if !w.apply_alive(c, false, opts) {
            return None;
        }
    }
    (!w.frozen).then_some(w)
}

/// What a finished word shows (as the space would leave it).
fn finished(w: &Word, opts: &Options) -> Vec<char> {
    w.open_uo().as_ref().unwrap_or(w).render(opts)
}

/// How many of each letter key there are in `keys`.
fn key_counts(keys: &[char]) -> [u8; 26] {
    let mut counts = [0u8; 26];
    for &c in keys {
        counts[(c as u8 - b'a') as usize] += 1;
    }
    counts
}

/// Every one of the keys (`counts` of each) went into the word: none took back a mark, replaced
/// a tone or was swallowed some other way ("consf" is no way to type còn, "rosoi" is one for rối).
fn every_key_used(w: &Word, counts: &[u8; 26]) -> bool {
    let at = |c: char| (c as u8).wrapping_sub(b'a') as usize;
    let mut need = [0u8; 26];
    for l in &w.letters {
        let keys = match l.standalone {
            Some(k) => [Some(k), None, None],
            None => [Some(l.base), l.circ.then_some(l.base).or(l.horn.then_some('w')), l.stroke.then_some('d')],
        };
        for k in keys.into_iter().flatten() {
            match need.get_mut(at(k)) {
                Some(n) => *n += 1,
                None => return false,
            }
        }
    }
    if let Some(k) = w.tone.key() {
        need[at(k)] += 1;
    }
    // "uow" is ươ: one w for two horns
    let uo = w.letters.windows(2).any(|p| p[0].base == 'u' && p[0].horn && p[0].standalone.is_none() && p[1].base == 'o' && p[1].horn);
    let fits = |need: &[u8; 26]| {
        need == counts || (uo && {
            let mut n = *need;
            n[at('w')] -= 1;
            n == *counts
        })
    };
    fits(&need)
}

/// Every one of the lowercase letter keys `keys` went into the word `w` (see `every_key_used`).
pub fn keys_all_used(w: &Word, keys: &str) -> bool {
    keys.bytes().all(|b| b.is_ascii_lowercase()) && every_key_used(w, &key_counts(&keys.chars().collect::<Vec<_>>()))
}

/// A real syllable, from the list and by the rules.
fn real(text: &[char], opts: &Options) -> Option<f32> {
    let freq = lists().get(&canon(text)?)?.target?;
    let (w, _) = word_from_text(text, opts);
    if w.frozen || !syllable::check(&w.letters, w.tone, opts.rules(), syllable::Check::Exact) {
        return None;
    }
    Some(freq)
}

/// The keys of a word, whatever their order: how many of each letter (hashed).
fn bag(counts: &[u8; 26]) -> u64 {
    counts.iter().fold(0xCBF29CE484222325u64, |h, &c| (h ^ c as u64).wrapping_mul(0x100000001B3))
}

/// The bag of keys of every syllable autocorrect may produce, however it is typed: Telex takes
/// the mark keys in any order, so keys that use every key for a syllable have its bag. Lets
/// `candidates` drop nearly every slip without typing it out.
fn target_bags() -> &'static HashSet<u64> {
    static S: OnceLock<HashSet<u64>> = OnceLock::new();
    S.get_or_init(|| {
        let mut out = HashSet::new();
        for k in lists().iter().filter(|(_, e)| e.target.is_some()).map(|(k, _)| k) {
            let mut counts = [0u8; 26];
            let mut add = |c: char| counts[(c as u8 - b'a') as usize] += 1;
            let letters: Vec<char> = k.chars().collect();
            for &ch in &letters {
                match ch {
                    'â' => "aa".chars().for_each(&mut add),
                    'ă' => "aw".chars().for_each(&mut add),
                    'ê' => "ee".chars().for_each(&mut add),
                    'ô' => "oo".chars().for_each(&mut add),
                    'ơ' => "ow".chars().for_each(&mut add),
                    'ư' => "uw".chars().for_each(&mut add),
                    'đ' => "dd".chars().for_each(&mut add),
                    c if c.is_ascii_lowercase() => add(c),
                    _ => {}
                }
            }
            let at = |c: char| (c as u8 - b'a') as usize;
            // "uow" is ươ; a w by itself is ư (Telex, Simple Telex 2)
            let mut typings = vec![counts];
            if letters.windows(2).any(|p| p == ['ư', 'ơ']) {
                let mut c = counts;
                c[at('w')] -= 1;
                typings.push(c);
            }
            if letters.contains(&'ư') {
                let mut c = counts;
                c[at('u')] -= 1;
                typings.push(c);
            }
            for c in typings {
                out.insert(bag(&c));
            }
        }
        out
    })
}

/// Every real syllable one slip away from `raw`, with its score (how common it is, how likely
/// the slip, how well it follows the word `before`), best first.
fn candidates(raw: &[char], opts: &Options, style: &Style, before: &str) -> Vec<(Vec<char>, f32)> {
    candidates_by(raw, opts, style, before, true)
}

/// `quick`: skip the slips whose keys are the keys of no syllable (false: type out every one,
/// to check that the shortcut loses nothing).
fn candidates_by(raw: &[char], opts: &Options, style: &Style, before: &str, quick: bool) -> Vec<(Vec<char>, f32)> {
    let o = compose_opts(opts);
    // the word after each prefix of the keys, shared by every slip after it
    let mut states = vec![Word::default()];
    for &c in raw {
        let mut w = states.last().unwrap().clone();
        w.apply(c, false, &o);
        states.push(w);
    }
    let typed = finished(&states[raw.len()], &o);
    // keys after a prefix that can no longer be Vietnamese ("chuq") make no syllable: only
    // slips before it can
    let ok = |w: &Word| !w.frozen && syllable::check(&w.letters, w.tone, o.rules(), syllable::Check::Loose);
    let dead = (0..=raw.len()).find(|&k| !ok(&states[k])).unwrap_or(usize::MAX);
    let mut best: HashMap<Vec<char>, f32> = HashMap::new();
    // the bag of the keys before each place
    let bags = target_bags();
    let kept: Vec<[u8; 26]> = (0..=raw.len()).map(|i| key_counts(&raw[..i])).collect();
    for (i, rest, cost) in slips(raw, style) {
        if i >= dead {
            continue;
        }
        let mut counts = kept[i];
        for &c in &rest {
            counts[(c as u8 - b'a') as usize] += 1;
        }
        if quick && !bags.contains(&bag(&counts)) {
            continue;
        }
        let Some(w) = type_on(states[i].clone(), &rest, &o) else { continue };
        if !every_key_used(&w, &counts) {
            continue;
        }
        let text = finished(&w, &o);
        if text == typed {
            continue;
        }
        if let Some(freq) = real(&text, &o) {
            let e = best.entry(text).or_insert(f32::MIN);
            *e = e.max(freq + cost);
        }
    }
    // a regional spelling of a real word ("nàm" is làm, "xẽ" sẽ)
    if opts.regional {
        for v in regional_variants(&typed.iter().collect::<String>()) {
            let text: Vec<char> = v.chars().collect();
            if let Some(freq) = real(&text, &o) {
                let e = best.entry(text).or_insert(f32::MIN);
                *e = e.max(freq + param(SLIP_REGIONAL));
            }
        }
    }
    let mut ranked: Vec<(Vec<char>, f32)> = best.into_iter().collect();
    if !before.is_empty() {
        for (text, score) in ranked.iter_mut() {
            *score += pair_lean_vi(before, &text.iter().collect::<String>());
        }
    }
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked
}

/// Vowel groups in the keys (w counts as a vowel; a tone key after a vowel does not split one).
/// A syllable has one; two is far more often an English word ("rosoli", "tarsier") than a slip.
fn vowel_groups(raw: &[char]) -> usize {
    let (mut groups, mut in_vowel, mut seen) = (0, false, false);
    for &c in raw {
        if matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'w') {
            if !in_vowel {
                groups += 1;
            }
            in_vowel = true;
            seen = true;
        } else if !(seen && matches!(c, 's' | 'f' | 'r' | 'x' | 'j')) {
            in_vowel = false;
        }
    }
    groups
}

/// What the best fix must score for the keys `raw` to count as a slip of it and not as a word
/// of their own (a name, an abbreviation, a word of another language).
fn floor(raw: &[char]) -> f32 {
    let keys: String = raw.iter().collect();
    let mut floor = if raw.len() <= 3 { param(SHORT_FLOOR) } else { param(FLOOR) };
    // the less the keys read as Telex for a Vietnamese word, the commoner the fix must be
    let lm = vietnamese_keys_score(&keys);
    if lm < param(FOREIGN_FROM) {
        floor += (param(FOREIGN_FROM) - lm) * param(FOREIGN_SLOPE);
    }
    // f, j, z start no Vietnamese word (they are tone keys), and many foreign ones; before
    // a consonant they start none at all but with l or r ("fcais", "jhown": a stray key)
    if matches!(raw[0], 'f' | 'j' | 'z') && raw.get(1).is_none_or(|c| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'w' | 'l' | 'r')) {
        floor += param(FOREIGN_INITIAL);
    }
    // two vowel groups: a syllable has one ("rosoli", "tarsier")
    if vowel_groups(raw) >= 2 {
        floor += param(TWO_GROUPS);
    }
    floor
}

/// What autocorrect makes of the keys of a word.
#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    /// one fix clearly wins
    Sure(Vec<char>),
    /// a slip, but of two or more words about as likely ("tooid": tôi, tối), best first with
    /// their scores: the next word may tell ([`resolve`])
    Unsure(Vec<(Vec<char>, f32)>),
    None,
}

impl Fix {
    pub fn sure(self) -> Option<Vec<char>> {
        match self {
            Fix::Sure(w) => Some(w),
            _ => None,
        }
    }
}

/// The fix for the lowercase keys `raw` typed after the word `before` ("" if none).
/// `style`: this person's slips weigh as often as they make them.
pub fn fix(raw: &[char], opts: &Options, style: &Style, before: &str) -> Fix {
    fix_over(raw, opts, style, before, 0.0)
}

/// The same for keys typed in capitals: the fix must be commoner (by CAPS_FLOOR), as capitals
/// are an abbreviation or a name far more often than lowercase keys are.
pub fn fix_capitals(raw: &[char], opts: &Options, style: &Style) -> Fix {
    fix_over(raw, opts, style, "", param(CAPS_FLOOR))
}

fn fix_over(raw: &[char], opts: &Options, style: &Style, before: &str, over: f32) -> Fix {
    // no vowel: an abbreviation ("mng", "ntn", "css"), not a slip, but for a longer one that
    // ends in a tone key ("mnhf" is mình with a slip, "khps" khó)
    let groups = vowel_groups(raw);
    if groups > 2 || (groups == 0 && !(raw.len() >= 4 && matches!(raw[raw.len() - 1], 's' | 'f' | 'r' | 'x' | 'j'))) {
        return Fix::None;
    }
    let mut ranked = candidates(raw, opts, style, before);
    let Some((text, score)) = ranked.first().cloned() else { return Fix::None };
    if score < floor(raw) + over {
        return Fix::None;
    }
    let next = ranked.get(1).map(|r| r.1).unwrap_or(f32::MIN);
    if score - next >= param(MARGIN) {
        return Fix::Sure(text);
    }
    ranked.retain(|r| score - r.1 < param(UNSURE_WITHIN));
    ranked.truncate(6);
    Fix::Unsure(ranked)
}

/// The fix among `fixes` (from [`Fix::Unsure`]) that the next word `next` (lowercase) picks:
/// the one it goes with ("tối" before "nay"), if that one now clearly wins and the next word
/// goes with it more than with any other of them ("vaoif chỗ" stays: vào chỗ, vài chỗ).
pub fn resolve(fixes: &[(Vec<char>, f32)], next: &str) -> Option<Vec<char>> {
    let mut scored: Vec<(&Vec<char>, f32, f32)> = fixes
        .iter()
        .map(|(text, score)| {
            let lean = pair_lean_vi(&text.iter().collect::<String>(), next);
            (text, score + lean, lean)
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (text, score, lean) = *scored.first()?;
    let second = scored.get(1).map(|r| r.1).unwrap_or(f32::MIN);
    let other = scored[1..].iter().map(|r| r.2).fold(0.0f32, f32::max);
    (lean > 0.0 && lean - other >= param(RESOLVE_OVER) && score - second >= param(MARGIN)).then(|| text.clone())
}

/// For the benchmark and tests: every fix with its score, best first, and the score the best
/// one needs.
#[doc(hidden)]
pub fn ranked(raw: &str, before: &str, opts: &Options) -> (Vec<(String, f32)>, f32) {
    let raw: Vec<char> = raw.chars().collect();
    (candidates(&raw, opts, &Style::default(), before).into_iter().map(|(t, s)| (t.into_iter().collect(), s)).collect(), floor(&raw))
}

/// What the word before adds to a fix that goes with it ("tối nay", not "tôi nay").
pub fn pair_lean_vi(a: &str, b: &str) -> f32 {
    param(VI_PAIR) * vietnamese_pair(a, b).min(param(VI_PAIR_MAX))
}

/// Fix a lowercase English typo one keyboard slip away from a common English word
/// ("reutrn" -> "return", "funtion" -> "function", "probllem" -> "problem", "thst" -> "that").
/// Strict on short words so abbreviations, code identifiers and foreign names stay untouched.
pub fn fix_english(raw: &str, before: &str, english_mode: bool) -> Option<String> {
    let n = raw.len();
    if !(3..=20).contains(&n) || !raw.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    if is_english(raw) || is_shorthand(raw) {
        return None;
    }
    let chars: Vec<char> = raw.chars().collect();
    if !chars.iter().any(|c| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y')) {
        return None;
    }
    // elongated chat ("sorryyy", "noooo", "heyyyy"): leave as typed
    if n >= 3 && chars[n - 1] == chars[n - 2] && chars[n - 2] == chars[n - 3] {
        return None;
    }
    // 1. Tripled (or longer) run inside the word ("autocorrrect", "commmit", "helllo")
    if n >= 5 && chars.windows(3).any(|w| w[0] == w[1] && w[1] == w[2]) {
        for keep in [2usize, 1usize] {
            let mut collapsed: Vec<char> = Vec::with_capacity(n);
            for &c in &chars {
                if collapsed.len() >= keep && collapsed[collapsed.len() - keep..].iter().all(|&x| x == c) {
                    continue;
                }
                collapsed.push(c);
            }
            let w: String = collapsed.into_iter().collect();
            if w.len() >= 4 {
                let word = |s: &str| english_score(s).is_some_and(|e| e >= 1.6);
                let known = english_score(&w).is_some_and(|e| e >= 1.6)
                    || (w.len() >= 6 && (4..=w.len().saturating_sub(4)).any(|i| word(&w[..i]) && word(&w[i..])));
                if known {
                    return Some(w);
                }
            }
        }
    }

    let mut best: HashMap<String, (f32, f32)> = HashMap::new(); // word -> (best_score, min_floor)
    let mut consider = |w: String, cost: f32, min_en: f32, req_floor: f32| {
        if !w.bytes().any(|b| b"aeiouy".contains(&b)) {
            return;
        }
        let Some(en) = english_score(&w) else { return };
        if en < min_en {
            return;
        }
        let score = en + cost + pair_lean(before, &w);
        let entry = best.entry(w).or_insert((f32::MIN, req_floor));
        if score > entry.0 {
            *entry = (score, req_floor);
        }
    };

    // 2. Adjacent swap ("reutrn" -> "return", "fucntion" -> "function", "teh" -> "the")
    let swap_floor = if n == 3 { 1.3 } else if n == 4 { if english_mode { 2.0 } else { 2.4 } } else { if english_mode { 0.8 } else { 1.2 } };
    let mut swap_hits_3 = 0usize;
    for i in 0..n - 1 {
        if chars[i] == chars[i + 1] {
            continue;
        }
        let mut w = chars.clone();
        w.swap(i, i + 1);
        let ws: String = w.into_iter().collect();
        if n == 3 {
            if english_score(&ws).is_some_and(|e| e >= 2.5) {
                swap_hits_3 += 1;
            }
        }
        // typing Vietnamese, three letters swap only into a very common word (300 per million:
        // the, and, you, not; "agy" is someone's own word, not "gay")
        consider(ws, -1.2, if n == 3 && !english_mode { 300f32.ln() } else { 2.5 }, swap_floor);
    }
    // 3-letter words: swap only, and must be unique ("adn" has both "and" and "dan")
    if n == 3 {
        if swap_hits_3 != 1 {
            return None;
        }
    } else {
        let base_floor = if n == 4 { if english_mode { 2.4 } else { 2.8 } } else { if english_mode { 0.8 } else { 1.2 } };
        let min_en = if n == 4 { 4.5 } else { 3.0 };

        // 3. Drop one extra key: doubled ("probllem", "writting", "deev", "reeview") or stray neighbour on long words
        for i in 0..n {
            let doubled = (i > 0 && chars[i - 1] == chars[i]) || (i + 1 < n && chars[i + 1] == chars[i]);
            let near = (i > 0 && neighbours(chars[i - 1], chars[i])) || (i + 1 < n && neighbours(chars[i + 1], chars[i]));
            if !doubled && !(near && n >= 7) {
                continue;
            }
            let mut w = Vec::with_capacity(n - 1);
            w.extend_from_slice(&chars[..i]);
            w.extend_from_slice(&chars[i + 1..]);
            let ws: String = w.into_iter().collect();
            if doubled {
                consider(ws, -1.0, 1.6, 0.5);
            } else {
                consider(ws, -2.2, 3.0, base_floor);
            }
        }

        // 4. Insert one missing key: doubled letter ("helo", "comit", "mesage") or any letter for len >= 6
        for i in 0..=n {
            if i < n {
                let mut w = Vec::with_capacity(n + 1);
                w.extend_from_slice(&chars[..i]);
                w.push(chars[i]);
                w.extend_from_slice(&chars[i..]);
                consider(w.into_iter().collect(), -1.5, min_en, base_floor);
            }
            if n >= 6 {
                let ins_floor = if english_mode { 0.4 } else { 0.7 };
                for c in 'a'..='z' {
                    if (i < n && chars[i] == c) || (i > 0 && chars[i - 1] == c) {
                        continue;
                    }
                    let mut w = Vec::with_capacity(n + 1);
                    w.extend_from_slice(&chars[..i]);
                    w.push(c);
                    w.extend_from_slice(&chars[i..]);
                    consider(w.into_iter().collect(), -2.0, 2.5, ins_floor);
                }
            }
        }

        // 5. Neighbouring key substitution on words of 5+ letters ("functuon" -> "function", "problrm" -> "problem")
        if n >= 5 {
            for i in 0..n {
                for c in 'a'..='z' {
                    if c == chars[i] || !neighbours(chars[i], c) {
                        continue;
                    }
                    let same = same_row(chars[i], c);
                    let mut w = chars.clone();
                    w[i] = c;
                    consider(w.into_iter().collect(), if same { -1.8 } else { -2.6 }, min_en, base_floor);
                }
            }
        }
    }

    let mut ranked: Vec<(String, f32, f32)> = best.into_iter().map(|(w, (s, f))| (w, s, f)).collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let (word, score, req_floor) = ranked.first()?.clone();
    if score < req_floor {
        return None;
    }
    let second = ranked.get(1).map(|r| r.1).unwrap_or(f32::MIN);
    (score - second >= 1.8).then_some(word)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_on_the_keyboard() {
        assert!(neighbours('a', 's') && neighbours('w', 'q') && neighbours('w', 's') && neighbours('w', 'a'));
        assert!(neighbours('s', 'w') && neighbours('s', 'e') && neighbours('g', 'b') && neighbours('b', 'h'));
        assert!(!neighbours('a', 'd') && !neighbours('q', 'p') && !neighbours('s', 'r'));
    }

    #[test]
    fn vowel_groups_of_keys() {
        let g = |s: &str| vowel_groups(&s.chars().collect::<Vec<_>>());
        // "chuqa" (chưa with q for w) is lost: blocking two groups saves more English words than it costs
        assert_eq!((g("nguwowf"), g("tieengs"), g("vieejt"), g("chuqa"), g("ddng")), (1, 1, 1, 2, 0));
        assert_eq!((g("rosoli"), g("gisarme"), g("tarsier"), g("api")), (2, 2, 1, 2));
    }

    /// Dropping slips by their bag of keys loses no fix: the same candidates as typing out every
    /// slip, for real slips of every kind and for every method.
    #[test]
    fn bags_lose_no_candidate() {
        let words = ["nguwowif", "dduwowcj", "khoong", "truwowngf", "nghieeng", "quyeenr", "gif", "giuwax", "thuowr", "nhuwngx", "cuar", "vieejt", "ddaay", "hoawcj", "khuyur", "uwowng", "ooi", "awn"];
        let mut seed = 0x9E3779B97F4A7C15u64;
        let mut rand = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let mut checked = 0;
        for method in [crate::telex::Method::SimpleTelex1, crate::telex::Method::SimpleTelex2, crate::telex::Method::Telex] {
            let opts = Options { method, regional: true, ..Options::default() };
            for w in words {
                for _ in 0..60 {
                    let mut k: Vec<char> = w.chars().collect();
                    let at = rand(k.len());
                    match rand(5) {
                        0 => {
                            k.remove(at);
                        }
                        1 => k.insert(at, (b'a' + rand(26) as u8) as char),
                        2 => k[at] = (b'a' + rand(26) as u8) as char,
                        3 => k.swap(at, (at + 1) % w.len()),
                        _ => k.insert(0, k[0]),
                    }
                    if k.len() < 2 {
                        continue;
                    }
                    let style = Style::default();
                    assert_eq!(candidates_by(&k, &opts, &style, "", true), candidates_by(&k, &opts, &style, "", false), "{k:?}");
                    checked += 1;
                }
            }
        }
        assert!(checked > 3000);
    }

    #[test]
    fn data_loads() {
        assert!(lists().values().filter(|e| e.target.is_some()).count() > 5000);
        assert!(is_english("review") && is_english("reviews") && is_english("dont") && !is_english("nguwowf"));
    }
}

/// How much the keys look like Telex for a Vietnamese word (above 0) or like a foreign word
/// (below 0): a logistic model over the runs of 1 to 4 characters (tests/train_lang_model.py).
/// "nguwowif" +12, "khoong" +15, "jira" -4, "lazi" -6.
pub fn vietnamese_keys_score(keys: &str) -> f32 {
    let m = LANG_MODEL;
    let buckets = u32::from_le_bytes([m[4], m[5], m[6], m[7]]) as usize;
    let scale = f32::from_le_bytes([m[8], m[9], m[10], m[11]]);
    let bias = f32::from_le_bytes([m[12], m[13], m[14], m[15]]);
    let weights = &m[16..16 + buckets];
    let mut w: Vec<u8> = Vec::with_capacity(keys.len() + 2);
    w.push(b'^');
    w.extend(keys.bytes().map(|b| b.to_ascii_lowercase()));
    w.push(b'$');
    let mut sum = 0i32;
    for n in 1..=4 {
        for gram in w.windows(n) {
            let mut h: u32 = 0x811C9DC5;
            for &b in gram {
                h = (h ^ b as u32).wrapping_mul(0x01000193);
            }
            sum += weights[h as usize % buckets] as i8 as i32;
        }
    }
    sum as f32 * scale + bias
}

/// A pair table (tests/gen_pairs.py, tests/gen_vi_pairs.py): 4 bytes of name, u32 count, the
/// sorted u32 hashes of "a b", then one u8 each, PMI * 16. 0 if the pair is not in it.
fn pair_in(m: &[u8], a: &str, b: &str) -> f32 {
    let n = u32::from_le_bytes([m[4], m[5], m[6], m[7]]) as usize;
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut h: u32 = 0x811C9DC5;
    for &c in a.as_bytes().iter().chain(b" ").chain(b.as_bytes()) {
        h = (h ^ c as u32).wrapping_mul(0x01000193);
    }
    let hash_at = |i: usize| u32::from_le_bytes(m[8 + 4 * i..12 + 4 * i].try_into().unwrap());
    let (mut lo, mut hi) = (0, n);
    while lo < hi {
        let mid = (lo + hi) / 2;
        match hash_at(mid).cmp(&h) {
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
            std::cmp::Ordering::Equal => return m[8 + 4 * n + mid] as f32 / 16.0,
        }
    }
    0.0
}

/// How much more often the English words `a b` come one after the other than by chance (ln;
/// 0 if not much more, or not in the table). Lowercase.
pub fn english_pair(a: &str, b: &str) -> f32 {
    if !a.is_ascii() || !b.is_ascii() {
        return 0.0;
    }
    pair_in(EN_PAIRS, a, b)
}

/// The same for the Vietnamese syllables `a b` (lowercase, either tone placement).
pub fn vietnamese_pair(a: &str, b: &str) -> f32 {
    let key = |w: &str| canon(&w.chars().collect::<Vec<_>>());
    match (key(a), key(b)) {
        (Some(a), Some(b)) => pair_in(VI_PAIRS, &a, &b),
        _ => 0.0,
    }
}

/// What `english_pair` adds to the lean to English.
pub fn pair_lean(a: &str, b: &str) -> f32 {
    param(EN_PAIR) * english_pair(a, b)
}

/// The keys read as a foreign word, too clearly for autocorrect to touch them.
pub fn looks_foreign(keys: &str) -> bool {
    vietnamese_keys_score(keys) < param(FOREIGN_AC)
}

/// The keys read as a foreign word clearly enough to stay as typed, when what Telex made of
/// them (`shown`, lowercase) is a syllable hardly anyone writes, under one in ten million words
/// ("Sapa", not "Sâp"). Strict: rare syllables typed in an odd order ("mama" for mâm) are
/// still Vietnamese far more often than names.
pub fn keep_foreign(keys: &str, shown: &[char], opts: &Options) -> bool {
    // (under one in a million when the hat came a letter late, as no one types Vietnamese:
    // "momo" is no môm)
    let late_hat = typing_order(keys, shown).1 == Some(true);
    let rare = if late_hat { 0.0 } else { -2.5 };
    vietnamese_score(shown, opts).is_some_and(|v| v < rare) && vietnamese_keys_score(keys) < param(FOREIGN_KEEP)
}

// Regional spelling (Options::regional): n/l, s/x, tr/ch, d/gi/r, r/g written for each other the
// way they are said in some regions. Both spellings are usually real words (nam/lam,
// sinh/xinh), so a word is changed only by the word next to it (data/vi_regional.tsv: "nàm
// việc" -> làm việc, the pair seen far more often than the slip) or, alone, when the slip is
// found in no text and exactly one variant is a common word ("xẽ" -> sẽ).

/// tests/gen_regional.py: "a b<TAB>count<TAB>sides" (which word may change towards the pair:
/// 1 the first, 2 the second), and "slip<TAB>word" for single words.
const REGIONAL: &str = include_str!("data/vi_regional.tsv");

struct Regional {
    pairs: HashMap<(&'static str, &'static str), (u32, u8)>,
    singles: HashMap<&'static str, &'static str>,
}

fn regional() -> &'static Regional {
    static R: OnceLock<Regional> = OnceLock::new();
    R.get_or_init(|| {
        let mut r = Regional { pairs: HashMap::new(), singles: HashMap::new() };
        for l in REGIONAL.lines().filter(|l| !l.starts_with('#')) {
            let f: Vec<&str> = l.split('\t').collect();
            match (f.as_slice(), f[0].split_once(' ')) {
                ([_, c, s], Some((a, b))) => {
                    if let (Ok(c), Ok(s)) = (c.parse(), s.parse()) {
                        r.pairs.insert((a, b), (c, s));
                    }
                }
                ([x, w], None) => {
                    r.singles.insert(x, w);
                }
                _ => {}
            }
        }
        r
    })
}

/// The other regional spellings of the lowercase syllable `w` ("nàm": làm; "gì": dì, rì).
pub fn regional_variants(w: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (a, b) in [("n", "l"), ("l", "n"), ("s", "x"), ("x", "s"), ("tr", "ch"), ("ch", "tr")] {
        if w.starts_with(a) && !w[a.len()..].starts_with('h') && !(a == "n" && w.starts_with("ng")) {
            out.push(format!("{b}{}", &w[a.len()..]));
        }
    }
    // d / r / gi: "gi" + vowel ("già"), but just g before i ("gì")
    let is_i = |c: char| "iìíỉĩị".contains(c);
    let chars: Vec<char> = w.chars().collect();
    let rest: Option<String> = match chars.as_slice() {
        ['d' | 'r', r @ ..] if !r.is_empty() => Some(r.iter().collect()),
        ['g', 'i', v, ..] if syllable::split_tone(*v).is_some_and(|(b, _)| "aăâeêioôơuưy".contains(b)) => Some(chars[2..].iter().collect()),
        ['g', i, ..] if is_i(*i) => Some(chars[1..].iter().collect()),
        _ => None,
    };
    if let Some(rest) = rest {
        let first = rest.chars().next().unwrap();
        for init in ['d', 'r', 'g'] {
            if init != chars[0] {
                out.push(match init {
                    'g' if is_i(first) => format!("g{rest}"),
                    'g' => format!("gi{rest}"),
                    c => format!("{c}{rest}"),
                });
            }
        }
    }
    // r / g in the south ("con rái" for con gái): g before a, o, u; gh before e, i
    let front = |c: char| syllable::split_tone(c).is_some_and(|(b, _)| "eêi".contains(b));
    let vowel = |c: char| syllable::split_tone(c).is_some_and(|(b, _)| "aăâeêioôơuưy".contains(b));
    match chars.as_slice() {
        ['r', v, ..] => out.push(format!("{}{}", if front(*v) { "gh" } else { "g" }, chars[1..].iter().collect::<String>())),
        ['g', 'h', _, ..] => out.push(format!("r{}", chars[2..].iter().collect::<String>())),
        ['g', v, ..] if *v != 'i' && !is_i(*v) && vowel(*v) => out.push(format!("r{}", chars[1..].iter().collect::<String>())),
        _ => {}
    }
    out.retain(|v| v != w);
    out
}

/// The word meant for the lowercase syllable `w` alone, if it is a regional slip found in no text.
pub fn regional_single(w: &str) -> Option<&'static str> {
    // (a word of the dictionary that people do write, however seldom, is never changed by
    // itself: "nùi" is no lùi)
    let written = |w: &str| canon(&w.chars().collect::<Vec<_>>()).is_some_and(|k| lists().get(&k).is_some_and(|e| e.written));
    regional().singles.get(w).copied().filter(|_| !written(w))
}

/// The pair of lowercase words `a b` is in the table: a pair people write.
pub fn regional_known(a: &str, b: &str) -> bool {
    regional().pairs.contains_key(&(a, b))
}

/// The word meant for `a` (`second` false) or `b` (true) when `a b` is a regional slip of a
/// far commoner pair, with how often that pair occurs.
pub fn regional_pair(a: &str, b: &str, second: bool) -> Option<(u32, String)> {
    let r = regional();
    // a pair people write, in the news or in talk ("ăn cơm chưa" is no cơm trưa)
    if r.pairs.contains_key(&(a, b)) || vietnamese_pair(a, b) > 0.0 {
        return None;
    }
    let mut found: Vec<(u32, String)> = Vec::new();
    for v in regional_variants(if second { b } else { a }) {
        let key = if second { (a, v.as_str()) } else { (v.as_str(), b) };
        if let Some(&(c, s)) = r.pairs.get(&key) {
            if s & if second { 2 } else { 1 } != 0 {
                found.push((c, v));
            }
        }
    }
    // the word as typed is far the commoner one: it was meant ("cả buổi chưa ra" is no buổi trưa)
    let typed = if second { b } else { a };
    let common = |w: &str| vietnamese_score(&w.chars().collect::<Vec<_>>(), &Options::default()).unwrap_or(-3.0);
    found.retain(|(_, v)| common(typed) - common(v) < 1.6);
    found.sort_by(|x, y| y.0.cmp(&x.0));
    match found.as_slice() {
        [] => None,
        // two readings: only one far ahead of the other
        [best, next, ..] if best.0 < 4 * next.0 => None,
        [best, ..] => Some(best.clone()),
    }
}

/// The common syllables that the keys `bare` are without their marks ("gio": giờ, gió, giỏ;
/// "dang": đang, dáng), written as `canon` does.
fn marked(bare: &str) -> &'static [String] {
    static S: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    let index = S.get_or_init(|| {
        let mut out: HashMap<String, Vec<String>> = HashMap::new();
        for (k, e) in lists() {
            if e.target.is_none_or(|f| f < param(UNMARKED_COMMON)) {
                continue;
            }
            // the letters without their marks; the tone key at the end of `k` goes
            let letters: String = k
                .chars()
                .filter_map(|c| match c {
                    'â' | 'ă' => Some('a'),
                    'ê' => Some('e'),
                    'ô' | 'ơ' => Some('o'),
                    'ư' => Some('u'),
                    'đ' => Some('d'),
                    c if c.is_ascii_lowercase() => Some(c),
                    _ => None,
                })
                .collect();
            // (no syllable ends in the letter s, f, r, x or j)
            let toned = letters.len() > 1 && letters.ends_with(['s', 'f', 'r', 'x', 'j']);
            let bare = if toned { &letters[..letters.len() - 1] } else { &letters[..] };
            if bare != k {
                out.entry(bare.to_string()).or_default().push(k.clone());
            }
        }
        out
    });
    index.get(bare).map_or(&[], |v| v.as_slice())
}

/// The word `typed` (lowercase), which regional spelling would change to `target` by the word
/// `other` next to it (after it if `typed_first`), has no marks and is as likely a commoner
/// word with its marks left out: one that goes with `other` at least as well as `target` does
/// ("gio tôi" is giờ tôi as much as do tôi; "dang có" is đang có, no giang có), or is so much
/// commoner that it wins all the same, scored as autocorrect scores a fix ("bên da": đã, no
/// gia). Without `other` (a slip found in no text: "dau" for rau), any common word with marks
/// will do (đâu, đầu, đau).
pub fn unmarked_rather(typed: &str, target: &str, other: &str, typed_first: bool) -> bool {
    if !typed.is_ascii() {
        return false;
    }
    if other.is_empty() {
        return !marked(typed).is_empty();
    }
    let Some(other) = canon(&other.chars().collect::<Vec<_>>()) else { return false };
    let fit = |w: &str| if typed_first { pair_in(VI_PAIRS, w, &other) } else { pair_in(VI_PAIRS, &other, w) };
    let score = |w: &str| lists().get(w).and_then(|e| e.target).unwrap_or(-3.0) + param(VI_PAIR) * fit(w).min(param(VI_PAIR_MAX));
    let Some(target) = canon(&target.chars().collect::<Vec<_>>()) else { return false };
    marked(typed).iter().any(|v| fit(v) >= fit(&target) || score(v) >= score(&target))
}

#[cfg(test)]
mod regional_tests {
    use super::*;

    #[test]
    fn variants() {
        let v = |w: &str| {
            let mut v = regional_variants(w);
            v.sort();
            v
        };
        assert_eq!(v("nàm"), ["làm"]);
        assert_eq!(v("gì"), ["dì", "rì"]);
        assert_eq!(v("già"), ["dà", "rà"]);
        assert_eq!(v("dất"), ["giất", "rất"]);
        assert_eq!(v("rái"), ["dái", "giái", "gái"]);
        assert_eq!((v("gái"), v("ghế"), v("rế")), (vec!["rái".to_string()], vec!["rế".to_string()], vec!["dế".to_string(), "ghế".to_string(), "giế".to_string()]));
        assert_eq!(v("trung"), ["chung"]);
        assert!(v("nghe").is_empty() && v("nhà").is_empty() && v("chung") == ["trung"]);
        assert_eq!(regional_single("xẽ"), Some("sẽ"));
        assert_eq!(regional_pair("nàm", "việc", false).map(|r| r.1), Some("làm".into()));
        assert_eq!(regional_pair("miền", "lam", true).map(|r| r.1), Some("nam".into()));
        assert_eq!(regional_pair("làm", "việc", false), None);
    }
}
