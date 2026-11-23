#!/usr/bin/env bash
#
# Build OpenTelex.app (Apple Silicon only, Release), sign it with Developer ID, notarize,
# staple and wrap it in a DMG. Flow adapted from continuo-app/scripts/build-one-arch.sh.
#
# Usage:
#   scripts/build.sh                    # sign + notarize + staple + DMG  (make b)
#   scripts/build.sh --unsigned         # compile check only, no app is packaged (CI on pull requests)
#
# Every packaged build is notarized. There is deliberately no "sign but skip notarization" mode.
#
# Env:
#   VERSION        marketing version (default: MARKETING_VERSION in macos/project.yml)
#   BUILD_NUMBER   CFBundleVersion   (default: git commit count, monotonic on master;
#                  Sparkle compares this, so it must only go up)
#   NOTARY_PROFILE notarytool keychain profile (default: continuo-notary — same team; or create one with
#                  xcrun notarytool store-credentials <name> --apple-id … --team-id S5PPDYUJ5F)
#   OPENTELEX_SIGN_IDENTITY  40-hex SHA-1 to sign with (default: picked by scripts/lib/signing-identity.sh)
#   DEVTOOLS=1     a DevTools build (make b): the key log is compiled in (macos/OpenTelex/KeyLog.h)
#                  and the DMG is OpenTelex-<VERSION>-devtools.dmg. Never shipped: release.sh and
#                  appcast.sh refuse it, CI never sets it.
#
# Output: build/dist/OpenTelex-<VERSION>.dmg (+ .sha256), build/dist/OpenTelex-<VERSION>.dSYM.zip
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

SIGN=1
while [ $# -gt 0 ]; do
  case "$1" in
    --unsigned) SIGN=0; shift ;;
    -h|--help) awk 'NR>1 && !/^#/ {exit} NR>1' "$0"; exit 0 ;;
    *) echo "!! unknown argument: $1" >&2; exit 1 ;;
  esac
done

VERSION="${VERSION:-$(awk -F'"' '/MARKETING_VERSION:/ {print $2; exit}' macos/project.yml)}"
BUILD_NUMBER="${BUILD_NUMBER:-$(git rev-list --count HEAD)}"
NOTARY_PROFILE="${NOTARY_PROFILE:-continuo-notary}"
DEVTOOLS="${DEVTOOLS:-0}"
DEVTOOLS_FLAGS=()
if [ "$DEVTOOLS" = 1 ]; then
  DEVTOOLS_FLAGS=(GCC_PREPROCESSOR_DEFINITIONS='$(inherited) OPENTELEX_DEVTOOLS=1'
                  SWIFT_ACTIVE_COMPILATION_CONDITIONS='$(inherited) OPENTELEX_DEVTOOLS')
fi
DERIVED="$ROOT/build/release"
DIST="$ROOT/build/dist"
APP="$DERIVED/Build/Products/Release/OpenTelex.app"
ENTITLEMENTS="$ROOT/macos/OpenTelex/OpenTelex.entitlements"
[ -n "$VERSION" ] || { echo "!! cannot determine VERSION" >&2; exit 1; }
mkdir -p "$DIST"

# One build at a time: two runs share build/release, and the second one's
# rm + rebuild pulls the app out from under the first one's notarize/staple
# (stapler then fails with "OpenTelex.app does not exist", exit 66).
LOCK="$ROOT/build/.build.lock"
if ! mkdir "$LOCK" 2>/dev/null; then
  OTHER="$(cat "$LOCK/pid" 2>/dev/null || true)"
  if [ -n "$OTHER" ] && ps -p "$OTHER" >/dev/null 2>&1; then
    echo "!! another scripts/build.sh is running (pid $OTHER) — wait for it to finish" >&2; exit 1
  fi
  rm -rf "$LOCK"; mkdir "$LOCK"   # stale lock from a killed run
fi
echo $$ > "$LOCK/pid"
trap 'rm -rf "$LOCK"' EXIT

command -v xcodegen >/dev/null || { echo "!! xcodegen not found (brew install xcodegen)" >&2; exit 1; }

echo "==> OpenTelex $VERSION ($BUILD_NUMBER)$([ "$DEVTOOLS" = 1 ] && echo ' — DevTools build (key log), not for release')"
echo "==> Generating Xcode project…"
xcodegen generate --spec macos/project.yml --quiet

echo "==> Building Release (arm64)…"
rm -rf "$DERIVED/Build/Products/Release/OpenTelex.app"
# Signing is done below, inside-out, never by xcodebuild (same as continuo).
xcodebuild -project macos/OpenTelex.xcodeproj -scheme OpenTelex -configuration Release \
  -derivedDataPath "$DERIVED" \
  ARCHS="arm64" ONLY_ACTIVE_ARCH=NO \
  MARKETING_VERSION="$VERSION" CURRENT_PROJECT_VERSION="$BUILD_NUMBER" \
  CODE_SIGNING_ALLOWED=NO ${DEVTOOLS_FLAGS[@]+"${DEVTOOLS_FLAGS[@]}"} \
  build > "$DIST/xcodebuild.log" 2>&1 || { tail -60 "$DIST/xcodebuild.log"; echo "!! xcodebuild failed" >&2; exit 1; }
[ -d "$APP" ] || { echo "!! $APP not produced" >&2; exit 1; }
lipo -archs "$APP/Contents/MacOS/OpenTelex"
# the key log is in a DevTools build and in no other
if [ "$DEVTOOLS" = 1 ]; then
  grep -q "DevTools key log" "$APP/Contents/MacOS/OpenTelex" || { echo "!! DevTools build without the key log" >&2; exit 1; }
else
  ! grep -q "DevTools key log" "$APP/Contents/MacOS/OpenTelex" || { echo "!! key log compiled into a release build" >&2; exit 1; }
fi

DSYM="$DERIVED/Build/Products/Release/OpenTelex.app.dSYM"
if [ -d "$DSYM" ]; then
  rm -f "$DIST/OpenTelex-$VERSION.dSYM.zip"
  ditto -c -k --keepParent "$DSYM" "$DIST/OpenTelex-$VERSION.dSYM.zip"
fi

if [ "$SIGN" = 0 ]; then
  echo "✅ unsigned build → $APP"
  exit 0
fi

source "$ROOT/scripts/lib/signing-identity.sh"
IDENTITY="$(opentelex_signing_identity 7)"

# A file that is the main executable of a bundle is signed through its bundle root.
is_bundle_main_executable() {
  local item="$1" base dir bundle_dir bundle_name
  base="$(basename "$item")"
  case "$item" in
    */Contents/MacOS/*)
      bundle_dir="$(dirname "$(dirname "$(dirname "$item")")")"
      bundle_name="$(basename "$bundle_dir")"
      case "$bundle_name" in *.app|*.xpc) [ "$base" = "${bundle_name%.*}" ] && return 0 ;; esac ;;
  esac
  dir="$(dirname "$item")"
  case "$dir" in
    */Versions/*)
      bundle_dir="$(dirname "$(dirname "$dir")")"
      bundle_name="$(basename "$bundle_dir")"
      case "$bundle_name" in *.framework) [ "$base" = "${bundle_name%.framework}" ] && return 0 ;; esac ;;
  esac
  return 1
}

[ -d "$APP/Contents/Frameworks/Sparkle.framework" ] || {
  echo "!! Sparkle.framework missing from the app — this build would have no updater" >&2; exit 1; }

echo "==> Signing nested code (inside-out)…"
# Pass 1: loose executables (e.g. Sparkle.framework/Versions/B/Autoupdate).
find "$APP/Contents/Frameworks" -depth -type f -perm -u+x -print0 \
  | while IFS= read -r -d '' item; do
      is_bundle_main_executable "$item" && continue
      echo "    $(basename "$item")"
      codesign --force --options runtime --timestamp --sign "$IDENTITY" "$item"
    done
# Pass 2: bundles, deepest first; symlinked compatibility paths skipped.
find "$APP/Contents/Frameworks" -depth \
     \( -name "*.framework" -o -name "*.app" -o -name "*.xpc" -o -name "*.dylib" \) \
     ! -type l -print0 \
  | while IFS= read -r -d '' item; do
      echo "    ${item#"$APP/"}"
      codesign --force --options runtime --timestamp --sign "$IDENTITY" "$item"
    done

echo "==> Signing OpenTelex.app (Developer ID, hardened runtime, timestamp)…"
codesign --force --options runtime --timestamp \
  --sign "$IDENTITY" --entitlements "$ENTITLEMENTS" "$APP"
codesign --verify --strict --deep --verbose=2 "$APP"

echo "==> Notarizing (profile: $NOTARY_PROFILE)…"
ZIP="$DERIVED/OpenTelex-notarize.zip"
LOG="$DERIVED/notary.log"
rm -f "$ZIP"
# notarytool takes a zip/dmg/pkg, never a bare .app
ditto -c -k --norsrc --noextattr --keepParent "$APP" "$ZIP"
xcrun notarytool submit "$ZIP" --keychain-profile "$NOTARY_PROFILE" --wait 2>&1 | tee "$LOG"
if ! grep -q "status: Accepted" "$LOG"; then
  SUBID="$(grep -m1 "  id:" "$LOG" | awk '{print $2}')"
  [ -n "${SUBID:-}" ] && xcrun notarytool log "$SUBID" --keychain-profile "$NOTARY_PROFILE" || true
  echo "!! notarization failed" >&2; exit 1
fi
rm -f "$ZIP"
# The ticket can take a minute to reach Apple's CDN after "Accepted"
# (stapler: CloudKit "Record not found"), so retry before giving up.
for try in 1 2 3 4 5 6 7 8 9 10; do
  xcrun stapler staple "$APP" > "$DERIVED/staple.log" 2>&1 && break
  [ "$try" = 10 ] && { cat "$DERIVED/staple.log"; echo "!! stapling failed" >&2; exit 1; }
  echo "    ticket not available yet, retrying in 20s ($try/10)…"
  sleep 20
done
xcrun stapler validate "$APP"
SPCTL_OUT="$(spctl -a -vvv -t exec "$APP" 2>&1)" && SPCTL_STATUS=0 || SPCTL_STATUS=$?
echo "$SPCTL_OUT"
if [ "$SPCTL_STATUS" -ne 0 ] || ! grep -q ': accepted' <<<"$SPCTL_OUT"; then
  echo "!! Gatekeeper rejects the stapled app" >&2; exit 1
fi

echo "==> Creating DMG…"
DMG="$DIST/OpenTelex-$VERSION$([ "$DEVTOOLS" = 1 ] && echo -devtools).dmg"
STAGE="$DERIVED/dmg-stage"
rm -rf "$STAGE" "$DMG"
mkdir -p "$STAGE"
ditto "$APP" "$STAGE/OpenTelex.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "OpenTelex" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
rm -rf "$STAGE"
codesign --force --timestamp --sign "$IDENTITY" "$DMG"
shasum -a 256 "$DMG" | awk '{print $1}' > "$DMG.sha256"

echo "✅ notarized + stapled → $DMG"
