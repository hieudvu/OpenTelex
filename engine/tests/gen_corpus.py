#!/usr/bin/env python3
"""Generate key-sequence corpora for the differential test (engine vs legacy oracle).

Writes into the given directory:
  syllables.txt  every Vietnamese syllable the rules allow, typed several ways
  english.txt    words from /usr/share/dict/words (and a few capitalised)
  edits.txt      typing with backspaces, multi-word lines, punctuation

Usage: gen_corpus.py OUTDIR REAL_SYLLABLES_TSV [--english N]

REAL_SYLLABLES_TSV is engine/tests/golden/syllables.tsv ("keys<TAB>syllable").
"""
import os
import random
import sys

INITIALS = ["", "b", "c", "ch", "d", "dd", "g", "gh", "gi", "h", "k", "kh", "l", "m", "n", "ng", "ngh",
            "nh", "p", "ph", "qu", "r", "s", "t", "th", "tr", "v", "x"]
# nucleus (Telex spelling of the marks), can take a final consonant
NUCLEI = [
    ("a", 1), ("aw", 1), ("aa", 1), ("e", 1), ("ee", 1), ("i", 1), ("o", 1), ("oo", 1), ("ow", 1),
    ("u", 1), ("uw", 1), ("y", 1),
    ("ai", 0), ("ao", 0), ("au", 0), ("aau", 0), ("ay", 0), ("aay", 0), ("eo", 0), ("eeu", 0),
    ("ieeu", 0), ("ia", 0), ("iee", 1), ("iu", 0), ("oai", 0), ("oay", 0), ("oeo", 0), ("oa", 1),
    ("oaw", 1), ("oe", 1), ("oi", 0), ("ooi", 0), ("owi", 0), ("uyu", 0), ("uyee", 1), ("uya", 0),
    ("uwowu", 0), ("uwowi", 0), ("uooi", 0), ("uaay", 0), ("ua", 0), ("uaa", 1), ("uwa", 0),
    ("uee", 1), ("ui", 0), ("uwi", 0), ("uoo", 1), ("uwow", 1), ("uwu", 0), ("uy", 1), ("yeeu", 0),
    ("yee", 1),
]
FINALS = ["", "c", "ch", "m", "n", "ng", "nh", "p", "t"]
TONES = ["", "s", "f", "r", "x", "j"]


def plain(nuc):
    return nuc.replace("aa", "a").replace("ee", "e").replace("oo", "o").replace("w", "")


def valid(ini, nuc, can_end, fin, tone):
    if fin and not can_end:
        return False
    if fin in ("c", "ch", "p", "t") and tone not in ("", "s", "j"):
        return False
    p = plain(nuc)
    if ini == "qu" and p.startswith("u"):
        return False
    if ini == "gi" and p.startswith("i"):
        return False
    if ini in ("k", "gh", "ngh") and p[0] not in "eiy":
        return False
    if ini in ("c", "g", "ng") and p[0] in "eiy" and ini != "g":
        return False
    if fin == "ch" and p[-1] not in "aeiy":
        return False
    if fin == "nh" and p[-1] not in "aeiy":
        return False
    if p.startswith("y") and ini not in ("", "ngh", "kh", "q"):
        if ini != "":
            return False
    return True


def variants(ini, nuc, fin, tone):
    out = [ini + nuc + fin + tone]                      # vieejt: marks inline, tone last
    if tone:
        out.append(ini + nuc + tone + fin)              # tone before the final consonant
    if nuc != plain(nuc) or ini == "dd":
        # marks typed after the plain letters: viete+j / nguoiw / dayd
        marks = ""
        base = plain(nuc)
        if "aa" in nuc: marks += "a"
        if "ee" in nuc: marks += "e"
        if "oo" in nuc: marks += "o"
        if "w" in nuc: marks += "w"
        i2 = "d" if ini == "dd" else ini
        dmark = "d" if ini == "dd" else ""
        out.append(i2 + base + fin + marks + dmark + tone)
    return out


def syllables():
    seen = set()
    for ini in INITIALS:
        for nuc, can_end in NUCLEI:
            for fin in FINALS:
                for tone in TONES:
                    if not valid(ini, nuc, can_end, fin, tone):
                        continue
                    for v in variants(ini, nuc, fin, tone):
                        if v not in seen:
                            seen.add(v)
                            yield v


def english(n):
    path = "/usr/share/dict/words"
    words = [w.strip() for w in open(path) if w.strip().isalpha() and w.strip().isascii()]
    rnd = random.Random(42)
    lower = [w for w in words if w.islower()]
    pick = rnd.sample(lower, min(n, len(lower)))
    caps = [w.capitalize() for w in rnd.sample(lower, min(n // 20, len(lower)))]
    upper = [w.upper() for w in rnd.sample(lower, min(n // 50, len(lower)))]
    common = ("the and for with this that from have will your about class windows missing test "
              "hello world deploy commit merge branch issue review release build feature user "
              "server data file code java python swift rust zoom slack email phone office").split()
    return common + pick + caps + upper


def edits(sylls):
    rnd = random.Random(7)
    s = list(sylls)
    out = []
    for _ in range(4000):
        w = rnd.choice(s)
        k = rnd.randint(1, max(1, len(w)))
        cut = rnd.randint(1, k)
        tail = w[len(w) - k:]
        out.append(w + "<" * cut + tail[-cut:])          # delete and retype
        out.append(w + "<")                              # plain delete
    for _ in range(3000):
        ws = [rnd.choice(s) for _ in range(rnd.randint(2, 5))]
        sep = rnd.choice([" ", " ", " ", ", ", ". "])
        out.append(sep.join(ws))
    for _ in range(1500):
        w = rnd.choice(s)
        out.append(w + " <" + rnd.choice(TONES[1:]))    # back into the previous word, add a tone
    return out


def real_variants(path):
    """Each real syllable typed several ways: as listed, tone before the final,
    marks after the plain letters."""
    seen = set()
    for line in open(path, encoding="utf-8"):
        if line.startswith("#") or not line.strip():
            continue
        keys, syl = line.rstrip("\n").split("\t")[:2]
        tone = keys[-1] if keys[-1] in "sfrxj" else ""
        body = keys[:-1] if tone else keys
        outs = [keys]
        # tone right after the last vowel (before the final consonant)
        j = max((i for i, c in enumerate(body) if c in "aeiouyw"), default=-1)
        if tone and 0 <= j < len(body) - 1:
            outs.append(body[: j + 1] + tone + body[j + 1:])
        # marks typed after the whole word: "nguoiw", "vietej"
        marks = ""
        plain = []
        i = 0
        while i < len(body):
            c = body[i]
            if c == "w":
                marks += "w"
            elif i > 0 and c == body[i - 1] and c in "aeo" and (i < 2 or body[i - 2] != c):
                marks += c
            elif i > 0 and c == "d" and body[i - 1] == "d":
                marks += "d"
            else:
                plain.append(c)
            i += 1
        while "ww" in marks:  # ươ: one w after the plain letters marks both
            marks = marks.replace("ww", "w")
        late = "".join(plain) + marks + tone
        if late != keys:
            outs.append(late)
        for o in outs:
            if o not in seen:
                seen.add(o)
                yield o, syl


def main():
    outdir = sys.argv[1]
    real = sys.argv[2]
    n = int(sys.argv[sys.argv.index("--english") + 1]) if "--english" in sys.argv else 20000
    os.makedirs(outdir, exist_ok=True)
    pairs = list(real_variants(real))
    sy = [k for k, _ in pairs]
    open(os.path.join(outdir, "syllables.txt"), "w").write("\n".join(sy) + "\n")
    open(os.path.join(outdir, "syllables.expected"), "w").write("\n".join(f"{k}\t{v}" for k, v in pairs) + "\n")
    en = english(n)
    open(os.path.join(outdir, "english.txt"), "w").write("\n".join(en) + "\n")
    # the same words followed by a space, so word-end rules (restore, quick consonants) run
    open(os.path.join(outdir, "english-spaced.txt"), "w").write("\n".join(w + " " for w in en) + "\n")
    open(os.path.join(outdir, "edits.txt"), "w").write("\n".join(edits(sy)) + "\n")
    print(f"{len(sy)} syllable sequences, english {n}, edits written to {outdir}")


if __name__ == "__main__":
    main()
