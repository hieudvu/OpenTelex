#!/usr/bin/env python3
"""Score typed output against what the person meant.

usage: score.py units.tsv output.txt [--show N] [--row LABEL]
  units.tsv   from prep.py (W keys isvn meant slip / S sep / N)
  output.txt  one line per message: the text on screen after typing it (Enter not included)

Each word on screen is compared with the word as meant, in order (either tone placement counts:
hóa = hoá). Prints words right overall,
and split into Vietnamese words typed cleanly, Vietnamese words with a slip, and English words.
"""
import difflib, re, sys, unicodedata

WORD = re.compile(r'[^\W\d_]+')
TONES = '\u0301\u0300\u0309\u0303\u0323'


def canon(w):
    """Same for both tone placements (hóa / hoá, thủy / thuỷ): the letters, then the tone."""
    d = unicodedata.normalize('NFD', w)
    tone = ''.join(c for c in d if c in TONES)
    return unicodedata.normalize('NFC', ''.join(c for c in d if c not in TONES)) + tone


def messages(path):
    msg = []
    for line in open(path, encoding='utf-8'):
        f = line.rstrip('\n').split('\t')
        if f[0] == 'W':
            msg.append((f[3], f[2] == '1', len(f) > 4 and f[4] == '1', f[1]))
        elif f[0] == 'N':
            yield msg
            msg = []


def main():
    a = sys.argv[1:]
    show = int(a[a.index('--show') + 1]) if '--show' in a else 0
    row = a[a.index('--row') + 1] if '--row' in a else None
    outs = [unicodedata.normalize('NFC', l.rstrip('\n')) for l in open(a[1], encoding='utf-8')]
    cats = {'vi clean': [0, 0], 'vi slip': [0, 0], 'english': [0, 0]}
    shown = 0
    msgs = list(messages(a[0]))
    assert len(msgs) == len(outs), f'{len(msgs)} messages, {len(outs)} output lines'
    for msg, out in zip(msgs, outs):
        got = [canon(w) for w in WORD.findall(out)]
        want = [canon(m[0]) for m in msg]
        ok = [False] * len(want)
        for blk in difflib.SequenceMatcher(None, got, want, autojunk=False).get_matching_blocks():
            for k in range(blk.size):
                ok[blk.b + k] = True
        for (w, vn, slip, keys), right in zip(msg, ok):
            c = cats['vi slip' if slip else 'vi clean' if vn else 'english']
            c[0] += 1
            c[1] += right
            if not right and shown < show:
                shown += 1
                print(f'  {"slip " if slip else "     "}{keys!r:>14} meant {w!r}', file=sys.stderr)
    total = sum(c[0] for c in cats.values())
    right = sum(c[1] for c in cats.values())
    if row:
        pct = lambda r, n: f'{100 * r / n:.2f}%' if n else '-'
        cols = [pct(right, total)] + [pct(c[1], c[0]) for c in cats.values()]
        print(f'{row:<36}' + ''.join(f'{c:>10}' for c in cols))
        return
    parts = '  '.join(f'{k} {c[1]}/{c[0]} ({100 * c[1] / max(1, c[0]):.2f}%)' for k, c in cats.items())
    print(f'words right {right}/{total} ({100 * right / total:.2f}%)  {parts}')


main()
