# App Store Connect record for Teletype (macOS)

Status on 2026-12-25: **bundle ID registered, app record created.**

App Store Connect app ID: **6852103025**.
App name in App Store Connect: `Teletype - app` (because `Teletype` was already taken by another developer's app; rename in the web UI if needed).
Platform: `IOS` (web create default). The bundle ID is universal, so macOS can be added later.
Primary locale: `en-US`. Category: `PRODUCTIVITY`. Pricing: free (USD 0). Version: `1.0`.
Availability: not set yet (the web availability create returned 404; set it in the App Store Connect web UI).

Metadata filled in via asc (2026-12-25):
- Name: Teletype Dictation (Teletype was taken by another developer)
- Subtitle: Private voice dictation
- Description, keywords, promotional text, support URL: set
- Privacy policy URL: set (GitHub repo)
- Age rating: all-none (4+)
- Remaining: screenshots, preview video, availability territories, whatsNew (editable after version state change).

Apple has no public API to create an app record. `asc` can create the bundle ID
but not the app. The record needs one signed-in Apple web session.

## Done

| Step | Result |
|---|---|
| API key auth | `asc doctor` — profile `BlitzKey`, key `AR2QHDY26Y`, no issues |
| Bundle ID | `com.teletype.app`, id `T7U7UXC2G4`, platform `UNIVERSAL`, team `3477R2P24R` |
| Existing app check | `asc apps list --bundle-id com.teletype.app` returns nothing |
| Web session | `asc web auth status` → `{"authenticated":false}` |

## The one manual step

Sign in, then either path works.

Path A — App Store Connect web UI:

1. Open <https://appstoreconnect.apple.com/apps> and sign in.
2. Click **+** → **New App**.
3. Fill the form:

   | Field | Value |
   |---|---|
   | Platform | macOS |
   | Name | `Teletype` |
   | Primary Language | English (U.S.) |
   | Bundle ID | `Teletype - com.teletype.app` |
   | SKU | `TELETYPE-MAC-001` |
   | User Access | Full Access |

4. Click **Create**. The app id appears in the URL as `/apps/<APP_ID>/`.

Path B — the agent drives the form in a visible browser. Run
`asc web auth login --apple-id "<apple id>"` first (it asks for the password and
the 2FA code), then `asc web apps create --name "Teletype" --bundle-id
"com.teletype.app" --sku "TELETYPE-MAC-001"`.

Then confirm:

```sh
asc apps list --bundle-id "com.teletype.app" --pretty
```

## After the record exists

```sh
APP_ID=<id from the URL>
asc app-setup info set --app "$APP_ID" --primary-locale en-US
asc app-setup categories set --app "$APP_ID" --primary PRODUCTIVITY
asc pricing availability create --app "$APP_ID" --territory "USA,GBR" \
  --available true --available-in-new-territories true
```

## Two blockers before any submission

1. **Sandbox.** D055 and D061: App Sandbox forbids the Accessibility paste
   helper and the `llama-server` subprocess. A Mac App Store build is a reduced
   build and must say so in its own plan.
2. **Payment.** D057 ships Pro checkout as RevenueCat Web Billing inside the
   app's webview. App Store Review Guideline 3.1.1 does not allow that for
   digital features bought inside an app. A Mac App Store build therefore needs
   either StoreKit in-app purchase (StoreKit 2, with RevenueCat as the record)
   or no purchase path and no link to one. This is unresolved and needs an owner
   decision before submission.

Do not submit until both are answered.

## 2026-12-26 — owner chose the direct-download release (A)

The App Store submission is paused. The 0.4.0 direct-download release is built
and signed:

- `target/release/bundle/dmg/Teletype_0.4.0_aarch64.dmg`
  (43,453,891 bytes, sha256 `e70191ff360243e1a839b18e4946ca72dfa50852b9a16d199e9d8fce43e70746`)
- Developer ID Application `3477R2P24R`, hardened runtime, secure timestamp.
- `codesign --verify --deep --strict` passes for the `.app`, also when mounted
  from the DMG.

Not notarized yet. Three `notarytool submit --wait` runs failed at the S3
multipart upload with `HTTPClientError.deadlineExceeded`. Cause: this host
routes through the `ipsec0` VPN tunnel (~30 KB/s up, 60% loss). The same
upload on `en0` gets ~3 MB/s.

To finish, with the VPN off:

```bash
xcrun notarytool submit target/release/bundle/dmg/Teletype_0.4.0_aarch64.dmg \
  --key ~/.blitz/asc-agent/AuthKey_BlitzKey.p8 \
  --key-id AR2QHDY26Y --issuer 0c63f07a-8524-4aa3-a3b4-4150f9755a40 --wait
xcrun stapler staple target/release/bundle/dmg/Teletype_0.4.0_aarch64.dmg
spctl -a -vvv -t open --context context:primary-signature \
  target/release/bundle/dmg/Teletype_0.4.0_aarch64.dmg
```
