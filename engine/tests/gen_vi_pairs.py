#!/usr/bin/env python3
"""Vietnamese word pairs: how much better a syllable follows another than chance says.

usage: gen_vi_pairs.py TEXT...   (writes src/data/vi_pairs.bin)

Input: Vietnamese text, one sentence or subtitle line per line (.gz, .bz2 or plain; for a
Tatoeba .tsv the text after the last tab is used):
  - OpenSubtitles 2018, Vietnamese (the text the syllable counts of vi_syllables.tsv come from;
    https://opus.nlpl.eu/OpenSubtitles-v2018.php, mono/vi.txt.gz), for how people talk
  - Tatoeba (CC BY 2.0 FR): https://downloads.tatoeba.org/exports/per_language/vie/vie_sentences.tsv.bz2

Autocorrect uses it to choose between fixes that are about as likely by themselves ("tooid
nay": tối nay, not tôi nay; "anwm phuts" after "đợi mình": năm) and never by itself.

Kept: two syllables of src/data/vi_syllables.tsv straight after each other (a space between
them, nothing else), seen at least MIN_COUNT times, with pointwise mutual information
ln(P(a b) / (P(a) P(b))) of at least MIN_PMI, from counts discounted by 1.

The file (the layout of en_pairs.bin): b"OTVP", u32 pair count, then the pairs sorted by hash:
u32 FNV-1a of "a b", and one u8 each, PMI * 16. Each syllable is written as the engine's
correct::canon does, the letters without the tone and then the tone key ("tối" = "tôis"), so
both tone placements (hoá, hóa) are one. engine/src/correct.rs reads it.
"""
import bz2, collections, gzip, math, os, re, struct, sys, unicodedata

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, '..', 'src', 'data')
MIN_COUNT = 12
MIN_PMI = 1.0
TONE_KEY = {'́': 's', '̀': 'f', '̉': 'r', '̃': 'x', '̣': 'j'}
TOKEN = re.compile(r'[^\W\d_]+|[^\w ]|\d+|_')


def canon(w):
    d = unicodedata.normalize('NFD', w)
    tone = ''.join(TONE_KEY[c] for c in d if c in TONE_KEY)
    return unicodedata.normalize('NFC', ''.join(c for c in d if c not in TONE_KEY)) + tone[:1]


def fnv(s):
    h = 0x811C9DC5
    for b in s.encode():
        h = ((h ^ b) * 0x01000193) & 0xFFFFFFFF
    return h


def lines(path):
    opener = gzip.open if path.endswith('.gz') else bz2.open if path.endswith('.bz2') else open
    with opener(path, 'rt', encoding='utf-8', errors='ignore') as f:
        for line in f:
            yield line.rstrip('\n').rsplit('\t', 1)[-1]


def main():
    known = set()
    for line in open(os.path.join(DATA, 'vi_syllables.tsv'), encoding='utf-8'):
        if not line.startswith('#'):
            known.add(canon(line.split('\t')[0]))
    words, pairs = collections.Counter(), collections.Counter()
    cache = {}
    for path in sys.argv[1:]:
        for line in lines(path):
            prev = None
            for tok in TOKEN.findall(unicodedata.normalize('NFC', line.lower())):
                c = cache.get(tok)
                if c is None:
                    c = cache[tok] = canon(tok) if tok[0].isalpha() else ''
                if c in known:
                    words[c] += 1
                    if prev:
                        pairs[prev, c] += 1
                    prev = c
                else:
                    prev = None
    total = sum(words.values())
    out = {}
    for (a, b), c in pairs.items():
        if c < MIN_COUNT:
            continue
        pmi = math.log((c - 1) * total / (words[a] * words[b]))
        if pmi >= MIN_PMI:
            h = fnv(f'{a} {b}')
            out[h] = max(out.get(h, 0), min(255, round(pmi * 16)))
    rows = sorted(out.items())
    with open(os.path.join(DATA, 'vi_pairs.bin'), 'wb') as fo:
        fo.write(b'OTVP' + struct.pack('<I', len(rows)))
        fo.write(b''.join(struct.pack('<I', h) for h, _ in rows))
        fo.write(bytes(v for _, v in rows))
    print(f'{len(rows)} pairs, {total} words of text')
    for a, b in [('tối', 'nay'), ('tôi', 'nay'), ('cái', 'này'), ('cái', 'ngày'), ('cơm', 'chưa'), ('cơm', 'trưa'), ('năm', 'phút'), ('ăn', 'phút'), ('bên', 'mình'), ('con', 'chó'), ('không', 'có')]:
        a, b = canon(a), canon(b)
        c = pairs[a, b]
        print(f'  {a} {b}: {c}', f'{math.log(max(c - 1, 0.5) * total / (words[a] * words[b])):+.2f}' if words[a] and words[b] else '')


main()
