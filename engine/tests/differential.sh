#!/usr/bin/env bash
#
# Differential test: the Rust engine against the legacy C++ engine (oracle).
#
# The legacy engine is a reference, not the truth (it accepts rhymes that do
# not exist, puts tones on the wrong vowel of "oao", …), so this does not ask
# for identical output. It fails when the new engine
#   1. types fewer real syllables right than the legacy one, or types one wrong
#      that the legacy one gets right and that is not listed in allowed-regressions.tsv;
#   2. changes more English words than the legacy one;
#   3. the app's bridge (EngineBridge.cpp + the static library) types anything
#      differently from the engine itself.
# Every difference is still written to build/differential/<set>-<corpus>.diff for review.
#
# Usage: engine/tests/differential.sh [option-set …]
#   option sets: default telex simple2 nospell oldtone restore quick
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="$ROOT/build/differential"
mkdir -p "$OUT"
SETS=("$@")
[ ${#SETS[@]} -gt 0 ] || SETS=(default telex simple2 nospell oldtone restore quick)

flags() {
  case "$1" in
    default) echo "--type simple1" ;;
    telex)   echo "--type telex" ;;
    simple2) echo "--type simple2" ;;
    nospell) echo "--type simple1 --spelling 0" ;;
    oldtone) echo "--type simple1 --modern 0" ;;
    restore) echo "--type simple1 --restore 1" ;;
    quick)   echo "--type telex --quick-telex 1 --quick-start 1 --quick-end 1" ;;
    *) echo "unknown option set $1" >&2; exit 2 ;;
  esac
}

clang++ -std=gnu++17 -O1 -w -I"$ROOT/legacy-engine" "$ROOT/engine/oracle/oracle.cpp" \
  "$ROOT"/legacy-engine/{Engine,Vietnamese,Macro,SmartSwitchKey,ConvertTool}.cpp -o "$OUT/oracle"
(cd "$ROOT/engine" && cargo build -q --release --example typer --lib)
# The same harness linked with the app's bridge (macos/OpenTelex/EngineBridge.cpp) and the
# Rust library: it must type exactly what the typer types, or the app is not the engine we test.
clang++ -std=gnu++17 -O1 -w -I"$ROOT/legacy-engine" -I"$ROOT/engine/include" "$ROOT/engine/oracle/oracle.cpp" \
  "$ROOT/macos/OpenTelex/EngineBridge.cpp" "$ROOT"/legacy-engine/{Vietnamese,Macro,SmartSwitchKey,ConvertTool}.cpp \
  "$ROOT/engine/target/release/libopentelex_engine.a" -o "$OUT/bridge"
TYPER="$ROOT/engine/target/release/examples/typer"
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
    "$TYPER" $F < "$corpus" > "$OUT/$name.new"
    # shellcheck disable=SC2086
    if ! "$OUT/bridge" $F < "$corpus" | cmp -s - "$OUT/$name.new"; then
      echo "$name: the app bridge types differently from the engine" >&2; FAIL=1
    fi
    paste "$OUT/$name.legacy" "$OUT/$name.new" | awk -F'\t' '$2 != $4 { print $1 "\t" $2 "\t" $4 }' > "$OUT/$name.diff"
    diffs=$(wc -l < "$OUT/$name.diff" | tr -d ' ')
    total=$(wc -l < "$corpus" | tr -d ' ')
    case "$corpus" in
      */syllables.txt)
        # oldtone: the golden list is in the modern style, so only compare where both styles agree
        paste "$OUT/corpus/syllables.expected" "$OUT/$name.legacy" "$OUT/$name.new" | awk -F'\t' -v s="$set" '
          { n++; if ($4 == $2) ol++; if ($6 == $2) nw++;
            if ($6 != $2 && $4 == $2) print s "\t" $1 "\t" $2 "\t" $6 > "/dev/stderr" }
          END { printf "%d %d %d\n", n, ol, nw }' > "$OUT/$name.score" 2> "$OUT/$name.regressions"
        read -r n ol nw < "$OUT/$name.score"
        awk -F'\t' 'FILENAME == ARGV[1] { if ($0 !~ /^#/) ok[$1 FS $2] = 1; next } !(($1 FS $2) in ok)' \
          "$ALLOWED" "$OUT/$name.regressions" > "$OUT/$name.unexpected"
        bad=$(wc -l < "$OUT/$name.unexpected" | tr -d ' ')
        printf '%-26s %6s cases %5s differ | real syllables right: legacy %5s  new %5s | unlisted regressions %s\n' \
          "$name" "$total" "$diffs" "$ol" "$nw" "$bad"
        if [ "$set" != oldtone ] && { [ "$nw" -lt "$ol" ] || [ "$bad" != 0 ]; }; then FAIL=1; fi
        ;;
      */english*.txt)
        ol=$(awk -F'\t' '{ w = $1; sub(/ $/, "", w); o = $2; sub(/ $/, "", o); if (w != o) d++ } END { print d + 0 }' "$OUT/$name.legacy")
        nw=$(awk -F'\t' '{ w = $1; sub(/ $/, "", w); o = $2; sub(/ $/, "", o); if (w != o) d++ } END { print d + 0 }' "$OUT/$name.new")
        printf '%-26s %6s cases %5s differ | English words changed: legacy %5s  new %5s\n' "$name" "$total" "$diffs" "$ol" "$nw"
        [ "$nw" -le "$ol" ] || FAIL=1
        ;;
      *)
        printf '%-26s %6s cases %5s differ (review %s)\n' "$name" "$total" "$diffs" "$OUT/$name.diff"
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
