#!/usr/bin/env bash
#
# make b: DEVTOOLS=1 scripts/build.sh (build with the key log, sign, notarize, staple, DMG), then make install, with one
# progress line on the terminal and everything else in a log (like continuo-app's make b).
#
#   build/logs/make-b-<date>-<time>.log   the whole run: xcodebuild, codesign, notarytool…
#   build/logs/make-b-latest.log          link to the last one
#
# A step that fails clears the bar and prints its last lines and the log's path.
# Not a terminal (CI, a pipe) or VERBOSE=1: the step lines only, the rest still in the log.
# On CI (CI set) everything is also printed, as before, and nothing is installed.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

LOGS="$ROOT/build/logs"
mkdir -p "$LOGS"
LOG="$LOGS/make-b-$(date +%Y%m%d-%H%M%S).log"
: >"$LOG"
ln -sf "$(basename "$LOG")" "$LOGS/make-b-latest.log"
# keep the last 20 runs
ls -1t "$LOGS"/make-b-2*.log 2>/dev/null | tail -n +21 | while IFS= read -r old; do rm -f "$old"; done

BAR=0
[ -t 2 ] && [ "${VERBOSE:-0}" != 1 ] && [ -z "${CI:-}" ] && BAR=1
START=$SECONDS

elapsed() {
  local s=$(( SECONDS - START ))
  if [ "$s" -ge 60 ]; then printf '%dm %02ds' $(( s / 60 )) $(( s % 60 )); else printf '%ds' "$s"; fi
}

# Where each step of build.sh starts and the next one begins (percent), and how long it
# usually takes (seconds), so a long step still moves.
step_of() {
  case "$1" in
    *"Generating Xcode project"*) echo "1 3 5 Generating the project" ;;
    *"Building Release"*)         echo "3 50 90 Building" ;;
    *"Signing nested code"*)      echo "50 54 10 Signing Sparkle" ;;
    *"Signing OpenTelex.app"*)    echo "54 58 10 Signing the app" ;;
    *"Notarizing"*)               echo "58 90 150 Notarizing with Apple" ;;
    *"Creating DMG"*)             echo "90 95 15 Making the DMG" ;;
    *"Installing"*)               echo "95 99 5 Installing in /Applications" ;;
    *) return 1 ;;
  esac
}

draw() { # pct label
  local pct="$1" label="$2" width=30 filled bar
  filled=$(( pct * width / 100 ))
  bar="$(printf '%*s' "$filled" '' | tr ' ' '=')$(printf '%*s' $(( width - filled )) '' | tr ' ' '-')"
  local cols="${COLUMNS:-$(tput cols 2>/dev/null || echo 80)}" max
  max=$(( cols - 50 )); [ "$max" -lt 12 ] && max=12
  [ "${#label}" -gt "$max" ] && label="${label:0:$((max - 1))}…"
  printf '\r\033[K[%s] %3d%%  %s  (%s)' "$bar" "$pct" "$label" "$(elapsed)" >&2
}

run() { # the whole pipeline, output to the log only
  # a DevTools build (key log in ~/Library/Logs/OpenTelex), like continuo's make b; CI never
  if [ -z "${CI:-}" ]; then DEVTOOLS=1 scripts/build.sh || return $?; else scripts/build.sh || return $?; fi
  if [ -z "${CI:-}" ]; then
    echo "==> Installing in /Applications…"
    make --no-print-directory install || return $?
  fi
}

if [ -n "${CI:-}" ]; then
  run 2>&1 | tee -a "$LOG"
  exit "${PIPESTATUS[0]}"
fi

run >>"$LOG" 2>&1 &
PID=$!
[ "$BAR" = 1 ] && { tput civis >&2 2>/dev/null || true; trap 'tput cnorm >&2 2>/dev/null || true' EXIT; echo "OpenTelex release build — log: ${LOG#"$ROOT/"}" >&2; }

seen=0 from=0 to=1 expect=5 label="Starting" since=$SECONDS
while kill -0 "$PID" 2>/dev/null; do
  # new step lines in the log
  lines="$(wc -l <"$LOG" | tr -d ' ')"
  if [ "$lines" -gt "$seen" ]; then
    while IFS= read -r line; do
      case "$line" in
        "==> "*)
          if s="$(step_of "$line")"; then
            read -r from to expect label <<<"$s"
            since=$SECONDS
          fi
          [ "$BAR" = 1 ] || echo "$line"
          ;;
      esac
    done < <(sed -n "$((seen + 1)),${lines}p" "$LOG")
    seen=$lines
  fi
  if [ "$BAR" = 1 ]; then
    # within a step: towards its end over its usual time, never past it
    t=$(( SECONDS - since ))
    pct=$(( from + (to - from) * t / expect ))
    [ "$pct" -ge "$to" ] && pct=$(( to - 1 ))
    [ "$pct" -lt "$from" ] && pct=$from
    status="${label}…"
    case "$label" in
      Notarizing*) apple="$(grep -o 'Current status: [A-Za-z ]*' "$LOG" | tail -1 | sed 's/Current status: //')"
                   [ -n "$apple" ] && status="${label}… ($apple)" ;;
    esac
    draw "$pct" "$status"
  fi
  sleep 0.3
done
wait "$PID"
rc=$?

[ "$BAR" = 1 ] && printf '\r\033[K' >&2
if [ "$rc" -ne 0 ]; then
  echo "✗ make b failed during: ${label} (exit $rc), after $(elapsed)" >&2
  echo "── last lines ──────────────────────────────────────────" >&2
  tail -40 "$LOG" >&2
  echo "────────────────────────────────────────────────────────" >&2
  echo "full log: ${LOG#"$ROOT/"}  (also build/logs/make-b-latest.log)" >&2
  exit "$rc"
fi
[ "$BAR" = 1 ] && { draw 100 "Done"; printf '\n' >&2; }
grep -E '^✅' "$LOG"
echo "in $(elapsed) — log: ${LOG#"$ROOT/"}"
