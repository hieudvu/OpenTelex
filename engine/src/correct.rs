//! Autocorrect: a word that came out as no Vietnamese syllable is replaced, at a space, by
//! the likeliest real syllable one slip away ("nguwowf" -> "người", "lanwm" -> "lắm").
//!
//! A slip is one key changed for a neighbouring one, one key dropped, one extra key, or two
//! keys swapped. Each fix is scored by how common the syllable is (FrequencyWords vi_50k) and
//! how likely that slip is; the best fix is used only when it clearly beats the next one.
//!
//! What is never changed (checked by the caller, `session`): a word that is Vietnamese as
//! typed, an English word (data/english.tsv), words of fewer than three keys, words with
//! capitals other than the first letter of a sentence, words after `. _ - /` or inside
//! other text. The fix is always a syllable from the frequency list, never a made-up one.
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
/// tests/train_lang_model.py: "OTLM", u32 buckets, f32 scale, f32 bias, i8 weights
const LANG_MODEL: &[u8] = include_bytes!("data/lang_model.bin");
/// tests/gen_pairs.py: "OTPR", u32 count, sorted u32 hashes of "a b", then u8 PMI * 16 each
const EN_PAIRS: &[u8] = include_bytes!("data/en_pairs.bin");

/// Scores are natural logs of words per million. Tuned on the chat benchmark (tests/bench),
/// checked on the synthetic one. Values in hundredths.
static PARAMS: [AtomicI32; 13] = [
    AtomicI32::new(150),  // MARGIN: the best fix must beat the next one by this
    AtomicI32::new(0),    // FLOOR: and score at least this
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

fn syllables() -> &'static HashMap<String, f32> {
    static S: OnceLock<HashMap<String, f32>> = OnceLock::new();
    S.get_or_init(|| {
        let mut m = HashMap::new();
        for l in SYLLABLES.lines().filter(|l| !l.starts_with('#')) {
            let Some((w, c)) = l.split_once('\t') else { continue };
            // subtitles have some English in them: "that", "team" are not fixes
            if w.is_ascii() && english().contains_key(w) {
                continue;
            }
            let (Some(k), Ok(c)) = (canon(&w.chars().collect::<Vec<_>>()), c.parse::<f32>()) else { continue };
            let e = m.entry(k).or_insert(0.0);
            *e += c;
        }
        m.into_iter().map(|(k, c)| (k, c.ln())).collect()
    })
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
fn unusual_order(raw: &str, shown: &[char], style: &Style) -> f32 {
    let (early, late) = typing_order(raw, shown);
    let mut cost = 0.0;
    if early == Some(true) {
        cost += param(EN_ORDER) * style.early_tone_weight();
    }
    if late == Some(true) {
        cost += param(EN_LATE) * style.late_hat_weight();
    }
    cost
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
        // an extra key: doubled (cos -> coos is a mark, so only the other way) or stray
        let doubled = (i > 0 && raw[i - 1] == raw[i]) || (i + 1 < n && raw[i + 1] == raw[i]);
        out.push((i, raw[i + 1..].to_vec(), extra + if doubled { -1.2 } else { -2.8 }));
        // a neighbouring key
        for c in 'a'..='z' {
            if c != raw[i] && neighbours(raw[i], c) {
                let mut w = vec![c];
                w.extend_from_slice(&raw[i + 1..]);
                out.push((i, w, near - 1.0));
            }
        }
        // two keys swapped
        if i + 1 < n && raw[i] != raw[i + 1] {
            let mut w = vec![raw[i + 1], raw[i]];
            w.extend_from_slice(&raw[i + 2..]);
            out.push((i, w, swap - 2.5));
        }
    }
    // a key left out: a mark key (w, a tone, the second a of aa) is the usual one
    for i in 0..=n {
        for c in 'a'..='z' {
            let mut w = vec![c];
            w.extend_from_slice(&raw[i..]);
            out.push((i, w, missing + if TELEX_MARK_KEYS.contains(c) { -2.0 } else { -3.5 }));
        }
    }
    out
}

fn compose_opts(opts: &Options) -> Options {
    Options { autocorrect: false, keep_english: false, restore_invalid: false, ..*opts }
}

/// What the word is after `keys`, typed on their own.
fn type_on(mut w: Word, keys: &[char], opts: &Options) -> Word {
    for &c in keys {
        w.apply(c, false, opts);
    }
    w
}

/// What a finished word shows (as the space would leave it).
fn finished(w: &Word, opts: &Options) -> Vec<char> {
    w.open_uo().as_ref().unwrap_or(w).render(opts)
}

/// A real syllable, from the list and by the rules.
fn real(text: &[char], opts: &Options) -> Option<f32> {
    let &freq = syllables().get(&canon(text)?)?;
    let (w, _) = word_from_text(text, opts);
    if w.frozen || !syllable::check(&w.letters, w.tone, opts.rules(), syllable::Check::Exact) {
        return None;
    }
    Some(freq)
}

/// Every real syllable one slip away from `raw`, with its score, best first.
fn candidates(raw: &[char], opts: &Options) -> Vec<(Vec<char>, f32)> {
    candidates_at(raw, opts, None, &Style::default())
}

/// `only_at`: only a neighbouring vowel or w in place of that key.
fn candidates_at(raw: &[char], opts: &Options, only_at: Option<usize>, style: &Style) -> Vec<(Vec<char>, f32)> {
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
    let mut seen: HashSet<Vec<char>> = HashSet::new();
    let mut best: HashMap<Vec<char>, f32> = HashMap::new();
    for (i, rest, cost) in slips(raw, style) {
        if i >= dead {
            continue;
        }
        // the key at i is changed for its neighbour ("rosoli" is no rối without its l)
        // and it was a vowel or w, which joins the two groups
        if only_at.is_some_and(|k| {
            k != i || rest.len() != raw.len() - i || rest[1..] != raw[i + 1..] || !matches!(rest[0], 'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'w')
        }) {
            continue;
        }
        let mut keys = raw[..i].to_vec();
        keys.extend_from_slice(&rest);
        if !seen.insert(keys) {
            continue;
        }
        let text = finished(&type_on(states[i].clone(), &rest, &o), &o);
        if text == typed {
            continue;
        }
        if let Some(freq) = real(&text, &o) {
            let e = best.entry(text).or_insert(f32::MIN);
            *e = e.max(freq + cost);
        }
    }
    let mut ranked: Vec<(Vec<char>, f32)> = best.into_iter().collect();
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

/// Where one key splits the keys into two vowel groups ("chuqa": the q), if it does.
fn splitting_key(raw: &[char]) -> Option<usize> {
    (0..raw.len()).find(|&i| {
        let mut w = raw.to_vec();
        w.remove(i);
        !matches!(raw[i], 'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'w') && vowel_groups(&w) == 1
            && i > 0 && i + 1 < raw.len()
    })
}

/// The fix for the lowercase keys `raw`, if one clearly wins.
/// `style`: this person's slips weigh as often as they make them.
pub fn fix(raw: &[char], opts: &Options, style: &Style) -> Option<Vec<char>> {
    // two vowel groups: only a neighbouring key for the one between them ("chuqa" -> chưa)
    let only_at = match vowel_groups(raw) {
        0 | 1 => None,
        2 => Some(splitting_key(raw)?),
        _ => return None,
    };
    let ranked = candidates_at(raw, opts, only_at, style);
    let (text, score) = ranked.first()?.clone();
    let next = ranked.get(1).map(|r| r.1).unwrap_or(f32::MIN);
    (score >= param(FLOOR) && score - next >= param(MARGIN)).then_some(text)
}

/// For the benchmark and tests: every fix with its score, best first.
#[doc(hidden)]
pub fn ranked(raw: &str, opts: &Options) -> Vec<(String, f32)> {
    let raw: Vec<char> = raw.chars().collect();
    candidates(&raw, opts).into_iter().map(|(t, s)| (t.into_iter().collect(), s)).collect()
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

    #[test]
    fn data_loads() {
        assert!(syllables().len() > 5000);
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

/// How much more often the English words `a b` come one after the other than by chance (ln;
/// 0 if not much more, or not in the table). Lowercase.
pub fn english_pair(a: &str, b: &str) -> f32 {
    let m = EN_PAIRS;
    let n = u32::from_le_bytes([m[4], m[5], m[6], m[7]]) as usize;
    if a.is_empty() || b.is_empty() || !a.is_ascii() || !b.is_ascii() {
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
    vietnamese_score(shown, opts).is_some_and(|v| v < -2.5) && vietnamese_keys_score(keys) < param(FOREIGN_KEEP)
}
