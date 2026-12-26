#!/usr/bin/env bash
# Notarize and staple the signed macOS DMG, on a host whose default route is a
# slow VPN tunnel.
#
#   scripts/notarize-macos.sh                 # latest DMG in target/release/bundle/dmg
#   scripts/notarize-macos.sh <path.dmg>      # one specific DMG
#   scripts/notarize-macos.sh --check         # preflight only, nothing uploaded
#
# Why this is not plain `xcrun notarytool`: on 2026-12-26 this ISP blocks
# appstoreconnect.apple.com on the Wi-Fi path, and the VPN path carries the
# 44 MB upload at ~25 KB/s with packet loss, so notarytool aborted four times
# with `HTTPClientError.deadlineExceeded`.
#
# The working split, measured on this host:
#   - the ASC API call goes through the VPN (Wi-Fi cannot reach it at all),
#   - the S3 upload goes over Wi-Fi (3 MB/s, while the VPN managed 25 KB/s).
#
# `scripts/notary-relay.py` is a local CONNECT proxy that applies exactly that
# split. `asc` is a Go binary, so it honours HTTPS_PROXY; `notarytool` does not.
#
# Credentials: read by `asc` from ~/.blitz/asc-agent/config.json.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DMG_DIR="$ROOT/target/release/bundle/dmg"
PORT="${NOTARY_RELAY_PORT:-8899}"

CHECK_ONLY=0
DMG=""
for arg in "$@"; do
  case "$arg" in
    --check) CHECK_ONLY=1 ;;
    -h|--help) sed -n '2,25p' "$0"; exit 0 ;;
    *) DMG="$arg" ;;
  esac
done

if [ -z "$DMG" ]; then
  DMG="$(ls -t "$DMG_DIR"/Teletype_*.dmg 2>/dev/null | head -1 || true)"
fi
if [ -z "$DMG" ] || [ ! -f "$DMG" ]; then
  echo "FAIL: no DMG found. Build one first, or pass a path." >&2
  exit 1
fi

echo "DMG:    $DMG"
echo "SHA256: $(shasum -a 256 "$DMG" | awk '{print $1}')"
echo "SIZE:   $(stat -f %z "$DMG") bytes"

echo
echo "--- signature ---"
codesign -dv --verbose=2 "$DMG" 2>&1 | egrep "Identifier|Authority|Timestamp|TeamIdentifier" || true

# Every Mach-O inside the app must carry Developer ID, hardened runtime and a
# secure timestamp. A linker-signed helper (llama-server was one) fails
# notarization with "not signed with a valid Developer ID certificate".
APP="$ROOT/target/release/bundle/macos/Teletype.app"
if [ -d "$APP" ]; then
  echo
  echo "--- nested binaries ---"
  BAD=0
  while IFS= read -r f; do
    case "$(file -b "$f")" in
      *Mach-O*)
        info="$(codesign -dv --verbose=2 "$f" 2>&1 || true)"
        if printf '%s' "$info" | grep -q "Developer ID" \
          && printf '%s' "$info" | grep -q "runtime"; then
          echo "ok   $f"
        else
          echo "FAIL $f (missing Developer ID or hardened runtime)"
          BAD=1
        fi
        ;;
    esac
  done < <(find "$APP/Contents" -type f -perm +111)
  if [ "$BAD" = "1" ]; then
    echo "FAIL: sign the listed binaries with scripts/sign-macos-app.sh first." >&2
    exit 1
  fi
fi

echo
echo "--- network ---"
IFACE="$(route -n get default 2>/dev/null | awk '/interface:/{print $2}')"
LAN_IP="$(ipconfig getifaddr en0 2>/dev/null || true)"
echo "default route: ${IFACE:-unknown}   en0: ${LAN_IP:-none}"

if [ "$CHECK_ONLY" = "1" ]; then
  echo
  echo "CHECK OK: preflight only, nothing was uploaded."
  exit 0
fi

# Reuse a relay that is already running; otherwise start one for this run.
RELAY_PID=""
if ! nc -z 127.0.0.1 "$PORT" 2>/dev/null; then
  python3 "$ROOT/scripts/notary-relay.py" --port "$PORT" >/tmp/notary-relay.log 2>&1 &
  RELAY_PID=$!
  sleep 1
  if ! nc -z 127.0.0.1 "$PORT" 2>/dev/null; then
    echo "FAIL: relay did not start; see /tmp/notary-relay.log" >&2
    exit 1
  fi
fi

cleanup() {
  if [ -n "$RELAY_PID" ]; then kill "$RELAY_PID" 2>/dev/null || true; fi
}
trap cleanup EXIT

echo
echo "--- submit (ASC via VPN, S3 upload via Wi-Fi) ---"
HTTPS_PROXY="http://127.0.0.1:$PORT" HTTP_PROXY="http://127.0.0.1:$PORT" \
  asc notarization submit --file "$DMG" --wait --timeout 40m

echo
echo "--- staple ---"
xcrun stapler staple "$DMG"

echo
echo "--- gatekeeper ---"
xcrun stapler validate "$DMG"
spctl -a -vvv -t open --context context:primary-signature "$DMG"

echo
echo "DONE: notarized and stapled."
