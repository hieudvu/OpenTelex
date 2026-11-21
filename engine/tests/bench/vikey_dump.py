#!/usr/bin/env python3
"""Vikey's `sim --lazy --dump` file -> one line per message (what was on screen).
A message's text in the dump may hold line breaks; each record is "got<TAB>want" with as many in both."""
import sys
lines, buf = open(sys.argv[1], encoding='utf-8').read().split('\n'), []
for line in lines:
    buf.append(line)
    rec = '\n'.join(buf)
    if '\t' in rec:
        got, want = rec.split('\t', 1)
        if got.count('\n') == want.count('\n'):
            print(got.replace('\n', ' '))
            buf = []
