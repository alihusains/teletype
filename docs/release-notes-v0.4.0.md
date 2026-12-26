# Teletype v0.4.0 — Pro inside the app, per-app style lock

This is the first minor release after v0.3.0. Its main change is how Pro is
sold: the purchase now happens in the app's own window, through the RevenueCat
paywall. It also locks the per-app style picker for Free.

## Added

- **Purchase in the paywall.** The plan cards in Settings > Pro call the
  RevenueCat purchase directly. The card sheet, the payment and the receipt all
  stay inside the app. No browser window opens and no Teletype server takes
  part.
- **Manage subscription link.** "Manage" opens the customer portal URL that
  RevenueCat returns (`managementURL`), so a user can cancel or change a plan
  without a support message.
- **Per-app style lock.** Polish > Style now needs Pro. A Free user sees the
  usual locked panel with a link to the plans, not an empty list.

## Fixed

- **The paywall drew no card fields.** The app loaded its UI from
  `tauri://localhost`, and macOS WebKit does not treat that scheme as a secure
  context. Stripe runs in live mode here, and live mode refuses to draw the
  card form outside a secure context, so the RevenueCat sheet opened with no
  way to pay. The two windows now load from `http://localhost:43117`, served by
  `tauri-plugin-localhost`; `localhost` is a secure context. Measured in a real
  WKWebView: over `localhost` `isSecureContext` is true and the Stripe frames
  load; over a plain http origin the page does not load at all.
- **The bundled `llama-server` blocked notarization.** Tauri signs the main
  binary and the bundle but not extra executables in `Contents/Resources`, and
  `llama-server` was still linker-signed (adhoc). Apple returned `Invalid` with
  three errors: no Developer ID, no secure timestamp, no hardened runtime.
  `scripts/sign-macos-app.sh` signs nested binaries first and the bundle last.
- **`beforeBuildCommand` broke from some directories.** `npm --prefix ../../ui`
  resolved relative to the wrong directory. It now resolves the repo root with
  `git rev-parse --show-toplevel`.

## Changed

- **No external plan link.** The old "View plans" row that pointed at
  `teletype.app/pro` is gone from the app when billing is configured. It stays
  only as a fallback for a build with no billing key.
- The Style tab makes no backend call while it is hidden. The feature check
  runs only when the tab is active, so the existing "reads nothing while
  inactive" rule still holds.
- The UI origin changed from `tauri://localhost` to `http://localhost:43117`.
  Browser storage is per origin, so the first launch of this build starts with
  empty `localStorage` (the privacy note and two view switches reset once).
  Dictation settings live in Rust and are unaffected.

## Not changed

- Local premium-size models are not gated. Nothing marks them as premium, and
  a size threshold would be an arbitrary rule. Pro covers named features only.

## Verification

- UI: 781 tests pass across the suite; `tsc --noEmit` clean.
- The style tab test covers the locked and the allowed path
  (`get_feature_access` for `style_per_app_routing`).
- Bundle: `codesign --verify --deep --strict` passes on `Teletype.app`;
  `spctl --assess` accepts the app and the DMG as `Notarized Developer ID`.
- Paywall: a WKWebView probe loaded the same RevenueCat SDK build and drew the
  Stripe payment frames (30 KB of checkout markup, seven Stripe iframes) over
  `http://localhost`. The app itself was launched and serves its UI on
  `http://localhost:43117` (index and pill both answer 200).
- Not verified: a real card purchase end to end, and a click on "Buy" inside
  the installed app. No payment was made.

## Release channel

- Artifact: `target/release/bundle/dmg/Teletype_0.4.0_aarch64.dmg`
  (44,240,892 bytes, sha256
  `63e3c23f51fe61ae8ea355fe7ea06d9278850591566662e033a72665e1675433`).
- Signed with Developer ID Application `Hasan Abbas Sorathiya (3477R2P24R)`,
  hardened runtime on, secure timestamp present.
- **Notarized and stapled** (submission `89765004-2e59-4741-bbc7-f70367ff6974`,
  `Accepted`). `spctl` reports `source=Notarized Developer ID`.
- Direct download. The Mac App Store build stays paused: RevenueCat Web
  Billing is not an allowed in-app purchase under guideline 3.1.1, the App
  Sandbox blocks the accessibility injection and the local model server, and no
  Mac App Store certificate is installed.
- Re-running the release on this host: `scripts/sign-macos-app.sh` then
  `scripts/notarize-macos.sh`. That script sends the ASC API call over the VPN
  (the ISP blocks appstoreconnect.apple.com on Wi-Fi) and the S3 upload over
  Wi-Fi (3 MB/s against 25 KB/s on the VPN), through `scripts/notary-relay.py`.
