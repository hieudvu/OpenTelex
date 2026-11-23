#!/usr/bin/env bash
#
# Cut a release from this Mac: build + notarize, appcast, tag, GitHub release.
# (CI does the same on a pushed v* tag — .github/workflows/release.yml. Use one or the other.)
#
# Usage: scripts/release.sh 3.0.1 [--notes notes.md]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
VERSION="${1:?usage: scripts/release.sh <version> [--notes file]}"; shift
NOTES=""
[ "${1:-}" = "--notes" ] && NOTES="${2:?}"

[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-beta\.[0-9]+)?$ ]] || { echo "!! bad version: $VERSION" >&2; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "!! working tree not clean" >&2; exit 1; }
git rev-parse "v$VERSION" >/dev/null 2>&1 && { echo "!! tag v$VERSION already exists" >&2; exit 1; }
command -v gh >/dev/null || { echo "!! gh not found" >&2; exit 1; }

# never a DevTools build (it logs keys)
DEVTOOLS=0 VERSION="$VERSION" scripts/build.sh
scripts/appcast.sh --version "$VERSION" ${NOTES:+--notes "$NOTES"}

# The commit must be on GitHub; `gh release create --target` then makes the tag and the
# release in one step, so the tag-triggered CI release sees an existing release and skips.
HEAD_SHA="$(git rev-parse HEAD)"
git branch -r --contains "$HEAD_SHA" | grep -q . || { echo "!! push $HEAD_SHA first" >&2; exit 1; }

EXTRA=(--generate-notes)
[ -n "$NOTES" ] && EXTRA=(--notes-file "$NOTES")
[[ "$VERSION" == *-beta* ]] && EXTRA+=(--prerelease)
gh release create "v$VERSION" --target "$HEAD_SHA" \
  "build/dist/OpenTelex-$VERSION.dmg" "build/dist/OpenTelex-$VERSION.dmg.sha256" \
  "build/dist/OpenTelex-$VERSION.dSYM.zip" build/dist/appcast.xml \
  --title "OpenTelex $VERSION" "${EXTRA[@]}"
git fetch --tags --quiet origin
echo "✅ released v$VERSION"
