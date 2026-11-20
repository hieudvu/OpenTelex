#!/usr/bin/env bash
#
# Build OpenTelex app icons for macOS 15 (legacy) and macOS 26/27 (Liquid Glass).
# Same scheme as continuo/scripts/build-app-icons.sh:
#
#   * macOS 26+ : assets/app-icon/OpenTelex.icon (layered Icon Composer bundle:
#                 ivory gradient fill, "o" layer, glass "hat" layer). The system owns
#                 the shape, glass, specular, dark / tinted / clear appearances.
#                 Compiled by actool into Assets.car  -> Info.plist CFBundleIconName = AppIcon
#   * macOS 15  : the system does not mask or glass icons, so we ship a pre-baked
#                 squircle with transparent corners (assets/app-icon/legacy.svg).
#                 -> OpenTelexLegacy.icns            -> Info.plist CFBundleIconFile = OpenTelexLegacy
#
# The menu-bar template images (MenuBarVi / MenuBarEn) are compiled into the same Assets.car.
#
# Outputs go to assets/app-icon/build/ and are committed, so CI does not need a browser.
#
# Usage: scripts/build-app-icons.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/assets/app-icon"
OUT="$SRC/build"
ACTOOL="${ACTOOL:-$(xcrun --find actool)}"
MIN_MACOS="${MIN_MACOS:-15.0}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$OUT"

# --- Render legacy.svg to a 1024 PNG with real alpha --------------------------------
# qlmanage paints a white background, so use a headless Chromium (Chrome or Edge).
BROWSER="${BROWSER:-}"
if [[ -z "$BROWSER" ]]; then
  for b in "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" \
           "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge" \
           "/Applications/Chromium.app/Contents/MacOS/Chromium"; do
    [[ -x "$b" ]] && BROWSER="$b" && break
  done
fi
[[ -n "$BROWSER" ]] || { echo "error: need Chrome/Edge/Chromium for SVG rendering (set BROWSER=)" >&2; exit 1; }

printf '<html><body style="margin:0;background:transparent"><img src="file://%s" width="1024" height="1024" style="display:block"></body></html>' \
  "$SRC/legacy.svg" > "$TMP/legacy.html"
"$BROWSER" --headless=new --disable-gpu --hide-scrollbars --allow-file-access-from-files \
  --default-background-color=00000000 --force-device-scale-factor=1 --window-size=1024,1024 \
  --screenshot="$TMP/legacy.png" "file://$TMP/legacy.html" >/dev/null 2>&1
[[ -f "$TMP/legacy.png" ]] || { echo "error: browser did not render legacy.png" >&2; exit 1; }

python3 - "$TMP/legacy.png" <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGBA")
assert im.size == (1024, 1024), im.size
corners = [im.getpixel(p)[3] for p in [(2, 2), (1021, 2), (2, 1021), (1021, 1021)]]
assert max(corners) <= 4, f"legacy corners not transparent: {corners}"
assert im.getpixel((512, 160))[3] >= 250, "legacy body not opaque"
im.save(sys.argv[1])
print("ok: legacy 1024 render, transparent corners, opaque body")
PY

# --- OpenTelexLegacy.icns ------------------------------------------------------------
ICONSET="$TMP/OpenTelexLegacy.iconset"
mkdir -p "$ICONSET"
while read -r name size; do
  sips -z "$size" "$size" "$TMP/legacy.png" --out "$ICONSET/$name" >/dev/null
done <<'EOF'
icon_16x16.png 16
icon_16x16@2x.png 32
icon_32x32.png 32
icon_32x32@2x.png 64
icon_128x128.png 128
icon_128x128@2x.png 256
icon_256x256.png 256
icon_256x256@2x.png 512
icon_512x512.png 512
icon_512x512@2x.png 1024
EOF
iconutil -c icns "$ICONSET" -o "$OUT/OpenTelexLegacy.icns"
echo "ok: $OUT/OpenTelexLegacy.icns"

# --- Assets.car: .icon (Liquid Glass) + menu-bar templates ---------------------------
mkdir -p "$TMP/car"
"$ACTOOL" "$SRC/Assets.xcassets" "$SRC/OpenTelex.icon" \
  --compile "$TMP/car" \
  --platform macosx \
  --minimum-deployment-target "$MIN_MACOS" \
  --app-icon OpenTelex \
  --include-all-app-icons \
  --output-partial-info-plist "$TMP/partial.plist" \
  --errors --warnings --notices > "$TMP/actool.plist"
if /usr/libexec/PlistBuddy -c "Print :com.apple.actool.errors" "$TMP/actool.plist" >/dev/null 2>&1; then
  cat "$TMP/actool.plist" >&2; echo "error: actool failed" >&2; exit 1
fi
/usr/libexec/PlistBuddy -c "Print :com.apple.actool.warnings" "$TMP/actool.plist" 2>/dev/null && echo "(actool warnings above)" || true
cp "$TMP/car/Assets.car" "$OUT/Assets.car"
[[ -f "$TMP/car/OpenTelex.icns" ]] && cp "$TMP/car/OpenTelex.icns" "$OUT/OpenTelex-actool.icns" || true
cp "$TMP/partial.plist" "$OUT/partial-info.plist"
echo "ok: $OUT/Assets.car"

cat <<EOF
==> Done. In the app target:
    - add assets/app-icon/build/Assets.car and OpenTelexLegacy.icns to Copy Bundle Resources
      (or add OpenTelex.icon + Assets.xcassets directly and let Xcode compile them)
    - Info.plist: CFBundleIconName = OpenTelex, CFBundleIconFile = OpenTelexLegacy
    - LSMinimumSystemVersion = $MIN_MACOS
EOF
