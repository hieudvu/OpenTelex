#!/usr/bin/env python3
"""Word pairs that tell a regional spelling slip from the word meant: "nàm việc" is làm việc.

usage: gen_regional.py SENTENCES...   (writes src/data/vi_regional.tsv)

Input: Vietnamese sentences, one per line (the text after the last tab is used):
  - Leipzig Corpora Collection (CC BY 4.0, https://wortschatz.uni-leipzig.de/en/download/Vietnamese):
    vie_news_2022_300K-sentences.txt, vie_wikipedia_2021_300K-sentences.txt
  - Tatoeba (CC BY 2.0 FR): https://downloads.tatoeba.org/exports/per_language/vie/vie_sentences.tsv.bz2

Regional pronunciation merges some initials (northern n/l, s/x, tr/ch, d/gi/r; r/g in the
south), so people write one for the other. Both spellings are usually real words (nam/lam,
sinh/xinh), so no single word is ever fixed by this table alone: a pair of words is.

Kept: two words straight after each other, both syllables of src/data/vi_syllables.tsv, where
one of them has a regional variant that is also a listed syllable. A pair is written when it
occurs at least MIN_COUNT times and RATIO times more often than every pair made by swapping
that word for a variant (counts + 1), each of which occurs at most MAX_SLIP times. The sides column says which word may be fixed towards
the pair: 1 the first ("nàm việc" -> làm việc), 2 the second ("miền lam" -> miền nam), 3 both.

Single words are fixed on their own only when the slip occurs nowhere in the text and exactly
one variant is common ("xẽ" -> sẽ). engine/src/correct.rs reads the file.
"""
import collections, os, re, sys, unicodedata

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, '..', 'src', 'data')
MIN_COUNT = 30
RATIO = 30
MAX_SLIP = 2            # and the slip at most this often: more is a phrase people write ("phòng trống")
SINGLE_COMMON = 500     # the word meant occurs this often in the text
SINGLE_SEEN = 1         # and the slip at most this often
SINGLE_SUBTITLES = 0.5  # and under this per million in vi_syllables.tsv
SINGLE_RIVAL = 20       # no other variant occurs this often
I_FORMS = 'iìíỉĩị'
FRONT = 'eèéẻẽẹêềếểễệiìíỉĩị'
VOWEL = re.compile('[aàáảãạăằắẳẵặâầấẩẫậeèéẻẽẹêềếểễệiìíỉĩịoòóỏõọôồốổỗộơờớởỡợuùúủũụưừứửữựyỳýỷỹỵ]')
WORD = re.compile('[a-zàáảãạăằắẳẵặâầấẩẫậđèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵ]+')


def variants(w):
    """The other regional spellings of `w` (not checked against the list)."""
    out = set()
    for a, b in (('n', 'l'), ('l', 'n'), ('s', 'x'), ('x', 's'), ('tr', 'ch'), ('ch', 'tr')):
        if w.startswith(a) and not w.startswith(a + 'h') and not (a == 'n' and w.startswith('ng')):
            out.add(b + w[len(a):])
    # d / r / gi: "gi" + vowel ("già" = gi + à); before i it is written g ("gì")
    rest = None
    if w[:1] in ('d', 'r') and len(w) > 1:
        rest = w[1:]
    elif w.startswith('gi') and len(w) > 2 and VOWEL.match(w[2]):
        rest = w[2:]
    elif w[:1] == 'g' and len(w) > 1 and w[1] in I_FORMS:
        rest = w[1:]
    if rest is not None:
        if w[0] != 'd':
            out.add('d' + rest)
        if w[0] != 'r':
            out.add('r' + rest)
        if w[0] != 'g':
            out.add(('g' if rest[0] in I_FORMS else 'gi') + rest)
    # r / g in the south ("con rái" for con gái): g before a, o, u; gh before e, i
    if w[:1] == 'r' and len(w) > 1:
        out.add(('gh' if w[1] in FRONT else 'g') + w[1:])
    elif w.startswith('gh') and len(w) > 2:
        out.add('r' + w[2:])
    elif w[:1] == 'g' and len(w) > 1 and not w.startswith('gi') and w[1] not in I_FORMS and VOWEL.match(w[1]):
        out.add('r' + w[1:])
    out.discard(w)
    return out


def main():
    freq = {}
    for line in open(os.path.join(DATA, 'vi_syllables.tsv'), encoding='utf-8'):
        if not line.startswith('#'):
            w, c = line.rstrip('\n').split('\t')
            freq[w] = float(c)
    listed = set(freq)
    alts = {w: {v for v in variants(w) if v in listed} for w in listed}
    alts = {w: v for w, v in alts.items() if v}
    pairs, words = collections.Counter(), collections.Counter()
    for path in sys.argv[1:]:
        for line in open(path, encoding='utf-8'):
            text = unicodedata.normalize('NFC', line.rstrip('\n').split('\t')[-1].lower())
            # words straight after each other, a space between them
            prev = None
            for tok in text.split(' '):
                head = WORD.match(tok)
                if head:
                    words[head.group()] += 1
                if WORD.fullmatch(tok) and tok in listed:
                    if prev:
                        pairs[prev, tok] += 1
                    prev = tok
                else:
                    if head and prev and head.group() in listed:
                        pairs[prev, head.group()] += 1
                    prev = None
    rows = []
    for (a, b), c in pairs.items():
        if c < MIN_COUNT or not (a in alts or b in alts):
            continue
        sides = 0
        if a in alts and all(c >= RATIO * (pairs[v, b] + 1) and pairs[v, b] <= MAX_SLIP for v in alts[a]):
            sides |= 1
        if b in alts and all(c >= RATIO * (pairs[a, v] + 1) and pairs[a, v] <= MAX_SLIP for v in alts[b]):
            sides |= 2
        if sides:
            rows.append((a, b, c, sides))
    rows.sort(key=lambda r: (-r[2], r[0], r[1]))
    # one word alone: the slip is found nowhere in the text (nor much in the subtitles), and
    # exactly one of its variants is a common word ("xẽ" -> sẽ; not "nạc", "diết": real words)
    singles = {}
    for v in listed:
        if words[v] < SINGLE_COMMON:
            continue
        for x in variants(v):
            if words[x] > SINGLE_SEEN or freq.get(x, 0) >= SINGLE_SUBTITLES:
                continue
            common = [y for y in variants(x) if words[y] >= SINGLE_RIVAL]
            if common == [v]:
                singles[x] = v
    with open(os.path.join(DATA, 'vi_regional.tsv'), 'w', encoding='utf-8') as f:
        f.write('# Regional spelling slips (n/l, s/x, tr/ch, d/gi/r, r/g). Word pairs: the pair, how often it occurs,\n'
                '# and which word may be fixed towards it (1 first, 2 second, 3 both). Single words: the slip\n'
                '# and the word meant. Leipzig Corpora Collection vie_news_2022_300K + vie_wikipedia_2021_300K\n'
                '# (CC BY 4.0) and Tatoeba (CC BY 2.0 FR). Generated by tests/gen_regional.py.\n')
        for x in sorted(singles):
            f.write(f'{x}\t{singles[x]}\n')
        for a, b, c, s in rows:
            f.write(f'{a} {b}\t{c}\t{s}\n')
    print(len(rows), 'pairs,', len(singles), 'single words')
    for a, b in [('làm', 'việc'), ('sinh', 'viên'), ('trung', 'thực'), ('gì', 'vậy'), ('rất', 'nhiều'), ('nàm', 'việc'), ('xinh', 'viên'), ('chung', 'thực'), ('dì', 'vậy'), ('dất', 'nhiều'), ('phòng', 'trống'), ('gia', 'những')]:
        print(f'  {a} {b}: {pairs[a, b]}')


main()
