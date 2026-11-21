#!/usr/bin/env python3
"""English word pairs that say a word is English: "has been", "i did", "did you", "a car".

usage: gen_pairs.py eng_sentences.tsv   (writes src/data/en_pairs.bin)

Input: the English sentences of Tatoeba (https://tatoeba.org, CC BY 2.0 FR), as exported at
https://downloads.tatoeba.org/exports/per_language/eng/eng_sentences.tsv.bz2 (id, lang, text).

Only words Telex could change matter (an English word in english.tsv with a tone key, w or z
in it, or a second a, e, o or d anywhere after the first: "did" is đi, "meme" is mêm), so only pairs with one of those in them are kept: two
words straight after each other in a sentence, a space between them. Each pair gets its
pointwise mutual information, ln(P(a b) / (P(a) P(b))), from counts discounted by 1; pairs
seen fewer than MIN_COUNT times, or that say less than MIN_PMI, are left out.

The file: b"OTPR", u32 pair count, then the pairs sorted by hash: u32 FNV-1a of "a b"
(lowercase), and one u8 each, PMI * 16. engine/src/correct.rs reads it.
"""
import collections, math, os, re, struct, sys

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, '..', 'src', 'data')
MIN_COUNT = 8
MIN_PMI = 1.5
TELEX = re.compile(r'[sfrxjwz]|a.*a|e.*e|o.*o|d.*d')


def fnv(s):
    h = 0x811C9DC5
    for b in s.encode():
        h = ((h ^ b) * 0x01000193) & 0xFFFFFFFF
    return h


def main():
    english = set()
    for line in open(os.path.join(DATA, 'english.tsv'), encoding='utf-8'):
        if not line.startswith('#'):
            english.add(line.split('\t')[0])
    changed = {w for w in english if TELEX.search(w)}
    words, pairs = collections.Counter(), collections.Counter()
    for line in open(sys.argv[1], encoding='utf-8'):
        f = line.rstrip('\n').split('\t')
        if len(f) < 3:
            continue
        # words are runs of letters; anything else between two of them breaks the pair
        prev = None
        for tok in re.split(r'( )', f[2].lower()):
            if tok == ' ':
                continue
            if re.fullmatch(r'[a-z]+', tok):
                words[tok] += 1
                if prev and (prev in changed or tok in changed):
                    pairs[prev, tok] += 1
                prev = tok
            else:
                # "it's", "end." : a word with something stuck to it ends the run
                m = re.match(r'[a-z]+', tok)
                if m and prev and (prev in changed or m.group() in changed) and not re.match(r"[a-z]+'", tok):
                    pairs[prev, m.group()] += 1
                if m:
                    words[m.group()] += 1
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
    with open(os.path.join(DATA, 'en_pairs.bin'), 'wb') as fo:
        fo.write(b'OTPR' + struct.pack('<I', len(rows)))
        fo.write(b''.join(struct.pack('<I', h) for h, _ in rows))
        fo.write(bytes(v for _, v in rows))
    print(f'{len(rows)} pairs, {total} words of text')
    for a, b in [('i', 'did'), ('did', 'you'), ('has', 'been'), ('a', 'car'), ('my', 'car'), ('the', 'test'), ('too', 'much'), ('the', 'theme'), ('the', 'bus')]:
        c = pairs[a, b]
        print(f'  {a} {b}: {c}', f'{math.log(max(c - 1, 0.5) * total / (words[a] * words[b])):+.2f}' if words[a] and words[b] else '')


main()
