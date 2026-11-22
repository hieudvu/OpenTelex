//! Telex composition for one word.
//!
//! [`Word::apply`] takes one key and changes the word the way Telex says:
//! tone keys (s f r x j z), doubling (aa ee oo dd), w (ă ơ ư), and in full
//! Telex the brackets ([ -> ơ, ] -> ư). Every change is checked against the
//! syllable structure first; a key that would make the word impossible in
//! Vietnamese is typed as a plain letter instead ("class", "Zoom").
//!
//! Undo: pressing the same modifier again removes it and types the key
//! ("hoaff" -> "hoaf", "aaa" -> "aa"). After that the word is *frozen*: every
//! further key is typed literally.

use crate::syllable::{self, Check, Letter, Rules, Tone};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Method {
    Telex,
    #[default]
    SimpleTelex1,
    SimpleTelex2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub method: Method,
    /// Only apply marks that keep the word a possible Vietnamese syllable.
    pub spell_check: bool,
    /// oà, uý instead of òa, úy.
    pub modern_tone: bool,
    /// cc=ch, gg=gi, kk=kh, nn=ng, qq=qu, pp=ph, tt=th at the start of a word (the legacy UI also
    /// says uu=ươ; it never did that). Not after the vowels: "ann", "tennis", "accept" stay.
    pub quick_telex: bool,
    /// At the end of a word, put back the keys as typed if the result is not Vietnamese.
    pub restore_invalid: bool,
    /// Allow z, f, w, j as initial consonants.
    pub allow_zfwj: bool,
    /// Capitalise the first letter of a sentence.
    pub upper_first: bool,
    /// At a space, fix a word that is not Vietnamese into the likeliest syllable one
    /// slip away ("nguwowf" -> "người"). See `correct`.
    pub autocorrect: bool,
    /// At the end of a word, put back the keys of an English word whose Vietnamese reading is
    /// rare or no word ("test" stays "test", not "tét"). The input mode never changes.
    pub keep_english: bool,
    /// Learn this person's habits: typos they keep repairing the same way get fixed, keys
    /// whose fixes they keep undoing are left alone. See `learn`.
    pub learn: bool,
    /// Fix regional spelling slips (n/l, s/x, tr/ch, d/gi/r) by the word next to them
    /// ("nàm việc" -> "làm việc"), never one real word into another on its own. See `correct`.
    pub regional: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            method: Method::SimpleTelex1,
            spell_check: true,
            modern_tone: true,
            quick_telex: true,
            restore_invalid: true,
            allow_zfwj: true,
            upper_first: true,
            autocorrect: true,
            keep_english: true,
            learn: true,
            regional: false,
        }
    }
}

impl Options {
    pub fn rules(&self) -> Rules {
        Rules { allow_zfwj: self.allow_zfwj, any_initial: !self.spell_check }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Word {
    pub letters: Vec<Letter>,
    pub tone: Tone,
    /// After an undo (or for text the engine cannot rebuild) keys are typed as is.
    pub frozen: bool,
    /// Where the tone was last drawn while the word was still Vietnamese; it
    /// stays there once the word stops being Vietnamese ("dícommend…").
    pub tone_at: Option<usize>,
}

impl Word {
    pub fn render(&self, opts: &Options) -> Vec<char> {
        let pos = if self.tone == Tone::None {
            None
        } else if syllable::parse(&self.letters, opts.rules()).is_none() && self.tone_at.is_some() {
            self.tone_at
        } else {
            syllable::tone_position(&self.letters, opts.modern_tone, opts.rules())
        };
        self.letters
            .iter()
            .enumerate()
            .map(|(i, l)| l.render(if Some(i) == pos { self.tone } else { Tone::None }))
            .collect()
    }

    /// "ươ" cannot end a word: at the word end "thưở" becomes "thuở", "hươ" "huơ".
    pub fn open_uo(&self) -> Option<Word> {
        let n = self.letters.len();
        if n < 3 || self.frozen {
            return None;
        }
        let (u, o) = (self.letters[n - 2], self.letters[n - 1]);
        let before = self.letters[n - 3];
        if u.base == 'u' && u.horn && u.standalone.is_none() && o.base == 'o' && o.horn && before.is_consonant_letter() && before.base != 'q' {
            let mut w = self.clone();
            w.letters[n - 2].horn = false;
            return Some(w);
        }
        None
    }

    /// Shows a tone, ^, horn, breve or đ right now.
    pub fn has_marks(&self) -> bool {
        self.tone != Tone::None || self.letters.iter().any(|l| l.circ || l.horn || l.stroke)
    }

    fn has_vowel(&self) -> bool {
        self.letters.iter().any(|l| l.is_vowel())
    }

    /// Whether `cand` is still a possible Vietnamese syllable (always true with spell check off).
    fn ok(&self, cand: &Word, opts: &Options, how: Check) -> bool {
        syllable::check(&cand.letters, cand.tone, opts.rules(), how)
    }

    fn push(&mut self, c: char, caps: bool) {
        self.letters.push(Letter::plain(c, caps));
    }

    /// Apply one key (`c` lowercase).
    pub fn apply(&mut self, c: char, caps: bool, opts: &Options) {
        self.apply_alive(c, caps, opts);
    }

    /// [`Word::apply`]; false if the word was already frozen or not Vietnamese, so the key was
    /// typed as it is (and so will every key after it: nothing makes it a syllable again).
    pub fn apply_alive(&mut self, c: char, caps: bool, opts: &Options) -> bool {
        let alive = self.apply_key(c, caps, opts);
        if syllable::parse(&self.letters, opts.rules()).is_some() {
            self.tone_at = syllable::tone_position(&self.letters, opts.modern_tone, opts.rules());
        }
        alive
    }

    fn apply_key(&mut self, c: char, caps: bool, opts: &Options) -> bool {
        if self.frozen {
            self.push(c, caps);
            return false;
        }
        // a word that is already not Vietnamese takes every key as typed ("windows",
        // and the last s of "discommendableness" must not take off the first one's tone)
        if opts.spell_check && !syllable::check(&self.letters, self.tone, opts.rules(), Check::Loose) {
            self.push(c, caps);
            return false;
        }
        if opts.quick_telex && self.quick_telex(c, caps) {
            return true;
        }
        let handled = match c {
            's' | 'f' | 'r' | 'x' | 'j' => self.tone_key(c, opts),
            'z' => self.clear_tone(),
            'd' => self.stroke_key(opts),
            'a' | 'e' | 'o' => self.circ_key(c, opts),
            'w' => self.w_key(caps, opts),
            '[' | ']' if opts.method == Method::Telex => self.bracket_key(c, caps, opts),
            _ => false,
        };
        if !handled {
            self.push(c, caps);
        }
        true
    }

    fn undo_with(&mut self, c: char) {
        // the key itself is typed; caps follow the previous letter
        let caps = self.letters.last().map(|l| l.caps).unwrap_or(false);
        self.push(c, caps);
        self.frozen = true;
    }

    fn tone_key(&mut self, c: char, opts: &Options) -> bool {
        let tone = Tone::from_key(c).unwrap();
        if !self.has_vowel() {
            return false;
        }
        if self.tone == tone {
            self.tone = Tone::None;
            self.undo_with(c);
            return true;
        }
        let mut cand = self.clone();
        cand.tone = tone;
        if !self.ok(&cand, opts, Check::Loose) {
            return false;
        }
        self.tone = tone;
        true
    }

    fn clear_tone(&mut self) -> bool {
        if self.tone == Tone::None {
            return false;
        }
        self.tone = Tone::None;
        true
    }

    fn stroke_key(&mut self, opts: &Options) -> bool {
        let Some(first) = self.letters.first() else { return false };
        if first.base != 'd' {
            return false;
        }
        if first.stroke {
            self.letters[0].stroke = false;
            self.undo_with('d');
            return true;
        }
        let mut cand = self.clone();
        cand.letters[0].stroke = true;
        if !self.ok(&cand, opts, Check::Loose) {
            return false;
        }
        self.letters[0].stroke = true;
        true
    }

    fn circ_key(&mut self, c: char, opts: &Options) -> bool {
        // the doubled vowel must be among the word's vowels ("vietej", not the a of "amia")
        let (s, e) = syllable::vowel_range(&self.letters, opts.rules());
        let Some(i) = (s..e).rev().find(|&i| self.letters[i].base == c) else {
            return false;
        };
        if self.letters[i].circ {
            // spell check off, "êk" + e: a consonant came after the ^ vowel, so this
            // e starts the next syllable of a word typed in one go ("êke", "sâmbanh")
            if !opts.spell_check && self.letters[i + 1..].iter().any(|l| l.is_consonant_letter()) {
                return false;
            }
            self.letters[i].circ = false;
            self.undo_with(c);
            return true;
        }
        let mut cand = self.clone();
        cand.letters[i].circ = true;
        cand.letters[i].horn = false;
        if !self.ok(&cand, opts, Check::Marked) {
            return false;
        }
        *self = cand;
        true
    }

    fn w_key(&mut self, caps: bool, opts: &Options) -> bool {
        // "ww", "[w" style: the standalone ư turns back into the key
        if let Some(last) = self.letters.last() {
            if last.standalone == Some('w') {
                let caps = last.caps;
                self.letters.pop();
                self.push('w', caps);
                self.frozen = true;
                return true;
            }
        }
        let (s, e) = syllable::vowel_range(&self.letters, opts.rules());
        // the u of "qu" can take a horn only when nothing else can ("quw" -> "qư")
        let hornable = |l: &Letter| matches!(l.base, 'a' | 'o' | 'u');
        let cands: Vec<usize> = (s..e).filter(|&i| hornable(&self.letters[i])).collect();

        if !cands.is_empty() {
            // already horned -> undo
            if cands.iter().all(|&i| self.letters[i].horn) {
                for &i in &cands {
                    self.letters[i].horn = false;
                }
                self.undo_with('w');
                return true;
            }
            let mut tries: Vec<Vec<usize>> = Vec::new();
            // u + o -> ươ
            for w in cands.windows(2) {
                if w[1] == w[0] + 1 && self.letters[w[0]].base == 'u' && self.letters[w[1]].base == 'o' {
                    tries.push(vec![w[0], w[1]]);
                }
            }
            for &i in &cands {
                tries.push(vec![i]);
            }
            let mut fallback: Option<Word> = None;
            for t in tries {
                let mut cand = self.clone();
                let mut changed = false;
                for &i in &t {
                    if !cand.letters[i].horn {
                        cand.letters[i].horn = true;
                        cand.letters[i].circ = false;
                        changed = true;
                    }
                }
                if !changed {
                    continue;
                }
                if self.ok(&cand, opts, Check::Marked) {
                    *self = cand;
                    return true;
                }
                if !opts.spell_check && fallback.is_none() {
                    fallback = Some(cand);
                }
            }
            if let Some(cand) = fallback {
                *self = cand;
                return true;
            }
            return false;
        }
        // standalone w -> ư (full Telex and Simple Telex 2)
        if opts.method == Method::SimpleTelex1 {
            return false;
        }
        // the u of "qu" ("quw" -> "qư")
        if s >= 2 && self.letters[s - 1].base == 'u' && self.letters[s - 2].base == 'q' && e == s {
            let mut cand = self.clone();
            cand.letters[s - 1].horn = true;
            if self.ok(&cand, opts, Check::Marked) {
                *self = cand;
                return true;
            }
        }
        let mut cand = self.clone();
        let mut l = Letter::plain('u', caps);
        l.horn = true;
        l.standalone = Some('w');
        cand.letters.push(l);
        if !self.ok(&cand, opts, Check::Marked) {
            return false;
        }
        *self = cand;
        true
    }

    fn bracket_key(&mut self, c: char, caps: bool, opts: &Options) -> bool {
        if let Some(last) = self.letters.last() {
            if last.standalone == Some(c) {
                let caps = last.caps;
                self.letters.pop();
                self.push(c, caps);
                self.frozen = true;
                return true;
            }
        }
        let mut l = Letter::plain(if c == '[' { 'o' } else { 'u' }, caps);
        l.horn = true;
        l.standalone = Some(c);
        let mut cand = self.clone();
        cand.letters.push(l);
        if !self.ok(&cand, opts, Check::Marked) {
            return false;
        }
        *self = cand;
        true
    }

    /// cc=ch, gg=gi, kk=kh, nn=ng, qq=qu, pp=ph, tt=th: the second key of the word
    fn quick_telex(&mut self, c: char, caps: bool) -> bool {
        // only the first letter doubled: after the vowels a doubled letter is English far more
        // often than ch / ng ("ann", "tennis", "dinner", "accept", "cotton", "hippy")
        if self.letters.len() != 1 {
            return false;
        }
        let last = self.letters[0];
        if last.base != c || last.circ || last.horn || last.stroke {
            return false;
        }
        let second = match c {
            'c' => 'h',
            'g' => 'i',
            'k' => 'h',
            'n' => 'g',
            'q' => 'u',
            'p' => 'h',
            't' => 'h',
            _ => return false,
        };
        self.push(second, caps);
        true
    }
}
