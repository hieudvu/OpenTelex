#!/usr/bin/env python3
"""Build the "every real syllable" golden list from a Vietnamese word list.

Reads a word list (one word/phrase per line), keeps syllables made only of
Vietnamese letters, and prints "<telex keys>\t<syllable>" lines, keys typed
the usual way (marks right after their vowel, tone last).

Usage: real_syllables.py Viet74K.txt > real-syllables.tsv
"""
import re
import sys
import unicodedata

TONES = {"̀": "f", "́": "s", "̉": "r", "̃": "x", "̣": "j"}
LETTERS = set("abcdeghiklmnopqrstuvxyđ")


def keys_for(syl):
    tone = ""
    out = []
    for ch in unicodedata.normalize("NFD", syl):
        if ch in TONES:
            if tone:
                return None
            tone = TONES[ch]
        elif ch == "̂":       # circumflex: double the vowel
            out.append(out[-1])
        elif ch in ("̛", "̆"):  # horn / breve
            out.append("w")
        elif ch == "đ":
            out.append("dd")
        elif ch in LETTERS:
            out.append(ch)
        else:
            return None
    return "".join(out) + tone


seen = {}
for line in open(sys.argv[1], encoding="utf-8"):
    for syl in re.split(r"[\s\-]+", line.strip().lower()):
        syl = unicodedata.normalize("NFC", syl)
        if not syl or syl in seen:
            continue
        k = keys_for(syl)
        if k and len(syl) <= 7:
            seen[syl] = k
for syl, k in sorted(seen.items(), key=lambda x: x[1]):
    print(f"{k}\t{syl}")
