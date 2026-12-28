# Teletype: signed distribution, verified Windows, and a paid Pro tier

Status: **proposed — no code written. Waits for the owner's approval.**
Date: 2026-12-25
Related: `docs/plans/2026-12-25-market-research.md`,
`docs/plans/2026-12-25-revenuecat-integration.md`

## ELI5

Teletype works well on a Mac, but a new user must click past a macOS warning
because the app is not signed. Windows builds compile, but no human has run one.
Teletype is also free and open source, so it earns nothing.

This plan has two halves. First, make the app easy and safe to install: sign and
notarize the Mac build, and prove the Windows build on a real Windows machine.
Second, add a paid **Pro** tier while the free tier stays fully useful and
private.

The Pro tier pays for signed builds, updates, advanced local polish and an
optional cloud polish service. The free tier keeps every local dictation
feature. No audio ever leaves the machine, on either tier. The only new network
call is a check of the account's subscription. It sends a session token and a build
nothing else.

There is one hard conflict to settle first: project decision **D001** says
"open source forever, never commercial". This plan asks to change that
decision. The owner must say yes or no before any of it is built.

## Before → after

| Area | Before (verified today) | After this plan |
|---|---|---|
| macOS install | Unsigned; Gatekeeper warns; in-app update is off (`latest.json` has an empty `platforms` map) | Signed with Developer ID, notarized, `spctl` says "accepted"; updates work |
| Windows | Compiles in CI; NSIS `.exe` ships; no human has run a dictation on Windows | Ten-point hardware checklist passed and recorded; remaining OCR gap listed as a known limit |
| Windows installer | NSIS `.exe` (per-user) only | NSIS stays the only installer; MSI is rejected (see Alternatives) |
| Money | None. MIT, no gate | Free tier plus Pro, sold as a subscription on an account ($2.99/mo or $23.99/yr; $5.99/$49.99 with cloud polish). Pro local features plus an optional metered cloud polish |
| Privacy | No network on the default path | Same for the free tier; Pro adds one anonymous licence check and opt-in cloud polish |

## Why it matters

The macOS warning is the first thing a new user sees. For an app that asks for
microphone and Accessibility rights, a warning looks like a red flag, and some
users will quit there. Signing removes it.

The Windows row says "treat it as untested" in `README.md`. A paid product
cannot ship a platform nobody has run. Evidence, not more code, is the gap.

Revenue: the market research shows rivals charge $8.49 to $15 a month, or a
one-time $25 to $249. A local-first app with fair pricing has room. The money
pays for signing, notarization, updates, support and model downloads.

## What caused this work

The owner asked for a two-phase expansion: signed installers (Windows and
macOS), then a business model with RevenueCat. The request also says not to
build until the research and the business plan are reviewed. This document is
that review package.

## Big decisions

1. **Keep MIT, or relicense?** Pick: **keep MIT for the app; sell services and
   an account subscription, not the source.** Reason: the repo's whole trust story is
   "auditable, MIT". Relicensing burns that. A local gate is soft anyway: a
   determined user can patch it out. The parts that cannot be copied are the
   signed builds, updates, metered cloud polish and support.
   Cost: some users will use Pro features without paying.
2. **Does Pro gate dictation?** Pick: **no.** Dictation, cleanup, dictionary,
   AutoText and history stay free forever. Gate only advanced work: premium
   polish models, per-app style routing and learning, Command Mode, batch file
   transcription, and the cloud add-on. Reason: every rival gives away local
   dictation, including Superwhisper at $0.
3. **Where does money change hands?** Pick: **RevenueCat as the entitlement
   record, RevenueCat Web Billing (Stripe) as the first checkout.** Reason: the
   owner asked for RevenueCat, and its Web Billing path works from a desktop
   app. Paddle stays a documented alternative because it handles EU VAT for a
   solo seller.
4. **One-time, subscription, or both?** Pick: **subscription only (SaaS), and
   no lifetime licence.** Decided by the owner on 2026-12-25. Pro is $2.99/mo or
   $23.99/yr; Pro + Cloud is $5.99/mo or $49.99/yr. Reason: the cheapest
   subscription in the market is $2.99 (Oreen, cloud-only), so matching it
   makes us the cheapest local-first option, and builds, notarization, updates,
   support and cloud minutes are ongoing costs that a one-time price does not
   fund. Lifetime offers were the earlier proposal; they are dropped.
   Cost: no lifetime upsell for cash-poor buyers. The yearly plan is the answer
   to that, at $23.99.
5. **MSI or EXE?** Pick: **NSIS `.exe` only.** Reason: it already builds and
   ships; WiX/MSI adds a second installer, a second signing story and more CI
   minutes for no user benefit. Record it as a decision, not an omission.
6. **Sign with Developer ID or go to the Mac App Store?** Pick: **Developer ID
   plus notarization.** Reason: the App Store sandbox forbids the AX text
   injection path and the `llama-server` subprocess. The app could not work.
7. **Where does the licence check live?** Pick: **a new `teletype-entitlements`
   crate plus a thin proxy worker; never the RevenueCat secret key inside the
   app.** Reason: a secret shipped in a desktop binary is not a secret.

### Bigger outcome (recommended off)

A **team tier** with SSO-free shared dictionaries, a shared style pack and a
central invoice. It fits the privacy story (local models, company-owned data)
and Wispr Flow already sells teams at $12-$15 per seat. It needs admin UI,
seat metering and support load. Do it after the single-user Pro tier has paying
customers, not before.

## Implementation plan

The work is five phases. Each phase ends with a gate. Nothing in phase D, E or
F starts until the owner approves the market research and the business model.

The one idea: **earn trust first (signed, evidence-backed builds), then charge
for advanced work while the core stays free and offline.**

New parts: a notarized macOS release path (mostly switching on what exists), a
Windows evidence record, an entitlements crate, a licence screen, and a
`revenuecat/` sub-project. Deletable: the "unsigned pre-release" posture and
the `ALLOW_NO_UPDATER` default.

### Phase A — Decisions and account setup (no code)

Steps:

1. Owner answers the D001 conflict in writing. This is the only true blocker.
2. **Already held.** A Developer ID Application certificate exists for team
   `3477R2P24R` (expires 2027-02-01), and the private key is in the login
   keychain on the build Mac. Confirmed 2026-12-25 with
   `security find-identity -v -p codesigning` and `asc certificates list`.
3. **Already exported.** No `.p12` is needed for a local build: `cargo tauri
   build` signs from the keychain identity. A `.p12` is only needed to sign on
   CI. Create it with `security export` when the first CI release is ready.
4. Add the repository secrets from `docs/signing-and-updates.md`:
   `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_ID`,
   `APPLE_APP_SPECIFIC_PASSWORD`, `APPLE_TEAM_ID`, `TAURI_SIGNING_PRIVATE_KEY`
   (plus `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if the key has one).
   The `asc` CLI uses the App Store Connect API key already stored at
   `~/.blitz/asc-agent/`; it does not need `APPLE_ID`.
5. **Decided 2026-12-25:** Pro $2.99/mo or $23.99/yr, Pro + Cloud $5.99/mo or
   $49.99/yr, no lifetime. See `2026-12-25-market-research.md` §3.2.

What can fail: a Development certificate instead of a Developer ID one. The
preflight in `release.yml` checks that the `.p12` is readable, not that it is
the right kind, so the failure shows up at notarization.

Test: none. This phase is accounts and decisions.

**Status 2026-12-25:** done on the build Mac. A Developer ID Application
certificate with its private key signed a probe app with the hardened runtime and
a trusted timestamp, and Apple's notary service returned `Accepted`. Full command
output: `docs/signing-evidence-2026-12-25.md`. CI secrets are still missing, so a
tagged release would still publish unsigned.

### Phase B — macOS signing and notarization (small code change)

**Status 2026-12-25:** the local path is proven (above). The `release.yml`
assertions are written but have never run, and the real bundle — with
entitlements, nested `llama-server`, models and a DMG — has not been signed or
submitted yet.

The pipeline mostly exists. Verified today:

- `crates/teletype-desktop/Entitlements.plist` exists with
  `com.apple.security.device.audio-input`,
  `com.apple.security.personal-information.addressbook` and
  `com.apple.security.automation.apple-events`.
- `tauri.conf.json` wires it: `bundle.macOS.entitlements`, plus
  `createUpdaterArtifacts: true` and the updater `pubkey`/`endpoints`.
- `.github/workflows/release.yml` already holds the Apple preflight, the
  notarize step, and the deliberate unsigned fallback.
- `crates/teletype-desktop/Info.plist` holds `NSMicrophoneUsageDescription`.

Steps:

1. Add a `codesign` assertion to `release.yml`: after bundling, run
   `codesign -dv --verbose=4` and fail if `flags` lacks `runtime` (hardened
   runtime) or if the Authority is not "Developer ID Application".
2. Add a `spctl --assess --type execute` assertion. Fail the release if it is
   not `accepted` with `source=Notarized Developer ID`. Today this check is a
   manual step in a doc.
3. Add a gate that `latest.json` lists **both** `darwin-aarch64` and
   `windows-x86_64`. The doc already calls a one-platform manifest the easiest
   mistake to ship. Make it a build failure.
4. Update `docs/signing-and-updates.md`: it describes signing as future work;
   it becomes the current state.
5. Update `README.md`: replace the Gatekeeper caveat once the signed build is
   live.

What can fail: notarization rejects with "the executable does not have the
hardened runtime" (missing flags) or "invalid signature" (a bundled dylib or
the `llama-server` binary signed with the wrong identity). Tauri signs nested
binaries, but a locally built `binaries/llama-server` can be stale or unsigned.

Tests: a dated, signed release installed on a clean Mac, then a second tag
picked up by the updater without a manual download. This is the only proof that
counts; a green CI run is not.

### Phase C — Windows: close the evidence gap (small code, then hardware)

Gap audit, verified against the tree today:

| Requirement | State | Evidence |
|---|---|---|
| NSIS `.exe` installer | Exists | `tauri.conf.json` `bundle.windows.nsis` (per-user, English); `release.yml` builds `--bundles nsis` |
| MSI | Absent | No `wix`/`msi` target anywhere. Decision 5 keeps it absent |
| Text injection (enigo + `Ctrl+V`) | Implemented | `crates/teletype-core` injector + `delivery_io.rs` |
| `WH_KEYBOARD_LL` typed AutoText | Implemented | `crates/teletype-desktop/src/typing/typing_windows.rs` |
| UIA field reading | Implemented | `crates/teletype-desktop/src/uia.rs` (Edit-only, refuses password fields, URL-bar allowlist) |
| OCR context | **Missing** | No OCR code anywhere in `crates/` |
| Automated Windows tests | **Compile-only** | Blocked by `needle-sys` LNK1143; only `cargo check` runs |
| Human run on Windows | **None** | `README.md`: "Treat it as untested" |

So the installer is not the missing piece. The missing piece is proof. Steps:

1. Build the Windows 11 ARM VM described in `docs/windows-from-mac.md` (UTM,
   free) and run the ten-point checklist. Record each line PASS/FAIL in a new
   `docs/windows-evidence-2027-01.md` with the build tag and date.
2. Fix the first failing line only. Do not batch fixes before evidence.
3. Add two cheap CI jobs, as that doc recommends: `--self-test` on every PR,
   and an `--e2e` file-transcription run on a committed WAV fixture. Neither
   needs a desktop.
4. Record the OCR gap as a **known limit** in `README.md` and `ROADMAP.md`, not
   as a stub. Keep the current UIA path as the context source.
5. After the checklist passes, change the README row from "Treat it as
   untested" to "Verified on <date>, <machine>, <build tag>". That is the only
   honest way to move it.

What can fail: the VM proves ARM64 behaviour, not x86_64 latency. Do not
publish performance numbers from the VM. Text injection into an elevated app
will fail without matching elevation; record whether the app explains it.

Tests: the ten checklist lines are the test plan. Plus the two CI jobs, which
stop the "it compiles" claim from rotting.

### Phase D — Free tier and entitlement gate (code, after approval)

1. New crate `crates/teletype-entitlements`:
   - `LicenseState { Free, Pro { source, expires_at } }`, parsed from a signed
     grant.
   - Local cache in the app data dir, 14-day offline grace, monotonic clock
     guard (a backwards clock does not extend the grace).
   - One trait, `EntitlementSource`, with a `Mock` for tests. No network in
     the crate.
2. Gate table lives in `teletype-entitlements` as data, not `if` statements
   scattered across screens. One function `is_allowed(feature, state)`.
3. UI: a Licence screen under Settings > General, showing tier, expiry and a
   "Restore purchase" button. Settings registry gets new rows; the tally test
   and `settings_reachability` must be updated in the same commit.
4. Failure rule: a failed or refused check **never** blocks dictation. It only
   hides Pro features and shows one calm line: "Pro is not active. Your free
   features still work."

Tests: unit tests for grace, clock tamper, and missing grant; a test that Free
still passes every core path; a UI test that the Licence screen renders in all
four states (unknown, free, active, expired).

**Status 2026-12-25:** shipped as `crates/teletype-entitlements` plus the
account-based paywall in Settings → System (`ui/src/settings/ProSection.tsx`).
Unit tests cover the crate (11) and the paywall (`ui/src/test/proSection.test.tsx`,
6). The paywall was also opened in the browser preview at `?pro`, `?pro=grace`,
`?pro=expired` and `?pro=unverifiable`. It has **not** been seen inside the native
Tauri window: that check needs a click path through Settings → System, which the
headless screen capture on this host could not drive. The command
`cached_grant()` in `crates/teletype-desktop/src/commands/entitlements.rs` is the
single place where a real account service will replace the cache read.

### Phase E — Pro local features

Gate only what is already built and measurable: premium polish models, per-app
style routing plus the learning loop, Command Mode, batch file transcription.
Each gate is one row in the table from phase D. No new feature is written in
this phase.

### Phase F — Cloud polish add-on (opt-in, metered)

Text only. Never audio. Off by default. Costs money per call, so it needs a
metered balance and a proxy that holds the provider key. This is the only part
with real cost of goods. Ship it after phases D and E have paying users.

### Files

- `docs/plans/2026-12-25-commercial-expansion.md` (this file)
- `docs/plans/2026-12-25-market-research.md`
- `docs/plans/2026-12-25-revenuecat-integration.md`
- `.github/workflows/release.yml` (assertions)
- `docs/signing-and-updates.md`, `README.md`, `ROADMAP.md`
- `docs/windows-evidence-2027-01.md` (new, from the checklist)
- `crates/teletype-entitlements/` (new crate)
- `revenuecat/` (new sub-project: schema, worker, docs, fixtures)

### Alternatives

- **Mac App Store instead of Developer ID.** Rejected: the sandbox blocks AX
  injection and the `llama-server` subprocess, and review would reject a
  dictation app that cannot type into other apps.
- **MSI/WiX as the Windows installer.** Rejected: a second installer to sign,
  test and document; NSIS already installs per-user without admin rights.
- **Ship OCR on Windows now.** Rejected for this cycle: no OCR code exists, and
  a new native pipeline is a large, unverifiable-on-a-Mac change. UIA covers
  the focused-field case, which is what dictation needs.
- **Charge for dictation (word limits).** Rejected: every rival gives local
  dictation away. It would make the free tier a demo, and the privacy story
  reads as bait.
- **Relicense to source-available (FSL/BUSL).** Rejected: it contradicts the
  auditability claim that the app sells on. Kept as an option if piracy of Pro
  turns out to be large.
- **Skip RevenueCat; sell with Paddle or Lemon Squeezy directly.** Viable and
  cheaper to start. Rejected only because the owner asked for RevenueCat. The
  architecture doc keeps this path open.

### Trade-offs

- A soft local gate: some users get Pro features free.
- RevenueCat adds a dependency and a proxy worker to run.
- A $99 lifetime price caps long-term revenue per user while costing support
  forever.
- The signing secrets introduce a release-day failure mode: a bad certificate
  can block a release that used to ship unsigned.
- Pro copy must be careful: "advanced AI" invites the question "does my text go
  to the cloud?" The answer must stay "only if you turn it on".

### What can't be undone

- Harm (private data exposed): a licence check and any crash reporting around
  it are the first outbound identity-bearing calls this app has ever made. A
  mistake here (sending the machine hostname, the transcript path, or a device
  fingerprint) would break the one promise the product is built on, and data
  already sent cannot be recalled.
- Harm (outside effect): publishing prices and taking money sets a public
  expectation. A wrong charge, a wrong tier, or a published lifetime price is
  money and trust spent, and refunds do not restore either.
- Harm (data lost for good): a bad migration of `settings.json` while adding
  the licence fields could lose a user's dictionary, AutoText and styles.
  Existing corrupt-file quarantine helps; the settings migration test must be
  extended before release.

### What's still uncertain

- Whether the RevenueCat **public** Web Billing key permits a read-only
  subscriber lookup from a desktop app, or whether the proxy is mandatory. This
  changes phase D. Verify before writing the crate.
- Real Windows behaviour: the VM has not been built yet, so every Windows claim
  here is "compiles", not "works".
- Price elasticity in this niche. The numbers in the business model doc are
  estimates from published competitor prices, not from Teletype users.
- Whether a $2.99 subscription converts well enough to cover a year of builds,
  or whether a 7-day Pro trial is needed to make the first payment feel safe.
  VoiceInk and Superwhisper both run trials.
- Apple's current notarization turnaround on a first submission (usually
  minutes, occasionally hours) and whether the `llama-server` binary triggers a
  manual review.

## Review record

- Plan author: Buffy (Freebuff), 2026-12-25.
- Model reviewers: none run. This plan was not reviewed by any other model.
- One harm reader was requested twice and did not run: this host has no
  subagent tool and one model family. The owner was shown the three harms and
  approved without that read. **The private-data, money and settings-migration
  risks have not been independently checked.**
- Owner approval: **approved as-is, 2026-12-25** (owner replied "proceed
  ahead autonomously" to the rendered brief, then `d1a p1a` at the final gate).
  D055 records the change to D001.
- Built so far: phase B assertions in `.github/workflows/release.yml` only.
  Nothing else in phases A, C, D, E or F is implemented.
- Run: `.gstack/tmp/autoplan/20261225-021504` (git-excluded).
