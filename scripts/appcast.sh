#!/usr/bin/env bash
#
# Generate the Sparkle appcast for build/dist/OpenTelex-<VERSION>.dmg.
#
# The app reads SUFeedURL = https://github.com/hieudvu/OpenTelex/releases/latest/download/appcast.xml,
# so every GitHub release carries its own appcast.xml next to the DMG, and the
# enclosure URL points at that release's download.
#
# Usage: scripts/appcast.sh --version 3.0.1 [--notes path/to/notes.md]
#
# Key: SPARKLE_PRIVATE_KEY (CI secret; export locally with
#   generate_keys --account opentelex -x <file>), otherwise the login keychain
#   item created by `generate_keys --account opentelex`.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
REPO="${REPO:-hieudvu/OpenTelex}"
VERSION=""
NOTES=""
while [ $# -gt 0 ]; do
  case "$1" in
    --version) VERSION="${2:?}"; shift 2 ;;
    --notes) NOTES="${2:?}"; shift 2 ;;
    -h|--help) awk 'NR>1 && !/^#/ {exit} NR>1' "$0"; exit 0 ;;
    *) echo "!! unknown argument: $1" >&2; exit 1 ;;
  esac
done
[ -n "$VERSION" ] || { echo "!! --version is required" >&2; exit 1; }

DMG="build/dist/OpenTelex-$VERSION.dmg"
[ -f "$DMG" ] || { echo "!! $DMG missing — run scripts/build.sh first" >&2; exit 1; }

GENERATE_APPCAST="$(find build/release/SourcePackages build/dev/SourcePackages \
  -name generate_appcast -type f 2>/dev/null | head -1 || true)"
[ -n "$GENERATE_APPCAST" ] || { echo "!! generate_appcast not found — build once so SPM resolves Sparkle" >&2; exit 1; }

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
cp "$DMG" "$STAGE/"
# generate_appcast picks up release notes named like the archive.
[ -n "$NOTES" ] && cp "$NOTES" "$STAGE/OpenTelex-$VERSION.${NOTES##*.}"

ARGS=(--download-url-prefix "https://github.com/$REPO/releases/download/v$VERSION/"
      --link "https://github.com/$REPO"
      --embed-release-notes
      -o "$STAGE/appcast.xml")
if [ -n "${SPARKLE_PRIVATE_KEY:-}" ]; then
  printf '%s' "$SPARKLE_PRIVATE_KEY" | "$GENERATE_APPCAST" --ed-key-file - "${ARGS[@]}" "$STAGE"
else
  "$GENERATE_APPCAST" --account opentelex "${ARGS[@]}" "$STAGE"
fi

grep -q 'sparkle:edSignature' "$STAGE/appcast.xml" || { echo "!! appcast is not signed" >&2; exit 1; }
cp "$STAGE/appcast.xml" build/dist/appcast.xml
echo "✅ build/dist/appcast.xml"
