#!/usr/bin/env bash
#
# Build the Rust engine as a static library for the archs Xcode is building
# and put one (universal) libopentelex_engine.a in OUTDIR.
# Run by the Xcode "Rust engine" pre-build phase; also usable by hand:
#   ARCHS="arm64 x86_64" scripts/build-engine.sh build/engine
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:?usage: build-engine.sh OUTDIR}"
# Xcode runs scripts with a minimal PATH
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-15.0}"
ARCHS="${ARCHS:-$(uname -m)}"

command -v cargo >/dev/null || { echo "error: cargo not found — install Rust (brew install rustup && rustup-init)" >&2; exit 1; }

libs=()
for arch in $ARCHS; do
  case "$arch" in
    arm64) triple=aarch64-apple-darwin ;;
    x86_64) triple=x86_64-apple-darwin ;;
    *) echo "error: no Rust target for arch $arch" >&2; exit 1 ;;
  esac
  if [ ! -d "$(rustc --print sysroot)/lib/rustlib/$triple/lib" ]; then
    if command -v rustup >/dev/null; then
      rustup target add "$triple"
    else
      echo "error: the Rust standard library for $triple is not installed." >&2
      echo "       Homebrew's rust only has the host target; use rustup instead:" >&2
      echo "       brew uninstall rust; brew install rustup; rustup-init -y; rustup target add $triple" >&2
      exit 1
    fi
  fi
  cargo build --quiet --release --lib --target "$triple" --manifest-path "$ROOT/engine/Cargo.toml"
  libs+=("$ROOT/engine/target/$triple/release/libopentelex_engine.a")
done

mkdir -p "$OUT"
if [ ${#libs[@]} -eq 1 ]; then
  cp -f "${libs[0]}" "$OUT/libopentelex_engine.a"
else
  lipo -create "${libs[@]}" -output "$OUT/libopentelex_engine.a"
fi
