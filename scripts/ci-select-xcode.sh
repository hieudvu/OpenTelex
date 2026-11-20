#!/usr/bin/env bash
#
# Print the DEVELOPER_DIR of the newest Xcode installed on a CI runner.
#
# Usage:  DEVELOPER_DIR="$(./scripts/ci-select-xcode.sh)"
#         ./scripts/ci-select-xcode.sh --applications /some/dir   # tests
#
# The runner image defaults to an old Xcode; OpenTelex needs a macOS 26 SDK
# (Liquid Glass icon in Assets.car, SMAppService). Picks the newest installed.
# Copied from continuo-app/scripts/ci-select-xcode.sh.
set -euo pipefail

APPLICATIONS="/Applications"
while [ $# -gt 0 ]; do
  case "$1" in
    --applications) APPLICATIONS="${2:?}"; shift 2 ;;
    -h|--help) awk 'NR>1 && !/^#/ {exit} NR>1' "$0"; exit 0 ;;
    *) echo "!! unknown argument: $1" >&2; exit 1 ;;
  esac
done

# Only `Xcode_<version>.app`. A bare `Xcode.app` is the symlink to whichever
# version the image chose as its default — the one this script exists to get
# away from — and its name carries no version to compare, so it is skipped
# rather than guessed at.
#
# `sort -V`, not `sort`: lexically 26.3 sorts after 26.10, so a plain sort would
# quietly pick an older Xcode as soon as the image gains a double-digit minor.
NEWEST="$(
  for app in "$APPLICATIONS"/Xcode_*.app; do
    [ -d "$app/Contents/Developer" ] || continue
    printf '%s\n' "${app##*/Xcode_}|$app"
  done | sed 's/\.app|/|/' | sort -V -t'|' -k1,1 | tail -1 | cut -d'|' -f2-
)"

[ -n "$NEWEST" ] || {
  echo "!! no Xcode_<version>.app with a Contents/Developer under $APPLICATIONS" >&2
  exit 1
}

printf '%s\n' "$NEWEST/Contents/Developer"
