#!/usr/bin/env python3
"""Train the small model that tells Telex keys of a Vietnamese word from a foreign word.

usage: train_lang_model.py   (needs numpy; reads src/data/*.tsv, writes src/data/lang_model.bin)

Each word is its keys with ^ and $ around, cut into every run of 1 to 4 characters; each run is
hashed (FNV-1a, 32 bit) into one of 2^14 weights. The weights add up to a score: above 0 reads
as Vietnamese, below as foreign. Plain logistic regression, a few seconds on a CPU.

Vietnamese: every syllable in vi_syllables.tsv, typed every way prep.py's typing model types it
(tone key last, after its vowel, after the last vowel; ươ as uwow and uow). Foreign: every word
in english.tsv. Each word counts by how common it is (log), both sides weigh the same in total.

The file: b"OTLM", u32 bucket count, f32 scale, f32 bias, then one i8 per bucket (weight =
i8 * scale). engine/src/correct.rs reads it.
"""
import math, os, struct, unicodedata
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, '..', 'src', 'data')
BUCKETS = 1 << 14
TONE_KEY = {'́': 's', '̀': 'f', '̉': 'r', '̃': 'x', '̣': 'j'}


def fnv(s):
    h = 0x811C9DC5
    for b in s.encode():
        h = ((h ^ b) * 0x01000193) & 0xFFFFFFFF
    return h


def features(keys):
    w = f'^{keys}$'
    return [fnv(w[i:i + n]) % BUCKETS for n in range(1, 5) for i in range(len(w) - n + 1)]


def telex_ways(word):
    """Every way the typing model types `word`, with how likely each is."""
    chunks, tone = [], None
    for ch in unicodedata.normalize('NFC', word):
        d = unicodedata.normalize('NFD', ch)
        base, marks = d[0], d[1:]
        if base == 'đ':
            chunks.append('dd')
            continue
        c = base
        for m in marks:
            if m in TONE_KEY:
                tone = (TONE_KEY[m], len(chunks))
            elif m == '̂':
                c += base
            elif m in '̛̆':
                c += 'w'
            else:
                return []
        chunks.append(c)
    bases = [(chunks, 1.0)]
    if any(a == 'uw' and b == 'ow' for a, b in zip(chunks, chunks[1:])):
        short = [c[:1] if c == 'uw' and n == 'ow' else c for c, n in zip(chunks, chunks[1:] + [''])]
        bases = [(chunks, 0.5), (short, 0.5)]
    out = {}
    for cs, p in bases:
        if not tone:
            out[''.join(cs)] = out.get(''.join(cs), 0) + p
            continue
        key, at = tone
        vowels = [i for i, c in enumerate(cs) if c[0] in 'aeiouy']
        for where, q in (('end', 0.6), (at, 0.25), (vowels[-1] if vowels else at, 0.15)):
            c2 = list(cs)
            if where == 'end':
                c2.append(key)
            else:
                c2[where] += key
            k = ''.join(c2)
            out[k] = out.get(k, 0) + p * q
    return [(k, p) for k, p in out.items() if k.isascii()]


def table(name):
    rows = []
    for line in open(os.path.join(DATA, name), encoding='utf-8'):
        if not line.startswith('#'):
            w, c = line.rstrip('\n').split('\t')
            rows.append((w, float(c)))
    return rows


def main():
    samples = []  # (keys, label 1 = Vietnamese, weight)
    for w, c in table('vi_syllables.tsv'):
        for k, p in telex_ways(w):
            samples.append((k, 1, p * math.log1p(c + 0.1)))
    for w, c in table('english.tsv'):
        samples.append((w, 0, math.log1p(c + 0.1)))
    for label in (0, 1):
        total = sum(s[2] for s in samples if s[1] == label)
        samples = [(k, y, wt / total if y == label else wt) for k, y, wt in samples]
    rng = np.random.default_rng(1)
    order = rng.permutation(len(samples))
    test = set(order[: len(samples) // 10].tolist())
    rows, cols = [], []
    for i, (k, _, _) in enumerate(samples):
        for f in features(k):
            rows.append(i)
            cols.append(f)
    rows, cols = np.array(rows), np.array(cols)
    y = np.array([s[1] for s in samples], dtype=np.float64)
    wt = np.array([s[2] for s in samples])
    train = np.array([i not in test for i in range(len(samples))])

    def fit(mask):
        w, b = np.zeros(BUCKETS), 0.0
        m, v, mb, vb = np.zeros(BUCKETS), np.zeros(BUCKETS), 0.0, 0.0
        sw = wt * mask
        sw = sw / sw.sum()
        for step in range(1, 401):
            z = np.bincount(rows, weights=w[cols], minlength=len(samples)) + b
            p = 1 / (1 + np.exp(-z))
            g = (p - y) * sw
            gw = np.bincount(cols, weights=g[rows], minlength=BUCKETS) + 1e-6 * w
            gb = g.sum()
            m = 0.9 * m + 0.1 * gw
            v = 0.999 * v + 0.001 * gw * gw
            mb = 0.9 * mb + 0.1 * gb
            vb = 0.999 * vb + 0.001 * gb * gb
            lr = 0.05
            w -= lr * (m / (1 - 0.9 ** step)) / (np.sqrt(v / (1 - 0.999 ** step)) + 1e-9)
            b -= lr * (mb / (1 - 0.9 ** step)) / (math.sqrt(vb / (1 - 0.999 ** step)) + 1e-9)
        return w, b

    def scores(w, b):
        return np.bincount(rows, weights=w[cols], minlength=len(samples)) + b

    w, b = fit(train.astype(float))
    z = scores(w, b)
    held = ~train
    for t in (0.0, -2.0, -4.0):
        vi = held & (y == 1)
        en = held & (y == 0)
        print(f'held out, threshold {t:+.0f}: Vietnamese called foreign {np.mean(z[vi] < t):.2%}, '
              f'foreign called foreign {np.mean(z[en] < t):.2%}')
    # the shipped model learns from everything
    w, b = fit(np.ones(len(samples)))
    scale = float(np.abs(w).max() / 127) or 1.0
    q = np.clip(np.round(w / scale), -127, 127).astype(np.int8)
    with open(os.path.join(DATA, 'lang_model.bin'), 'wb') as f:
        f.write(b'OTLM' + struct.pack('<Iff', BUCKETS, scale, b) + q.tobytes())
    # spot checks with the quantized weights
    for k in ['nguwowif', 'khoong', 'tieesng', 'infra', 'jira', 'sapa', 'nginx', 'chuqa', 'khogn', 'garen', 'seru', 'lazi', 'momo']:
        s = sum(int(q[f]) for f in features(k)) * scale + b
        print(f'{k:>10} {s:+.2f}')


main()
