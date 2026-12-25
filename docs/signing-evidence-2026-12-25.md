# macOS signing and notarization evidence — 2026-12-25

Purpose: record what was actually run on the build Mac, so "signed and
notarized" stops being a plan and becomes a checked fact. Companion to
`docs/windows-from-mac.md`, which does the same job for Windows.

Host: Apple silicon Mac, Xcode command line tools, `asc` from the Blitz toolchain.

## 1. The identity

```
$ security find-identity -v -p codesigning
  1) 53B5851448F898E21C0D725966FA92CFD3A05CC7 "Developer ID Application: Hasan Abbas Sorathiya (3477R2P24R)"
  2) 80880B7364467913F7AA4E19AAAD286F8A7A3CA9 "Apple Development: Hasan Abbas Sorathiya (25YB8CTRZ4)"
  3) 54318AEBAE65B9F61254BD69FCB04AD08477BB12 "Apple Development: Hasan Abbas Sorathiya (TWHCF83XJV)"
  4) E67F345F62E70CECB8A2B85746CF3BED17AAED3D "iPhone Distribution: Hasan Abbas Sorathiya (3477R2P24R)"
  4 valid identities found
```

The one that matters is #1: a **Developer ID Application** certificate, team
`3477R2P24R`, with its private key present in the login keychain. This is the
certificate type a notarized, outside-the-App-Store build needs. An "Apple
Development" certificate is not enough and a "3rd Party Mac Developer
Application" certificate is the App Store kind.

```
$ asc certificates list
  786Z4AN76L  Developer ID Application: Hasan Abbas Sorathiya   expires 2027-02-01
  UFXHZHDHM8  iOS Distribution: Hasan Abbas Sorathiya           expires 2027-10-18
  XC887UNNAP  Apple Development: Hasan Abbas Sorathiya          expires 2027-07-08
```

**Renew by 2027-01-01.** The Developer ID certificate expires 2027-02-01. A
release signed after that date fails notarization, and the fix needs the
membership to be active.

## 2. The signing check (probe app)

A minimal `.app` was signed the same way the real release is signed, to prove
the identity and the flags work before spending a full build on them:

```
$ codesign --force --options runtime --timestamp --sign 53B5851... /tmp/teprobe/TeletypeProbe.app
$ codesign --verify --strict --verbose=2 /tmp/teprobe/TeletypeProbe.app
  valid on disk
  satisfies its Designated Requirement
$ codesign -dv --verbose=4 /tmp/teprobe/TeletypeProbe.app
  CodeDirectory v=20500 size=356 flags=0x10000(runtime) hashes=4+3 location=embedded
  Authority=Developer ID Application: Hasan Abbas Sorathiya (3477R2P24R)
  Authority=Developer ID Certification Authority
  Authority=Apple Root CA
  Timestamp=25 Dec 2026 at 6:57:40 AM
  TeamIdentifier=3477R2P24R
```

- `flags=0x10000(runtime)` is the hardened runtime. Notarization requires it.
- `--timestamp` produced a real Apple timestamp, so the Mac reached the
  timestamp server (notarization fails without one).
- The chain verifies to the Apple Root CA, so the certificate is not
  self-signed and the trust settings are correct.

## 3. The notarization check

```
$ ditto -c -k --keepParent TeletypeProbe.app TeletypeProbe.zip
$ asc notarization submit --file ./TeletypeProbe.zip --wait
  {"data":{"id":"41921692-d469-4fac-bcb8-0232123498da","type":"submissions",
    "attributes":{"status":"Accepted","name":"TeletypeProbe.zip",
    "createdDate":"2026-12-25T02:57:49.860Z"}}}
```

**Status `Accepted`** means Apple's notary service validated the signature,
the hardened runtime, the timestamp and the code signature's integrity. The API
key in `~/.blitz/asc-agent/` is authorized for the Notary API, so the CI path
(`xcrun notarytool` with the same key, or `asc notarization submit`) works
without `APPLE_ID` / `APPLE_APP_SPECIFIC_PASSWORD`.

The probe was a plain app with no entitlements. The real app adds
`Entitlements.plist` (audio input, address book, Apple events). Those are
allowed under the hardened runtime for a Developer ID build, but they were
**not** part of this probe. First real release must be checked with
`spctl -a -vv` after stapling.

## 4. What this proves, and what it does not

Proves:

- The certificate type is right and the private key is on the host.
- Hardened-runtime signing with a trusted timestamp works.
- The Notary API accepts submissions from this account and returns `Accepted`.

Does not prove:

- That the **real** Teletype bundle passes. It has entitlements, nested
  `llama-server`, model resources and a DMG — none of which the probe had.
- That the DMG, not just a ZIP, is accepted.
- That `stapler` attach and `spctl` acceptance work on the real artifact.

Next real check: `cargo tauri build --bundles app,dmg`, then submit the DMG,
then `xcrun stapler staple` and `spctl -a -vv`. Record the output here.

## 5. Secrets still needed for CI

A local build signs from the keychain. CI cannot, so these repository secrets
are still required before the first tagged release:

| Secret | Where it comes from |
|---|---|
| `APPLE_CERTIFICATE` | `security export` of the Developer ID identity as `.p12`, base64 |
| `APPLE_CERTIFICATE_PASSWORD` | chosen when exporting |
| `APPLE_TEAM_ID` | `3477R2P24R` |
| `APPLE_ID`, `APPLE_APP_SPECIFIC_PASSWORD` | only for `notarytool` app-specific-password auth; skip if CI uses the API key |
| `APPLE_API_KEY`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER` | the App Store Connect key, for `notarytool --key` |
| `TAURI_SIGNING_PRIVATE_KEY` (+ password) | updater payload signing |

Do not commit any of them.
