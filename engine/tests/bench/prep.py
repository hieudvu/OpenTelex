#!/usr/bin/env python3
"""Keystrokes for a mixed Vietnamese/English text, typed the way people type Telex.

usage: prep.py corpus.txt... [--typos RATE] [--seed N] [--person] > units.tsv

How the simulated person types a Vietnamese word:
  - a hat, horn, breve or đ right after its letter (aa, ow, aw, dd); ươ is "uwow" or "uow"
    (even odds)
  - the tone key last (60%), straight after the vowel that carries it (25%), or straight after
    the last vowel of the word (15%)
  - with --typos RATE, that share of Vietnamese words gets one slip: a key next to the right one
    (60%), a key left out (20%) or a key pressed twice (20%)
With --person, one particular person instead (for the learning benchmark, examples/learnsim.rs):
  - 40 of the commonest Vietnamese words each have a slip of their own that this person makes
    7 times in 10 (always the same one: khoong typed khogn)
  - the tone key goes early (straight after its vowel) 4 times in 5
  - each W line gets a sixth field: the keys typed without any slip
English words, names and anything without Vietnamese letters are typed as written. Every word
keeps what the person meant, so an engine that repairs a slip gets it right.

Output, one unit per line (the format engine/tests/bench/score.py and the engines read):
  W <TAB> keys <TAB> 1 if Vietnamese else 0 <TAB> the word as meant <TAB> 1 if a slip was added
  S <TAB> one separator character (anything that is not a letter becomes a space)
  N        end of a message (Enter)
"""
import argparse
import random
import re
import sys
import unicodedata

TONE_KEY = {'́': 's', '̀': 'f', '̉': 'r', '̃': 'x', '̣': 'j'}
HAT, HORN, BREVE = '̂', '̛', '̆'
PUNCTUATION = " ,.;:?!'\"()-/0123456789"
KEYBOARD = ('qwertyuiop', 'asdfghjkl', 'zxcvbnm')


def side_keys(c):
    """The keys left and right of c on its row."""
    for row in KEYBOARD:
        i = row.find(c)
        if i >= 0:
            return [row[j] for j in (i - 1, i + 1) if 0 <= j < len(row)]
    return []


class Typist:
    def __init__(self, seed, slip_rate, habits=None, tone_early=None):
        self.rng = random.Random(seed)
        self.slip_rate = slip_rate
        self.habits = habits or {}
        self.tone_early = tone_early

    def chunks(self, word):
        """One chunk of keys per letter, with whether the letter is a vowel; and the tone key
        with the index of the chunk that carries it. None if Telex can't type the word."""
        out, tone = [], None
        for ch in word:
            parts = unicodedata.normalize('NFD', ch)
            base, marks = parts[0], parts[1:]
            if base.lower() == 'đ':
                out.append(('D' if base.isupper() else 'd') + 'd')
                continue
            chunk = base
            for m in marks:
                if m in TONE_KEY:
                    tone = (TONE_KEY[m], len(out))
                elif m == HAT:
                    chunk += base.lower()
                elif m in (HORN, BREVE):
                    chunk += 'w'
                else:
                    return None
            out.append(chunk)
        return out, tone

    def keys_for(self, word):
        parsed = self.chunks(word)
        if parsed is None:
            return None
        chunks, tone = parsed
        # ươ: the first w is often left out (uow), Telex puts the horn on both
        lower = [c.lower() for c in chunks]
        if any(a == 'uw' and b == 'ow' for a, b in zip(lower, lower[1:])) and self.rng.random() < 0.5:
            for i in range(len(chunks) - 1):
                if lower[i] == 'uw' and lower[i + 1] == 'ow':
                    chunks[i] = chunks[i][:1]
        if tone:
            key, at = tone
            roll = self.rng.random()
            vowels = [i for i, c in enumerate(chunks) if c[:1].lower() in 'aeiouy']
            if self.tone_early is not None:
                # this person: straight after the vowel (tone_early of the time), else last
                roll = 0.7 if roll < self.tone_early else 0.0
            if roll < 0.6:
                chunks.append(key)
            elif roll < 0.85:
                chunks[at] += key
            else:
                chunks[vowels[-1] if vowels else at] += key
        keys = ''.join(chunks)
        return keys.upper() if len(word) > 1 and word.isupper() else keys

    def slip(self, keys):
        """keys with one slip in a random place (or unchanged if that place can't slip)."""
        at = self.rng.randrange(len(keys))
        c = keys[at]
        if not c.isalpha():
            return keys
        roll = self.rng.random()
        if roll < 0.6:
            options = side_keys(c.lower())
            if not options:
                return keys
            wrong = self.rng.choice(options)
            return keys[:at] + (wrong.upper() if c.isupper() else wrong) + keys[at + 1:]
        if roll < 0.8:
            return keys[:at] + keys[at + 1:] if len(keys) > 2 else keys
        return keys[:at + 1] + c + keys[at + 1:]

    def units(self, line):
        for token in re.findall(r'[^\W\d_]+|\W|\d|_', line):
            if not token[0].isalpha():
                yield f'S\t{token if token in PUNCTUATION else " "}'
            elif token.isascii():
                yield f'W\t{token}\t0\t{token}\t0'
            else:
                keys = self.keys_for(token)
                if keys is None or not keys.isascii():
                    yield 'S\t '
                    continue
                clean, slipped = keys, 0
                habit = self.habits.get(token.lower())
                if habit and self.rng.random() < 0.7:
                    keys = habit if token.islower() else habit[0].upper() + habit[1:]
                    slipped = int(keys != clean)
                elif self.slip_rate and self.rng.random() < self.slip_rate:
                    new = self.slip(keys)
                    slipped, keys = int(new != keys), new
                extra = f'\t{clean}' if self.habits else ''
                yield f'W\t{keys}\t1\t{token}\t{slipped}{extra}'
        yield 'N'


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('corpus', nargs='+')
    ap.add_argument('--typos', type=float, default=0.0)
    ap.add_argument('--seed', type=int, default=42)
    ap.add_argument('--person', action='store_true')
    a = ap.parse_args()
    habits, tone_early = {}, None
    if a.person:
        # the commonest Vietnamese words of the corpus, each with this person's slip
        counts = {}
        for path in a.corpus:
            for w in re.findall(r'[^\W\d_]+', open(path, encoding='utf-8').read()):
                if not w.isascii() and w.islower():
                    counts[w] = counts.get(w, 0) + 1
        planner = Typist(a.seed + 1, 0)
        for w, _ in sorted(counts.items(), key=lambda x: (-x[1], x[0]))[:40]:
            keys = planner.keys_for(w)
            if keys and len(keys) >= 3:
                for _ in range(10):
                    slip = planner.slip(keys)
                    if slip != keys:
                        habits[w] = slip
                        break
        tone_early = 0.8
    typist = Typist(a.seed, a.typos, habits, tone_early)
    for path in a.corpus:
        with open(path, encoding='utf-8') as f:
            for line in f:
                line = unicodedata.normalize('NFC', line.strip())
                if line:
                    sys.stdout.write('\n'.join(typist.units(line)) + '\n')


main()
