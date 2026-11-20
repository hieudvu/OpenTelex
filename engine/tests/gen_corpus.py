#!/usr/bin/env python3
"""Generate key-sequence corpora for the differential test (engine vs legacy oracle).

Writes into the given directory (NAME.expected = "keys<TAB>expected text" for the
corpora that have a known right answer; differential.sh scores both engines on them):
  syllables       every real syllable, typed several ways (tone last, tone before the
                  final, marks after the plain letters)
  caps            the same, Capitalised and ALL CAPS
  sentences       several syllables with spaces and punctuation
  edits-checked   backspacing with a known result: retype a deleted word, delete and
                  retype the last consonant, go back into the previous word for the tone
  loanwords       golden/known-gaps.tsv (taxi, kilô…): expected per the word list
  standalone-w    ư/ơ typed with w, [ and ] alone (Telex and Simple Telex 2 only;
                  standalone-w.sets lists the option sets)
  english         words from /usr/share/dict/words (and a few capitalised)
  english-spaced  the same, each followed by a space
  edits           random editing, no expected text (review only)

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
        # loanwords written as one word ("đeca", "aids"): nobody types them any other way
        import re
        if len(re.findall(r"[aeiouyw]+", body)) > 1 or re.search(r"[aeiouy][^aeiouyw]+[aeiouy]", syl):
            if keys not in seen:
                seen.add(keys)
                yield keys, syl
            continue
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


def write(outdir, name, pairs, sets=None):
    open(os.path.join(outdir, name + ".txt"), "w").write("".join(k + "\n" for k, _ in pairs))
    open(os.path.join(outdir, name + ".expected"), "w").write("".join(f"{k}\t{v}\n" for k, v in pairs))
    if sets:
        open(os.path.join(outdir, name + ".sets"), "w").write(" ".join(sets) + "\n")


def ends_word(keys):
    """Keys as typed at the end of a word: a space so word-end rules run."""
    return keys + " "


def caps_pairs(pairs):
    out = []
    for k, v in pairs:
        out.append((ends_word(k[0].upper() + k[1:]), v[0].upper() + v[1:] + " "))
        out.append((ends_word(k.upper()), v.upper() + " "))
    return out


def sentence_pairs(pairs):
    rnd = random.Random(11)
    out = []
    for _ in range(4000):
        ws = [rnd.choice(pairs) for _ in range(rnd.randint(2, 6))]
        keys, text = [], []
        for i, (k, v) in enumerate(ws):
            sep = rnd.choice([" ", " ", " ", ", ", ". ", "; ", " - "]) if i < len(ws) - 1 else " "
            keys.append(k + sep)
            text.append(v + sep)
        out.append(("".join(keys), "".join(text)))
    return out


def edit_pairs(pairs):
    rnd = random.Random(5)
    out = []
    for k, v in pairs:
        # type, delete the whole word, type it again
        out.append((k + "<" * len(v) + k + " ", v + " "))
        # delete the last letter and type it again (plain final consonant)
        if v[-1] in "cghmnpt" and k[-1] == v[-1]:
            out.append((k + "<" + v[-1] + " ", v + " "))
        # go back into the previous word and add the tone there
        if k[-1] in "sfrxj" and len(k) > 1:
            out.append((k[:-1] + " <" + k[-1] + " ", v + " "))
    for _ in range(3000):
        (k1, v1), (k2, v2) = rnd.choice(pairs), rnd.choice(pairs)
        out.append((k1 + "<" * len(v1) + k2 + " ", v2 + " "))      # replace a word
        out.append((k1 + " |" + k2 + " ", v1 + " " + v2 + " "))    # click, then type on
    return out


def loanword_pairs(path):
    out = []
    for line in open(path, encoding="utf-8"):
        if line.startswith("#") or not line.strip():
            continue
        keys, want = line.rstrip("\n").split("\t")[:2]
        out.append((ends_word(keys), want + " "))
    return out


def standalone_pairs(pairs):
    """ư typed as a lone w (Telex, Simple Telex 2), ơ/ư as [ ] (Telex): "tw" -> "tư"."""
    out = []
    for k, v in pairs:
        if "uw" in k and "uwow" not in k and "uwo" not in k and not k.startswith("q"):
            out.append((ends_word(k.replace("uw", "w", 1)), v + " "))
    return out


def main():
    outdir = sys.argv[1]
    real = sys.argv[2]
    n = int(sys.argv[sys.argv.index("--english") + 1]) if "--english" in sys.argv else 20000
    os.makedirs(outdir, exist_ok=True)
    pairs = list(real_variants(real))
    sy = [k for k, _ in pairs]
    write(outdir, "syllables", pairs)
    write(outdir, "caps", caps_pairs(pairs))
    write(outdir, "sentences", sentence_pairs(pairs))
    write(outdir, "edits-checked", edit_pairs(pairs))
    write(outdir, "loanwords", loanword_pairs(os.path.join(os.path.dirname(real), "known-gaps.tsv")))
    write(outdir, "standalone-w", standalone_pairs(pairs), sets=["telex", "simple2"])
    en = english(n)
    open(os.path.join(outdir, "english.txt"), "w").write("\n".join(en) + "\n")
    # the same words followed by a space, so word-end rules (restore, quick consonants) run
    open(os.path.join(outdir, "english-spaced.txt"), "w").write("\n".join(w + " " for w in en) + "\n")
    open(os.path.join(outdir, "edits.txt"), "w").write("\n".join(edits(sy)) + "\n")
    print(f"{len(sy)} syllable sequences, english {n}, edits written to {outdir}")


if __name__ == "__main__":
    main()
