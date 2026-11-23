//! Autocorrect evaluation on realistic slips: `cargo run --release --example eval [-- --show KIND]`
//!
//! Types the sentences of tests/eval/vi.txt in Telex with the app's defaults, once clean and
//! once per slip (one word of the sentence gets one slip), and reports per kind of slip:
//!   fixed    the word came out as meant
//!   left     it came out as it would without autocorrect
//!   wrong    autocorrect made something else of it (the worst outcome)
//!   real     (not counted above) the slip itself typed a real word ("nay" for này): nothing
//!            says it was a slip, so it must be left alone
//! and how many *other* words of those sentences changed (collateral). The negative sets
//! (clean Vietnamese in three typing styles, names.txt, en.txt, code.txt) must come out as
//! meant. Then the time per word end.
//!
//! tests/eval.rs runs the same and fails when a number gets worse than its floor.
//! `--show KIND` (extra, doubled, missing, swap, neighbour, tone, mark-missing, mark-extra,
//! tone-doubled, caps, wrong, clean, foreign, regional, unmarked, slow) lists the cases behind a number.
use opentelex_engine::{correct, syllable, type_keys, Engine, Options};

extern "C" {
    /// processor time this process has used, in microseconds on macOS and Linux
    fn clock() -> std::ffi::c_ulong;
}

/// A stopwatch on processor time, so other work on the machine doesn't count.
struct Instant(u64);
impl Instant {
    fn now() -> Instant {
        Instant(unsafe { clock() } as u64)
    }
    fn elapsed_us(&self) -> f64 {
        (unsafe { clock() } as u64 - self.0) as f64
    }
}

pub const KINDS: [&str; 8] = ["extra", "doubled", "missing", "swap", "neighbour", "tone", "mark-missing", "mark-extra"];
/// Reported after "all", not part of it: a tone key typed early and twice ("qussa" for quá),
/// and the slips above typed in capitals (all of them, or Shift let go a key or two early).
pub const MORE_KINDS: [&str; 2] = ["tone-doubled", "caps"];

/// The app's defaults (macos/OpenTelex/App/Defaults.swift).
pub fn app_options() -> Options {
    Options { regional: true, modern_tone: false, ..Options::default() }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

const ROWS: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];

/// Keys touching `c` on a US keyboard: (same row, row above or below).
fn near(c: char) -> (Vec<char>, Vec<char>) {
    let (mut side, mut other) = (Vec::new(), Vec::new());
    for (r, row) in ROWS.iter().enumerate() {
        let Some(i) = row.find(c) else { continue };
        let row: Vec<char> = row.chars().collect();
        for j in [i.wrapping_sub(1), i + 1] {
            side.extend(row.get(j));
        }
        // the row below sits half a key to the right
        if r > 0 {
            let up: Vec<char> = ROWS[r - 1].chars().collect();
            other.extend(up.get(i));
            other.extend(up.get(i + 1));
        }
        if r < 2 {
            let down: Vec<char> = ROWS[r + 1].chars().collect();
            other.extend(i.checked_sub(1).and_then(|j| down.get(j)));
            other.extend(down.get(i));
        }
    }
    (side, other)
}

fn near_key(c: char, rng: &mut Rng) -> Option<char> {
    let (side, other) = near(c);
    let from = if !side.is_empty() && (other.is_empty() || rng.below(10) < 7) { side } else { other };
    (!from.is_empty()).then(|| from[rng.below(from.len())])
}

#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    /// marks straight after their letter, the tone key last ("nguwowif")
    ToneLast,
    /// the tone key straight after its vowel ("nguwowfi")
    ToneAtVowel,
    /// ươ typed "uow", the tone key last ("nguowif")
    ShortUo,
}

/// Telex keys for a Vietnamese word (None: a character Telex can't type).
pub fn keys_for(word: &str, style: Style) -> Option<String> {
    let mut chunks: Vec<String> = Vec::new();
    let mut tone: Option<(char, usize)> = None;
    for ch in word.chars() {
        let lower = ch.to_lowercase().next()?;
        let (bare, t) = syllable::split_tone(lower)?;
        let mut k: String = match bare {
            'â' => "aa".into(),
            'ă' => "aw".into(),
            'ê' => "ee".into(),
            'ô' => "oo".into(),
            'ơ' => "ow".into(),
            'ư' => "uw".into(),
            'đ' => "dd".into(),
            c if c.is_ascii_lowercase() => c.to_string(),
            _ => return None,
        };
        if ch.is_uppercase() {
            k = k[..1].to_uppercase() + &k[1..];
        }
        if let Some(key) = t.key() {
            tone = Some((key, chunks.len()));
        }
        chunks.push(k);
    }
    if style == Style::ShortUo {
        for i in 0..chunks.len().saturating_sub(1) {
            if chunks[i].to_lowercase() == "uw" && chunks[i + 1] == "ow" {
                chunks[i].truncate(1);
            }
        }
    }
    if let Some((key, at)) = tone {
        if style == Style::ToneAtVowel {
            chunks[at].push(key);
        } else {
            chunks.push(key.to_string());
        }
    }
    Some(chunks.concat())
}

/// `keys` (lowercase) with one slip of `kind`, if that kind can happen at the place drawn.
fn slip(keys: &str, kind: &str, rng: &mut Rng) -> Option<String> {
    let k: Vec<char> = keys.chars().collect();
    let n = k.len();
    let mut out = k.clone();
    let is_tone = |c: char| "sfrxj".contains(c);
    // mark keys: a w, the second key of aa / ee / oo / dd, a tone key at the end
    let marks: Vec<usize> = (1..n).filter(|&i| k[i] == 'w' || (k[i] == k[i - 1] && "aeod".contains(k[i])) || (i == n - 1 && is_tone(k[i]))).collect();
    match kind {
        "extra" => {
            // two keys hit at once: a stray key next to one of its neighbours in the word
            let i = rng.below(n + 1);
            let by = if i > 0 && (i == n || rng.below(2) == 0) { k[i - 1] } else { k[i] };
            out.insert(i, near_key(by, rng)?);
        }
        "doubled" => {
            let i = rng.below(n);
            out.insert(i, k[i]);
        }
        "missing" => {
            out.remove(rng.below(n));
        }
        "swap" => {
            let i = rng.below(n - 1);
            out.swap(i, i + 1);
        }
        "neighbour" => {
            let i = rng.below(n);
            out[i] = near_key(k[i], rng)?;
        }
        "tone" => {
            // the tone key typed too early: anywhere after the first key
            if !is_tone(*k.last()?) || n < 3 {
                return None;
            }
            let t = out.pop()?;
            out.insert(1 + rng.below(n - 2), t);
        }
        "tone-doubled" => {
            // the tone key early, after the first vowel or (as after "qu", "gi") before the
            // last one, and pressed twice there
            if !is_tone(*k.last()?) || n < 3 {
                return None;
            }
            let t = out.pop()?;
            let first = out.iter().position(|c| "aeiouyw".contains(*c))?;
            let at = first + 1 + rng.below(n - 1 - first);
            if at >= out.len() {
                return None;
            }
            out.insert(at, t);
            out.insert(at, t);
        }
        "mark-missing" => {
            out.remove(*marks.get(rng.below(marks.len()))?);
        }
        "mark-extra" => {
            // w, the doubled key or the tone key once more ("dduwowwcj", "ddduowcj", "khooong")
            let i = *marks.get(rng.below(marks.len()))?;
            if is_tone(k[i]) || i == n - 1 {
                // a doubled tone key takes the tone back on purpose, and so does any mark key
                // typed once more at the end of the word ("tooo" is too, "nhuww" nhuw)
                return None;
            }
            out.insert(i, k[i]);
        }
        _ => unreachable!(),
    }
    (out != k).then(|| out.into_iter().collect())
}

/// The same for both tone placements (hoá = hóa): letters without the tone, then the tone.
fn canon(w: &str) -> String {
    let mut s = String::new();
    let mut tone = None;
    for ch in w.chars() {
        let lower = ch.to_lowercase().next().unwrap_or(ch);
        match syllable::split_tone(lower) {
            Some((bare, t)) => {
                if let Some(k) = t.key() {
                    tone = Some(k);
                }
                s.extend(if ch.is_uppercase() { bare.to_uppercase().collect::<Vec<_>>() } else { vec![bare] });
            }
            None => s.push(ch),
        }
    }
    s.extend(tone);
    s
}

/// A token as meant: the word and the punctuation after it.
struct Token {
    word: String,
    tail: String,
}

fn tokens(line: &str) -> Vec<Token> {
    line.split(' ')
        .map(|t| {
            let word = t.trim_end_matches([',', '.', '?', '!']);
            Token { word: word.to_string(), tail: t[word.len()..].to_string() }
        })
        .collect()
}

fn word_keys(word: &str, style: Style) -> String {
    if word.is_ascii() {
        word.to_string()
    } else {
        keys_for(word, style).unwrap_or_else(|| panic!("can't type {word}"))
    }
}

/// Type the sentence, word `at` typed as `keys` instead; the words on screen.
fn type_sentence(toks: &[Token], style: Style, slipped: Option<(usize, &str)>, o: Options) -> Vec<String> {
    let mut keys = String::new();
    for (i, t) in toks.iter().enumerate() {
        match slipped {
            Some((at, k)) if at == i => keys.push_str(k),
            _ => keys.push_str(&word_keys(&t.word, style)),
        }
        keys.push_str(&t.tail);
        keys.push(' ');
    }
    let out = type_keys(&mut Engine::new(o), &keys);
    out.trim_end().split(' ').map(|w| w.trim_end_matches([',', '.', '?', '!']).to_string()).collect()
}

fn lines(file: &str) -> Vec<String> {
    let path = format!("{}/tests/eval/{file}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect()
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Slips {
    pub fixed: usize,
    pub left: usize,
    pub wrong: usize,
    /// the slip typed a real word: (left alone, changed back to the word meant, changed to another)
    pub real: (usize, usize, usize),
    pub collateral: usize,
}

impl Slips {
    pub fn recall(&self) -> f64 {
        100.0 * self.fixed as f64 / (self.fixed + self.left + self.wrong).max(1) as f64
    }
}

/// One word of a sentence typed as another spelling.
#[derive(Default, Clone, Copy, Debug)]
pub struct Swaps {
    /// came out as meant
    pub fixed: usize,
    /// stayed as typed
    pub left: usize,
    /// became a third word
    pub wrong: usize,
    /// of the wrong ones, those that regional spelling made (it stays as typed with it off)
    pub by_regional: usize,
    /// other words of the sentence that changed
    pub collateral: usize,
}

/// `word` without tone and marks, as keys ("giờ": gio, "đang": dang).
fn bare(word: &str) -> Option<String> {
    word.chars()
        .map(|ch| {
            let (b, _) = syllable::split_tone(ch)?;
            Some(match b {
                'â' | 'ă' => 'a',
                'ê' => 'e',
                'ô' | 'ơ' => 'o',
                'ư' => 'u',
                'đ' => 'd',
                c if c.is_ascii_lowercase() => c,
                _ => return None,
            })
        })
        .collect()
}

#[derive(Default, Debug)]
pub struct Report {
    pub slips: Vec<(&'static str, Slips)>,
    /// the kinds of `MORE_KINDS`
    pub more: Vec<(&'static str, Slips)>,
    /// (words wrong, words) for clean Vietnamese, names; (lines wrong, lines) for English, code
    pub clean: (usize, usize),
    pub names: (usize, usize),
    pub english: (usize, usize),
    pub code: (usize, usize),
    /// (words autocorrect changed, words) for tests/eval/foreign.txt and for $EVAL_WORDS
    pub foreign: (usize, usize),
    pub words: (usize, usize),
    /// regional spelling: a word typed with the other initial (n/l, s/x, tr/ch, d/gi/r)
    pub regional: Swaps,
    /// a word typed without any of its marks ("gio" for giờ, "dang" for đang)
    pub unmarked: Swaps,
    /// (clean words that regional spelling changed into something not meant, words)
    pub regional_clean: (usize, usize),
    /// microseconds per word end: mean over the slipped sentences, and the slowest single word
    pub us_mean: f64,
    pub us_max: f64,
}

impl Report {
    pub fn total(&self) -> Slips {
        let mut t = Slips::default();
        for (_, s) in &self.slips {
            t.fixed += s.fixed;
            t.left += s.left;
            t.wrong += s.wrong;
            t.real.0 += s.real.0;
            t.real.1 += s.real.1;
            t.real.2 += s.real.2;
            t.collateral += s.collateral;
        }
        t
    }
}

pub fn run(show: Option<&str>) -> Report {
    let o = app_options();
    let plain = Options { autocorrect: false, ..o };
    let telex_only = Options { autocorrect: false, keep_english: false, restore_invalid: false, learn: false, regional: false, upper_first: false, ..o };
    let mut report = Report::default();
    let shown = |kind: &str| show == Some(kind);

    // negatives: clean Vietnamese in each typing style, and names in a sentence
    for (file, into) in [("vi.txt", 0), ("names.txt", 1)] {
        for line in lines(file) {
            let toks = tokens(&line);
            for style in [Style::ToneLast, Style::ToneAtVowel, Style::ShortUo] {
                let got = type_sentence(&toks, style, None, o);
                for (i, t) in toks.iter().enumerate() {
                    let ok = got.len() == toks.len() && canon(&got[i]) == canon(&t.word);
                    let c = if into == 0 { &mut report.clean } else { &mut report.names };
                    c.1 += 1;
                    if !ok {
                        c.0 += 1;
                        if shown("clean") {
                            println!("clean\t{}\t{:?}\tmeant {}", word_keys(&t.word, style), got.get(i), t.word);
                        }
                    }
                }
            }
        }
    }
    for (file, into) in [("en.txt", 0), ("code.txt", 1)] {
        for line in lines(file) {
            let got = type_keys(&mut Engine::new(o), &format!("{line} "));
            let c = if into == 0 { &mut report.english } else { &mut report.code };
            c.1 += 1;
            if got.trim_end() != line {
                c.0 += 1;
                if shown("clean") {
                    println!("clean\t{line}\t{}", got.trim_end());
                }
            }
        }
    }

    // words that are no slip: as without autocorrect
    let mut sets: Vec<(Vec<String>, usize)> = vec![(lines("foreign.txt").iter().flat_map(|l| l.split(' ').map(String::from).collect::<Vec<_>>()).collect(), 0)];
    // optional, not in the repo: any list of words, one per line (EVAL_WORDS=/usr/share/dict/words)
    if let Ok(path) = std::env::var("EVAL_WORDS") {
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        sets.push((text.lines().filter(|w| (3..=11).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase())).map(String::from).collect(), 1));
    }
    for (words, into) in sets {
        for w in words {
            let keys = format!("{w} ");
            let (got, without) = (type_keys(&mut Engine::new(o), &keys), type_keys(&mut Engine::new(plain), &keys));
            let c = if into == 0 { &mut report.foreign } else { &mut report.words };
            c.1 += 1;
            if got != without {
                c.0 += 1;
                if shown("foreign") {
                    println!("foreign\t{w}\t{}", got.trim_end());
                }
            }
        }
    }

    // regional spelling: every word with its other initials, and every word without its marks
    let no_regional = Options { regional: false, ..o };
    for line in lines("vi.txt") {
        let toks = tokens(&line);
        let clean = type_sentence(&toks, Style::ToneLast, None, o);
        let clean_off = type_sentence(&toks, Style::ToneLast, None, no_regional);
        for (i, t) in toks.iter().enumerate() {
            report.regional_clean.1 += 1;
            if clean.len() != toks.len() || (clean.get(i) != clean_off.get(i) && clean[i] != t.word) {
                report.regional_clean.0 += 1;
                if shown("regional") {
                    println!("regional\tclean\t{}\t{:?}", t.word, clean.get(i));
                }
            }
        }
        for (at, t) in toks.iter().enumerate() {
            if t.word.chars().any(|c| !c.is_lowercase()) || syllable::split_tone(t.word.chars().next().unwrap()).is_none() || (t.word.is_ascii() && correct::is_english(&t.word)) {
                continue;
            }
            let mut cases: Vec<(bool, String)> = correct::regional_variants(&t.word).into_iter().filter_map(|v| keys_for(&v, Style::ToneLast)).map(|k| (true, k)).collect();
            if !t.word.is_ascii() {
                cases.extend(bare(&t.word).map(|k| (false, k)));
            }
            for (swap, k) in cases {
                let got = type_sentence(&toks, Style::ToneLast, Some((at, &k)), o);
                let off = type_sentence(&toks, Style::ToneLast, Some((at, &k)), no_regional);
                // as it comes out with neither autocorrect nor regional spelling
                let without = type_sentence(&toks, Style::ToneLast, Some((at, &k)), Options { regional: false, ..plain });
                let c = if swap { &mut report.regional } else { &mut report.unmarked };
                let same_len = got.len() == toks.len();
                let outcome = if same_len && canon(&got[at]) == canon(&t.word) {
                    c.fixed += 1;
                    "fixed"
                } else if same_len && without.get(at) == Some(&got[at]) {
                    c.left += 1;
                    "left"
                } else {
                    c.wrong += 1;
                    if off.get(at) != got.get(at) {
                        c.by_regional += 1;
                    }
                    "wrong"
                };
                let hit = if same_len { (0..toks.len()).filter(|&i| i != at && clean.get(i) == Some(&toks[i].word) && got[i] != toks[i].word).count() } else { 1 };
                c.collateral += hit;
                let kind = if swap { "regional" } else { "unmarked" };
                if shown(kind) && (outcome != "left" || hit > 0) || shown("wrong") && (outcome == "wrong" || hit > 0) {
                    println!("{kind}\t{outcome}\t{k}\t{}\tmeant {}\t{}", got.get(at).map_or("?", |g| g.as_str()), t.word, got.join(" "));
                }
            }
        }
    }

    // slips: every Vietnamese word of every sentence, two draws per kind
    let mut rng = Rng(0x2545F4914F6CDD1D);
    let mut timed: Vec<(String, f64)> = Vec::new();
    let (mut total_time, mut total_words) = (0.0, 0usize);
    for kind in KINDS.into_iter().chain(MORE_KINDS) {
        let mut s = Slips::default();
        for line in lines("vi.txt") {
            let toks = tokens(&line);
            let clean = type_sentence(&toks, Style::ToneLast, None, o);
            for (at, t) in toks.iter().enumerate() {
                if t.word.is_ascii() || t.word.chars().next().is_some_and(|c| c.is_uppercase()) {
                    continue;
                }
                let keys = word_keys(&t.word, Style::ToneLast);
                if keys.len() < 3 {
                    continue;
                }
                let mut tried: Vec<String> = Vec::new();
                for _ in 0..2 {
                    let base = if kind == "caps" { KINDS[rng.below(KINDS.len())] } else { kind };
                    let Some(mut k) = slip(&keys, base, &mut rng) else { continue };
                    // what Telex alone makes of the keys: the word meant (no slip), a real word, or not
                    let telex = type_keys(&mut Engine::new(telex_only), &k);
                    let real = correct::known_syllable(&telex.chars().collect::<Vec<_>>()) || correct::is_english(&k);
                    let mut meant = t.word.clone();
                    if kind == "caps" {
                        // in capitals, the last key or two in lowercase one time in three each
                        let lower = rng.below(3).min(k.len().saturating_sub(2));
                        k = k[..k.len() - lower].to_uppercase() + &k[k.len() - lower..];
                        meant = meant.to_uppercase();
                    }
                    if tried.contains(&k) || canon(&telex) == canon(&t.word) {
                        continue;
                    }
                    tried.push(k.clone());
                    let t = &Token { word: meant, tail: String::new() };
                    let start = Instant::now();
                    let got = type_sentence(&toks, Style::ToneLast, Some((at, &k)), o);
                    total_time += start.elapsed_us();
                    total_words += toks.len();
                    let without = type_sentence(&toks, Style::ToneLast, Some((at, &k)), plain);
                    let same_len = got.len() == toks.len();
                    let fixed = same_len && canon(&got[at]) == canon(&t.word);
                    let left = same_len && without.len() == got.len() && got[at] == without[at];
                    let outcome = match (real, fixed, left) {
                        (false, true, _) => {
                            s.fixed += 1;
                            "fixed"
                        }
                        (false, false, true) => {
                            s.left += 1;
                            "left"
                        }
                        (false, false, false) => {
                            s.wrong += 1;
                            "wrong"
                        }
                        (true, true, _) => {
                            s.real.1 += 1;
                            "real-fixed"
                        }
                        (true, false, true) => {
                            s.real.0 += 1;
                            "real-left"
                        }
                        (true, false, false) => {
                            s.real.2 += 1;
                            "real-wrong"
                        }
                    };
                    // other words that were right when typed clean
                    let mut hit = 0;
                    if same_len {
                        for i in (0..toks.len()).filter(|&i| i != at) {
                            if clean.get(i) == Some(&toks[i].word) && got[i] != toks[i].word && !(kind == "caps" && i == at + 1) {
                                hit += 1;
                            }
                        }
                    } else {
                        hit = 1;
                    }
                    s.collateral += hit;
                    if shown(kind) || (outcome.ends_with("wrong") || hit > 0) && shown("wrong") {
                        println!("{kind}\t{outcome}\t{k}\t{}\tmeant {}{}", got.get(at).map_or("?", |g| g.as_str()), t.word, if hit > 0 { format!("\tcollateral: {}", got.join(" ")) } else { String::new() });
                    }
                    timed.push((k, 0.0));
                }
            }
        }
        if MORE_KINDS.contains(&kind) {
            report.more.push((kind, s));
        } else {
            report.slips.push((kind, s));
        }
    }
    report.us_mean = total_time / total_words.max(1) as f64;
    // the slowest word end: a tenth of the slipped words, each alone (the clock ticks in
    // microseconds: ten runs)
    timed = timed.into_iter().step_by(10).collect();
    for (k, us) in timed.iter_mut() {
        let keys = format!("{k} ");
        let t = Instant::now();
        for _ in 0..10 {
            type_keys(&mut Engine::new(o), &keys);
        }
        *us = t.elapsed_us() / 10.0;
    }
    timed.sort_by(|a, b| b.1.total_cmp(&a.1));
    report.us_max = timed.first().map_or(0.0, |t| t.1);
    if shown("slow") {
        for (k, us) in timed.iter().take(15) {
            println!("slow\t{k}\t{us:.1} µs");
        }
    }
    report
}

pub fn print(r: &Report) {
    println!("{:<14}{:>7}{:>7}{:>7}{:>9}   {:>22}{:>11}", "slip", "fixed", "left", "wrong", "recall", "real word: left/back/other", "collateral");
    let row = |name: &str, s: &Slips| {
        println!("{name:<14}{:>7}{:>7}{:>7}{:>8.1}%   {:>22}{:>11}", s.fixed, s.left, s.wrong, s.recall(), format!("{}/{}/{}", s.real.0, s.real.1, s.real.2), s.collateral);
    };
    for (k, s) in &r.slips {
        row(k, s);
    }
    row("all", &r.total());
    for (k, s) in &r.more {
        row(k, s);
    }
    let pct = |c: (usize, usize)| format!("{}/{} wrong ({:.2}% right)", c.0, c.1, 100.0 * (c.1 - c.0) as f64 / c.1.max(1) as f64);
    let swaps = |s: &Swaps| format!("{} fixed, {} left, {} wrong ({} by regional spelling), {} other words changed", s.fixed, s.left, s.wrong, s.by_regional, s.collateral);
    println!("regional spelling swaps {}; precision {:.1}%", swaps(&r.regional), 100.0 * r.regional.fixed as f64 / (r.regional.fixed + r.regional.wrong).max(1) as f64);
    println!("words without marks     {}", swaps(&r.unmarked));
    println!("clean words changed by regional spelling {}/{}", r.regional_clean.0, r.regional_clean.1);
    println!("clean Vietnamese words  {}", pct(r.clean));
    println!("names in sentences      {}", pct(r.names));
    println!("English lines           {}", pct(r.english));
    println!("code lines              {}", pct(r.code));
    println!("shorthand, names, foreign {}/{} changed by autocorrect", r.foreign.0, r.foreign.1);
    if r.words.1 > 0 {
        println!("$EVAL_WORDS             {}/{} changed by autocorrect ({:.2}%)", r.words.0, r.words.1, 100.0 * r.words.0 as f64 / r.words.1 as f64);
    }
    println!("time per word end       {:.1} µs mean, {:.0} µs slowest word", r.us_mean, r.us_max);
}

#[allow(dead_code)]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let show = args.iter().position(|a| a == "--show").and_then(|i| args.get(i + 1)).map(|s| s.as_str());
    // the first word end loads the lists (once per run of the app)
    let t = Instant::now();
    type_keys(&mut Engine::new(app_options()), "nguwowf ");
    let load = t.elapsed_us() / 1e3;
    // tuning: EVAL_PARAMS="1=200,24=50" sets correct::PARAMS (hundredths); --brief prints one line
    if let Ok(spec) = std::env::var("EVAL_PARAMS") {
        for kv in spec.split(',').filter(|s| !s.is_empty()) {
            let (i, v) = kv.split_once('=').expect("EVAL_PARAMS: i=v,...");
            correct::set_param(i.parse().unwrap(), v.parse().unwrap());
        }
    }
    let r = run(show);
    if args.iter().any(|a| a == "--brief") {
        let t = r.total();
        println!(
            "fixed {} left {} wrong {} recall {:.1}%  real-word back {} other {}  collateral {}  clean {} names {} en {} code {}  foreign {} words {}",
            t.fixed, t.left, t.wrong, t.recall(), t.real.1, t.real.2, t.collateral, r.clean.0, r.names.0, r.english.0, r.code.0, r.foreign.0, r.words.0
        );
    } else if show.is_none() {
        print(&r);
        println!("first word end (lists)  {load:.1} ms");
    }
}
