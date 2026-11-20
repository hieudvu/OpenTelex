#!/usr/bin/env bash
#
# Adapted from continuo-app/scripts/lib/signing-identity.sh.
#
# Picks the Developer ID Application identity that OpenTelex builds
# sign with, and prints its SHA-1.
#
# Signing by NAME stopped being safe the day a second certificate arrived. Apple
# retired the original Developer ID Sub-CA (every certificate it issued dies on
# 2027-02-01) and the replacement has the same common name, so with both in the
# login keychain `codesign --sign "Developer ID Application: Hieu Vu (…)"` is
# ambiguous. Worse, "Manage Certificates ▸ + ▸ Developer ID Application" in
# Xcode 27.0 issued its replacement from the OLD Sub-CA (2026-10-02: issuer OU
# "Apple Certification Authority", notAfter Feb 1 2027) — so "the newest one"
# is not automatically a good one either. This picks the identity that stays
# valid longest, refuses one that is about to lapse, and says so out loud when
# the winner is not from the G2 Sub-CA.
#
# Override: OPENTELEX_SIGN_IDENTITY=<40-hex SHA-1> signs with exactly that one.

OPENTELEX_SIGN_NAME="Developer ID Application: Hieu Vu (S5PPDYUJ5F)"

# Pure selection, for tests. stdin: "<sha1> <notBefore-epoch> <notAfter-epoch>"
# per line. $1 = now (epoch), $2 = minimum days of validity left.
# Prints the SHA-1 with the latest notAfter (ties: latest notBefore, i.e. the
# most recently issued). Fails when nothing is left or the best one expires
# within the minimum window.
signing_identity_pick() {
  local now="$1" min_days="$2"
  sort -k3,3nr -k2,2nr | awk -v now="$now" -v min="$min_days" '
    NR == 1 {
      if ($3 - now < min * 86400) {
        printf "!! signing identity %s expires in %d day(s) — under the %d-day minimum\n", \
          $1, int(($3 - now) / 86400), min > "/dev/stderr"
        bad = 1; exit
      }
      print $1; found = 1; exit
    }
    END { if (!found || bad) exit 1 }
  '
}

# Prints "<sha1> <notBefore-epoch> <notAfter-epoch> <G2|old>" for every VALID
# (find-identity -v) codesigning identity carrying $OPENTELEX_SIGN_NAME.
signing_identity_candidates() {
  local tmp hash pem nb na g2
  tmp="$(mktemp -d)" || return 1
  security find-certificate -a -Z -p -c "$OPENTELEX_SIGN_NAME" 2>/dev/null | awk -v dir="$tmp" '
    /^SHA-1 hash:/ { out = dir "/" $3 ".pem"; next }
    /^SHA-256 hash:/ { next }
    out != "" { print > out }
  '
  security find-identity -v -p codesigning 2>/dev/null \
    | awk -v name="\"$OPENTELEX_SIGN_NAME\"" 'index($0, name) { print $2 }' \
    | while read -r hash; do
        pem="$tmp/$hash.pem"
        [ -s "$pem" ] || continue
        # LibreSSL prints "Feb  1 22:12:15 2027 GMT"; %e takes the padded day.
        nb="$(date -j -u -f "%b %e %T %Y %Z" "$(openssl x509 -in "$pem" -noout -startdate | cut -d= -f2)" +%s)" || continue
        na="$(date -j -u -f "%b %e %T %Y %Z" "$(openssl x509 -in "$pem" -noout -enddate | cut -d= -f2)" +%s)" || continue
        if openssl x509 -in "$pem" -noout -issuer | grep -Eq 'OU ?= ?G2([/,]|$)'; then g2=G2; else g2=old; fi
        echo "$hash $nb $na $g2"
      done
  rm -rf "$tmp"
}

# Prints the SHA-1 to sign with. $1 = minimum days of validity left (default 7).
opentelex_signing_identity() {
  local min_days="${1:-7}" candidates picked
  if [ -n "${OPENTELEX_SIGN_IDENTITY:-}" ]; then
    printf '%s\n' "$OPENTELEX_SIGN_IDENTITY"
    return 0
  fi
  candidates="$(signing_identity_candidates)"
  if [ -z "$candidates" ]; then
    echo "!! no valid \"$OPENTELEX_SIGN_NAME\" identity in the keychain" >&2
    return 1
  fi
  picked="$(printf '%s\n' "$candidates" | cut -d' ' -f1-3 | signing_identity_pick "$(date +%s)" "$min_days")" || return 1
  if ! printf '%s\n' "$candidates" | grep -q "^$picked .* G2$"; then
    echo "!! warning: signing identity $picked was NOT issued by the G2 Developer ID Sub-CA;" >&2
    echo "!!          it stops working on 2027-02-01. Create a G2 one at developer.apple.com." >&2
  fi
  echo "==> Signing identity: $picked" >&2
  printf '%s\n' "$picked"
}
