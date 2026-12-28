#!/usr/bin/env bash
# Sign the built Teletype.app the way notarization requires.
#
#   scripts/sign-macos-app.sh [path/to/Teletype.app]
#
# Tauri signs the main binary and the bundle, but not the extra executables
# copied into Contents/Resources. On 2026-12-26 the bundled `llama-server` was
# still linker-signed (adhoc), and Apple rejected the whole DMG:
#   "The binary is not signed with a valid Developer ID certificate."
#   "The signature does not include a secure timestamp."
#   "The executable does not have the hardened runtime enabled."
#
# Order matters: nested code first, the bundle last, because signing the bundle
# seals the helpers and any later change to them breaks the seal.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP="${1:-$ROOT/target/release/bundle/macos/Teletype.app}"
IDENTITY="${MACOS_SIGNING_IDENTITY:-Developer ID Application: Hasan Abbas Sorathiya (3477R2P24R)}"
ENTITLEMENTS="$ROOT/crates/teletype-desktop/Entitlements.plist"

if [ ! -d "$APP" ]; then
  echo "FAIL: no app bundle at $APP" >&2
  exit 1
fi

echo "app:      $APP"
echo "identity: $IDENTITY"

echo
echo "--- nested binaries ---"
while IFS= read -r f; do
  case "$(file -b "$f")" in
    *Mach-O*)
      echo "sign $f"
      codesign --force --options runtime --timestamp --sign "$IDENTITY" "$f"
      ;;
  esac
done < <(find "$APP/Contents" -type f -perm +111)

echo
echo "--- app bundle ---"
codesign --force --options runtime --timestamp \
  --entitlements "$ENTITLEMENTS" --sign "$IDENTITY" "$APP"

echo
echo "--- verify ---"
codesign --verify --deep --strict --verbose=2 "$APP"
echo "DONE: signed."
