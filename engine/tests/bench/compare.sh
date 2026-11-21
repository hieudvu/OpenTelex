#!/usr/bin/env bash
#
# Autocorrect benchmark: OpenTelex against Vikey on Vikey's own mixed Vietnamese/English text.
#
# usage: engine/tests/bench/compare.sh VIKEY_CHECKOUT [OPTIONS]
#   VIKEY_CHECKOUT  a clone of github.com/tonyminibot/Vikey (GPL-3.0; not part of this repo)
#   OPTIONS         OpenTelex options for examples/bench.rs (default: the app's defaults)
#
# Both engines type the same keys (prep.py: Vikey's typing model, with 0%, 3% and 10% of the
# Vietnamese words given one slip) and are scored on what the person meant (score.py).
# Vikey runs as its macOS app does (auto switch on, its defaults), through its own simulator;
# "vikey+touch" adds its iOS auto-correct (TouchModel) on each word, the best it has for slips.
set -euo pipefail
VIKEY="$(cd "$1" && pwd)"
OPTS="${2:-restore}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ENGINE="$(cd "$HERE/../.." && pwd)"
OUT="$ENGINE/../build/bench"
mkdir -p "$OUT"

E="$VIKEY/Engine"
clang++ -std=c++17 -O2 -w -DAS_TESTING -I"$E" -I"$E/platforms" -o "$OUT/vikey-sim" \
  "$VIKEY/Tools/autoswitch/sim/sim.cpp" "$E/Engine.cpp" "$E/Vietnamese.cpp" "$E/SmartSwitchKey.cpp"
clang++ -std=c++17 -O2 -w -I"$E" -I"$E/platforms" -o "$OUT/vikey-touch" "$HERE/vikey_touch.cpp" \
  "$E/Driver.cpp" "$E/TouchModel.cpp" "$E/Engine.cpp" "$E/Vietnamese.cpp" "$E/SmartSwitchKey.cpp"
(cd "$ENGINE" && cargo build -q --release --example bench)

printf '%-36s%10s%10s%10s%10s\n' "corpus, engine" words "vi clean" "vi slip" english
for corpus in chat_messages synthetic_val; do
  for typos in 0 0.03 0.1; do
    u="$OUT/$corpus-$typos.units"
    python3 -I "$HERE/prep.py" "$VIKEY/Tools/autoswitch/sim/corpus/$corpus.txt" --typos "$typos" > "$u"
    "$OUT/vikey-sim" "$u" --lazy --dump "$OUT/vikey.dump" > /dev/null
    python3 -I "$HERE/vikey_dump.py" "$OUT/vikey.dump" > "$OUT/$corpus-$typos.vikey"
    "$OUT/vikey-touch" "$u" > "$OUT/$corpus-$typos.vikey+touch"
    "$ENGINE/target/release/examples/bench" "$OPTS" < "$u" > "$OUT/$corpus-$typos.opentelex"
    for eng in vikey vikey+touch opentelex; do
      python3 -I "$HERE/score.py" "$u" "$OUT/$corpus-$typos.$eng" --row "$corpus $typos, $eng"
    done
  done
done
