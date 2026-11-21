//! Vietnamese letters, tones and syllable structure.
//!
//! A word is a list of [`Letter`]s plus one word-level [`Tone`]. Where the tone
//! is drawn is decided by [`tone_position`], so moving it when more letters
//! arrive ("hoaf" + "n" -> "hoàn") needs no bookkeeping.

/// The five Vietnamese tone marks (plus none). Telex keys: s f r x j, z clears.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tone {
    #[default]
    None,
    Grave, // huyền  f
    Acute, // sắc    s
    Hook,  // hỏi    r
    Tilde, // ngã    x
    Dot,   // nặng   j
}

impl Tone {
    pub fn from_key(c: char) -> Option<Tone> {
        match c {
            's' => Some(Tone::Acute),
            'f' => Some(Tone::Grave),
            'r' => Some(Tone::Hook),
            'x' => Some(Tone::Tilde),
            'j' => Some(Tone::Dot),
            _ => None,
        }
    }
    pub fn key(self) -> Option<char> {
        match self {
            Tone::None => None,
            Tone::Acute => Some('s'),
            Tone::Grave => Some('f'),
            Tone::Hook => Some('r'),
            Tone::Tilde => Some('x'),
            Tone::Dot => Some('j'),
        }
    }
    fn index(self) -> usize {
        match self {
            Tone::None => 0,
            Tone::Grave => 1,
            Tone::Acute => 2,
            Tone::Hook => 3,
            Tone::Tilde => 4,
            Tone::Dot => 5,
        }
    }
    fn from_index(i: usize) -> Tone {
        [Tone::None, Tone::Grave, Tone::Acute, Tone::Hook, Tone::Tilde, Tone::Dot][i]
    }
}

/// One letter of the word being typed.
///
/// `base` is the plain lowercase letter (a–z) or, for anything else (digits,
/// punctuation, characters re-read from the screen that the engine cannot
/// rebuild), the character itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Letter {
    pub base: char,
    pub caps: bool,
    /// â ê ô
    pub circ: bool,
    /// ă ơ ư (breve on a, horn on o/u)
    pub horn: bool,
    /// đ
    pub stroke: bool,
    /// Made by a standalone key (w -> ư, [ -> ơ, ] -> ư); pressing that key again turns it back.
    pub standalone: Option<char>,
}

impl Letter {
    pub fn plain(base: char, caps: bool) -> Letter {
        Letter { base, caps, circ: false, horn: false, stroke: false, standalone: None }
    }
    pub fn is_vowel(&self) -> bool {
        is_vowel_base(self.base)
    }
    pub fn is_consonant_letter(&self) -> bool {
        self.base.is_ascii_lowercase() && !self.is_vowel()
    }
    /// The lowercase letter without tone (a, ă, â, đ, …).
    pub fn bare(&self) -> char {
        match (self.base, self.circ, self.horn, self.stroke) {
            ('a', true, _, _) => 'â',
            ('a', _, true, _) => 'ă',
            ('e', true, _, _) => 'ê',
            ('o', true, _, _) => 'ô',
            ('o', _, true, _) => 'ơ',
            ('u', _, true, _) => 'ư',
            ('d', _, _, true) => 'đ',
            (b, _, _, _) => b,
        }
    }
    pub fn render(&self, tone: Tone) -> char {
        let bare = self.bare();
        let c = if tone == Tone::None { bare } else { with_tone(bare, tone).unwrap_or(bare) };
        if self.caps {
            c.to_uppercase().next().unwrap_or(c)
        } else {
            c
        }
    }
}

pub fn is_vowel_base(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
}

const TONED: [&str; 12] = [
    "aàáảãạ", "ăằắẳẵặ", "âầấẩẫậ", "eèéẻẽẹ", "êềếểễệ", "iìíỉĩị",
    "oòóỏõọ", "ôồốổỗộ", "ơờớởỡợ", "uùúủũụ", "ưừứửữự", "yỳýỷỹỵ",
];

fn with_tone(bare: char, tone: Tone) -> Option<char> {
    TONED
        .iter()
        .find(|row| row.starts_with(bare))
        .and_then(|row| row.chars().nth(tone.index()))
}

/// Split a lowercase Vietnamese character into (bare letter, tone). `None` if
/// the character is not a Vietnamese letter (or is a plain non-letter).
pub fn split_tone(c: char) -> Option<(char, Tone)> {
    if c == 'đ' {
        return Some(('đ', Tone::None));
    }
    for row in TONED {
        if let Some(i) = row.chars().position(|x| x == c) {
            return Some((row.chars().next().unwrap(), Tone::from_index(i)));
        }
    }
    if c.is_ascii_lowercase() {
        return Some((c, Tone::None));
    }
    None
}

/// Rebuild a [`Letter`] from a bare lowercase letter (â, ơ, đ, a, …).
pub fn letter_from_bare(bare: char, caps: bool) -> Option<Letter> {
    let mut l = Letter::plain('a', caps);
    match bare {
        'â' => l.circ = true,
        'ă' => l.horn = true,
        'ê' => {
            l.base = 'e';
            l.circ = true
        }
        'ô' => {
            l.base = 'o';
            l.circ = true
        }
        'ơ' => {
            l.base = 'o';
            l.horn = true
        }
        'ư' => {
            l.base = 'u';
            l.horn = true
        }
        'đ' => {
            l.base = 'd';
            l.stroke = true
        }
        c if c.is_ascii_lowercase() => l.base = c,
        _ => return None,
    }
    Some(l)
}

// --- Structure ---------------------------------------------------------------

/// Initial consonants, longest first. `gi` and `qu` are handled in [`parse`].
const INITIALS: [&str; 26] = [
    "ngh", "ng", "nh", "ph", "th", "tr", "ch", "kh", "gh", "b", "c", "d", "đ", "g", "h", "k", "l",
    "m", "n", "p", "q", "r", "s", "t", "v", "x",
];
const LOOSE_INITIALS: [&str; 4] = ["f", "j", "w", "z"]; // only with "allow z f w j"
const FINALS: [&str; 8] = ["ch", "nh", "ng", "c", "m", "n", "p", "t"];
const LOOSE_FINALS: [&str; 3] = ["g", "h", "k"]; // only with "quick end consonant"

/// Vietnamese rhymes (vần): each nucleus with the finals it takes ("" = open).
/// `gi` and `qu` are parsed as initials, so "ua"/"uy" after q are "a"/"y" here.
const RHYMES: [(&str, &str); 52] = [
    ("a", " c ch m n ng nh p t"), ("ă", "c m n ng p t"), ("â", "c m n ng p t"),
    ("e", " c m n ng p t"), ("ê", " c ch m n ng nh p t"), ("i", " c ch m n nh p t"),
    ("o", " c m n ng p t"), ("oo", "c ng"), ("ô", " c m n ng p t"), ("ơ", " m n p t"),
    ("u", " c m n ng p t"), ("ư", " c m n ng t"), ("y", " "),
    ("ai", " "), ("ao", " "), ("au", " "), ("âu", " "), ("ay", " "), ("ây", " "),
    ("eo", " "), ("êu", " "), ("ia", " "), ("iu", " "), ("iê", "c m n ng p t"), ("iêu", " "),
    ("yê", "m n ng t"), ("yêu", " "),
    ("oa", " c ch m n ng nh p t"), ("oă", "c m n ng t"), ("oe", " c m n ng t"), ("oi", " "),
    ("ôi", " "), ("ơi", " "), ("oai", " "), ("oay", " "), ("oao", " "), ("oeo", " "),
    ("ua", " "), ("uâ", "n ng t"), ("uây", " "), ("uê", " ch nh"), ("ui", " "), ("uơ", " "),
    ("uô", "c m n ng t"), ("uôi", " "), ("uy", " ch n nh p t"), ("uya", " "), ("uyu", " "),
    ("uyê", "c n t"), ("ưa", " "), ("ưi", " "), ("ươ", "c m n ng p t"),
];
const RHYMES_MORE: [(&str, &str); 4] = [("ươi", " "), ("ươu", " "), ("ưu", " "), ("oây", " ")];

/// Is `rhyme` (vowels + final, bare letters) a Vietnamese rhyme?
/// `prefix`: may it still grow into one ("ươ" -> "ương").
/// `loose`: ignore ^ / horn / breve, they may still come ("viet" + e).
pub fn rhyme_ok(rhyme: &str, prefix: bool, loose: bool, quick_end: bool) -> bool {
    rhyme_match(rhyme, prefix, loose, quick_end, false)
}

/// `exact`: a letter without its mark does not match the marked one.
fn rhyme_match(rhyme: &str, prefix: bool, loose: bool, quick_end: bool, exact: bool) -> bool {
    let want: Vec<char> = if loose { rhyme.chars().map(strip_char).collect() } else { rhyme.chars().collect() };
    let want_open = want.iter().all(|&c| is_vowel_base(strip_char(c)));
    let n = want.len();
    full_rhymes().iter().any(|r| {
        // quick end consonants: g, h, k stand for ng, nh, ch, so only where those may end the rhyme
        if r.quick && !quick_end {
            return false;
        }
        let r = if loose { &r.bare } else { &r.chars };
        // only the vowels may still be incomplete; a final consonant must be whole
        if r.len() < n || (r.len() > n && !(prefix && want_open)) {
            return false;
        }
        // a letter without a mark yet still matches its marked forms (e + ^ later)
        r.iter().zip(want.iter()).all(|(&rc, &wc)| rc == wc || (!exact && strip_char(rc) == wc))
    })
}

/// Every whole rhyme (nucleus + final), also with its marks taken off.
struct FullRhyme {
    chars: Vec<char>,
    bare: Vec<char>,
    /// with g / h / k standing for ng / nh / ch (quick end consonants)
    quick: bool,
}

fn full_rhymes() -> &'static [FullRhyme] {
    static R: std::sync::OnceLock<Vec<FullRhyme>> = std::sync::OnceLock::new();
    R.get_or_init(|| {
        let mut out = Vec::new();
        for (nuc, finals) in RHYMES.iter().chain(RHYMES_MORE.iter()) {
            for fin in finals.split(' ') {
                let quick = match fin {
                    "ng" => Some("g"),
                    "nh" => Some("h"),
                    "ch" => Some("k"),
                    _ => None,
                };
                for (f, q) in std::iter::once((fin, false)).chain(quick.map(|q| (q, true))) {
                    let chars: Vec<char> = nuc.chars().chain(f.chars()).collect();
                    let bare = chars.iter().map(|&c| strip_char(c)).collect();
                    out.push(FullRhyme { chars, bare, quick: q });
                }
            }
        }
        out
    })
}

fn strip_char(c: char) -> char {
    match c {
        'ă' | 'â' => 'a',
        'ê' => 'e',
        'ô' | 'ơ' => 'o',
        'ư' => 'u',
        'đ' => 'd',
        c => c,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rules {
    pub allow_zfwj: bool,
    pub quick_end: bool,
    /// Spell checking off: anything may come before the last vowels, only the
    /// rhyme is checked (so ^ and horns still land on sensible letters).
    pub any_initial: bool,
}

/// Where the parts of a word are: `letters[..vowel_start]` is the initial
/// consonant (including the u of "qu" / the i of "gi" when they act as one),
/// `letters[vowel_start..vowel_end]` the vowels, the rest the final consonant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts {
    pub vowel_start: usize,
    pub vowel_end: usize,
}

/// Parse a word into initial / vowels / final by its consonant structure.
/// `None` if the letters cannot form (the start of) a Vietnamese syllable.
/// The vowels and final are checked by [`check`].
pub fn parse(letters: &[Letter], rules: Rules) -> Option<Parts> {
    parse_inner(letters, rules)
}

/// The vowel letters of the word: from [`parse`], or the last run of vowels
/// for words that are not Vietnamese.
pub fn vowel_range(letters: &[Letter], rules: Rules) -> (usize, usize) {
    let p = parse(letters, rules).unwrap_or_else(|| last_vowels(letters));
    (p.vowel_start, p.vowel_end)
}

fn parse_inner(letters: &[Letter], rules: Rules) -> Option<Parts> {
    if letters.is_empty() {
        return Some(Parts { vowel_start: 0, vowel_end: 0 });
    }
    if letters.iter().any(|l| !(l.base.is_ascii_lowercase())) {
        return None;
    }
    let bare: Vec<char> = letters.iter().map(|l| l.bare()).collect();
    let s: String = bare.iter().collect();
    if rules.any_initial {
        let mut p = last_vowels(letters);
        // gi / qu before the vowels still belong to the initial ("giấc", "quét")
        if p.vowel_end - p.vowel_start >= 2 {
            let first = bare[p.vowel_start];
            let before = if p.vowel_start > 0 { bare[p.vowel_start - 1] } else { ' ' };
            if (first == 'i' && before == 'g') || (first == 'u' && before == 'q') {
                p.vowel_start += 1;
            }
        }
        let rest: String = bare[p.vowel_end..].iter().collect();
        let final_ok = rest.is_empty()
            || p.vowel_end > p.vowel_start
                && (FINALS.contains(&rest.as_str()) || (rules.quick_end && LOOSE_FINALS.contains(&rest.as_str())));
        return final_ok.then_some(p);
    }

    // initial consonant
    let mut i = 0;
    let mut found = false;
    for ini in INITIALS.iter().chain(if rules.allow_zfwj { LOOSE_INITIALS.iter() } else { [].iter() }) {
        if s.starts_with(ini) {
            i = ini.chars().count();
            found = true;
            break;
        }
    }
    if !found && !letters[0].is_vowel() {
        return None;
    }
    // "qu": the u belongs to the initial when a vowel follows; "gi" likewise.
    if i == 1 && bare[0] == 'q' {
        if bare.len() == 1 {
            return Some(Parts { vowel_start: 1, vowel_end: 1 });
        }
        if bare[1] != 'u' {
            return None;
        }
        if !letters[1].horn {
            i = 2;
        }
    } else if i == 1 && bare[0] == 'g' && bare.len() > 2 && bare[1] == 'i' && letters[2].is_vowel() {
        i = 2;
    }

    // vowels
    let mut v = i;
    while v < letters.len() && letters[v].is_vowel() {
        v += 1;
    }
    let nvow = v - i;
    if nvow > 3 {
        return None;
    }
    // final consonant
    let rest: String = bare[v..].iter().collect();
    if !rest.is_empty() {
        if nvow == 0 {
            return None;
        }
        let ok = FINALS.contains(&rest.as_str()) || (rules.quick_end && LOOSE_FINALS.contains(&rest.as_str()));
        if !ok {
            return None;
        }
    }
    Some(Parts { vowel_start: i, vowel_end: v })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    /// While typing a tone or a plain letter: the rhyme ignoring ^/horn could still become real.
    Loose,
    /// While adding ^ / horn / breve / đ: the rhyme with its marks could still become real.
    Marked,
    /// At the end of the word: a real syllable.
    Final,
    /// Like `Final`, and every vowel has exactly the marks of a real rhyme ("nguòi" is not:
    /// only uôi / ươi exist). Used by autocorrect to tell a slip from a word.
    Exact,
}

/// Is the word acceptable as Vietnamese at this stage?
pub fn check(letters: &[Letter], tone: Tone, rules: Rules, how: Check) -> bool {
    let Some(parts) = parse(letters, rules) else { return false };
    if !tone_fits_final(letters, parts, tone) {
        return false;
    }
    if parts.vowel_end == parts.vowel_start {
        // no vowel yet ("ng", "qu"): fine while typing, but nothing can carry a tone
        return how != Check::Final && tone == Tone::None;
    }
    let rhyme: String = letters[parts.vowel_start..].iter().map(|l| l.bare()).collect();
    let (prefix, loose) = match how {
        Check::Loose => (true, true),
        Check::Marked => (true, false),
        Check::Final | Check::Exact => (false, false),
    };
    let exact = how == Check::Exact;
    if exact {
        // open "uơ" only in huơ, thuở (quơ is qu + ơ)
        let initial: String = letters[..parts.vowel_start].iter().map(|l| l.bare()).collect();
        if rhyme == "uơ" && initial != "h" && initial != "th" {
            return false;
        }
    }
    let ok = |r: &str| rhyme_match(r, prefix, loose, rules.quick_end, exact);
    if ok(&rhyme) {
        return true;
    }
    // "giếng": the i of gi also starts the rhyme (gi + iêng); "quýt": qu + uyt
    if parts.vowel_start == 2 && letters[0].base == 'g' && letters[1].base == 'i' {
        return ok(&format!("i{rhyme}"));
    }
    if parts.vowel_start == 2 && letters[0].base == 'q' && letters[1].base == 'u' && !letters[1].horn {
        return ok(&format!("u{rhyme}"));
    }
    false
}

/// Tones allowed with a final consonant: after -c, -ch, -p, -t only sắc or nặng.
pub fn tone_fits_final(letters: &[Letter], parts: Parts, tone: Tone) -> bool {
    if parts.vowel_end >= letters.len() || tone == Tone::None {
        return true;
    }
    let fin: String = letters[parts.vowel_end..].iter().map(|l| l.base).collect();
    if matches!(fin.as_str(), "c" | "ch" | "p" | "t" | "k") {
        return matches!(tone, Tone::Acute | Tone::Dot);
    }
    true
}

/// Index of the letter that carries the tone, or `None` if there is no vowel.
pub fn tone_position(letters: &[Letter], modern: bool, rules: Rules) -> Option<usize> {
    let parts = parse(letters, rules).unwrap_or_else(|| fallback_parts(letters));
    let (s, e) = (parts.vowel_start, parts.vowel_end);
    if e <= s {
        return None;
    }
    let n = e - s;
    if n == 1 {
        return Some(s);
    }
    // a vowel with a diacritic takes the tone; in ươ the second one
    let marked: Vec<usize> = (s..e).filter(|&i| letters[i].circ || letters[i].horn).collect();
    if let Some(&last) = marked.last() {
        return Some(if marked.len() >= 2 { last } else { marked[0] });
    }
    if e < letters.len() {
        return Some(e - 1); // closed syllable: last vowel ("hoàn", "toán")
    }
    if n == 3 {
        return Some(s + 1);
    }
    let pair: String = letters[s..e].iter().map(|l| l.base).collect();
    // ie, ye, ue only exist as iê, yê, uê: the tone goes where it will end up. (Plain "uo"
    // also appears in loanwords, "kủo", so it keeps the default until ô/ơ shows up.)
    if matches!(pair.as_str(), "ie" | "ye" | "ue") || modern && matches!(pair.as_str(), "oa" | "oe" | "uy") {
        Some(s + 1)
    } else {
        Some(s)
    }
}

/// For words that are not Vietnamese: the last run of vowels.
fn fallback_parts(letters: &[Letter]) -> Parts {
    last_vowels(letters)
}

fn last_vowels(letters: &[Letter]) -> Parts {
    let Some(last) = letters.iter().rposition(|l| l.is_vowel()) else {
        return Parts { vowel_start: letters.len(), vowel_end: letters.len() };
    };
    let mut s = last;
    while s > 0 && letters[s - 1].is_vowel() && last + 1 - s < 3 {
        s -= 1;
    }
    Parts { vowel_start: s, vowel_end: last + 1 }
}
