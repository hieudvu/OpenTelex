#!/usr/bin/env bash
#
# Differential test: the Rust engine against the legacy C++ engine (oracle).
#
# The legacy engine is a reference, not the truth (it accepts rhymes that do
# not exist, puts tones on the wrong vowel of "oao", …), so this does not ask
# for identical output. For every corpus with a known answer (see gen_corpus.py:
# syllables, caps, sentences, edits-checked, loanwords, standalone-w) it fails when
# the new engine
#   1. gets fewer cases right than the legacy one, or
#   2. gets a case wrong that the legacy one gets right, unless that case is
#      listed (with the reason) in allowed-regressions.tsv;
# and for the English word lists when it changes more words than the legacy one.
# Every difference is still written to build/differential/<set>-<corpus>.diff for review.
#
# Usage: engine/tests/differential.sh [option-set …]
#   option sets: default telex simple2 nospell oldtone restore quick smart
#   smart: restore plus autocorrect and keep-English (the app's defaults), against legacy restore.
#          Those two change words on purpose (random syllables that are English words, slips like
#          "hroi"), so for smart only the English counts gate; the rest is written for review.
#          They are measured on real text instead: tests/bench (see README there).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="$ROOT/build/differential"
mkdir -p "$OUT"
SETS=("$@")
[ ${#SETS[@]} -gt 0 ] || SETS=(default telex simple2 nospell oldtone restore quick smart)

flags() {
  case "$1" in
    default) echo "--type simple1" ;;
    telex)   echo "--type telex" ;;
    simple2) echo "--type simple2" ;;
    nospell) echo "--type simple1 --spelling 0" ;;
    oldtone) echo "--type simple1 --modern 0" ;;
    restore) echo "--type simple1 --restore 1" ;;
    quick)   echo "--type telex --quick-telex 1 --quick-start 1 --quick-end 1" ;;
    smart)   echo "--type simple1 --restore 1" ;;
    *) echo "unknown option set $1" >&2; exit 2 ;;
  esac
}

# what only the new engine has
new_flags() {
  case "$1" in
    smart) echo "--autocorrect 1 --keep-english 1" ;;
    *) echo "" ;;
  esac
}

LEGACY="$ROOT/engine/tests/legacy"
clang++ -std=gnu++17 -O1 -w -I"$LEGACY" "$ROOT/engine/tests/oracle.cpp" \
  "$LEGACY"/{Engine,Vietnamese,Macro,SmartSwitchKey,ConvertTool}.cpp -o "$OUT/oracle"
(cd "$ROOT/engine" && cargo build -q --release --example typer)
TYPER="$ROOT/engine/target/release/examples/typer"
rm -rf "$OUT/corpus" "$OUT"/*.unexpected "$OUT"/*.regressions
python3 "$ROOT/engine/tests/gen_corpus.py" "$OUT/corpus" "$ROOT/engine/tests/golden/syllables.tsv" >/dev/null
ALLOWED="$ROOT/engine/tests/allowed-regressions.tsv"

FAIL=0
for set in "${SETS[@]}"; do
  F=$(flags "$set")
  for corpus in "$OUT"/corpus/*.txt; do
    name="$set-$(basename "$corpus" .txt)"
    # shellcheck disable=SC2086
    "$OUT/oracle" $F < "$corpus" > "$OUT/$name.legacy"
    # shellcheck disable=SC2086
    "$TYPER" $F $(new_flags "$set") < "$corpus" > "$OUT/$name.new"
    paste "$OUT/$name.legacy" "$OUT/$name.new" | awk -F'\t' '$2 != $4 { print $1 "\t" $2 "\t" $4 }' > "$OUT/$name.diff"
    diffs=$(wc -l < "$OUT/$name.diff" | tr -d ' ')
    total=$(wc -l < "$corpus" | tr -d ' ')
    if [ -f "${corpus%.txt}.sets" ] && ! grep -qw "$set" "${corpus%.txt}.sets"; then
      continue
    fi
    case "$corpus" in
      */english*.txt)
        ol=$(awk -F'\t' '{ w = $1; sub(/ $/, "", w); o = $2; sub(/ $/, "", o); if (w != o) d++ } END { print d + 0 }' "$OUT/$name.legacy")
        nw=$(awk -F'\t' '{ w = $1; sub(/ $/, "", w); o = $2; sub(/ $/, "", o); if (w != o) d++ } END { print d + 0 }' "$OUT/$name.new")
        printf '%-28s %6s cases %5s differ | English words changed: legacy %5s  new %5s\n' "$name" "$total" "$diffs" "$ol" "$nw"
        [ "$nw" -le "$ol" ] || FAIL=1
        ;;
      *)
        if [ ! -f "${corpus%.txt}.expected" ]; then
          printf '%-28s %6s cases %5s differ (review %s)\n' "$name" "$total" "$diffs" "$OUT/$name.diff"
          continue
        fi
        # right = exactly the expected text; a regression = legacy right, new wrong
        paste "${corpus%.txt}.expected" "$OUT/$name.legacy" "$OUT/$name.new" | awk -F'\t' -v s="$set" '
          { n++; if ($4 == $2) ol++; if ($6 == $2) nw++;
            if ($6 != $2 && $4 == $2) print s "\t" $1 "\t" $2 "\t" $6 > "/dev/stderr" }
          END { printf "%d %d %d\n", n, ol, nw }' > "$OUT/$name.score" 2> "$OUT/$name.regressions"
        read -r n ol nw < "$OUT/$name.score"
        # allowed-regressions.tsv: set (or *)<TAB>keys (trailing space of the case ignored)
        # Keys are compared in lower case ("Aa" and "AA" are covered by "aa"), and a listed
        # word also covers sentences and edits that contain it as one of their words.
        awk -F'\t' 'FILENAME == ARGV[1] { if ($0 !~ /^#/ && NF >= 2) ok[$1 FS tolower($2)] = 1; next }
                     { n = split(tolower($2), w, /[ ,.;|<-]+/); allowed = 0
                       for (i = 1; i <= n; i++) if (w[i] != "" && ((($1 FS w[i]) in ok) || (("*" FS w[i]) in ok))) allowed = 1
                       if (!allowed) print }' \
          "$ALLOWED" "$OUT/$name.regressions" > "$OUT/$name.unexpected"
        bad=$(wc -l < "$OUT/$name.unexpected" | tr -d ' ')
        printf '%-28s %6s cases %5s differ | right: legacy %5s  new %5s | unlisted regressions %s\n' \
          "$name" "$total" "$diffs" "$ol" "$nw" "$bad"
        # oldtone: the expected text is in the modern style, so only regressions count
        [ "$set" = smart ] && continue
        if [ "$bad" != 0 ] || { [ "$set" != oldtone ] && [ "$nw" -lt "$ol" ]; }; then FAIL=1; fi
        ;;
    esac
  done
done
if [ "$FAIL" = 1 ]; then
  echo "FAILED — see $OUT/*.unexpected and the English counts above"
  head -n 8 "$OUT"/*.unexpected 2>/dev/null | head -60
  exit 1
fi
echo "OK"
