# Project Brain

<!-- brain-freshness: version=v0.4.0 head=0deb3bc updated=2026-12-28 (premium paywall modal, bounded permission check) -->

This file is the durable working memory for this project.

It is written for both humans and coding agents.

Keep it concise, factual, current.

---

## 1. Project identity

**Project name:**
Teletype

**One-line purpose:**
Local-first cross-platform voice dictation app: hold a hotkey, speak, get text
transcribed on-device and typed into the focused app, with deterministic cleanup,
AutoText snippets, text transforms, and optional local/remote LLM polish.

**Open proposal (2026-12-25, no code written):** a commercial-expansion package
asks to sign/notarize macOS, verify Windows on real hardware, and add a paid
Pro tier via RevenueCat. It **conflicts with D001** ("open source forever,
never commercial") and is unapproved. Source: `docs/plans/2026-12-25-*.md` and
`ROADMAP.md` §17. Verified while writing it: macOS signing wiring already
exists (`crates/teletype-desktop/Entitlements.plist`, the Apple preflight and
notarize step in `release.yml`), the Windows installer is already NSIS `.exe`,
and OCR is the only Windows context piece with no code at all. Do not describe
Teletype as commercial until the owner changes D001.

**Current status:**
Feature-rich and working on macOS. **Do not describe the product as "at parity
with Wispr Flow"**: the honest position is measured per-axis, and the platform,
language, and streaming-preview gaps are real. `usp.md` §3/§4 is the current
verified competitive sheet.

**Update 2026-12-26 (Paywall deploy + per-app style lock + App Store status):**
The RevenueCat paywall now ships: `ui/dist` was rebuilt so the installed
`/Applications/Teletype.app` (Developer ID, team `3477R2P24R`) contains the
`buy()` / `openManagePortal()` code, and the teletype.app/pro "View plans"
fallback is hidden when billing is configured. Per-app styles (Polish > Style)
are now gated by `Feature::StylePerAppRouting`; `useFeatureAccess(enabled)`
accepts a flag so a hidden Style tab makes no Rust call. All 781 UI tests and
`tsc` pass. App Store (MAC_OS version 1.0 is `PREPARE_FOR_SUBMISSION`, app
`6852103025`) remains blocked on three facts, unchanged since D061: (1)
guideline 3.1.1 forbids RevenueCat Web Billing (Stripe) for in-app purchase,
so the App Store build needs StoreKit; (2) App Sandbox forbids AX injection
and `llama-server`; (3) no Mac App Store distribution certificate is in the
keychain. Owner decision needed before an App Store submission.

**Release 0.4.0 shipped (direct download, owner chose A on 2026-12-26):**
`target/release/bundle/dmg/Teletype_0.4.0_aarch64.dmg` (44,240,892 bytes,
sha256 `63e3c23f51fe61ae8ea355fe7ea06d9278850591566662e033a72665e1675433`) is
**notarized and stapled** (submission `89765004-2e59-4741-bbc7-f70367ff6974`,
`Accepted`); `spctl` reports `source=Notarized Developer ID` for the DMG and the
app. Notes: `docs/release-notes-v0.4.0.md`.

Two blockers were removed on the way, and both are reusable:

1. **The paywall drew no card fields.** RevenueCat mounted its sheet, then
   Stripe (live mode) refused to draw the card form because `tauri://localhost`
   is **not a secure context** in macOS WebKit: measured `isSecureContext`
   false on the custom scheme, true on `http://localhost`. Fix: both windows
   now load from `http://localhost:43117`, served by `tauri-plugin-localhost`
   (registered in `lib.rs`, `LOCAL_UI_PORT`), with `remote.urls` added to
   `capabilities/default.json`. The port appears in three places and must
   match: `lib.rs`, `tauri.conf.json` `app.windows[*].url`, and the capability.
   Cost: browser storage is per origin, so `localStorage` starts empty once
   (privacy note, two view switches). Rust-side settings are unaffected.
2. **Notarization failed for two separate reasons.** (a) Tauri does not sign
   extra executables in `Contents/Resources`; `llama-server` was linker-signed
   (adhoc), so Apple returned `Invalid`: no Developer ID, no secure timestamp,
   no hardened runtime. `scripts/sign-macos-app.sh` signs nested binaries first
   and the bundle last. (b) `notarytool` uploads through whatever the default
   route is: the `ipsec0` tunnel (~25 KB/s) failed four times with
   `HTTPClientError.deadlineExceeded`, and on this ISP Wi-Fi cannot reach
   `appstoreconnect.apple.com` at all (Akamai IP times out) while it *can*
   reach S3 at ~3 MB/s. The working split is in `scripts/notarize-macos.sh` +
   `scripts/notary-relay.py`: a local CONNECT proxy that binds only
   `amazonaws.com`/`cloudfront.net` traffic to `en0` and sends the ASC API call
   on the default route; `asc notarization submit` is a Go binary and honours
   `HTTPS_PROXY`, `notarytool` does not. Both scripts ran green on 2026-12-26.
   Also fixed there: `beforeBuildCommand` now resolves the UI with
   `git rev-parse --show-toplevel`, because the tauri CLI ran it from the
   workspace root and `../../ui` pointed outside the repo.
3. **Serving the UI from `http://localhost` broke every command** (found
   2026-12-27: onboarding sat on "Loading permissions…"). Tauri treats an
   `http://` page as a *remote* origin and, by its own source comment, "remote
   content can never reach custom commands unless an explicit `remote`
   capability has been configured for them". The capability alone is not
   enough: the app needs an ACL manifest. Fix: `permissions/teletype-ipc.toml`
   (generated by `scripts/gen-app-permissions.py` from `generate_handler![...]`
   in `lib.rs`, 167 commands) plus `"teletype-ipc"` in
   `capabilities/default.json`. Re-run the generator after adding a command;
   the failure mode is silent (the UI swallows the rejected invoke).
4. **The checkout mounted but stayed invisible** (2026-12-27). RevenueCat's
   card layout is `height: 100%` of the element we hand it, and the element had
   `height: 0` while still `hidden`, so 30 KB of markup rendered into a 0 px
   box while the button said "Opening…". Fix: `ProSection.tsx` gives the mount
   `height: min(620px, 70vh)` while a purchase runs, waits two frames and
   scrolls it into view before calling `buy()`. Verified in a bare WKWebView at
   620 px: the form draws ("Subscribe to Teletype Pro Yearly", "Pay now").

Not verified: a real card purchase end to end. The checkout form is confirmed to
render in the app and in a bare WKWebView probe, but no payment was made.

**Update 2026-11-29 (Polish and Settings consolidation, D054):** the working
tree on top of `v0.3.0` (`c92da8b`, uncommitted) replaces the AI Polish, Style
and Personalization sidebar items with one **Polish** screen (screen id stays
`transforms`) that has five tabs: Style, Cleanup, Try it, Learning, Advanced
(`ui/src/screens/polish/**`). Settings is four tabs: General, System, Privacy,
Experimental (`ui/src/settings/tabs/**`). `StylesScreen.tsx`,
`PersonalizationScreen.tsx`, the temporary `PolishMovingArea.tsx` and almost
all of `DictationPolishSections.tsx` are deleted; old routes `style` and
`personalization` are aliases in `polishRoutes.ts`. Exactly one "Delete all
learning data" control exists (Settings > Privacy). Settings search
(`ui/src/settings/settingsIndex.ts`) also finds every `polish/*` registry row
and navigates to `transforms:<tab>`. Spec and work breakdown:
`docs/polish-settings-spec.md`. Not measured: model quality per Cleanup level
(G8/G9), a real side-by-side against Wispr Flow, and Windows UI paths.

**Update 2026-11-25 (docs consolidation):** all scattered root-level roadmap,
plan, audit, and bug-fix files were consolidated into a single `ROADMAP.md`
and deleted. Removed: `Teletype Agent Plan  Beat Wispr Flow.md`,
`Teletype Agent Plan  NeuDecide Addendum.md`, `Teletype Refactoring and
Feature Roadmap.md`, `teletype_complete_roadmap.md`, `mobile-app-plan.md`,
`PROGRESS.md`, `checkpoint.md`, `BRIDGE-PROGRESS.md`,
`polish-feature-update.md`, `ponytail.md`, `agvity.md`, `humanqa.md`,
`design-changes.md`, `voice-command-testing-library.md`, `windows-testing.md`,
`Super-wispr-DESIGN.md`, `LettersDESIGN.md`, `ticket/amie-style-reference.md`,
and the entire `bugs/` directory (BUG-001 through BUG-020 + README).
`ROADMAP.md` is now the single forward-looking plan document. The project
brain remains the source for verified decisions and learnings; `ROADMAP.md`
references it. References in `README.md`, `PRODUCT.md`, `plans/README.md`,
`.agents/agents/teletype-product-manager.md`, and 4 `tasks/` files were
updated to point at `ROADMAP.md`.

**Update 2026-11-25 (reported freeze/shutdown bug):** the reported "minimize → hotkey
stops → the app never comes to the foreground → Force Quit" chain has two
causes. (1) The window: `CloseRequested` only hides `main`, and the app had no
`RunEvent::Reopen` handler, so the Dock-icon click was dropped and the window
could never come back (L100/G014) — now handled, and it also re-registers a
dead hotkey. (2) The hotkey/freeze: v0.2.21 shipped L095's unbounded tap
teardown (fixed by `2978641`, contained in `v0.2.22`) and the idle-unload race
that lets `tick()` free a model under a live take (plans/009, fixed in this
batch). Both fixes are in this worktree; only the window fix is new code here.

**Cold-press visibility (2026-11-25):** a press that finds the speech model
not loaded (fresh launch, a model switch, or a failed earlier load) now shows
`PillState::Warming` at the press and starts the load *before* the mic open,
instead of painting the recording pill and flipping to "Getting model ready…"
only once capture was live. That ordering made a cold take read as a dead
hotkey: a flat waveform and no explanation while the press was in fact working.
The rule is `dictation::press_warms_visibly(tier, ready)` — announce only when
the policy loads on press and the model is not resident; the `off` policy
deliberately defers its load to the release, so it keeps the recording pill
first. The automatic unload that made this common is retired (D052).

**Update 2026-11-26 (plans 001–021 all DONE, 17 commits on main):**
All 21 plans from the improve-skill audit are implemented and on `main`
@ `11a2dc7`. Batch 1 (001–007) cherry-picked from `advisor/*` branches.
Batch 2 (008–013) was already on main's worktree. Batch 3 (014–018):
engine pins (whisper.cpp/parakeet.cpp/ggml) added to THIRD-PARTY-NOTICES.txt
and `check-artifact-pins.sh` (now 11 checks); `tauri-plugin-updater` aligned
to 2.13.3 with a JS/Rust plugin version check for all 5 pairs;
`@tauri-apps/cli` exact-pinned to 2.12.0; production `eprintln!` in audio
stream callbacks replaced with `tracing::warn!`. Batch 4 (019–021):
SQLite FTS5 full-text search for dictation history (search bar in Insights,
explicit FTS index sync — no triggers due to a rusqlite quirk; **use
`bundled` not `bundled-full`** — the latter breaks FTS5 DDL);
last-dictation timing panel in Developer tab (Mic/Polish/Words/models);
Windows `DeliveryIo` seam (enigo SendInput for typing + Ctrl+V, arboard for
clipboard text-only snapshot/restore; `FieldReader` is a stub — UIA is a
separate effort). Windows cross-compile not verified (no target on dev
machine). **The UIA stub was replaced 2026-11-27** — see the 2026-11-28 note
below; this sentence records the state at batch 4, not the current state. Verified: 1413 core + 649 desktop + 624 UI tests pass, tsc clean,
11/11 pin checks green.

**Update 2026-11-27 (public marketing site):** the GitHub Pages site is live at
https://alihusains.github.io/teletype/, served from the `gh-pages` branch. It is
a dependency-free static site (`index.html`, `styles.css`, `app.js`, local Open
Runde + Inter fonts, app icon, `.nojekyll`), with the editable working copy in
`site/` on `main's` worktree. The section order and layout mirror the
EnviousWispr reference (hero product demo, app strip, five-stage pipeline, two
speech engines, BYOK/local polish lanes, 12 cleanup examples, nine use cases,
evidence, comparisons, founder, closing, footer), restyled to Teletype violet.
The proof section deliberately carries no testimonials or press quotes — only
in-repo evidence (test counts, eval latency/WER, delivery matrix, MIT) with its
limits stated. Deploy = rebuild the `gh-pages` tree from `site/`; do not edit the
branch by hand. The temporary `site/_preview.html` / `_measure.html` review
harnesses were deleted before publishing.

**Update 2026-11-27 (critical bug fixes, released as v0.2.23):** reviewed and
fixed the reported take lifecycle, settings lost-update, wrong-window delivery, clipboard
overwrite, and history deletion races. The delivery cascade now revalidates the
recorded target immediately before paste/type/AX writes; clipboard restoration
compares against Teletype's post-write change count; per-entry history removal
waits for SQLite acknowledgment before memory/recording cleanup; settings
writers mutate the latest locked snapshot. Regression tests, full core and
desktop suites, CI run `45934065921`, release rehearsal, and publish workflow
`45938212535` passed. The unsigned pre-release is live at
https://github.com/alihusains/teletype/releases/tag/v0.2.23 with macOS Apple
Silicon, macOS Intel, and Windows installers. `latest.json` has no platform
entries: in-app updates are disabled until signing keys are configured. The
user explicitly approved this unsigned public pre-release channel.

**Update 2026-11-28 (dictation.rs split, shipped in v0.3.0):**
the 16,461-line `dictation.rs` is now a 3,738-line root. Tests moved to
`dictation/tests.rs` (4,921) plus six sibling test modules; the 6,434-line
`impl Session` moved verbatim into `dictation/session/{state,hotkey,take,
transcribe,learning,delivery,lifecycle}.rs`; the controller surface (`Event`,
`Controller`, `HotkeyConflict`, `visible_conflict`) moved to
`dictation/controller.rs`; the trace machinery was already in
`dictation_stages.rs`. Method bodies are unchanged; private methods were
widened only to `pub(in crate::dictation)`. Verified 661 desktop lib tests
(3 ignored), 1,416 core tests (one timing-sensitive VAD test flakes under
parallel load and passes alone), 628 UI tests, fmt/clippy clean.

**Update 2026-11-28 (roadmap items 2, 4, 5, shipped in v0.3.0):**

- The per-app polish learning loop is closed in the desktop layer:
  `choose_take_profile_for_app` in `dictation.rs` resolves the bandit choice
  and encodes it into the instruction channel; the pipeline no longer
  consults its own empty `BanditState::default()` (`pipeline.rs`). An
  explicit per-app override wins. Regression tests pin the seam.
- The UI `active` gate is complete (see L063 above). The non-obvious part:
  gating only the poll in `useRuntimeStatus` is insufficient — its
  `runtime-status` event path resets the poll timer, so the subscription
  itself must follow `active`. `ReadinessPanel` also owns a 1 s
  `useNow` tick that must be gated, because the hook retains its last
  value while hidden.
- Windows delivery uses `WindowsFieldReader` (UIA) instead of the stub.
  Deliberate conservatism: `set_selected_text` always returns `Err` so the
  core cascade falls back to `HeldForPasteLast` (UIA `SetValue` replaces the
  whole field, not the selection); writable focus is Edit-only, never
  Document/Text or a password field; URL-bar detection is a token allowlist
  on AutomationId/ClassName/Name; COM is initialized per thread with
  `CoInitializeEx(MTA)`. Verified by Windows-target compilation only —
  real-hardware behaviour remains unproven (`docs/windows-from-mac.md`).

**Update 2026-11-25 (plans/ batch 2 landed uncommitted on `main` @ `8746c1c`):**
the `plans/` folder (improve-skill audit, 001-013) is now fully implemented.
Batch 1 (001-007) lives on seven unmerged `advisor/*` branches; batch 2
(008-013) was applied to this worktree on 2026-11-25: setup docs now state
Rust 1.90 / Node 24 / `tauri-cli 2.12.0 --locked` with an `engines.node`
range in `ui/package.json`; `SpeechModelManager::tick` holds the `active`
guard across `unload()`; a DFN3 setup failure (detection worker or stream
rebuild) now sends a mic error through `ready_tx` instead of running a
hook-less stream that silently starves VAD/silent-tail/mid-take commits; the
macOS hotkey panel hands the binding to Rust through the
`teletype_hotkey_captured_result` C callback instead of the world-writable
`/tmp/teletype_hotkey_result.txt`; the Settings permissions screen refreshes
on focus/visibility only (no 2 s poll) and `get_permissions` probes on
`spawn_blocking`; and `scripts/check-artifact-pins.sh` now also pins the
llama.cpp Windows release tag (`b12200`) across build script, `release.yml`
and notices. Verified: `cargo test --workspace` 0 failures,
`cd ui && npm test` 622 passed, `tsc --noEmit` clean,
`cargo fmt --all -- --check` clean, pin check positive + two negative runs.

**Update 2026-11-19 (current state — read this before the historical blocks below):**
`main` @ `66fe309`, tracking `origin/main`; latest tag **v0.2.19** (2026-11-11),
50 commits since v0.2.14 (2026-10-29). One worktree only
(`~/Documents/projects/teletype`). Work since v0.2.14: model-scoped AI Polish +
cleanup-only model capability gate, Command Mode CMD-1 `no_action` / CMD-2 chord
takeover + decider model picker, delivery fixes (paste instead of type, including
terminals), ASR silent-tail cut (ASRHALL-1), polish sanitizers (doubled
punctuation, spoken self-repair splicing), Windows llama-server prebuilt guard,
UI audits u1–u5, the Transforming pill (t9), the lean 0.8B polish prompt (t8),
Insights nav wiring, and committed `tasks/pi-reports/` (t8/t9/u1–u5). Notetaker
replaced Scratchpad (see D044 and the 2026-11-25 learning). A brag/HyperFrames
promo composition was produced (`brag-output/`, 2026-11-07 learning). At this
check the only untracked paths were the 2026-11-07 brag learning, `brag-output/`
and `skills-lock.json`. Verify freshness any time with
`bash scripts/check-brain-freshness.sh` (see §14).

**Full workspace test suite green (2026-10-06 re-run):** `cargo test --workspace`
→ **0 failures** across all crates (389 core, 73, 62, 50, 48 inference, 15, 13,
11, 6, 4, 2, 1 + doc-tests). `tsc --noEmit` clean, `vite build` green. This is
the verified "battle-tested, fully working" baseline for the production-readiness
pass.

**15-item overhaul (2026-10-07, v0.2.5):** All 15 items implemented and
committed. Key additions: (1) grouped sidebar nav (App/Record/Process/You/
System sections, item 11); (2) selection transforms with global shortcuts
(Wispr Flow style, item 2); (3) list-style setting bullets/numbered (item 3);
(4) create-your-own transform modal (item 4); (5)+(7) self-learning dictionary
wired into `record_dictation_edit` → `learn_terminology_to_dictionary` (items
5, 7); (6) vocabulary pack word chips with × remove (item 6); (8) Quick Add
global shortcut → `quick_add_selected_word` (item 8); (9) system-sound fix:
`pathForResource` never searches absolute dirs, path built directly
(item 9); (10) dedicated Keybinds screen with record/cancel/quick-add/
transform shortcuts + conflict detection (item 10); (12) responsive pill
previews (item 12); (13) real transcripts path via `get_transcripts_dir` +
`TranscriptsDirField` (item 13); (14) settings grouped into Dictation/Input/
Per-app/Floating Pill/App Icon/Appearance/Transcripts/About (item 14);
(15) user-created vocabulary packs: `UserPackStore` in `teletype-core`,
persisted to `user_packs.json`, fed into the correction tier alongside
built-in packs (item 15). New IPC commands: `list_user_packs`,
`create_user_pack`, `delete_user_pack`, `set_user_pack_enabled`,
`add_user_pack_word`, `remove_user_pack_word`, `quick_add_selected_word`.
New settings fields: `quickAddHotkey`. New Insights fields:
`dictionaryWords`, `learnedWords`, plus a "Fastest take"
personal record (the single best measured speaking rate, clamped to a
plausible range and shown only when a take was long enough to time).
Sound-cue fix (item 9) is learning L021: NSBundle `pathForResource:
inDirectory:` never searches absolute directories, so every system-sound
lookup returned nil and the cue was silently dead; the path is now built
directly. All 12 nav screens + Keybinds = 13.
Full test suite green: 483 core+ipc+eval, 79 desktop, tsc clean, clippy
clean, fmt clean.

Production-readiness pass (2026-10-06; landed with the v0.2.6 release, `8ff97ae`): all 12 tabs verified
rendering + key interactions; the Dictation "Choose file" button is fixed
(missing `dialog:allow-open` capability — see L016); the dev-tools auto-open
bug is removed in favor of a `devtools_toggle` command + Developer-screen
button; and the **Insights tab got a premium revamp** (richer multi-layer
gradient hero, elevated cards via `--shadow-*` tokens, icon-chip headers,
tabular-nums figures, gradient bar/donut/phrase bars, section eyebrows) with
no change to the data model, IPC calls, `dictation-state` refresh, or
empty-state copy — built on the `ui/index.html` design tokens (see L017).
During the tab-by-tab battle test a real bug was found and fixed: every
destructive action gated by the global `confirm()` (Transforms, AutoText,
Personalization, Scratchpad) was silently denied because the capability only
allowed `dialog:allow-open`. Tauri's `confirm()` invokes the dialog plugin's
`message` command, so the fix is adding **`dialog:allow-message`** (not
`dialog:allow-confirm`) to `capabilities/default.json` — verified the native
OK/Cancel NSAlert now appears (see L018). Tab-by-tab battle test complete
(2026-10-06): all 12 nav screens — Home, Dictation, Insights, Transforms,
AutoText, Dictionary, Style, Scratchpad, Personalization, Models, Settings,
Developer — verified rendering with real data and key interactions. Remaining
open items: a real-microphone end-to-end dictation pass (untested in this
environment) — now resolved via the file path: `transcribe_file` was driven
through the real app (DevTools `invoke('transcribe_file',{path})`) on a
synthesized WAV, and it produced a correctly transcribed + cleaned history
entry ("The quarterly report is ready to send to the team by end of day.",
tagged `File: hello.wav`), exercising decode → Parakeet ASR → ITN → AutoText →
filler removal → transform → emoji restore → history. Note: the symphonia
decoder rejects AIFC (`no suitable format reader found`) but accepts plain
LEI16 WAV. React duplicate-key `''` warnings: every `key=` across all screens
and settings sections was audited and none can be empty in the current data;
the one data-driven key with a theoretical empty-value path (the Insights
`Donut`, keyed by app label) was hardened to a stable index key
(`InsightsScreen.tsx`, `tsc`-clean). The exact dev-only warning could not be
captured because the Codex CLI terminal reclaims focus between keystrokes, so
DevTools-console capture is unreliable in this environment (L018) — it is
non-functional and dev-only, so it does not affect any feature.

S1-mini parity re-verified live (2026-10-06): spawned `target/debug/llama-server`
on the local `s1-mini.gguf` with the current spawn flags (`--jinja
--chat-template-kwargs '{"enable_thinking":false}'`) and the current `run_s1`
request shape; all three control axes (styling/structure/context) returned
correct, distinct output with `finish_reason=stop` and no empty-content
failures — matches the Better Stack reference video (see L013/L014). During
this pass a stray **installed** `/Applications/Teletype.app` instance was found
running in parallel with the dev build (goal item 3: no duplicate copies) and
was killed; only the dev build + vite remain. It kept relaunching (manual, not a
login item), so on 2026-10-06 it was **moved to Trash** — the dev build is now
the only Teletype on the machine, so the duplicate-process recurrence is gone.

Four changes landed 2026-09-27 (this session, uncommitted at time of writing):

1. **Direct AX injection tier** (`crates/teletype-desktop/src/ax_text.rs`). Tier 1
   writes at the caret through the Accessibility API with read-back verification,
   removing ~600 ms of fixed sleeps (250 ms pre-paste + 350 ms pre-restore) and the
   clipboard round trip on every dictation. Falls back to the clipboard when AX is
   unavailable or the write cannot be confirmed. New `Platform::insert_text` /
   `focused_text` default to the clipboard, so Windows and Linux are unaffected.
   Built against `objc2-application-services` rather than an `.m` bridge: the AX
   headers ship only in the full Xcode SDK, and the pre-generated bindings compile
   with the Command Line Tools SDK that CI uses.
2. **Personalization loop is actually wired** (`edit_watch.rs` +
   `dictation.rs::observe_pending_edit`). It was dormant: `record_dictation_edit`
   had no production caller. The observation point is the *next* dictation, which
   is when the user has finished editing the previous one. Every guard fails closed.
   **2026-10-24: live proof on the real AX path.** `scripts/e2e/learn_from_edits_macos.sh`
   takes into TextEdit, types a correction, and asserts the learned dictionary alias
   (PASS: `Shavano` -> `Shivon`) plus the learning-store observation. Four breaks had
   made it inert; see L057. This proves the write path, not accuracy: the lexicon
   boost is still inert (D029) and no eval axis measures personalization (L055).
3. **Eval harness + CI gate** (`crates/teletype-eval/`, `evals/`). 445 tests pass.
   Replay mode runs in CI with no model; measure mode produced the first real
   numbers: **ASR 142 ms p50 / 665 ms p95, micro-WER 0.056** over a 17-case
   `say`-synthesised corpus. Human-recorded audio is still needed before any claim
   about real-speech accuracy.
4. **Signing, notarization, and updater** (`docs/signing-and-updates.md`,
   `release.yml`, `tauri.conf.json`). Tauri updater chosen over Sparkle. The
   updater keypair exists; the Apple credentials do not, so releases are still
   unsigned until those secrets are added.

**2026-10-01 placeholder audit (EW v2.5.2 delta review).** Verified against the
tree; task files `tasks/honesty-block.md`, `tasks/deferred-settings-ui-misc.md`,
`tasks/deferred-lifecycle-hardening.md` were stale and are now corrected.
Verdicts:
- BUG-002 (spoken emoji/punctuation toggles) — **fixed**: `transforms/spoken_emoji.rs`
  + `autotext/system.rs`, both wired via `pipeline.rs`.
- BUG-003 (unload-model timer) — **fixed, hardened, then retired**: `end_dictation(delay)`
  arms the deadline on session end; a 5 s tick thread in `lib.rs` drives
  `SpeechModelManager::tick()` for both speech managers. 2026-10-01: the
  launch-time warm-up path now disarms a pending deadline
  (`end_dictation(None)`) before loading, so a warm-up cannot be undone by the
  tick thread; new end-to-end test
  `end_dictation_arms_unload_that_tick_fires_on_a_real_provider` in
  `teletype-inference/src/manager.rs`. 2026-11-25: the automatic unload itself
  is retired (D052) — every take end passes `None`, so nothing ever arms that
  deadline; the model is freed only by a manual model switch or delete.
- BUG-013/014/015/016 (lifecycle) — **all fixed** (commit `d34f6d0` + T1.1
  streaming + P1-A `llm_loading` gate + `.part`→verify→rename downloads).
- BUG-017/018 (fillerCounts, save race) — **fixed** (`d34f6d0`).
- P5.1 polish gate — **done as a deterministic rule** (`transforms/gate.rs`,
  on by default), not the logprob `DecisionProvider` the P5 section describes.
- Still open: language-drift validator (NOTE in `validator.rs`), ITN 2b
  (`itn_parity_fixtures` `#[ignore]`d), P1.4 Apple Intelligence provider (dep
  removed, never built), VAD is the pure-Rust Silero port (no ONNX model).

**Streaming ASR was measured and rejected, not skipped.** Parakeet TDT has no
streaming state in this binding, so a sliding window re-derives the entire
utterance every call. The measured provisional tail is the whole window
(p50 11.4 s), so there is no stable prefix to commit and the roadmap's
"11 s chunk / 1 s hypothesis" design cannot work. The interim pill preview
therefore shows a *provisional* whole-take re-decode, and the inserted text is
still the single authoritative full decode. Details and the viable alternatives:
`tasks/pi-tasks/streaming-asr-spike-findings.md`. The reference project's numbers
come from a different engine arrangement and do not transfer to us.

**Update (2026-11-01, Decision D017):** the shipped successor is **commit-while-you-go** — per-segment incremental decode with a live preview (P4.1 endpointer/segmenter, P4.2 preview resync; `fcae04b` on `feat/beat-wispr`). It fixes the 2026-10-10 "miss in the stretch" gap while respecting the two-promises constraints. It is NOT a token-by-token live stream.

Earlier status (kept for history): the P0 "Polish" batch (subprocess LLM server,
OpenAI-compatible provider, keyring secrets, expanded model catalog) was
committed in `3fa2793` (2026-09-23), with verified P0 fixes on `main` as
`9163631` (P0-8 scaled timeouts) and `e2a9ec9` (P0-2/4/5/6/7/9/11/12/13,
2026-09-25). Recent `main` commits (2026-09-25/26): `38843a8` (T2.1
personalization backend), `b7ff674` (T3.2 privacy front-page), `9a1969d`
(P3.7/P3.9/P2.3 placeholders + import/export + recovery spool), `903eab0` (P5.1
rule-based polish gate), `3d9f6f7` (P3.2/P3.3 emoji restore + per-app language
overrides), `3c9783a` (W1: Windows compile gate + WH_KEYBOARD_LL typing hook +
cross-platform speech). Independent verification of the then-completed-task claims
(OpenCode2, 2026-09-25): 11/14 confirmed with file:line evidence.

**Primary users / audience:**
Personal open-source project: built for the owner's daily use and the
open-source community (user-confirmed 2026-09-22).

**Repository / product owner:**
github.com/alihusains/teletype (origin remote), branch `main`, owner: Ali.

**Release line (verified 2026-10-18, live UAT + self-test + two-tier command battery — verified, not claimed):**
`feat/beat-wispr` @ `5aba0a4` (2026-10-18 20:11) IS the v0.2.7 line; `main` = v0.2.6 release line; last tag `v0.2.7-rc1`, prior stable release `v0.2.6`. What was re-verified against the live running app that day (worktree binary, started 23:03, observed to 23:1x):
App boots clean into running state (LLM s1-mini warm in ≈0.53 s; no crash report produced; controller thread `teletype-dictation` alive); **default decider is `neudecide` when `neudecide-v1` model is present in `~/Library/Caches/com.teletype.app/models`** (live log `command decider: neudecide (model present)`) — the Gate A parity gaps (0/50 direct, 45/50 conflate) were measured on TTS clips and remain a *known risk*, while the live-mic 3-line battery all landed through the same path, so it is not treated as a release blocker; the D019 VAD gate is what protects takes shorter than 300 ms. End-to-end delivery chain verified live (dictation→transcribe→polish→inject, with the raw-transcript fallback never blocked); recovery spool then sticks across restart and clears on the next clean delivery; no crash after sustained uptime + restart exercise. **Kill/restart contract: SIGTERM only** (app ignores SIGINT outright; TERM exits ≈0.35 s clean — see D020, G024). Two stale brain entries from sandbox lineage are **not** in this repo: the `SIGINT-limits` planned harness and `list_tests.rs`/`probe_sigint.rs` (described in the session/entries.md restore fragments, L05x–L07x-style) — verified absent from worktree and main tree and from history; do not cite as live. Spoken-phrase card rescans do **not** persist across restart (`recordings/` never populated post-restart; in-memory + trace only) — that an open product micro-call, not a blocker. Nightly CI on this line: gate-a/matrix/red-green + coverage-report jobs green; 4 non-blocking reds pre-existing (cross-8 delay test, mixed-sweep, nightly deploy report, unsigned-app + secret-gate on mask) — no release value inside them.

**Update 2026-10-19 (v0.2.7 line; supersedes the Gate-A risk note above):** `feat/beat-wispr` FF-merged into `origin/main`; tag `v0.2.7` = `797f4f1`. The 2026-10-18 tokenizer defect is fixed (`79d89dc` + follow-up) and the re-run (`evals/RESULTS.md` run `command_suite_2026-10-18_c`) flipped the A.5 gates: suite **61/185 (33.0%)** vs needle **15/185 (8.1%)** = **+24.9 pts MET**; parity **46/50 (92%) MET**; latency p95 **87.5 ms** under the recalibrated **≤ 200 ms** budget (Ali approved 2026-10-18; the 80 ms bound retired) — then `86ad110` made NeuDecide the default (`default = ["neudecide"]`). CI on this line (run `39208405054`): 9 jobs green; 3 real reds — Lint (`clippy`), Checks (third-party-notices sync: `neudecide`, `arc-swap`, `@testing-library/jest-dom` missing from `THIRD-PARTY-NOTICES.txt`), macOS Intel `cargo check` — plus benches (non-blocking); re-check `gh run list` before citing CI. Gate-A human spoken battery remains outstanding.

---

**Current work topology (2026-11-29):** this checkout is `main` @ `c92da8b`
(tag `v0.3.0`, 2026-11-28) with a large uncommitted working tree: the Polish
and Settings consolidation (D054), the Cleanup level backend
(`crates/teletype-core/src/cleanup.rs`), style categories
(`style_category.rs`, `commands/style_categories.rs`), backtrack on/off and
`SettingsPatch` completion. `git worktree list` shows only this checkout; the
`advisor/*` and `omp/*` worktrees recorded on 2026-11-27 are gone. The
2026-10-19 multi-branch topology below is historical provenance only; do not
act on it as current state.

**Historical work topology (2026-10-19, v0.2.7 line):** one governing plan; the execution branch is FF-merged into `main` and tagged `v0.2.7`.

- `main` — release line at **v0.2.7** (`797f4f1`; tag `v0.2.7`). FF-merged from `feat/beat-wispr` on 2026-10-19, carrying the full Beat-Wispr plan execution, the NeuDecide default decider (see the D018 update below), the refactor merge (`b8b8f38`), and the 2026-10-16/19 QA battery fixes; the EG-1 catalog removal (D019) is on this line.
- `feat/beat-wispr` — plan execution source branch (`888ca81`, one docs/brain commit ahead of `797f4f1`; shippable code identical to `v0.2.7`). `PROGRESS.md` on that branch is the plan's gate/phase source of truth. **Task-level state (2026-10-19):** all plan phases have their tasks implemented and committed — P0.1–P0.5; P1.1–P1.12; P2.1–P2.9; P3.1–P3.9 incl. the 86-cell bake-off + `docs/decisions/D-engine-defaults.md`; P4.1–P4.4; P5.1–P5.8 code; P6.1–P6.5; P7.1–P7.8 + P7.10; P8.1–P8.7; P9 hardening + Phase-10 harness. Optional P6.6/P7.9 not started. **P1.1/P1.2 ARE landed**: `crates/teletype-core/src/injector.rs` uses `BEFORE_PASTE_CAP` 150 ms + `wait_for_modifiers_released` (no fixed pre-paste sleep) and `BEFORE_RESTORE` 350 ms runs on a detached thread. **Gate evidence still outstanding:** human corpus 0/120 clips; live release→paste latency traces never captured; Windows real-hardware sherpa run; the 32-case e2e delivery matrix not executed (`evals/runs/e2e_matrix_2026-10-17/MATRIX.md` is a BLOCKED dry-run); no `WISPR_COMPARISON.md` (Phase 10 run not performed).
- `refactor` — the `Teletype Refactoring and Feature Roadmap.md` workstream (`efbd0d5`), merged into `feat/beat-wispr` as `b8b8f38` (recorded in PROGRESS `d0b6a69`). 4 stashes still present on the working checkout.
- The main checkout (`/Users/a.sorathiya/Documents/Ali/teletype`) now sits on `release/v0.2.7` (tracks `origin/main`, in sync at `797f4f1`). Worktrees: `ahsorathiya7-fuzzy-happiness` = `feat/beat-wispr` @ `888ca81`; `release-main-027` = `main-release` @ `797f4f1`; `copilot-prewarm-upgraded-waddle` = detached HEAD at the stale local `main`. Local `main` has 2 commits not on `origin/main` (`727c3f0`, `6694138`) — do not fast-forward it blindly.

Plan work has landed through the v0.2.7 merge; the remaining gate-evidence work (human corpus, live traces, Windows hardware, e2e matrix) continues from the `feat/beat-wispr` lineage.

**Update 2026-10-23 (CI/CD repair, `release/v0.2.7` @ `49354ab`):** CI run
`39906990439` is green on every job — including `Tests (inference)` with the two
formerly CI-only t7-sigterm tests, the coverage gate, benches, the Windows
compile check, and the macOS shipping link. Nightly run `39910266509` is the
first **job-level** green run: 9/9 jobs success with `E2E (self-hosted macOS)`
correctly `skipped`, including `Fuzz (hotwords_file)` after L053. (The earlier
run `39906998002` reported success overall but its hotwords fuzz job was red
behind `continue-on-error`.) `v0.2.10` is tagged on
`49354ab`, the first tag containing `lto = false`, the Windows SIGTERM gate, the
`Z+` parser fix, the dual cargo build layout and the `ort` pin; `v0.2.7`,
`v0.2.8` and `v0.2.9` predate those fixes and cannot publish. The schedule still
runs the workflow from `main`, so the nightly fix reaches scheduled runs only
after this branch merges there; `workflow_dispatch` on the branch proves it
meanwhile. See L051 and L052.

**Update 2026-10-23 (Windows release blocker, `v0.2.10`/`v0.2.11`):**
`v0.2.10` and `v0.2.11` built macOS and Intel green but failed the Windows
link with `LNK1143` in `needle.cpp.obj`, so neither published. `v0.2.11` ran
with an empty cargo cache and still failed, disproving the stale-cache theory.
The upstream `windows-x86_64/libneedle.a` is an LLVM-MinGW/libc++ archive and
cannot link into the MSVC app. `v0.2.12` stops linking it on Windows:
`needle-sys` compiles a pure-Rust stub (`cfg(needle_stub)`); Needle, Whistle
and Command Mode are unavailable on Windows until an MSVC-native engine is
available. `v0.2.12` published green on 2026-10-23 (run `39924951925`): all
four jobs passed, the Windows job log shows the `needle_stub` cargo warning
and the NSIS build + installer smoke passed; `Teletype_0.2.12_x64-setup.exe`
and both macOS assets are on the GitHub release. See L054 and D028. Note:
`latest.json` ships unsigned with empty `platforms` (no
`TAURI_SIGNING_PRIVATE_KEY` secret), so auto-update stays disabled — the
installers are downloadable from the release page.

**Update 2026-10-24 (`v0.2.13` published, `main` fast-forwarded):** the
`release/v0.2.7` line (79 commits) was fast-forwarded into `origin/main`; `main`
is now `e4d944a`, CI run `40132164271` is 16/16 green (one weekly job skipped).
`v0.2.13` is an annotated tag whose object `b8fb81f` peels to `246dbbc`, one
commit behind `main`; that commit only syncs `THIRD-PARTY-NOTICES.txt`, the
test-inventory baseline and two clippy lints, and the notices file is not a
bundled resource, so the shipped binaries match `main`. Release run
`40131065170`: all four jobs success, published 2026-10-24T21:21:10Z with
`latest.json`, both macOS zips + `dmg`s and `Teletype_0.2.13_x64-setup.exe`.
This release carries the Qwen3.5-2B all-rounder Polish editor (five-edit prompt,
axis protocol, `purpose` labels, host-aware shortlists), the rebuilt AI Models
screen, AutoText export/import, the mic-failure pill state, and the
phonetic-fallback learn-from-edits path. See ADR-021 and L055–L059. Standing
local quirk: the local lightweight `v0.2.10` tag points at `0d67fbd` while the
remote annotated tag peels to `49354ab`; do not move tags to "fix" it.

**Update 2026-10-29 (QA audit closed, `v0.2.14`):** all 19 tickets in
`bugs/` are fixed on `release/v0.2.7`; the last three code fixes (BUG-014
stream EOF, BUG-015 provider race, BUG-016 no-SHA resume) landed in `c256d62`,
which also added the BUG-001 `clients`→`customers` regression test. Evidence
that day: `cargo test --workspace` exit 0 with zero failures (938 core, 430
desktop, 122 + 115 + 68 + 62 integration); the **real** 32-case E2E delivery
matrix passed 28/28 executed cases, 0 failed, 4 skipped because VS Code is not
installed, across TextEdit, Notes, Safari, Chrome, Terminal, Slack and Word and
all four delivery fallbacks (`e49908d` fixed the harness, not the app); the UAT
UI gate was `npm run typecheck` exit 0 plus `npm test` 37 files / 311 tests;
and `teletype --self-test` returned `{"ok":true,"transcript":"Hello."}` with
exit 0. Local `main` still carried two stale "Phase 0 quick wins" commits
(`727c3f0`, `6694138`) that `origin/main` does not have; they were preserved as
`backup/main-local-6694138`, `main` was reset to `origin/main` and then
fast-forwarded to `release/v0.2.7` rather than merging the stale line. Do not
merge those two commits back without a reason. The E2E harness pitfalls
(short-fixture quick tap, stale result ids, clipboard contract, TextEdit AX
read, AppleScript delete) are recorded as L088.

## 2. What we are building

### Problem

Typing (~40 wpm) is far slower than speaking (~130-160 wpm). Existing dictation
tools either ship audio to the cloud (privacy problem), charge subscriptions
(cost), or require internet (dependency). See `README.md` (the public README is
the top-level file).

### Desired outcome

Hold a key anywhere in macOS (Windows planned), speak, and get clean written text
inserted at the cursor, entirely on-device, no account, no telemetry. Plus
AutoText expansion, AI transforms, dictionary, insights, and a transcript archive.

### In scope

- macOS dictation end-to-end: hotkey (Fn CGEventTap), mic capture, local ASR
  (Parakeet + Whisper), pipeline cleanup, clipboard-paste injection, floating pill
- Deterministic pipeline: capitalization, punctuation, fillers, dictionary,
  AutoText protection/restore, transforms, style profiles
- Local-first privacy: no telemetry, no network on default path
- Optional LLM polish via subprocess llama-server or OpenAI-compatible endpoint
- Cross-platform architecture (Rust core + Platform trait); Windows layer stubbed
- Personal open-source, never commercial (see Decisions)

### Out of scope

- Cloud speech APIs on the default path
- Telemetry/analytics (PostHog, Sentry-on-by-default explicitly rejected)
- Linux
- Commercial/subscription model
- Bundling large model weights in the base install (~13 MB binary target)

---

## 3. Important context from the user

Record durable context the user has explicitly provided.

| Topic | Context | Source | Date |
|---|---|---|---|
| Audience | Personal open-source project, never commercial | user answer | 2026-09-22 |
| Plan of record | `roadmap.md` is the authoritative plan; `checkpoint.md` is historical status. **`roadmap.md` is gitignored and exists only on the owner's machine** — see the note under this table | user answer | 2026-09-22 |
| Windows priority | Equal priority with macOS going forward | user answer | 2026-09-22 |
| Uncommitted P0 batch | ServerProvider / OpenAiCompat / keyring / catalog work needs review + verification before commit | user answer | 2026-09-22 |
| Personalization retention priority | The more the user uses the app, the more it learns, and the more visible that learning is. "Less effort, high impact, quick wins" is the sequencing rule for the T5 sprint. | user answer | 2026-10-02 |
| T5 sprint in roadmap | `roadmap.md` "2026-10-02 — Personalization & Insights visibility sprint" (T5.1-T5.13) is the current active plan for making personalization + insights visible. | user answer | 2026-10-02 |

**Sources that are not in the repository (2026-11-19).** `roadmap.md`,
`prompt.md` and `T2.1-plan.md` are deliberately gitignored (see `.gitignore`,
"Internal planning notes"). They exist only on the owner's machine, so every
reference to them below is history a fresh clone cannot follow. Do not treat
those files as readable evidence. Current state lives in §1 of this brain;
product positioning lives in `usp.md` and `PRODUCT.md`.

Rules:
- Prefer direct user statements over assumptions.
- Do not copy sensitive information.
- Record only context that will help future work.

---

## 4. Current architecture

### High-level flow

```text
hotkey (Fn tap / global shortcut)
  → mic capture (cpal, 16 kHz mono)
  → local ASR (Parakeet or Whisper via SpeechProvider)
  → pipeline.rs: context → AutoText protect → personalization packet
      → transforms (deterministic; LLM only if a transform applies and a
        provider is available) → validation → AutoText restore
  → TextInjector (clipboard save → paste → restore)
  → history.json + day-wise .md transcript archive
LLM path: InferenceProvider = ServerProvider (child llama-server process,
  POST 127.0.0.1:<port>/v1/chat/completions) | OpenAiCompatProvider |
  LlamaProvider (stub, "runtime not linked") | Mock (tests)
  The provider instance is memory-only; it is rehydrated at startup from
  settings.selected_llm_provider by commands::rehydrate_provider (see G006)
```

State machine (`teletype-core/src/state.rs`, pure `decide()`):
`Idle → Listening → Stopping → Transcribing → Transforming → Inserting →
Completed | Cancelled | Error`.

### Main components

| Component | Purpose | Location |
|---|---|---|
| teletype-core | Platform-independent logic: state machine, audio, pipeline, autotext, transforms, personalization, context, dictionary, style, scratchpad, insights, stats, history, injector, storage | `crates/teletype-core/` |
| teletype-speech | SpeechProvider trait + Parakeet + Whisper providers, model catalog | `crates/teletype-speech/` |
| teletype-inference | InferenceProvider trait, model catalog/download, ServerProvider (subprocess), OpenAiCompatProvider, LlamaProvider stub, mock | `crates/teletype-inference/` |
| parakeet-sys | CMake build of whisper.cpp v1.9.4 (provides parakeet + ggml) | `crates/parakeet-sys/` |
| teletype-desktop | Tauri 2 app: commands (IPC), dictation controller, tray, overlay pill, Fn tap, platform impls, keyring secrets | `crates/teletype-desktop/` |
| ui | React 19 + Vite 6 + TS screens + floating pill | `ui/` |

Model evaluation: the living ASR/audio eval register is
[`asrs.md`](asrs.md). It holds every catalog row, the candidate lane (including
Needle 3/Whistle), the first 5-engine/86-cell bake-off snapshot, and the
cadence. The measured top 3 per host class drive the recommended ranking (Ali,
2026-10-22). The human corpus is still 0/120, so the primary metric is null and
no recommendation may change until it is recorded.

### Important integrations

| System | Purpose | Interface / location | Notes |
|---|---|---|---|
| llama-server (llama.cpp) | Local GGUF LLM for Polish | spawned subprocess, `crates/teletype-inference/src/server.rs` | Built via `scripts/build-llama-server.sh`, pinned commit, Metal on, curl/OpenSSL off; never linked in-process |
| OpenAI-compatible APIs | Remote/Ollama/LocalLLM polish | `crates/teletype-inference/src/openai_compat.rs` | base_url + optional key + model |
| OS keychain | API key storage | `keyring` crate, `crates/teletype-desktop/src/secrets.rs` | service `com.teletype.app`, accounts `llm:<provider>`; never in settings.json |
| Hugging Face / publisher CDNs | Model downloads | `crates/teletype-inference/src/download.rs`, catalog | SHA-256 verified; `requires_license_accept` gates entries whose license needs an in-app accept (no catalog entry sets it today) |
| SpeakType (github.com/karansinghgit/speaktype, MIT) | Reference implementation | patterns reused (see `docs/architecture.md` Phase 0 audit) | Attribution required |
| EnviousWispr (EW) | Feature/quality reference for roadmap | no local clone since 2026-11-22; public repos only (see §10 source table) | Analysis source for P0-P4 plan; teardown in `docs/research/competitor-enviouswispr-teardown-2026-11-22.md` |

### Data flow

```text
~/Library/Application Support/com.teletype.app/
  settings.json, dictation.json, dictionary.json, styles.json,
  scratchpad.json (legacy key; now the notes store — see D010), autotext + transforms + personalization stores,
  models/ (speech + GGUF downloads), transcripts (day-wise .md archive)
```

---

## 5. Repository map

| Area | What it contains | Important files |
|---|---|---|
| `crates/` | Rust workspace (13 members) | `Cargo.toml` |
| `crates/teletype-mcp/` | Local read-only MCP server (stdio, five read tools, no audio) | `lib.rs` (JSON-RPC + dispatch), `data.rs` (read-only reads), `tools.rs` (schemas), `docs/mcp-server.md` |
| `crates/teletype-core/` | Pure business logic | `pipeline.rs`, `state.rs`, `llm.rs`, `transforms/`, `autotext/`, `personalization/`, `context/` |
| `crates/teletype-inference/` | LLM providers + catalog | `server.rs`, `openai_compat.rs`, `catalog.rs`, `llama.rs` (stub) |
| `crates/teletype-desktop/` | Tauri app shell | `lib.rs`, `commands.rs`, `dictation.rs` + `dictation/` (controller, session, tests, stages), `overlay.rs`, `secrets.rs`, `fn_tap.m` |
| `ui/` | React frontend | `src/App.tsx`, `src/pill.tsx`, `src/screens/` (sidebar screens; Polish is `TransformsScreen.tsx` + `screens/polish/` with `polishRoutes.ts` and one folder per tab: `style/`, `cleanup/`, `learning/`, `advanced/`), `src/settings/` (`tabs/` holds the four Settings tabs; `settingsIndex.ts` is the search index for Settings and Polish) |
| Settings visibility | Which `Settings` field is shown where | `crates/teletype-desktop/src/commands/settings_registry.rs` (79 rows, tally-tested), guarded by `tests/settings_reachability.rs`, `teletype-core/tests/ipc_contract.rs` and `ui/src/settings/settingsSearch.test.ts` |
| `docs/` | Architecture reference | `architecture.md` |
| `scripts/` | llama-server build | `build-llama-server.sh` |
| Root docs | Plans and status | `README.md` (public README), `PRODUCT.md`, `usp.md` (competitive sheet), `ROADMAP.md` (consolidated roadmap + plans + bug records, 2026-11-25). `roadmap.md`, `prompt.md` and `T2.1-plan.md` are **gitignored, local-only** — absent from a fresh clone |
| `docs/` roadmaps | Platform roadmaps (2026-09-26) | `roadmap-windows.md` (Windows port plan + measured learnings from the reference), `roadmap-macos.md` (macOS completion/parity/hardening plan) |
| `.agents/brain/` | This brain + learnings | `PROJECT_BRAIN.md`, `learnings/LEARNING_TEMPLATE.md` |

### Commands

**Install**

```text
cargo install tauri-cli --version "^2"
cd ui && npm install
```

**Run locally**

```text
cargo tauri dev          # dev log: /tmp/teletype-dev.log
```

**Test**

```text
cargo test --workspace
cd ui && npm run typecheck   # tsc --noEmit
```

**Lint / typecheck**

```text
cargo clippy --workspace --all-targets   # 0 real lints (2026-09-28 re-verify); 10 clang linker-noise lines only
npm run typecheck                        # in ui/
```

**Build**

```text
cd ui && npm run build && cd ..
cargo tauri build        # release bundle (~13 MB binary target)
```

**Deploy**

```text
No deploy step (desktop app). Notarization/updater not yet set up (roadmap P3.5).
```

**Build llama-server (for local Polish)**

```text
scripts/build-llama-server.sh
# installs to crates/teletype-desktop/binaries/llama-server and target/debug/
# REQUIRED before selecting any local LLM model (S1-mini, Qwen3), else
# select_model fails: llama-server binary not found (L004 / G009)
# Builds static + no OpenSSL (-DBUILD_SHARED_LIBS=OFF -DLLAMA_OPENSSL=OFF)
# so the single bundled resource is self-contained; clone+build takes minutes
```

---

## 6. Conventions

### Code conventions

- Rust workspace, edition 2021, rust-version 1.88, MIT
- `teletype-core` must contain no `#[cfg]` platform code and no Tauri dependency;
  platform access only via the `Platform` trait (see `docs/architecture.md`)
- Clippy lints are warnings (all, todo, dbg_macro, undocumented_unsafe_blocks);
  SAFETY comments required on unsafe blocks
- Deterministic code owns everything except narrow AI tasks ("the model is not
  the application")
- Spoken-list rendering belongs to deterministic code: `format_spoken_lists`
  in `transforms/engine.rs` (ordinal narration + colon-announced lists) runs on
  polish/professional output after validation, so it holds on the S1-mini route
  (fixed prompt, no rule possible) and on model fallback. It also repairs model
  output that crams `- ` markers onto one line (the failure EW's judge calls
  "merges several items onto one line"). Format convention, exactly per EW's
  runtime prompt examples: lead-in ends with `:`, one item per line starting
  `- `, each item capitalized with a trailing period. EW has no equivalent
  pass; they rely on prompt rules plus model capability (see External sources)

### Naming

- Crates: `teletype-*`; Tauri commands are `snake_case` and registered in
  `lib.rs`; serde fields are camelCase in IPC (UI must match, e.g. `sizeMb`)
- Provider traits: `SpeechProvider`, `InferenceProvider`, `TextInjector`,
  `ContextProvider`, `Platform`

### UI conventions

- A tab screen's top-level page heading is always `<h2 className="tt-screen-title">`
  (defined in `ui/index.html`, `--text-2xl` 28px / weight 650 / `--tracking-display`).
  Never hard-code `fontSize`/`fontWeight`/`letterSpacing` on it: every screen used to
  pick its own (18, 20, 22, 26) so switching tabs visibly resized the title. Non-typographic
  inline styles that the heading already relies on (`flex: 1` on Developer, `marginBottom: 4`
  on Personalization) stay; section headings further down the page keep their own styles.
  (2026-10-21, applied to Dictation/Dictionary/AutoText/Models/Personalization/Styles/
  Scratchpad/Developer/AI Polish/Keybinds/Settings)

### Testing

- Pure unit tests without mic/display/network; all mock providers
  (`MockSpeechProvider`, `MockInferenceProvider`, `MockPlatform`, etc.)
- One end-to-end pipeline test (Gmail + Professional + `/email` scenario)
- Settings fields are serde-defaulted for backward compatibility
- `release.yml` has a `workflow_dispatch` **rehearsal** (`dry_run`, the
  default): it runs the guard, all three builds, the installer self-test and
  the main-thread gate, then skips `publish`/`verify-release`. The v0.2.20 and
  v0.2.21 tag-day failures were all build steps that only ran on tag day. A
  dispatch has no tag, so the version-sync step keeps the workspace version
  and the two tag-only guard checks are skipped
- Windows from a Mac is `docs/windows-from-mac.md`: what is implemented, the
  free UTM/Win11-ARM path, and the 10-point desktop checklist. `windows-latest`
  is a compile + `--self-test` gate only; it is Session 0, so it can never
  prove focused-window injection
- Main-thread responsiveness is gated on the real bundle:
  `scripts/check-main-thread-responsive.sh` (qa.sh stage 7, release.yml after
  the bundle build) cycles the app background/foreground and fails on the
  watchdog's unresponsive line (L096). It skips — loudly — when it cannot
  observe; `--strict` makes a skip a failure

### Error handling

- Pipeline never loses the user's words: on any transform/inference failure,
  fall back to original text (AutoText still expanded); dictation never blocks
  on LLM failure
- `Result<_, String>` is common across the IPC boundary
- Corrupt settings files are moved aside, not crashed on

### Logging / observability

- `tracing` for operational events only (`transform_started`, `model_loaded`, ...)
- Never log transcripts, AutoText values, profile contents, or API keys
- In dictation paths use `log_line()`, never raw `eprintln!` (closed stderr on
  relaunch can abort the app, see Gotcha G002)
- `teletype-watchdog:` lines on stderr mean the main thread stopped answering
  probes; they are written with `let _ =` on purpose (a watchdog must not need
  the log mutex, and a closed stderr must not abort it), see L096

### API conventions

- LLM calls use `POST {base_url}/v1/chat/completions` with
  `Authorization: Bearer <token>`; local subprocess binds `127.0.0.1` only,
  ephemeral port, random API key
- Generation: temperature 0, no reasoning. S1-mini caps at max(input chars, 256);
  the generic path scales `max_tokens` with input length (clamped 300..2048).
  Hitting the cap makes providers return `Err`, which the engine treats as
  fallback-to-input, so an undersized cap silently drops the whole transform
  (see G007)

---

## 7. Decisions

Only record durable decisions here.

### Decision D001

**Title:** Open source forever, never commercial

**Date:** 2026-09-22

**Status:** accepted, amended 2026-12-25

**Update (2026-12-25):** the "never commercial" clause is superseded by **D055**
(the owner approved signed distribution and a paid Pro tier). The MIT licence
clause and the "never re-host or bundle publisher weights" clause still stand.

**Decision:**
Teletype remains open source and non-commercial. Publisher weights (when a
catalog entry offers any) are user-directed downloads; never re-host or bundle
them in the `.app`.

**Update (2026-10-15, P3.9):** EG-1 was removed from the catalog entirely (its
license only allows use inside Envious Labs apps and bans competing products —
plan §0.1 rule 5; commit `1ebd339`). Selections migrate to S1-mini with a
one-time notice. The open-source/non-commercial stance stands independent of
EG-1.

**Context:**
EG-1 Community Model License 1.0 forbids commercial/competitor use and
re-hosting; roadmap needed a permanent product stance.

**Alternatives considered:**
Commercial product (rejected: violates EG-1 clause 2.b and product intent).

**Reason:**
Keeps Teletype inside the EG-1 license and matches the local-first,
no-subscription positioning.

**Evidence / source:** `roadmap.md` "Open decisions" #1 (resolved) and EG-1
license analysis section.

### Decision D002

**Title:** LLM inference runs as a subprocess llama-server, never in-process

**Date:** 2026-09-20 (link-clash fix) / 2026-09-22 (subprocess direction)

**Status:** accepted (implemented and committed in `3fa2793`, 2026-09-23; timeout alignment in `9163631`)

**Decision:**
Do not link llama.cpp into the app process: its ggml collides with whisper.cpp's
ggml (duplicate-symbol link failure). Instead spawn a separately built
`llama-server` child process and talk to it over loopback HTTP.

**Context:**
In-process linking produced hundreds of duplicate symbols; `LlamaProvider` was
deliberately stubbed to return "runtime not linked" as the interim fix.

**Alternatives considered:**
Unify ggml in-process (rejected: unstable, explicitly deferred in roadmap P0.1);
static single-ggml rebuild (rejected for now).

**Reason:**
EW uses the same subprocess architecture; it is the stable path.

**Evidence / source:** `checkpoint.md` (now `ROADMAP.md` §14) "Linker error" section; `roadmap.md`
P0.1; `crates/teletype-inference/src/server.rs`.

### Decision D003

**Title:** Local-first, zero telemetry by default

**Date:** 2026-09-22 (recorded; original in `prompt.md`)

**Status:** accepted

**Decision:**
No network on the default path, no analytics/telemetry, no remote transcripts.
Model downloads are explicit user actions. Crash reporting only if ever added
must be opt-in and scrubbed (roadmap P2.4); PostHog explicitly rejected.

**Evidence / source:** `prompt.md` (NO NETWORK DEPENDENCY, PRIVACY sections);
`docs/architecture.md` Security section; `roadmap.md` non-negotiables.

### Decision D004

**Title:** API keys stored in OS keychain, never in settings.json

**Date:** 2026-09-22

**Status:** accepted (implemented and committed in `3fa2793`, 2026-09-23)

**Decision:**
Use the `keyring` crate (macOS Keychain / Windows Credential Manager), service
`com.teletype.app`, account `llm:<provider>`. Secrets never reach settings.json,
logs, or the UI/IPC surface.

**Reason:**
Mirrors EW's KeychainManager; roadmap P0.3 requirement.

**Evidence / source:** `crates/teletype-desktop/src/secrets.rs`;
`roadmap.md` P0.3.

### Decision D005

**Title:** roadmap.md is the plan of record

**Date:** 2026-09-22

**Status:** accepted (file is gitignored / local-only — see the note in §3)

**Decision:**
Priorities and sequencing come from `roadmap.md` (P0-P4, EW-derived).
`checkpoint.md` is historical status. Windows is equal priority with macOS
going forward.

**Evidence / source:** user answers 2026-09-22.

### Decision D006

**Title:** Learned corrections live on the dictionary word (aliases + provenance), not in a separate store; packs are corrector-lane only

**Date:** 2026-09-26

**Status:** accepted (planned; implementation per `T2.1-plan.md`)

**Decision:**
A learned correction is stored as an alias on the target `DictionaryWord`
(`aliases` + `learned_aliases` + `learned_at` provenance fields, EW
`CustomWord` model), with save-at-once + 3 s undo pill and a deterministic
rules judge in front of the write. Vocabulary pack terms enter only the
corrector (never the polish prompt), enforced by two distinct vocabulary
value types (EW `VocabularyLanes` model). The polish prompt gets a bounded,
frequency-ranked term subset, never pack terms, never the full word list.

**Context:**
T2.1 personalization loop; user asked whether aliases belong on
`DictionaryWord` or in a separate learned-corrections store, and for a plan
covering growth (dictionary + packs + learned words). Full plan, EW source
map, and impact analysis: `T2.1-plan.md`.

**Alternatives considered:**
Separate `learned_corrections.json` table (rejected: join logic, alias
ownership conflicts, third UI surface, breaks one-file-per-concept storage).

**Evidence / source:** EW reference tree
(`enviouswispr/EnviousWispr/Sources/.../CustomWord.swift`,
`LearnedCorrectionCoordinator.swift`, `RulesCorrectionJudge.swift`,
`VocabularyLanes.swift`, `VocabularyPackStore.swift`).

### Decision D007

**Title:** Windows ships via native `windows-latest` CI builds; typed-AutoText works on Windows via a `WH_KEYBOARD_LL` hook

**Date:** 2026-09-26

**Status:** accepted (implemented in `3c9783a`; full plan in `docs/roadmap-windows.md`)

**Decision:**
The Windows layer is built natively, not cross-compiled from macOS. CI runs a
`windows-latest` job (`cargo check --workspace` under MSVC) because whisper.cpp/ring C
dependencies cannot cross-compile from a macOS host (they need a native MSVC C
toolchain). The typed-AutoText watcher runs on Windows through a `WH_KEYBOARD_LL`
low-level keyboard hook (`typing_windows.rs`) on its own message-pumping thread, feeding
the same `i32` channel the macOS CGEventTap uses; `decode_key()` unifies the two
encodings (space/enter sentinels shared, `char` codepoint on Windows vs virtual-key-code
on macOS). Speech on Windows resolves to the Whisper (whisper.cpp) path because Parakeet
is CoreML/macos-only. [SUPERSEDED 2026-10-21: Windows speech now runs sherpa-onnx
Parakeet (`sherpa-parakeet-v3-int8`, default via `catalog::pick_engine`); whisper-rs and
the ggml Parakeet/whisper.cpp backends are macOS-only dependencies and error on load
under Windows (`teletype-speech/Cargo.toml`, `whisper/stub.rs`). The native-MSVC CI
rationale still holds.]

**Context:**
W1 was originally a cross-compile gate that failed on GitHub runners (ring C code). The
user chose the native `windows-latest` job. The reference project
(`enviouswispr/enviouswispr-windows/`) carried a real Windows port through 23 phases with
measured evidence; its mechanisms and numbers inform `docs/roadmap-windows.md`, but the
language (C#/WinUI 3) does not carry over to Rust/Tauri.

**Alternatives considered:**
Cross-compile from macOS (rejected: C deps need native MSVC toolchain); stub the Windows
speech providers (rejected: native builds make real providers viable).

**Evidence / source:** `3c9783a`; `.github/workflows/ci.yml`;
`crates/teletype-desktop/src/typing/typing_windows.rs` (relocated to `typing/` in `8f86c5c`); `docs/roadmap-windows.md` (learnings
section).

### Decision D008

**Title:** An ambiguous System AutoText phrase is decided by a deterministic context rule, not an LLM call, and ships with no settings switch

**Date:** 2026-09-28

**Status:** accepted (implemented; `crates/teletype-core/src/autotext/disambiguate.rs`)

**Decision:**
A System AutoText entry whose phrase is also ordinary English expands only when
the utterance shows the user was naming a character: the utterance is 1-2 words,
a naming cue is within two words before it, it opens or closes the utterance, or
an insertion marker follows it. `use` is deliberately not a naming cue. The
decision is one pure function, `disambiguate::entry_allowed`, called from both
`expand_snippets_with` and `protect_snippets_with`. A **custom** entry is exempt.
**No settings switch is added.**

**Context:**
The bug was the corruption of running text, not a preference: "the payment
period ends in March" typed `the payment. ends in March`, and because
`protect_snippets_with` runs first, the model was asked to polish
`the payment{{AUTOTEXT_0}} ends in March`. Measured, the polish gate returns
`short_clean` for every one of these sentences, so an LLM-based fix would have to
add a brand-new model call to the fastest path (500 ms-3 s on a 1.65 s median
dictation) for a bug that fires on roughly 1 word in 50.

The no-switch decision is a deliberate departure from the earlier recommendation
to keep one as a safety net. A switch would be a way to get the bug back, nothing
that worked correctly stops working, "full stop" and "insert a comma" are already
the escape hatch, and seven persisted settings already have no UI, each one a
place a user cannot undo a decision.

**Alternatives considered:**
- LLM disambiguation (rejected: new call on the fastest path; the polish gate
  cannot serve it).
- Restricting `DEFS` to phrases with no ordinary-word reading (rejected: deletes
  "comma", "period" and "star", which are the words people actually use).
- A real decision model (Jev / open-source Kev). Right shape, wrong runtime: its
  only implementation is Python + torch/MLX on Qwen3.5/3.8 with no llama.cpp
  path, which would break D002 and D003. Latency was never the objection
  (measured 149 ms on an M5). What was taken is the *decision point*: one small
  pure function that a calibrated model can replace later without touching the
  AutoText engine. See `docs/research/jev-kev-for-symbol-disambiguation.md`.
- A settings switch (rejected, above).

**Evidence / source:** `disambiguate.rs`; `text_integrity.rs`
(`protected_system_autotext_leaves_ordinary_words_alone`,
`protected_symbol_requests_still_expand`,
`protected_autotext_placeholder_is_not_inserted_for_prose`,
`protected_custom_snippets_are_never_ambiguous`).

### Decision D009

**Title:** Intel macOS ships as a separate x86_64 cross-compiled build, non-blocking, and the updater manifest is arch-verified

**Date:** 2026-09-28

**Status:** accepted (implemented; `ci.yml` `macos-intel-build`, `release.yml`
`release-macos-intel`)

**Decision:**
Two macOS builds, not a universal binary. Intel is cross-compiled from the same
Apple Silicon runner (`--target x86_64-apple-darwin`), so there is one macOS
build story. The job is `continue-on-error` in CI and in release: Intel is an
option, not a promise, and must never be able to block an arm64 or Windows
release. README says Intel is built but **not supported** and slower.

The updater manifest advertises `darwin-x86_64` **only** when the Intel artifact
exists and its own recorded architecture says x86_64.

**Context:**
A universal `.app` would need a `llama-server` that runs on both architectures,
and llama.cpp is compiled per architecture, so "universal" means two
llama-servers in one bundle, twice the size, and not code-signable as a single
file.

Before this, `release.yml` pointed `darwin-x86_64` at the arm64 payload. That is
the worst kind of bug: the signature is genuine over the arm64 tarball, so it
verifies, the app installs, and then refuses to launch on the Intel Mac that
asked for it.

**Alternatives considered:**
- Universal binary (rejected above).
- A native `macos-13` Intel runner (rejected: that runner label is a
  deprecation risk, and cross-compiling Darwin to Darwin needs no extra
  infrastructure).
- Advertising `darwin-x86_64` unconditionally (rejected: that is the original
  bug).

**Evidence / source:** verified locally, not assumed. `cargo check --workspace
--target x86_64-apple-darwin` passes (2m11s). `llama-server` cross-builds to
`Mach-O 64-bit executable x86_64`, 15,983,296 bytes, CPU and Metal backends. The
manifest assembly is exercised by a harness over 8 scenarios, including 5 that
must refuse to publish.

### Decision D010

**Title:** Ship unsigned builds instead of failing on missing signing secrets

**Date:** 2026-10-03

**Status:** accepted (implemented; `release.yml`, `scripts/check-updater-manifest.sh`, commit `ffca250`)

**Decision:**
An empty-but-present signing secret (absent or whitespace-only) is treated as
absent. Preflight and build steps trim before deciding whether to sign, and
clear the signing env vars before `cargo tauri build` so Tauri takes its
unsigned path. The updater manifest omits unsigned platforms (with a notice)
instead of refusing to publish; a fully unsigned release writes an
empty-platforms manifest. `pub_date` is stamped in UTC rather than deleted,
because the updater plugin treats a missing `pub_date` as "no update available."

**Context:**
The Apple and updater secrets are not yet configured, so every tagged release
was blocked even though an unsigned build installs fine (Gatekeeper asks the
user to right-click open). An empty-but-present secret was worse than an absent
one: Tauri does not distinguish them, and an empty value fails `security import`
/ minisign decode deep into a 20–30 minute build.

**Alternatives considered:**
Fail the release when signing is absent (rejected: blocks a valid, installable
artifact); distinguish absent vs. empty at the Tauri layer (rejected: not
controllable from the workflow side).

**Evidence / source:** full reasoning in `adr/ADR-010-unsigned-builds-ship.md`.

### Decision D044

**Title:** Scratchpad is now Notetaker — real notes, not an append-only list

**Date:** 2026-11-25

**Note:** renumbered 2026-11-19 from a duplicate D011; the controller/event-loop
decision below keeps D011. Physical position in this list is historical, not
chronological.

**Status:** accepted (implemented on `release/v0.2.7`; `teletype-core/src/scratchpad.rs`, `teletype-desktop/src/commands/scratchpad.rs`, `ui/src/screens/NotetakerScreen.tsx`)

**Decision:**
The append-only Scratchpad is replaced by a Notetaker. A note is `{id, title,
body, created_at, updated_at}` (a `Note`); `Notes` keeps a vector plus an
`open_id`. The screen has a list pane (search, create, delete-with-confirm) and
an editor pane (title + body) with debounced autosave. Dictation still routes
into the open note only when `scratchpad_enabled` is on and the window is
focused; the dictation-side logic is untouched. `scratchpad.json` is the storage
key and `scratchpadEnabled` the settings key (camelCase), both preserved for
backward compatibility. Legacy `scratchpad.json` arrays (old `ScratchEntry`
shape) migrate losslessly on first load: body is the transcript, title is the
first line, timestamps fall back to the file mtime, and the last entry becomes
the open note. IPC is camelCase (`list_notes`, `create_note`, `open_note`,
`save_note`, `delete_note`, `append_note`, `get_open_note`).

**Evidence / source:** `cargo test -p teletype-core` (scratchpad tests incl.
`legacy_json_migrates_without_loss`, `legacy_migration_preserves_old_key_compatibility`,
`save_moves_updated_at_and_renames`, `delete_closes_the_open_note`,
`set_open_note_rejects_unknown_ids`, `append_with_no_open_note_creates_one` all
pass); `cargo test -p teletype-desktop` green; `tsc --noEmit` exit 0; vitest
287/287 (incl. `notetakerScreen.test.tsx`); live app screenshots show the note
list, open note, autosave, and delete-confirm. See `learnings/2026-11-25-notetaker-replaces-scratchpad.md`.

### Decision D045

**Title:** Model weights are fetched, never committed; `needle_e2e` is a local-only harness

**Date:** 2026-11-19

**Status:** accepted (implemented; `models/needle3.cact` untracked, `scripts/fetch-needle-model.sh`)

**Decision:**
No model weights are tracked in git. `models/needle3.cact` (35 MB) was removed
from the index on 2026-11-19 and `models/*.cact` is ignored; the file is fetched
with `scripts/fetch-needle-model.sh`, which pins the SHA-256. Tests that need it
declare `Option` and print a `SKIP:` line when it is absent instead of exiting
non-zero, so a clean clone can run the workspace suite.

CI does **not** download the model. `needle_e2e` is a local-only harness, like
the `benchmark` binary: it runs where someone fetched the weights, and it skips
everywhere else. The skip is honest coverage loss, accepted deliberately over a
~35 MB download on every CI run.

**Alternatives considered:**
Keep the blob tracked (rejected: every clone pays 35 MB for a model one test
uses); add a fetch step to the inference CI job (considered and declined by the
user 2026-11-19); `#[ignore]` on the test (unnecessary — the skip path already
keeps the suite green and reads the same in logs).

**Evidence / source:** `git ls-files models/` is empty; guard in
`scripts/check-no-built-binaries.sh` fails on any tracked `models/*.cact` over
1 MB; `cargo test -p teletype-inference --test needle_e2e` prints SKIP and
passes with the file moved aside.

### Decision D011

**Title:** The controller/event loop is the sole authority for the final user-visible side effect (text injection); workers never inject

**Date:** 2026-10-08

**Status:** accepted (implemented in `dictation.rs`: `Event::PipelineReady`, `Session::pipeline_ready`, `cancelled_sessions`)

**Decision:**
The pipeline worker produces a result tagged with `session_id` and sends a
`PipelineReady` event to the single-threaded controller/event loop. Only the
controller validates `session_id` against `cancelled_sessions` and performs
the text injection. `Cancel` is processed by the same event loop, so FIFO
event order is the cancellation decision:

- `Cancel(session)` processed before `PipelineReady(session)` → session is
  tagged cancelled, the result is discarded, no injection.
- `PipelineReady(session)` processed before `Cancel(session)` → injection
  proceeds; the later cancel transitions the session state.

**Context:**
The original code called `insert_text` directly from the pipeline worker
closure. A check-then-act race meant a cancel arriving between the worker's
cancellation check and its injection could not be honored. The fix moves the
side effect into the event loop, where cancel and ready are serialized.

**Alternatives considered:**
- A cancellation flag checked by the worker (rejected: the flag check and the
  injection are not atomic; a cancel between check and inject is lost).
- A mutex around the injection (rejected: adds synchronization to a
  single-threaded loop that already serializes all events).

**Evidence / source:** `dictation.rs` — `Event::PipelineReady`,
`Session::pipeline_ready`, `Session::cancel_session`, `cancelled_sessions:
HashSet<u64>`; five concurrency tests in `dictation::tests` covering all
orderings.

### Decision D012

**Title:** AI Polish "Customize your Polish prompt" is a Wispr-style instruction list (base prompt is the first locked item), stored in `Settings.polishCustomInstructions`

**Date:** 2026-10-08

**Status:** accepted (implemented in `TransformsScreen.tsx` + `Settings.polish_custom_instructions: Vec<PolishInstruction>`)

**Decision:**
The Polish preset's "Customize your Polish prompt" is a list, not a single
free-text field. The base prompt (core rules + active rule fragments) is the
first, locked list item — no trash, no toggle. Each user-added instruction is
a `PolishInstruction { id, text, enabled }` row with a trash button and an
on/off toggle. The UI composes the stored transform instruction from the base
assembly + the *enabled* user instructions; Rust never reads the field
directly (same pattern as `polishRules`, hence in `SETTINGS_UI_ONLY` /
`SETTINGS_WITHOUT_UI`).

**Non-Polish presets** (Professional, Prompt Engineer, custom) keep a single
editable textarea bound to the preset's own `instruction` — the stored
instruction IS the prompt for those. `runPreview` ("See Updates") must NOT
re-assemble Polish rules over a non-Polish preset's instruction (it would
clobber it); it only refreshes the assembly for the auto-apply Polish preset.

**Context:**
The user's screenshots showed Wispr Flow's list UI (added instructions with
delete + toggle) and reported Teletype had no way to add instructions, that
the prompt stayed stuck on "polish" after switching presets, that the
keyboard-shortcut chooser was a dead `prompt()` dialog, and that the
learned-preference toast's Undo/Keep did nothing.

**Evidence / source:** `TransformsScreen.tsx` (`PolishInstruction`,
`assembleInstruction`, `persistInstructions`, `addInstruction`, the list
render + `HotkeyRecorder` shortcut card), `commands.rs`
(`PolishInstruction`, `Settings.polish_custom_instructions`),
`ipc_contract.rs` ratchet entries.

**Superseded 2026-10-08 (D013):** the instruction list is now available for
*every* preset, not just Polish. Each preset's base prompt is its own stored
instruction (Polish's is the rule assembly); user instructions are shared
across presets and appended to whichever preset runs. `runPreview` composes
the instruction for the selected preset. The Professional and Rewriter base
prompts were rewritten to the user's wording (Professional = the "professional
text editor" prompt; Rewriter = "well-structured, formal, simple… English" + a
user-instruction slot that the UI's added instructions fill).

### Decision D013

**Title:** Insights "Fixes made" counters are lifetime-only; impact baseline is 40 wpm; the "written" flourish is tiered by total words

**Date:** 2026-10-08

**Status:** accepted

**Decision:**
- **Usage counters (filler removed, AutoText expansions) are lifetime totals,
  not range-scoped.** Typed AutoText expansions happen in other apps and never
  create a dictation history entry, so they cannot be recomputed from the
  range-filtered history; the persisted `UsageStats` counters have no
  timestamps. `get_insights` always uses the persisted counters for these two
  (the old range recompute undercounted, so "AutoText expansions" read 0 in
  every bounded view). The card caption says "lifetime total".
- **Typing baseline is 40 wpm** (was 52, the CHI '18 mean). `insights.rs
  TYPING_WPM = 40`; the hero copy says "40 wpm average typing pace". The user
  asked for 40 specifically.
- **The "You've written N college essays!" flourish is tiered by total words**
  (essay 500 → article 1.5k → blog post 5k → short story 12k → novella 30k →
  book 90k), so praise escalates as the user writes more. `writtenTally()` in
  `InsightsScreen.tsx`.
- **The habit heatmap is 26 weeks** (was 12) so it fills the card width and
  leaves no gap. `HEAT_WEEKS = 26`; card title "last 26 weeks".

**Evidence / source:** `commands.rs` `get_insights`, `insights.rs`
(`TYPING_WPM`, `HEAT_WEEKS`), `InsightsScreen.tsx` (`writtenTally`),
`FixesCard.tsx`.

### Decision D014

**Title:** Dictionary page uses the reference-app rail layout; word rows carry aliases + usage counts; a master switch gates the correction pass

**Date:** 2026-10-09

**Status:** accepted

**Decision:**
- **Layout:** the Dictionary screen is a fixed banner (title + enable toggle +
  word counts) above a left `TabRail` (Your Words / Vocabulary Packs / Learn
  from / Quick Add) and an independently scrolling `TabPane`. Both are the
  shared `ui/src/components/TabRail.tsx` components, reused by any future
  rail/detail page. The Keybinds screen uses the same row pattern (icon tile +
  title + short line + "?" `Explainer` + trailing control) in grouped cards.
- **Data:** `DictionaryWord` gained `aliases: Vec<String>` (user-taught
  sound-alikes, distinct from `learned_from`) and `usage_count: u32`. Both are
  `#[serde(default)]`, so pre-existing `dictionary.json` files load unchanged.
  `Dictionary::update(word) -> Option<()>` is id-preserving (a hostile client
  cannot rename a word's identity); `Dictionary::record_usage(text)` is
  phrase-aware and case-insensitive, so multi-word entries like "VS Code"
  count. The dictation pipeline calls `record_usage` after each take, gated by
  the new `dictionary_enabled` setting (default true), which also empties the
  dictionary handed to the pipeline when off.
- **IPC:** `update_dictionary_word`, `record_dictionary_usage` (plus the
  pre-existing `export_custom_words` / `import_custom_words`, now surfaced in
  the UI via native dialogs).

**Evidence / source:** `crates/teletype-core/src/dictionary.rs`,
`crates/teletype-desktop/src/commands.rs` (+ `dictation.rs` usage hook),
`ui/src/screens/DictionaryScreen.tsx`, `ui/src/screens/KeybindsScreen.tsx`.

### Decision D015

**Title:** The refactor roadmap is executed on branch `refactor`; the parakeet-cpp/magnitude spike is committed alongside it because the S9 `speech_engine` migration is entangled with it

**Date:** 2026-10-14

**Status:** accepted (in progress)

**Decision:**
The `Teletype Refactoring and Feature Roadmap.md` (analyzed at `916f666`, v0.2.6)
is being executed on branch `refactor`. Progress as of 2026-10-14:
- **Phase 0 (quick wins): 10/10 DONE** (committed `05679e1`): P1 ITN LazyLock,
  B1 byte-level SSE, B3/B4/B5 storage, P3 delta tokens, B6/B7 tempfile, S5
  test-support→dev-deps, S8 repo hygiene, P8 whisper thread cap.
- **Phase 1 (measurement) + Phase 2 A1/A3/S9 (state/concurrency): committed**
  (`0d28caf`): criterion benches, cargo-fuzz, proptest, Vitest scaffold,
  llvm-cov CI floor, Windows `cargo test`; `Repo<T>` ArcSwap snapshot store
  wired into `AppState` for all 10 stores; engine behind `ArcSwap`
  (`EngineHandle`), no lock held across the LLM call (P2); `use_parakeet` bool
  → `speech_engine` enum with one-time migration (S9).
- **Phase 2: COMPLETE** (committed `6132ceb`): A4 background persistence actor
  + history/usage → SQLite (WAL, `teletype.db`) with one-time JSON→SQLite
  migration (JSON renamed to `*.migrated.json`, never deleted); dictation hot
  path is off disk (in-memory `Repo` `set_snapshot` + actor channel send;
  startup hydrates from SQLite). B8 patch-based `update_settings(patch)` +
  `SettingsObserver` (6 observers) fix the lost-update; `updateSettingsPatch`
  command, pill/Onboarding migrated.
- **Phases 3, 4, 5: not started** (structure, perf depth, features).
  - **Phase 3 first batch: DONE** (committed `1740289`, on `refactor`):
    S3 typed settings enums (`RecordingModeSetting`, `PillPositionSetting`,
    `ListStyleSetting`, `MatchStrictness`, `AppIcon`, `UiTheme`,
    `AutotextTiming`, `PillStyle`, `WarmEnginePolicy` — wire-identical JSON,
    `Unknown` fallback) + `CommandError{code,message}` at the IPC edge
    (`E_REQUEST`/`E_NOT_FOUND`/`E_MODEL`/`E_INTERNAL`; `thiserror` in desktop);
    S6 lib `eprintln!` → `tracing::warn!` (bins untouched); A2 unwired
    `dictation_stages.rs` (live/stub stages documented in-module; WIRED in
    `5c9e787` — worker spans + controller deliver + trace store + command); A7 `usePillMachine` reducer (behavior-identical);
    `docs/architecture.md` refreshed. Full `cargo test --workspace` green +
    85 vitest pass. Known follow-ups: UI `String(e)` error display now gets an
    object (`MicrophoneSoundsSections.tsx:103`) — FIXED via `errorMessage()`;
    commands split — DONE (`e460f70`, see below); specta,
    platform crate, tracing Layer still pending.
  - **A2 wiring: DONE** (committed `5c9e787`): worker records 8 spans,
    controller finishes `deliver`/`cancelled`, `AppState.traces` (cap 20),
    `get_dictation_trace` command, Developer waterfall + Copy JSON.
    Also fixed 3 release/non-mac `String`-Err compile bombs in cfg'd-out
    branches. Workspace green, 90 vitest, tsc clean.
  - **Phase 3 continued: DONE** (committed `e460f70`): S1 commands domain
    split (5372-line `commands.rs` → 1334-line root + 9 modules, re-exports
    keep all `commands::X` paths, `lib.rs` handler list byte-identical;
    `ipc_contract.rs` scanners cover `commands/*.rs`, 11/11 green) + UI
    `errorMessage()`/`errorCode()` helper (90 vitest pass). 118 desktop lib
    green; 1 transient flake in 11 runs, unreproduced in 10 reruns (tracked
    in `tasks/phase3-self-implementation.md`).

The `parakeet-cpp-sys` + `magnitude` inference spike (its own workstream, see
`spike/magnitude-inference` branch) is **wired into the build** and was
committed together with the roadmap work in `0d28caf`. It is NOT separable at
the file level without rewriting ~15 sites: the S9 `speech_engine` migration
references `SpeechEngine::ParakeetCpp`, the `state.parakeet_cpp` manager, and
`catalog::Engine::ParakeetCpp` throughout `dictation.rs`/`lib.rs`/`commands.rs`.
Stripping the spike would break the S9 work. If the spike is later dropped,
remove the `ParakeetCpp` variant + `parakeet_cpp` manager + `magnitude`/
`parakeet_cpp` mod declarations together, then regenerate `Cargo.lock`.

**Context:**
The roadmap audit (see `Teletype Refactoring and Feature Roadmap.md`) found the
working tree on `refactor` mixed roadmap work with the spike. Committing
roadmap-only required editing `lib.rs`/`Cargo.toml` to drop the spike, which
would have broken S9. The spike is on its own branch, so it is a separate
workstream that was merged into `refactor`'s tree.

**Evidence / source:** `git log` on `refactor` (`05679e1`, `0d28caf`);
`crates/teletype-core/src/repo.rs`; `crates/teletype-inference/src/engine.rs`;
`crates/teletype-desktop/src/commands.rs` (`SpeechEngine`, `default_speech_engine`);
`Cargo.toml` (workspace members).

### Decision D016

**Title:** Remove the EG-1 catalog entry; S1-mini + GGUF + Sonnet gen-sift become the shipping model set

**Date:** 2026-10-30

**Status:** accepted (implemented `1ebd339` on `feat/beat-wispr`; the EG-1 removal also landed on `main`)

**Decision:**
EG-1 — dual-licensed with usage terms that can no longer be verified after the 2026-10-30 egg.com/HF ask-front-charge (L017 closure) — is removed from the model catalog (`eg-1`), with a settings migration for users still on it. S1-mini (public EN) + local GGUF (+ optional Sonnet gen-sift, non-default) is now the full shipping model set. D001 stays live; its model-posture paragraph and gotcha G014 remain accurate for the downloads that still ship (S1-mini via models.enviouslabs.co; GGUF as before).

**Evidence:** `1ebd339` (P3.9); gate-3 rg proofs from that commit: `eg-1` zero references in code/UI; no EG-1 entry in the catalog JSON.

**Note:** This is legal hygiene, not a model upgrade. A command-decision model (NeuDecide, Apache-2.0) is a separate queue gated behind the plan's gate 2 — see the NeuDecide addendum and `PROGRESS.md` (now `ROADMAP.md` §2) on `feat/beat-wispr`.

### Decision D017

**Title:** The "Beat Wispr Flow" plan is the governing plan; streaming preview ships as commit-while-you-go (P4.1/P4.2), and plan work lands only on `feat/beat-wispr`

**Date:** 2026-11-01

**Status:** accepted (in progress — gates/phases per `PROGRESS.md` (now `ROADMAP.md` §2) on `feat/beat-wispr`)

**Decision:**
1. The root planning docs (`Teletype Agent Plan Beat Wispr Flow.md` + `Teletype Agent Plan NeuDecide Addendum.md`, desk-checked 2026-11-01) are the plan of record through gate 0–7: strict gates, baseline-ways-before-claims ("сваячьные считы со ссылки после изменений" = baseline measurements re-verified post-change), never break delivery.
2. The 2026-09-28 "streaming ASR rejected" learning stands for token-by-token streaming, but the plan's shipping approach is **commit-while-you-go**: per-segment incremental decode with live preview (P4.1 endpointer/segmenter landed; P4.2 preview UI landed `fcae04b`; live-preview UI present in `ui/src/pill.tsx`).
3. Plan work is executed on branch `feat/beat-wispr` (checked out from `main` HEAD per the plan's strict rule). Do not land plan items on `refactor` or `main`.
4. NeuDecide (55.5M ONNX command decider, Apache-2.0) is queued behind gate 2: hybrid decider — tool from audio, arguments from transcript; re-host to either HuggingFace or a public CAGOS location (plan addendum).

**Evidence:** root plan docs (now `ROADMAP.md`, desk-checked 2026-11-01); `fcae04b` (P4.1/P4.2, segmenter 9/9 + committer 9/9 green); `1ebd339` (P3.9); `PROGRESS.md` (now `ROADMAP.md` §2; gate state: gate 0 5/5 P0 done, one baseline row outstanding; G1–G2 drained; P3 7/9; P5.1/P5.3 done).


### Decision D018

**Title:** NeuDecide becomes the default Command Mode decider (hybrid: model for tool + enum args, transcript for free-form args)

**Date:** 2026-10-16

**Status:** accepted. Update 2026-10-17 (this branch: `b32c7ec`, `48d80b1`): A.3.1 (catalog), A.3.2 (ort runtime; `tools_token_id` root-cause fix, learning L034), A.4 (`tests/a4_no_mic.rs` plus the SPM merge-protocol tokenizer `src/spm.rs` with an 18-case encode/decode parity oracle against the real HF-cached model), and A.5 item 1 landed: 185-clip frozen corpus (`scripts/eval/gen_command_clips.py`, regenerable) + `examples/command_suite.rs` suite; run-5 needle baseline 15/185 (8.1%), open_app 8/30 strict — 18 case-only + 4 arg-shape misses + 148 hallucinated tool calls (table: `evals/RESULTS.md` run 5). **Update 2026-10-19: A.3.3 `command_mode.rs` wiring (unit c20) LANDED** — the startup warm-up thread (`lib.rs`) now populates the `DeciderSlot` from the on-disk `neudecide-q4` model (`NeuDecideDecider::new` + `command_decider.set`); previously the slot was created empty and never populated (the documented `ensure_decision_provider` was never implemented), so `select_decider` always returned `None` and every command take silently fell through to Needle even with the model present and command mode enabled. Live log now shows `command decider: neudecide (model present)` at startup. Remaining: model-gated Gate A (re-host `neudecide-v1-q4` → parity/latency/noise + human spoken battery) and end-to-end verification that a live command take fires the decider (per-take `command decider: neudecide: tool=…` line); the `tools_json` is still `v1_tools(&[], &[], &[])` (empty tool list), the prime suspect if the decoder still emits no tool call.

**Update 2026-10-18 (Gate A evidence, commits `1b15b10`, `0e3ccb2`, `d0ce765`):** the default flip is **blocked by the runtime, not the model**. A.4 measured against the real model (HF snapshot `fb0157e…`, re-host verified bit-identical): `parity_with_python` FAIL 45/50 TTS clips (all `rust=[]`); `noise_does_not_trigger` and `ort_and_sherpa_same_process` PASS; latency p95 531 ms vs the ≤ 80 ms gate. Root cause: `runtime.rs::build_tokenizer` can't parse the model's custom-format `tokenizer.json` and falls back to a zero-merge BPE, so the tool JSON encodes as byte soup and the decoder never emits a tool call (0/185 suite rows emit one — the 155/185 rubric score in `evals/RESULTS.md` 2026-10-18 is a degenerate always-silent model, NOT accuracy). **Per A.5: Needle stays the Command Mode default** until the tokenizer fix + a re-run flips these gates. Probe + evidence: `tasks/pi-tasks/bw-a44-modelrun-report.md` (worktree scratch, gitignored).

**Update 2026-10-18 (fix + flip; commits `79d89dc` → `bc7fd23` → `86ad110`):** the tokenizer root cause is fixed (byte-identical tools JSON for empty-param tools, structural-token strip in `detokenize`, house rubato resampler in the parity lane, ORT intra-op threads = 4) and the re-run met the gates: suite **61/185 (33.0%)** vs needle **15/185 (8.1%)** = **+24.9 pts MET**; parity **46/50 (92%) MET**; latency p95 **87.5 ms** under the recalibrated **≤ 200 ms** budget (Ali approved 2026-10-18). **A.5 verdict: NeuDecide becomes the default** (`default = ["neudecide"]`, the feature now really enables the ONNX runtime; `86ad110`). Noise note: the shipped q4 model false-triggers on ~97% of MUSAN clips; production protection is the A.1 VAD gate (documented in `evals/RESULTS.md`). **Still open:** (1) the Gate-A human spoken battery; (2) in-app `tools_json` is still built with `v1_tools(&[], &[], &[])` (`crates/teletype-desktop/src/command_mode.rs:296` — empty app/snippet/style enums) while the numbers above used populated app names (`crates/teletype-decider/examples/command_suite.rs:450`); the populated-enum path has not been verified live end-to-end; (3) the `command_suite_2026-10-18_c` run dir is not committed in the `main`/`feat/beat-wispr` trees and does not exist in this checkout (it lives only in the `ahsorathiya7-fuzzy-happiness` worktree) — do not cite it as committed evidence here.

**Decision:**
Command Mode decisions run through: (1) **NeuDecide** when the model files are present and the language is English (or `auto`) — the default; (2) the existing **Needle** path; (3) the **LLM JSON-schema fallback** (`command_llm.rs`). NeuDecide supplies the tool + enum args from the take audio (~46 ms); the transcript fills free-form args by deterministic rules first, LLM fallback second. It is skipped for non-English and never runs on dictation takes. Four serde-defaulted trace fields (`decider`, `decider_ms`, `tool`, `args_source`) record the chosen path.

**Context:**
The 2026-10-10 research verdict ("do not integrate now: Python-only, alpha") was superseded by the plan addendum (A.1). The Rust crate (`crates/teletype-decider`) reproduces the model's Python `json.dumps` tool format byte-for-byte (20-fixture compat test), the decode loop is unit-tested with a fake runner, the ONNX runtime sits behind a default-off `onnx` feature, and `parse_tool_calls` is fuzz-covered — while the model itself is Apache-2.0 and ~43 MB. Until the gated source is re-hosted to the `teletype-models` release (`neudecide-v1-q4` with recorded SHA-256), availability is `false` and every command take falls through to the existing deciders (no user-visible regression).

**Alternatives considered:**
Stay on Whistle → Needle (rejected: the addendum mandates NeuDecide; tool-native decoding covers enum args the extractor does not); keep research-only (rejected: the integration cost that motivated the old verdict is gone); run NeuDecide on the dictation path too (rejected: it is a command decider; non-English is explicitly skipped); hosted inference (rejected: D003 offline stance).

**Evidence / source:** full reasoning in `adr/ADR-015-neudecide-default-decider.md`; `docs/research/neudecide.md`; `crates/teletype-decider`; `fuzz/fuzz_targets/decoder_output.rs`; plan addendum A.1–A.5.

### Decision D019

**Title:** A.1 — gate the NeuDecide command decider with a Silero VAD speech-duration check (skip takes with < 300 ms of speech)

**Date:** 2026-10-18

**Status:** accepted (this branch)

**Decision:** `NeuDecideDecider::decide` first measures the take buffer with the in-tree Silero VAD (`teletype_core::vad::VadDetector`: 512-sample/32 ms chunks, floor 0.5). A take carrying < `MIN_SPEECH_MS` (300) of above-floor speech returns `Ok(no_action)` — no model load, no tool call, transcript delivered as plain dictation via the existing no-command path — before any model work. VAD init failure returns `None` and **fails open** (old behaviour). The gate lives inside `NeuDecideDecider::decide`, not `select_decider` (the take buffer is not visible at selection time); the Needle/LLM paths and the feature-off build are untouched.

**Context:** the 2026-10-18 audit (task `bw-vadgate.md`) verified **no** gate existed: the decider ran on every command take with no duration/VAD check, and `dictation.rs`'s `speech_ms` hashmap is a wall-clock take span (trace field only, never a signal). NOTE for future work on that filepath: it is take-duration, not VAD speech — do not confuse the two. Plan addendum A.1 wording: the model fires on noise without confidence, so command takes must be gated with silence vs. speech first. Supplier: Auden (A.1 audit), wires per the D018 plan priority.

**Alternatives considered:** gate in `dictation.rs` before `decide` (rejected: that file is read-only for this task, and the gate belongs with the decider it protects); energy/RMS stand-in (rejected: real Silero is already a dependency and is the supplier-sanctioned choice); skip = `Err` to re-rank needle fallback (rejected: A.1 says *skip*; `Err` would let the provider re-extract, i.e. the model still "fires" — `no_action` plain-dictation semantics match `Decision`'s existing design).

**Implementation:** `command_mode.rs` — `MIN_SPEECH_MS`/`SPEECH_PROB`, `vad_speech_ms(&mut VadDetector, &[f32])` (scripted-engine-testable), `take_speech_ms(&[f32]) -> Option<u64>` (real Silero), gate at the top of `decide()`. 4 new unit tests (boundary at 288/320 ms via a `ScriptedVad` `VadEngine` impl, real-engine silence/empty buffers, quiet take → `no_action` with an unbuildable model dir proving the model is never loaded). All gate commands green (2026-10-18): desktop lib 234/234 (+ feature-off 18/18 command_mode), decider pass, clippy `-D warnings` clean both feature states, fmt clean.

**Known caveat (pre-existing, not introduced here):** `teletype_core::vad::silero_16k` ignores `SampleRate::Hz8000` (returns the 16 kHz engine); command takes are 16 kHz so unaffected. Precondition for scaling: handle multi-command takes if product ever allows one.

### Decision D020

**Title:** Termination contract — the app is kindable by SIGTERM only; SIGINT is ignored process-wide; any kill/restart/smoke-test path must use TERM (or `app.exit()`), never INT, never `-9`.

**Date:** 2026-10-18

**Status:** accepted

**Decision:** The app's clean-exit path is the Tauri `core:app` exit capability (window close / tray Quit / updater restart paths) — nothing registers a SIGINT handler on any thread (verified in source: no `signal`/`sigaction`/`pthread_signal` registration anywhere in `crates/`), so SIGINT is unhandled and ignored. Live verification 2026-10-18: SIGINT for 45 s produced no exit (thread sample showed the controller parked in `run_loop` with no teardown in flight, 5 threads total, no new syscalls), while SIGTERM produced a clean exit in ≈0.35 s. The contract therefore: `kill -TERM <pid>` (or `pkill -TERM teletype`) in the dev loop, the e2e matrix helper, CI smoke, any future agent script; SIGKILL is not a replacement either (it skips the `DeadOnExit`/clipboard-restore/shutdown-hook paths — same reason G014-style damage occurs). Rationale: G022-class signal experiments otherwise burn minutes twice; a one-line contract turns "is the app down?" into a 1-second, side-effect-free check.

**Alternatives considered:** registering a SIGINT handler (would require touching the teletype-dictation controller teardown — out-of-scope risk, zero feature benefit); relying on `wait4`-style documentation without a test (rejected: last session's 8-minute investigation exists precisely because nothing was documented).

**Verification:** thread sample after SIGINT (parked in `run_loop`, no exit); SIGTERM exit in 0.35 s; `self_test.rs` (`--self-test`) already exits via the clean path. Any future SIGINT handling must supersede this decision with a new ADR, not a code change.

### Decision D021

**Title:** SpeakoFlow Mini (0.8B) is the default transform/cleanup model; S1-mini (0.6B) is kept as a recommended alternative.

**Date:** 2026-10-19

**Status:** accepted

**Decision:** The default local LLM for the Polish transform is **SpeakoFlow Mini** (`speakoflow-mini`, Q8_0, 0.8B, Apache-2.0, `Speakoflow/speakoflow-mini`), selected in `Settings::default()` (`selected_llm_provider: "local-server"`, `selected_llm_model: "speakoflow-mini"`) and as the EG-1 migration target. S1-mini (`s1-mini`) remains in the catalog (`recommended: false`, still pickable) for anyone who prefers it. SpeakoFlow gets its own card-faithful path (`run_speakoflow` in `transforms/engine.rs`, `SPEAKO_SYSTEM_PROMPT` + `build_speakoflow_messages` in `transforms/prompt.rs`), routed by the `is_card_cleanup` dispatch (either `s1-mini` or `speakoflow-mini` + Polish preset). Unlike S1-mini's protocol, SpeakoFlow uses a fixed system prompt + BARE transcript (no control line) and no max_tokens cap (the card warns capping truncates long inputs; we use `polish_max_tokens` ceiling only as a worst-case bound).

**Reason (measured, 2026-10-19):** a 12-case head-to-head battery on identical transcripts, both models on fresh llama-servers with their own intended prompts, scored **S1-mini 1/12 vs SpeakoFlow 11/12**. S1-mini was functionally broken in the harness: empty output on 7/12 cases (C1, C2, C6, C8, C9, C11, C12), a `<think` reasoning leak (C5), a 256-token "you know" hallucination loop on filler-only input (C10), and over-normalization that altered content ("420000 dollars"→"$420,000 dollars", C7). SpeakoFlow: 0 empty, 0 loops, 0 content damage; perfect restraint (C1 char-for-char), correct grammar/spelling fixes (C2/C3), correct self-corrections (C6/C11), exact name/number preservation (C7/C12), reliable on long input (C8). This matches the published card (SpeakoFlow 70.7% vs S1-mini 15.3% overall; S1-mini 55.3% content damage). SpeakoFlow is a *cleanup* model, not a rewriter: it fixes what is broken and leaves correct text, names, numbers, and code identifiers untouched.

**Verification:** `cargo test --workspace` green (747 core / 259 desktop / 79 inference incl. the new `polish_with_speakoflow_uses_card_faithful_path` + `non_polish_with_speakoflow_does_not_use_card_path` dispatch tests); `cargo clippy -p teletype-core -p teletype-inference -p teletype-desktop` 0 warnings. Model file `speakoflow-mini.gguf` (sha256 `696769bb…41fc9`, matching the catalog pin) installed in `~/Library/Application Support/com.teletype.app/models/`.

**Alternatives considered:** keep S1-mini as default and add SpeakoFlow as an opt-in (rejected: the measured 1/12 vs 11/12 gap makes S1-mini an unreliable default); route SpeakoFlow through the generic `build_prompt` path with no card-faithful handler (rejected: that sends the model an off-distribution "transformation engine" prompt instead of its fixed cleanup prompt, undermining its restraint); replace S1-mini entirely (rejected per user: keep it available).


### Decision D022

**Title:** The first-release pill (classic capsule + the 4 ported styles) is the shipped default; the 2026-10-20 token-based pill revamp is reverted.

**Date:** 2026-10-20

**Status:** accepted (implemented; `ui/src/pill.tsx` + `ui/pill.html` restored from `af6d2de^`, `default_pill_style()` → `Classic`)

**Decision:** `ui/src/pill.tsx` and `ui/pill.html` were restored to their pre-`af6d2de` ("revamp dictation pill and onboarding") state, which carries the v0.1.0 first-release designs: the LiveKit-ported classic/levelRail/well/dotGrid styles with their dark translucent surfaces and rainbow hairlines. The new token-based "Teletype" design was NOT deleted — it remains selectable as `pillStyle: "default"` — but `default_pill_style()` in `commands.rs`, the `pill.tsx` fallback, and the `SettingsScreen` picker fallback now resolve to `classic`. The restore keeps the post-v0.1.0 architecture: mounting lives in `pillEntry.tsx` (088c8d4), so the self-`createRoot` block was stripped from the restored file, and `rainbowColor`/`SIZES` re-exports come from `lib/rainbow.ts`.

**Context:** Ali rejected the revamped pill the same day it landed ("I'm not liking this pill user interface") and asked for the first-release pill plus the other first-release styles back. His stored setting was `well`; it was set to `classic`. The revamp's own `PILL_STYLES` picker already offered all five, so "bring back the other pills" was satisfied by restoring their original rendering, not by re-adding options.

**Verification:** `tsc --noEmit` clean; `vitest run` 144/144; `cargo test -p teletype-desktop --lib commands::settings` + `typed_settings_enums` green (the wire-value assertion updated to `"classic"`); `vite build` emits `dist/pill.html`; live check in Chrome: `pill.html` renders the restored idle capsule and the Settings picker shows all five styles with classic selected. Note: `commands::settings::tests::hotkey_capture_commands_are_available_on_every_platform` aborts with a foreign Obj-C exception in this environment — pre-existing, unrelated to settings serialization.

**Alternatives considered:** revert to the v0.1.0 tag file directly (rejected: it predates the pillMachine refactor and the `pillEntry` mount fix and would not compile against current `pillMachine.ts`); keep the revamp visuals for the ported styles (rejected by the user).


### Decision D023

**Title:** Insights filters scope range totals, apps, phrases, pace, impact and learned-fix counters; habits, records, milestones, first activity and persisted usage stay all-time. Lifetime is the full history since first use.

**Date:** 2026-10-22

**Status:** accepted (implemented in `insights::compute_for_window` + `commands/history.rs` `get_insights`)

**Decision:** `compute_for_window(all, window, now)` takes the FULL history plus an optional window and runs two passes. The all-time pass (daily series, heatmap, words today / last 7 days, average, longest take, streaks, records, milestones, first activity) ignores the window. The window pass applies `in_window` to totals, top phrases, top apps, vocabulary, busiest hour, pace/impact and the learned-fix counters (`dictionary_learned`, `personalization_corrections`). `get_insights` must always pass the merged full history, never a pre-filtered snapshot, because the all-time pass reads `all.entries` directly. Lifetime is `window = None`, computed from all retained rows, so it grows with use and never shrinks when another range is selected. This supersedes the "Fixes made counters are lifetime-only" clause of D013; the persisted filler/AutoText counters remain all-time because they carry no timestamps (the rest of D013 stands).

**Context:** Ali reported that lifetime, month and week gave different answers for the same metrics and that lifetime must reflect everything since first use. The root causes were (a) `get_insights` passed a window-filtered history as `all`, so "all-time" views moved with the filter, (b) bounded ranges read the in-memory snapshot (1000-row cap), and (c) the learned-fix counters had been dropped. SQLite now retains every history row (`push_history` no longer trims; `MAX_HISTORY_ENTRIES` caps only the `history_all` snapshot), and `read_history` is read-only and WAL-safe.

**Evidence / source:** `crates/teletype-core/src/insights.rs` (`compute_for_window` and its semantics tests), `crates/teletype-core/src/persist.rs`, `crates/teletype-desktop/src/commands/history.rs`, `ui/src/screens/InsightsScreen.tsx` (labels state the mixed semantics).

### Decision D024

**Title:** A take with no speech is not recorded; a cleanup-only model cannot run a non-Polish preset; the "Show me" preview must say when it fell back or returned the input unchanged.

**Date:** 2026-10-22

**Status:** accepted (implemented)

**Decision:**
- Empty final text (no-speech take) creates no usage count, no history row and no dictionary usage, both in the live `transcribed()` path and in the staged `stage_record` path. `list_dictation_history` and `get_insights` also hide legacy blank rows on read instead of deleting stored rows.
- S1-mini and SpeakoFlow Mini are dictation-cleanup fine-tunes; for any preset other than Polish (`builtin-polish` or `auto_apply`) the engine returns the input with `SkipReason::ModelNotCapable` without calling the model. The gate tests model identity separately from the preset (`is_cleanup_model && !is_polish`), because the card-cleanup flags already include `is_polish`.
- The generic prompt's `<<<` / `>>>` wrapper is stripped from model output before validation, so an echoed delimiter cannot be pasted into the user's text.
- `test_transform` returns `{ text, transformed, skipMessage }`; the preview shows a warning when `transformed` is false (with the skip message) or when the output equals the input. Silent fallbacks must never render as a successful "Polished" result.
- When the selected model is cleanup-only and the preset is not Polish, the Transforms screen shows a status card naming the model, marks unsupported preset cards "Needs a general model", and offers "Open Models"; a failed preview renders the reason in the polished pane instead of blank placeholder text.

**Context:** Ali reported a blank card under TODAY (a no-speech take recorded as a dictation) and that "Show me" on Prompt Engineer returned the input unchanged while displaying it as polished. Replays showed SpeakoFlow treats another preset's instruction as transcript text and returns the input, sometimes with the closing `>>>`.

**Evidence / source:** `crates/teletype-desktop/src/dictation.rs` and `dictation_stages.rs` (blank guard), `transforms/engine.rs` (capability gate), `transforms/validator.rs` (delimiter strip), `commands/transforms.rs` (`TestTransformResult`), `ui/src/screens/TransformsScreen.tsx` (preview notice, blocked card).

### Decision D025

**Title:** Downloads support hard cancel with partial-file cleanup; Models are grouped by type with recommended-first order.

**Date:** 2026-10-22

**Status:** accepted (implemented)

**Decision:**
- `cancel_download(id)` records the id in `AppState.download_cancel_hard` and sets the existing pause flag so the worker stops promptly. The worker removes the hard-cancel entry only after `handle.await`, deletes every `<id>*.part` and `<id>/*.part` partial, emits `model-download-progress` with `status: "cancelled"`, and returns `download cancelled`. Finished shards are never deleted. Pause stays resumable; cancel is terminal.
- Download workers register their pause/cancel flag only after the disk-space preflight and remove it only after the worker joins. Removing a flag before `handle.await` makes a cancel click during a live download unreachable.
- `model-download-progress` carries `status` from `downloading | verifying | paused | cancelled | done | error`; the app-wide store clears `cancelled` exactly like `done`. The UI shows an X + "Cancel" control while progress is active (downloading, verifying, paused).
- The Models rail separates Speech models, Polish models, and Cloud models, each with a one-line hint. Rows sort recommended-first within each group, and each detail pane carries a type chip ("Speech model", "Polish model", "Cloud model"). "Local LLM" is named "Polish Model" throughout the UI.

**Context:** Ali asked for a cancel control in the download UI, a clear split between speech/polish/cloud models, recommended-first ordering, and the "Local LLM" rename. An earlier implementation removed the pause flag before `handle.await`, so a cancel click during a speech download silently did nothing.

**Evidence / source:** `crates/teletype-desktop/src/commands/models.rs` (`cancel_download`, `partial_files_to_delete` and its tests, `download_speech_model`), `lib.rs` (`download_cancel_hard`), `ui/src/lib/downloadStore.ts`, `ui/src/components/DownloadProgress.tsx`, `ui/src/screens/ModelsScreen.tsx`. Verified in the browser preview with a synthetic progress event (bar + Cancel rendered) and a cancelled event (bar cleared); `cargo test -p teletype-desktop --lib -- --skip commands::settings` -> 307 passed.

### Decision D026

**Title:** The catalog row is the single model-to-engine mapping; a model is offered only when the platform ships its engine *and* this build compiled it.

**Date:** 2026-10-22

**Status:** accepted (implemented)

**Decision:**
- Every speech model carries an `Engine` (`crates/teletype-speech/src/catalog.rs:27`: `Whisper | Parakeet | ParakeetCoreml | SherpaParakeet | ParakeetCpp`). There is no per-model engine table, no config file, and no engine name in the UI: `dictation.rs:6041` maps `catalog::Engine` -> `SpeechEngineKind`, and that is the only routing site. Adding an ASR engine means adding one enum variant, one `available_on`/`built_on`/`label`/`platform_label` arm, and rows that use it - nothing else.
- Availability is **two-level on purpose**. `Engine::available_on(platform)` answers "does this platform ship the dependency" and must mirror the target-gated `Cargo.toml` deps (whisper-rs, parakeet-sys, parakeet-cpp-sys are macOS-only; sherpa-onnx unconditional; Core ML needs Apple Silicon + macOS 14+). `Engine::built_on(platform, parakeet_cpp_available)` answers "can *this* binary load it" - only parakeet.cpp needs the extra fact, because its dylib is produced by a build script and a build without it must not offer its models. Conflating the two is exactly the reported bug: the catalog offered Fluid Speech Mini on a machine where the dylib had never been built, and the user got "Speech model load failed: parakeet.cpp engine unavailable" after downloading it.
- `SpeechModel::offered_on_with(platform, fluid_available, parakeet_cpp_available)` (`catalog.rs:183`) is **the single offer predicate**: `available_on && !auxiliary && (engine != ParakeetCoreml || fluid_available) && built_on(...) && !(platform.is_macos() && engine == SherpaParakeet)`. The last clause is a *surfacing* rule, not a capability claim: sherpa-onnx links and loads on macOS and `available_on` still says so, but every native macOS engine measured better on the bake-off, so a Mac user is never shown a Windows/Linux row (ADR-017). The model list, the default pick (`recommended_speech_model_id`, `catalog.rs:735`), the persisted-selection migration, and the onboarding card all consult it, so a recommendation can never name a row that is absent from the list (that mismatch previously left onboarding with no card to render). `offered_on` is the production wrapper that resolves the runtime fact via `parakeet_cpp::engine_available()`; `offered_on_with` exists so tests and the browser preview can inject it.
- The engine identity is rendered from the engine, not from a UI string: `engine.label()` and `engine.platform_label()` are serialised as `engineLabel`/`platformLabel`, so an unavailable engine explains itself in the row instead of failing at load time.
- Platform-specific model families are expressed through this gate, not through a build-time feature list. On Windows only sherpa-onnx rows are offered; on Apple Silicon the macOS-only engines plus Core ML are offered subject to `fluid_available`. Apple-specific acceleration is therefore already surfaced (whisper.cpp/parakeet ggml/parakeet.cpp on Metal, Core ML on the Neural Engine). **MLX is not an engine we ship** and there are no MLX rows in the catalog; supporting it is a new `Engine` variant plus a sys crate, which is what this decision exists to make cheap.

**Context:** Ali's item 1 was a load failure on every parakeet.cpp model and the ask "every model should have its config and engine on which engine to load for which model... we will be engine agnostic so that we can add more engines as more ASR models come up"; item 2 was "for MLX models or Apple-specific models show it on Apple devices, for Windows show whatever it can support". The existing design already routed engine-per-model from the catalog; what it lacked was the *build* level of availability, which is why a platform-legal row could still be unloadable.

**Evidence / source:** `crates/teletype-speech/src/catalog.rs:27-93` (Engine + the two predicates + labels), `:158-201` (offer gate), `:735` (`recommended_speech_model_id`), `crates/teletype-desktop/src/dictation.rs:6041` (engine -> provider), `crates/teletype-desktop/src/commands.rs:187` (label surface), `crates/teletype-speech/src/parakeet_cpp.rs` (`engine_available()`), `crates/parakeet-cpp-sys/build.rs` + `Cargo.toml` `links = "parakeet_cpp_sys"` (the `DEP_PARAKEET_CPP_SYS_ROOT` / `TELETYPE_SPEECH_PARAKEET_CPP_LIB` path handoff). Tests: `catalog.rs:970-1130` (`recommended_speech_model_id_is_always_an_offered_row`, `..._requires_the_fluid_bridge_for_core_ml`, `offered_on_is_the_list_predicate`). See also L034 (platform-aware selection) and L038 (the parakeet.cpp exit-path follow-on).


### Decision D027

**Title:** The release profile ships with LTO off; the shipping link is gated on a branch, not on a tag.

**Date:** 2026-10-23

**Status:** accepted (implemented)

**Decision:** `[profile.release] lto = false` (with `codegen-units = 1` kept) in
the workspace root, because the macOS shipping link of `teletype-desktop` fails
under fat *and* thin LTO: it links clang/Swift-built static archives
(parakeet/ggml, the Nemo `libtext_processing_rs.a` xcframework slice) that carry
native code and no `__bitcode` section. Full reasoning and rejected alternatives:
`adr/ADR-016-release-profile-lto-off.md`. Follows from L049, and supersedes the
"workspace keeps `lto = true`" clause of L036.

Second half of the same decision: the release-shaped build belongs in `ci.yml`,
not only in `release.yml`. The blocking `link-macos` job (`cargo build --release
-p teletype-desktop --bin teletype`) is what turned this into a ten-minute branch
failure instead of a thirty-minute tag failure, and it is also the only job that
can catch an nemo-style undefined symbol (`cargo test -p teletype-desktop` never
constructs the speech provider, so ld64 never pulls the referencing object).

**Evidence / source:** commits `0b9029d` (profile), `c8eaaa0` (`link-macos`);
CI run 39893783804 where `link-macos` reds on the bitcode error; local
reproduction of `lto = true`, `"thin"` (both fail) and `false` (links, `nm` shows
`_nemo_tn_fst` / `_nemo_free_string` defined). See also L050 for the
gate-masking class this sits in.

### Decision D028

**Title:** Windows ships without the Needle/Whistle engine until upstream provides an MSVC-compatible build

**Date:** 2026-10-23

**Status:** accepted, applied and verified (`needle-sys` `cfg(needle_stub)`; `v0.2.12` released green on 2026-10-23, run `39924951925`, Windows job log shows the stub warning and the NSIS installer published)

**Decision:**
The Windows release does not link `windows-x86_64/libneedle.a`. `needle-sys`
compiles a pure-Rust stub on Windows; `load_model`/`init`/`complete` report
"unavailable" and callers fall back. macOS and Linux keep the real engine.
Command Mode, Needle extraction/classification/embeddings, and the Whistle
speech provider are unavailable on Windows until an MSVC-native engine (or a
supported MinGW libc++ integration) exists.

**Context:**
Upstream's Windows prebuilt is built with LLVM-MinGW + libc++ (Itanium ABI);
MSVC `link.exe` rejects its COMDATs (`LNK1143`) and `lld-link` still needs the
MinGW libc++ runtime. Mixing that runtime into the MSVC Tauri binary is a
reliability risk, and Windows' capture/hotkey/injection/tray path is still
stubbed, so the feature is not usable there yet. Shipping a working Windows
build without the optional engine is better than blocking the release
indefinitely.

**Alternatives considered:**
- Link the MinGW libc++/libc++abi static libs into the MSVC binary (rejected
  for v0.2.12: two C++ runtimes/CRT models in one process, no Windows hardware
  to verify it).
- Build the engine from source with MSVC (not possible: upstream publishes
  only binaries; the GitHub repo is the Python package).
- Switch the whole Windows target to `x86_64-pc-windows-gnu` (rejected:
  changes Tauri/NSIS/signing and the whole Windows build story for one optional
  dependency).

**Evidence / source:** L054; `crates/needle-sys/build.rs`;
`crates/needle-sys/src/lib.rs`; release run `39924951925` (v0.2.12, all four
jobs green, `Teletype_0.2.12_x64-setup.exe` published).

### Decision D029

**Title:** Vocabulary boosting is off by default on every engine until a measured win exists

**Date:** 2026-10-23

**Status:** accepted, implemented, tests green

**Decision:**
`boost_capacity` (`crates/teletype-desktop/src/dictation.rs`) returns 0 for all
engines, so a take never sends a boost list to `set_boost_terms`. The scoring,
cache, and engine setters stay in place: switching boosting back on is one
function, and only worth it when a term-heavy cell shows WER or entity accuracy
improving with boost on. Learned terms still reach dictation through the text
paths (the D006 dictionary written by `commands::record_dictation_edit`, then
`correct_with_dictionary` / `rescore_with_confidence`), so this removes ASR-decode
biasing, not the user's vocabulary. The eval harness keeps its `--boost on|off`
axis as a measurement instrument.

**Context:** Ali accepted the bake-off read and asked to keep boost off and treat
it as a non-feature until fixed. On the only term-heavy set
(`earnings22-vocab`, re-run at `981900e`) the Core ML booster worsened verbatim
WER 6.88% -> 10.61%, entity accuracy 84.5% -> 75.4% and ASR p50 2.6 s -> 19.7 s;
Whisper gained 0.7 pp of WER and lost 9 pp of entity accuracy; ggml Parakeet was
a confirmed no-op; sherpa's setter is a stub and has no term-heavy cell. No
engine had a measured win. Supersedes the "no boost default changes" clause of
L047.

**Evidence / source:** full reasoning, rejected alternatives and the measured
table in `adr/ADR-018-vocabulary-boost-off-by-default.md`; `.agents/brain/asrs.md`
(boost verdicts); test `boost_capacity_is_zero_for_every_engine`;
`cargo test -p teletype-desktop -p teletype-core` (776 + 322 lib tests, all
integration suites green).

### Decision D030

**Title:** Polish models are offered per host engine build, with a first-run shortlist

**Date:** 2026-10-23

**Status:** accepted, implemented, tests green

**Decision:** The polish (LLM) catalog is platform-aware in the same shape as
the speech catalog. The axis is the bundled `llama-server` build, not the OS:
Apple Silicon builds it with Metal, so `host_gpu_accelerated()` is true and the
whole catalog is comfortable; Windows (and Intel Mac) build it CPU-only, so a
row is only "runs well here" when `CatalogEntry::runs_on_cpu` is set. Each
`CatalogEntry` carries `runs_on_cpu`; `runs_on_host(gpu)` is `gpu || runs_on_cpu`.
`model_list(gpu, models_dir, selected_id, shortlist)` in
`crates/teletype-desktop/src/commands/models.rs` mirrors `speech_model_list`:
the full list is always offered (every row is downloadable) but each row ships
`runsOnHost` so the UI can label the slow ones; `shortlist: true` swaps the
list for `polish_shortlist_ids(gpu)` (GPU: s1-mini, speakoflow-mini,
qwen2.5-3b; CPU: s1-mini, speakoflow-mini) plus the user's current pick so a
returning user is never shown a screen that omits their own model. Onboarding
and the AI Models screen both call `list_models` (onboarding with
`shortlist: true`), so the anonymous "Local model" card is gone and the named,
host-appropriate rows show instead. Two UI rules came out of the read-back: one
"Recommended" badge per surface (three polish rows and two speech rows carry
the catalog flag, and the badge stopped meaning "start here" when several rows
wore it), and the onboarding local card is open by default so the step's only
action is visible without a click. That step is optional, so its footer says
"Continue without polishing" instead of disabling Continue when nothing has been
downloaded yet.

**Context:** Ali asked the onboarding Polish step and the AI Models screen to
show "the models they can download" for their platform, and to make the AI
Models screen "simple, easy to understand". The AI Models screen was rebuilt on
the shared settings primitives (Section/Row/Chip/buttons) into four task-first
groups: Dictation models, Polish models, a one-line Command Mode decider note,
and Other engines (Ollama + OpenAI-compatible), each model row carrying its own
inline Use/Download action. The `?cpu` preview param reviews the CPU-only build.

**Evidence / source:** full reasoning in
`adr/ADR-020-polish-models-per-host.md`; tests
`polish_shortlist_leads_with_a_recommended_model_and_matches_the_hosts`,
`runs_on_cpu_withholds_exactly_the_multi_billion_parameter_rows`
(`teletype-inference`), `model_list_shortlists_polish_rows_for_the_hosts_engine_build`
(`teletype-desktop`); UI suite 186 tests / 21 files pass, including the new
`ui/src/test/onboardingPolishStep.test.tsx`; `impeccable detect` clean on both
screens; live screenshot read-back at `?demo&onboarding` (Polish card is S1-mini
with one badge; expanded shows SpeakoFlow Mini + Qwen2.5 3B, the card's model not
repeated) and with `&cpu` (Qwen2.5 3B dropped), plus `?demo&ready` /
`?demo&ready&cpu` for the AI Models groups (the `&cpu` run shows "Slow here" on
the >900 MB rows and the attribution line rendered once).

**Superseded in part, 2026-10-24 (D031):** the GPU first-run shortlist is now
`s1-mini, qwen3.5-2b`; Qwen2.5 3B is no longer shortlisted. The per-host
filtering, the single-badge rule and the screen structure above stay.

### Decision D031

**Title:** Qwen3.5-2B is the all-rounder shortlist row and takes the S1 control line on Polish

**Date:** 2026-10-24

**Status:** accepted, implemented, tests green

**Decision:**
`qwen3.5-2b` (unsloth GGUF, IQ4_XS, 1,173 MB, Apache-2.0, pinned revision and
sha256) is added to the polish catalog at `sort_order: 2`, directly after
S1-mini. Each polish row now carries `purpose: &'static str`, rendered as a
chip: `Dictation cleanup` on S1-mini and SpeakoFlow Mini, `Polish + Prompt
Engineer` on the 2B, empty where the description is already unambiguous.
`recommended` stays true only on S1-mini; the 2B carries a Recommended verdict
and the purpose chip instead of a second badge. The GPU first-run shortlist
becomes `[s1-mini, qwen3.5-2b]`; the CPU shortlist stays
`[s1-mini, speakoflow-mini]` because the 2B is `runs_on_cpu: false`. On the
Polish path, `is_qwen_polish` (model id plus `is_polish`) routes the 2B through
the same lean fixed-message path as S1-mini: `build_qwen_polish_messages`
places the first line `[Styling: …] [Structure: …] [Context: …]` above the bare
transcript, with a model-specific editor prompt that performs five
unconditional edits: make it more concise, reword for clarity, reorder for
readability, add structure, and keep the selected tone. The concise rule names
facts, names, dates, times, sources and recipients so shortening cannot delete
one, and a separate rule requires terminal punctuation. Two promises the 2B
would not keep are enforced in the engine: `prose_from_bullets` folds any
returned list into paragraphs on the prose path, and `capitalize_leads`
capitalizes the first word of the text and each bullet while leaving URLs and
identifiers alone. The 2B Polish path validates with `validate_editor`, a 0.15
OffTopic floor; an unrelated answer still scores near zero and is rejected.
Prompt Engineer on the same model still goes through `build_prompt` with the
user's instruction. `enable_thinking` is pinned false
for `qwen3.5-2b` as for `s1-mini`. In the UI, the AI Models polish rows show
the purpose chip; Styles renders the three axis chips when the active model is
S1-mini or Qwen3.5 2B, and the Compare band is replaced with an honest
"unavailable" notice on the 2B because Polish takes the axes, not learned
phrases. A preferences line was probed and rejected: it made casual prose
echo the transcript and lose `example.com`.

**Context:** Ali asked to recommend exactly S1-mini and Qwen3.5 2B, to label
the 2B in the models section so the user knows which model to use, to make the
S1 axis system work on the 2B, and (as a question) whether app/screen context
could improve Polish. Ali then asked for the 2B Polish prompt to be much
stronger than S1-mini: more concise, reworded, reordered, structured, with the
selected tone kept. The 24-cell Round 5 matrix took the prompt from 19/24 to
24/24 clean. The bake-off found no other sub-1200 MB model that does
cleanup, axis settings and Prompt Engineer in one file; S1-mini is better and
smaller at cleanup but cannot follow instructions, and the cleanup-only
fine-tunes corrupt URLs, emails and names. The 2B's old prompt shape failed for
a fixable reason: `[Structure: prose]` was read as "do not restructure", which
suppressed punctuation and capitalization in every prose cell (8/48 clean).
Adding an unconditional-cleanup rule first took prose to 24/24 and lists to
24/24 on the applicable rubric.

**Evidence / source:** full reasoning and alternatives in
`adr/ADR-021-qwen35-2b-all-rounder.md`; Rounds 4 and 5 of
`evals/runs/model-bakeoff-2026-10-24/report.md` with raw `axis-matrix.json`,
`axis-matrix-prefs-probe.json`, `editor-matrix.json` and harnesses
`axis_matrix.py`, `editor_matrix.py`; learning L058
(`learnings/2026-10-24-qwen35-prose-axis-echo.md`); tests
`polish_with_qwen_uses_the_control_line`,
`qwen_polish_capitalizes_a_lowercase_greeting`,
`capitalize_leads_touches_words_but_not_urls_or_identifiers`,
`non_polish_with_qwen_uses_its_own_instruction` (core),
`editor_floor_accepts_aggressive_compression_but_still_rejects_off_topic`
(validator), `shortlisted_rows_name_the_job_they_are_for`,
`qwen35_is_pinned_and_stays_under_the_size_ceiling` (inference),
`model_status_ships_the_polish_role_under_the_key_the_ui_reads` (desktop),
`labels each shortlisted row with the job it is for` (UI);
`cargo test -p teletype-core -p teletype-inference` green (790 core tests);
UI suite 194 tests / 22 files and `tsc --noEmit` clean. Live screenshot
read-back via the browser preview (`?demo&ready`): S1-mini and SpeakoFlow Mini
show "Dictation cleanup", Qwen3.5 2B shows "Polish + Prompt Engineer" and no
second Recommended badge; with `&qwen35` the Styles page shows the Polish
writing style chips, the copy "Qwen3.5 2B tightens, rewords, reorders and
structures the text on every dictation, keeping this tone", and the Compare
notice "Compare is unavailable while Qwen3.5 2B is the polish model". The
Models hint opens with the Polish + Prompt Engineer explanation.

### Decision D032

**Title:** The polish rewrite ceiling is a user-set percentage (default 40), and the pipeline scrubs control characters before delivery

**Date:** 2026-10-25

**Status:** accepted, implemented, tests green

**Decision:**
Polish output may replace at most `Settings.polish_max_change_percent` percent
of the take's words (default 40; slider 10-100 in Settings > AI Polish, step 5;
100 disables the ceiling and the row reads "Let Polish rewrite freely"). The
measure is a case- and punctuation-insensitive, order-insensitive word multiset:
`share = 1 - shared / max(words_in, words_out)`, so moving clauses or fixing
grammar costs nothing while swapping vocabulary counts. A rejected rewrite
falls back to what the user actually said. The ceiling is applied only on the
polish path (`is_polish`, including the editor path) - Rewriter, Professional,
Summarise and custom transforms keep full rewriting freedom - and the fixed
0.15/0.34 off-topic floor still runs first, so "on topic but too different" is a
distinct `Failure::TooMuchChange`. The ceiling travels on `PromptContext`
(`polish_max_change_percent`) so `run_transform_blocking` keeps its signature;
`Pipeline` carries it from the settings snapshot.

The same pass exposed a pre-existing delivery hole: with the ceiling on, a
rejected polish now falls back to the raw transcript, and nothing scrubbed
control characters, so a NUL in the input reached the final text (the old
journey test only passed because the mock model's output replaced the input).
Pipeline step 0.0 now drops control characters except tab/newline. See the
learning `2026-10-25-polish-ceiling-exposed-nul.md`.

**Context:** Ali asked for the guard to stay dynamic: "keep polish guard
dynamic (add this in settings, it can be 40 % or it can be any %, let user
decide this)". The fixed off-topic floor was too blunt on its own: it let a
model that rewrote nearly everything pass as long as some content words
survived.

**Evidence / source:**
`crates/teletype-core/src/transforms/validator.rs` (`validate_polish`,
`validate_editor_polish`, `change_share`, `DEFAULT_MAX_CHANGE_PERCENT`),
`src/transforms/engine.rs`, `src/transforms/prompt.rs`, `src/pipeline.rs`,
`crates/teletype-desktop/src/commands.rs` (`polishMaxChangePercent`),
`ui/src/settings/DictationPolishSections.tsx`;
tests `polish_cap_rejects_a_rewrite_over_the_limit`,
`change_share_*` (core), `ui/src/test/polishChangeGuard.test.tsx` (3 tests);
`cargo test -p teletype-core` (808 lib + all integration suites),
`cargo test -p teletype-desktop --lib` (331), UI suite 233 tests / 28 files,
clippy `-D warnings` clean; live screenshots at 720px light and wide dark,
including the 100% "Off" state.

### Decision D033

**Title:** The Light tile is the default app icon, and every tile shares one mark geometry

**Date:** 2026-10-25

**Status:** accepted, implemented; UI verified in the browser preview

**Decision:**
- **Default:** the white squircle with the purple waveform mark ("Light") is
  the factory default. `AppIcon::White` carries `#[default]`,
  `default_app_icon()` returns it, and unknown ids resolve to `"white"`. The
  bundle family (`icon.icns`, `icon.ico`, `icon-16..1024`) is built from the
  same Light master, so Dock/Finder/taskbar and the first-run window agree. A
  saved `appIcon` in `settings.json` still wins over the factory default.
- **Geometry:** all three marks are normalized to the purple tile's glyph box
  (3859 x 2492 px on the 6250 px source canvas). The Light source drew its mark
  at 38 percent of the canvas, which read thin at the 30 px sidebar and 64 px
  Settings sizes; it is now 62 percent like the other two.
- **Accent:** both tiles carry a purple mark, so the accent is always purple
  (`--accent #702fd2` light / `#b69cff` dark). `data-brand="purple"` is static
  on `<html>`; the `App.tsx` brand effect was removed when Blue went away
  (see D034).
- **Order:** `APP_ICON_CHOICES` lists Light first, then Purple (Blue was
  removed in D034).

**Why:** the icon is the product's smallest identity surface; an undersized
glyph lost the waveform detail exactly where users see it most often. Making
the Light tile both the runtime default and the bundle icon avoids a mismatch
between the sidebar and the Dock.

**How to apply:** regenerate art from `app icon/` with
`/tmp/tt-icons/make_icons_v2.py` rather than hand-editing PNGs; when changing a
default icon, update the Rust default and the bundle family together. The
accent tokens live in `ui/index.html` under `:root[data-brand="purple"]` and
its dark variants.

### Decision D034

**Title:** The Blue app icon is removed; only Light and Purple remain

**Date:** 2026-10-25

**Status:** accepted, implemented; UI verified in the browser preview

**Decision:** the Blue tile is no longer a selectable app icon. It is removed
end to end: the `AppIcon::Blue` variant, the `"blue"` `FromStr` arm, the
`APP_ICONS` entry, the `ui` `APP_ICON_CHOICES` and `APP_ICON_SRC` entries, and
both blue PNG assets (`crates/teletype-desktop/icons/app-icon-blue.png`,
`ui/public/teletype-app-icon-blue.png`). Because both remaining tiles carry a
purple mark, `data-brand` is always `"purple"`; the `App.tsx` effect that
switched `data-brand` to `"blue"` was deleted. A saved `appIcon: "blue"` in an
old `settings.json` degrades through `#[serde(other)]` to `Unknown`, which
resolves to `"white"`, so existing installations keep working.

**Why:** the user pointed at the Blue tile in the Settings App Icon row and
asked for it to be removed. Keeping the mark palette to one colour (purple)
also simplifies the accent logic to a single, static brand.

**How to apply:** do not reintroduce a blue icon or a `data-brand="blue"`
palette without a new decision. The blue art masters are still available in
`/tmp/tt-icons/v2/blue-{1024,256}.png` if the choice is ever revisited.

### Decision D035

**Title:** Insights shows every insight at once, each labelled with its scope; no "Show" disclosure

**Date:** 2026-10-26

**Status:** accepted, implemented; UI verified at 1280px and 430px in the browser preview

**Decision:** the Insights screen renders all sections in one scroll — hero,
glance tiles, Habit (streak, heatmap, daily trend), Quality (learning, personal
accuracy, edit-rate trend, dictionary), Where your words go (apps, work mix,
AutoText/filler), Rhythm (weekdays + time-of-day bands), Language (repeated
phrases, top words, word habits) and All-time records/milestones. The previous
`Show`/`Hide` disclosure gate and the range-gated lifetime section are gone.
Every card states its scope in the header (`SCOPE | the last 7 days`, `All
time`, `Last 14 days`). Six new fields back the added views: `appCategories`,
`activeDaysLast7`, `priorWindowWords`, `wordsChangePct`, `topAutotext`,
`topFillers`, plus `learning.daily`. `busiestHour` (previously computed and
never rendered) is shown as "Busiest single hour: HH:00 UTC".

**Why:** the roadmap V0.7 business metric list (time saved, words, WPM, streak,
7-day activity, apps/macros, words learned, longest dictation, weekly time
saved, personal best) was partly invisible behind a disclosure or absent from
the UI, so the value of the product was not visible where users look for it.

**How to apply:** keep scope labels on every number; never window a counter
that has no timestamps (`fillerRemoved`, `autotextExpansions`, `topFillers`,
`topAutotext` are all-time). See `learnings/2026-10-26-insights-data-scopes.md`
for the full scope map and the traps (`share` is relative to the top item;
WER is 0..1; `wordsPerMinute` is null until a >1.2s take exists;
`day_start_ms` is UTC). "Favourite style" is deliberately not shown: history
never stores the applied style, so inferring it from app type would fabricate
a claim.

### Decision D036

**Title:** W1 command execution is evidence-based, not exit-code-based, and behind an `Effects` seam

**Date:** 2026-10-27

**Status:** accepted, implemented, live-checked 2026-10-27 for `send_message`. A real self-send delivered (two messages confirmed visually in Messages) and the tool reported `unverified` because macOS 27 exposes no scriptable message history. Spoken contact names are resolved through Contacts before sending (live-verified 2026-10-27: `Ali Husain Sorathiya` -> `+971582183498`; the mobile phone was added 2026-10-27 to the org card, so the lookup now prefers it over the work email `ali.sorathiya@cafu.com`). `type_text` live behavior remains unverified.

**Decision:** `teletype-desktop::command_executor` exposes an `Effects` trait
(`run(&self, tool, args, ctx) -> Result<String, String>`, `Send + Sync`) as the
single seam between tool dispatch and side effects. `SystemEffects` does the
real work; `DryRunEffects` records `"would <tool> <args-json>"` for tests and
the future dry-run API. `execute(cmd, ctx)` is the backward-compatible
entry point (now a one-liner over `SystemEffects`); `execute_with(&dyn Effects,
cmd, ctx)` is the new seam. The tool allowlist, the control-character guard, and
per-tool validation all run **before** effects, so a dry run never records an
unvalidated command.

**Live check 2026-10-27:** the original macOS-15-era send script did not
compile on macOS 27 at all (`participant ... of account` was removed from the
dictionary), so every send failed before leaving the machine. It now uses the
app-level `participant "<handle>"` form, which delivered to self twice. The
same dictionary has no message class, so the evidence read can never succeed
on macOS 27 and every send reports `unverified` with that reason. Messages
scripting cannot resolve a spoken name (the reference fabricates a handle
instead), so `execute_send_message` resolves non-handle recipients through
Contacts first: `parse_contact_lookup` prefers a mobile/iPhone phone, then
email, then any phone, ignores cards with no usable handle, and returns an
error asking for a phone number or email when the name is unknown or matches
several cards with handles. See L068.

`send_message` no longer trusts `osascript`'s exit code as proof of delivery.
It does a two-step evidence round-trip: (1) activate + type + Return in
Messages, (2) re-read the last message of the conversation and compare it to the
dictated text. Outcomes: `Verified` (text matches), `Unverified` (the send
completed but the readback could not confirm it — the LLM is told the result is
unknown), or `Failed` (the send itself failed). This matters because macOS
AppleScript's `send ... via Messages` can report success when Messages is
unauthorized, the handle is wrong, or the message is queued but not delivered.

Four new tools: `compose_email` (opens a prefilled Gmail compose URL, never sends),
`create_calendar_event` (opens a Google Calendar event template with
title/start/end/location/details, never creates), `open_file` (expands `~` and
the bare `downloads`/`documents`/`desktop`/`home` aliases, verifies existence,
then `open <path>`), and `type_text` (paste-based: ⌘V via enigo, never presses
Enter, refuses secure fields, restores the prior clipboard, and re-checks the
window identity — app id + live AX window title — immediately before the
keystroke; a mismatch aborts with "target window changed; nothing was
typed"). A `type_text` payload is capped at `TYPE_TEXT_MAX_CHARS` (5 000).
`\n`/`\t` are permitted in `type_text.text` and `compose_email.body` (the only
control-character exceptions).

**Why:** the W1 goal was to make the desktop command executor safe and
verifiable so the LLM can be told the truth about whether a side effect
actually happened, and to add the four highest-frequency "do a thing" tools
without giving the LLM a way to send/commit data it did not mean to.

**Evidence / source:** `crates/teletype-desktop/src/command_executor.rs`
(`Effects`, `SystemEffects`, `DryRunEffects`, `SendEvidence`, `parse_evidence_output`,
`WindowIdentity`, `same_window`, `execute_type_text`, the `compose_email`/
`create_calendar_event`/`open_file` handlers and their 60 unit tests); helper
`focused_window_title()` in `crates/teletype-desktop/src/ax_text.rs`; task file
`tasks/pi-tasks/cmd-w1-effects-evidence-tools.md`.

**How to apply:** any new command tool must route through `execute_with` (so it
is dry-runnable and validation-gated) and must not treat a child-process exit
code as proof of a side effect — collect read-back evidence and report
`Unverified` when the evidence is inconclusive. `type_text` live actions stay
behind `#[cfg(target_os = "macos")]`; the unit tests never touch the clipboard
or fire a keystroke.

### Decision D037

**Title:** Survival evidence from the settle window is measured and shown; it does not auto-rewrite text

**Date:** 2026-10-27

**Status:** accepted, implemented (measurement path), verified 2026-10-27

**Decision:** the Vocs settle-by-survival window is ported as judgement only: a
polish correction counts as accepted when the corrected form is still present at
the anchored span 30 minutes later, tallied onto the existing `learn_candidate`
row, and surfaced in Insights. `auto_apply` is computed and maintained (3 keeps,
0 undos; `manual` outranks arithmetic) but nothing reads it to change text. Full
reasoning, the producer/caller/consumer wiring, and the `reverted` tri-state gap:
`adr/ADR-023-settle-survival-measure-not-rewrite.md`.

**How to apply:** a future stage that *acts* on learned pairs needs per-stage
change attribution first, because a settle pair is a whole changed span and is
contaminated by filler removal and AutoText expansion on polish takes.

### Decision D038

**Title:** The polish guard admits only edits from a closed set of English grammar families

**Date:** 2026-10-27

**Status:** accepted, implemented, verified 2026-10-27

**Decision:** model output is a list of *proposed* edits and each is admitted only
if both sides are function words in the same `FAMILIES` entry or near-spellings
(`transforms/families.rs`, 69 families trimmed to 16 function-word ones).
`content_change_share` replaces `change_share` inside `enforce_change_limit`, so
the user's `polish_max_change_percent` budget is spent only on content changes,
and `Failure::LanguageDrift` rejects Latin-script input returning non-Latin output.
Full reasoning, the monotonicity invariant, and the open tokeniser limitation:
`adr/ADR-024-polish-guard-closed-set-edits.md`.

**How to apply:** add a word pair to `FAMILIES` only when both sides are also in
`FUNCTION_WORDS`, otherwise `is_grammar_edit` can never fire. Note that
`validator::words` splits on every non-alphanumeric character, so an
apostrophe-bearing family member (`they're`, `don't`) is unreachable and that fix
still costs one content change; loosening it widens the guard and needs corpus
evidence before shipping.

### Decision D039

**Title:** Filler removal exposes three user-facing strengths, shipped on Standard

**Date:** 2026-10-28

**Status:** accepted, implemented, verified 2026-10-28

**Decision:** the tiered filler engine (`crates/teletype-core/src/fillers/`, part of
the 2026-10-27 Vocs borrow) is exposed as one 3-way choice rather than being deleted.
Light = Tier 1
hesitations only (`FillerStrength::Hesitations`), Standard = adds punctuation-gated
Tier 2 discourse (`Fillers`), Strict = adds comma-set-off Tier 3 softeners (`Full`).
Shipped default is **Standard**; the master "Remove filler words" toggle keeps its
existing ON default. Wire values are `"light"`/`"standard"`/`"strict"` on
`Settings.filler_strength` (`FillerStrengthSetting` in `commands.rs`, camelCase
`fillerStrength` in the UI), with `#[serde(other)] Unknown` degrading to Standard so a
value from a newer build never fails the load and never means "remove nothing".

**Context:** Vocs ships the same idea as `FillerStrength { Off, Light, Standard,
Strong }` with the master toggle default **off** (`src-tauri/src/types/settings.rs`).
We already had the tiers built but Tier 3 was unreachable in production because the
pipeline hardcoded `FillerStrength::Fillers`. Ali chose adding the choice over
deleting the dead rung.

**Why:** a strength slider is the only honest way to sell the trade-off the tiers
exist for: higher levels can drop words that carry meaning. Standard matches what
the app already did, so the default changes nobody's output.

**How to apply:** the one Tier-2 gate is `FillerStrength::includes_discourse()` at the
top of the `Tier::Discourse` arm in `tiers.rs::decide_span`; both the single-token and
multi-word phrase paths route through `decide_span`, so a new arm must not bypass it.
Any new rung needs (a) a `to_core()` arm plus the three mapping assertions in
`filler_strength_wire_values_round_trip`, and (b) `fillers::corpus::tests::strengths_are_a_strict_superset`
to still hold. Corpus was re-measured at 1.0000 with 155 unique cases after the change.

### Decision D040

**Title:** The pill webview reports its exact target size; the backend sizes the
window to it and defers the first visible frame until that report lands

**Date:** 2026-10-28

**Status:** accepted, implemented, verified live on the built-in Retina

**Decision:**
1. `ui/src/pill.tsx` publishes the pill's logical size through `set_pill_size`.
   For the legacy `pillStyle` branch it reports the known `size` target directly,
   because that div animates width/height over 450 ms and its live
   `getBoundingClientRect()` is the old size mid-transition. Ported styles and the
   polish result card report their measured box (`ResizeObserver`).
2. `overlay::resize_to` sets the window size and re-anchors it on the screen
   recorded at placement (`LAST_SCREEN`), never on the mouse. A resize must not
   teleport the pill while the cursor is elsewhere.
3. A fresh take is placed first and shown only when the size report arrives, with
   a 150 ms fallback (`PENDING_SHOW`), so the first visible frame is never clipped
   by the previous, usually smaller, content.

**Context:** with `pillStyle: "default"` the earlier code only attached the
measuring ref to the ported wrapper, so the window kept whatever small size a
previous measurement left behind and every later take rendered clipped. The
Tauri window is configured 520x84; without a report nothing ever resized it.

**Why:** the pill's natural height differs per style and per phase (58x24 idle,
250x52 recording, 220x52 processing, up to 480x52 busy), and Tauri has no
auto-size. Sizing the OS window to the content is the only way the pill looks
right on every style without letterboxing.

**How to apply:** any new pill branch must report a size (measured or exact) or
accept the fixed 520x84 window. The monitor geometry model is unchanged and
live-verified: `cursor_position()` is global points times the primary monitor's
scale, `monitor_from_point` expects unscaled points, and monitor
position/size/work_area are physical pixels scaled by that monitor's own factor;
`overlay.rs` converts everything to logical points once, at the edge.

### Decision D041

**Title:** Qwen3-ASR 1.7B is an opt-in macOS speech row served by the bundled llama-server

**Date:** 2026-10-29

**Status:** accepted, implemented, verified live

**Decision:**
1. `Engine::Qwen3Asr` is a catalog row (`qwen3-asr`) that ships on macOS only,
   offered as a downloadable opt-in, never a platform default.
2. The row is a two-file artifact: the main GGUF (2,165,034,944 bytes) and the
   mmproj projector (355,709,344 bytes), both pinned by SHA-256 in
   `QWEN3_ASR_ARTIFACTS`. The installer verifies each file against its pin
   before renaming it into `<models>/qwen3-asr/`.
3. The provider (`teletype-inference/src/qwen3_asr.rs`) spawns the bundled
   `llama-server` with `--mmproj`, `--reasoning off`, and `--ctx-size 2048`,
   health-polls, and POSTs a 44-byte-header PCM16 mono 16 kHz WAV to
   `/v1/audio/transcriptions`. It strips the `language <L><asr_text>` header
   llama.cpp does not remove.
4. The streaming committer does not get a Qwen3-ASR handle: a second
   `llama-server` child would cost another 2.8 GB of RAM plus a multi-second
   model load mid-take. Takes decode whole after release.
5. The eval harness lists the row but refuses to drive it plainly (the
   provider lives in `teletype-inference`, which the harness does not depend
   on).

**Context:** the pinned llama.cpp commit (`f95b0d95`) carries the mtmd audio
tower and the `/v1/audio/transcriptions` route, confirmed by `--help` showing
`--mmproj` and `strings` showing `qwen3a`. The macOS build script sets
`-DLLAMA_BUILD_TOOLS=ON`; the Windows release job does not, so a Windows
llama-server has not been shown to accept `--mmproj`. Offering the row on an
unverified host is the dead download the `available_on` predicate exists to
prevent.

**Why:** the user chose "opt-in accuracy row" and "extend installer" (multi-file
download with SHA-256 verification, preserving the verify-before-install
invariant). The `--ctx-size 2048` flag is required: the model's trained
context is far larger than any dictation needs, and llama-server allocates the
full KV cache at load. Measured 2026-10-29 on an M4 Pro 24 GB: default context
costs 9.6 GB RSS; 2048 tokens costs 2.8 GB, for the same 120-word transcript
and the same 2.16 s decode of 33 s of audio.

**Evidence:** live transcription of 5 corpus clips (plain-01, question-01,
awkward-02, list-01, long-01) all matched their references with WER 0.
`qwen3_asr_live_transcribes_a_real_clip` (ignored, env-gated) is the durable
re-verification. The two downloaded files hash-match the pins exactly.

**How to apply:** to unlock Windows, verify the release llama-server accepts
`--mmproj` and the audio route, then widen `Engine::Qwen3Asr`'s `available_on`
to include `Platform::Windows`. To measure this engine in the bake-off, the
harness would need a `teletype-inference` dependency or a separate driver.

### Decision D042

**Title:** Windows llama-server is a Vulkan prebuilt, not a CPU-only build

**Date:** 2026-11-10

**Status:** accepted, implemented, pending first Windows release

**Decision:**
1. The Windows release job no longer builds llama-server from source with the
   CPU backend. It downloads the official
   `llama-b12200-bin-win-vulkan-x64.zip` from llama.cpp's GitHub releases
   (pinned to b12200, the same commit the macOS/Intel build uses via
   `scripts/build-llama-server.sh`).
2. The prebuilt is a dynamic build: `llama-server.exe` is a ~10 KB stub that
   loads `llama-server-impl.dll` → `ggml.dll` → `ggml-vulkan.dll` (40 MB) plus
   14 `ggml-cpu-*.dll` arch variants and `libomp.dll`. The whole directory
   ships to `binaries/llama-server-win/` and is bundled via
   `tauri.conf.json` resource `binaries/llama-server-win/`.
3. `find_llama_server_bin` checks
   `<exe_dir>/llama-server-win/llama-server.exe` first on Windows, so the
   runtime exe is found next to its DLLs. The extensionless
   `binaries/llama-server` (the resource-map path `cargo tauri build` checks)
   is a copy of the same exe.
4. `scripts/build-llama-server.sh` creates `binaries/llama-server-win/`
   (empty on macOS) so the tauri resource validator passes at build time.

**Context:** the old Windows job built llama-server CPU-only
(`-DBUILD_SHARED_LIBS=OFF`, no GPU backend), so every polish model on Windows
ran at CPU speed: the 2B took a minute per polish, the same "too slow" problem
ADR-020 solved for the catalog by withholding multi-billion rows from CPU
hosts. llama.cpp has shipped official Windows Vulkan prebuilts since well
before b12200, and the pinned commit's README lists Vulkan as a supported
backend. The prebuilt is the lower-risk path versus building with
`-DGGML_VULKAN=ON` (no Vulkan SDK needed in CI, and it is the exact binary
llama.cpp tests).

**Why:** GPU acceleration on Windows is the single highest-leverage
performance change for the polish pipeline. Every existing catalog model
(s1-mini, qwen3.5-2b, speakoflow-mini, qwen3-0.6b, etc.) benefits without a
new model or a new provider. The tradeoff is ~100 MB of DLLs in the NSIS
bundle instead of one ~30 MB static exe, and the first Windows release is the
live test (the path cannot be smoke-tested on macOS).

**Evidence:** the b12200 prebuilt zip was downloaded and inspected:
`llama-server.exe` is PE32+ x86-64, its dependency chain is
`llama-server-impl.dll` → `ggml.dll` → `ggml-vulkan.dll` + `vulkan-1.dll`.
`cargo test --workspace` green (57 binaries), `tsc --noEmit` clean,
`vitest` 545/545.

**How to apply:** when the llama.cpp pin moves, bump both the macOS/Intel
build (`scripts/build-llama-server.sh` `COMMIT`) and the Windows download
(`.github/workflows/release.yml` `b12200` tag) together. If the NSIS bundle
does not carry the DLLs to the install dir, the symptom is "llama-server
exited early" on Windows; the fix is a resource-path adjustment in
`tauri.conf.json`.

### Decision D043

**Title:** Qwen3.5 0.8B is the CPU-tier all-rounder polish model

**Date:** 2026-11-10

**Status:** accepted, implemented, verified (test suite green; live polish
quality not yet bakeoff-scored)

**Decision:**
1. `qwen3.5-0.8b` (unsloth/Qwen3.5-0.8B-GGUF, Q4_K_M, 532,517,120 bytes,
   sha256 `bd258782e35f7f458f8aced1adc053e6e92e89bc735ba3be89d38a06121dc517`,
   Apache-2.0) is added to the polish catalog at `sort_order: 12`,
   `runs_on_cpu: true`, specialty "Polish + Prompt Engineer (lightweight)"
   (`measured: false` — the 0.8B has not been bakeoff-scored; only the 2B was).
2. It takes the same Polish control-line path as the 2B:
   `model_style` → ControlLine / `polishes_from_card: true` /
   `cleanup_only: false`; `is_qwen_polish` in `engine.rs` includes the id;
   `enable_thinking: false` is pinned in `default_chat_template_kwargs`;
   `polishCustomizationFor` returns `"override"` in the UI.
3. The CPU first-run shortlist becomes
   `[s1-mini, speakoflow-mini, qwen3.5-0.8b]` (was two rows); the GPU
   shortlist stays `[s1-mini, qwen3.5-2b]`.

**Context:** the user asked for a sub-1B Qwen3.5 model for "all kinds of AI
polish" and, of the two 0.8B candidates on HuggingFace (the standard instruct
model and the weight-space-programming math variant), picked the standard
`Qwen/Qwen3.5-0.8B`. The WSP variant was rejected: it is a surgical edit of
131,072 weights in layers 15/19 `down_proj` tuned to fix math-looping
(reduces "hit token limit" from 93% to 33% on GSM8K/MATH), which is the
opposite of what a 200 ms polish budget needs. The 0.8B's non-thinking
IFEval is 52.1 (vs 61.2 for the 2B), so it is a step down on instruction
following, but it is the smallest model that runs the full Polish control-line
protocol and stays fast on a CPU-only host.

**Why:** CPU-only Windows hosts (and Intel Macs) previously had only two
shortlisted polish rows, both cleanup-only (s1-mini, speakoflow-mini). The
2B is `runs_on_cpu: false` because it takes a minute per polish on CPU. The
0.8B at 508 MB (Q4_K_M) is the smallest all-rounder that fills that gap: it
runs the Polish control-line and Prompt Engineer on a CPU-only build without
the 2B's cost.

**Evidence:** `cargo test --workspace` green (57 binaries, including the
updated `polish_shortlist_leads_with_a_recommended_model_and_matches_the_hosts`,
`runs_on_cpu_withholds_exactly_the_multi_billion_parameter_rows`,
`sort_orders_are_unique`, and `model_list_shortlists_polish_rows_for_the_hosts_engine_build`);
`tsc --noEmit` clean; `vitest` 545/545. The sha256 was computed by
downloading the full 532,517,120-byte file. Live polish quality is not yet
bakeoff-scored; the `measured: false` flag and the "(lightweight)" tag keep
the UI honest about that.

**How to apply:** to promote the 0.8B to a measured row, run it through the
`evals/` polish bakeoff and flip `measured: true` in the catalog entry. The
`unmeasured_rows_rank_below_measured_rows` test pins that an unmeasured row
must rank below the measured block (max sort_order 9), so the 0.8B's
`sort_order: 12` is the lowest valid value once 10 (neudecide-q4) and 11
(lfm3-omni) are taken.

### Gotcha G014

**Never `cp` a built binary over the path an app executes. Rename into place.**

**Symptom:** `llama-server` is SIGKILLed instantly, writes a 0-byte log, and the
app reports only "Polish skipped: no model loaded". Nothing names the cause.
Worse, it happened *after* the user selected a model, so it reads as the model
or the selection being broken.

**Why:** `cp` writes into the existing inode. When a `llama-server` is already
running from that path, which is the normal case in a dev loop, overwriting the
inode leaves a file macOS refuses to execute. The kill is `SIGKILL` with the
reason **`Code Signature Invalid`** (visible only in
`~/Library/Logs/DiagnosticReports/llama-server-*.ips`: `EXC_CRASH`, `signal:
SIGKILL (Code Signature Invalid)`, `bug_type 309`, before any frame). `file`
still reports a valid Mach-O and the executable bit is still set, so every
plausible check passes.

**Reproduced, then fixed, and both directions verified:**
- `cp` onto a file a process is exec'ing from → next exec exits 137.
- `codesign --force --sign -` on the same bytes → works again. Identical
  content, so it is the inode's state, not the bytes.
- `mv -f` a fresh temp file into place → works, and the running server keeps
  the old inode and is undisturbed.

**How to apply:** install binaries with a temp file plus `mv`, never `cp`. In
`server.rs`, `wait_until_ready` now names this cause whenever the child dies
with a 0-byte log, and `build-llama-server.sh` execs the binary it just
installed and fails with the `codesign` remedy if it cannot start. The second
one matters: the size check the script already had could not have caught this,
because the file is a perfectly good 14 MB Mach-O.

**Also fixed in the same pass:** a lying test. `StreamingMock` returned a bare
`"Hello"` for a 7-word input and its test asserted the validator must *accept*
it, so the nonsense mock had become the specification. It now returns a real
rewrite of the input, streamed word by word. Found because the new `OffTopic`
check rejected it, which was the check working correctly and the test being
wrong.

### Gotcha G015

**A timeout that is only checked *after* the blocking call is not a timeout.**

`stream.set_read_timeout(None)` with a `params.timeout` deadline checked after
`read()` returned. The deadline looked like it protected the call and did not:
a server that accepts the connection and then says nothing means `read()` never
returns, so the check is never reached. The symptom is "Transforming…" forever
with no error, which is the worst one available because it looks like a hang in
the app rather than a bug in the client.

**Why:** a deadline enforced between events only bounds the time spent *processing*
events. It says nothing about time spent waiting for the next one.

**How to apply:** give the blocking read its own short timeout (`READ_SLICE`,
5 s here) and treat a timeout as "no data yet": re-arm, and only fail once the
overall budget is spent. That distinguishes a slow model from a wedged one,
which a single long timeout cannot. Covered by
`a_silent_server_fails_instead_of_hanging`, which asserts both that it errors and
that it polls more than once, because a fix that gives up on the first timeout
would break every legitimately slow generation.

### Gotcha G016

**`.gitignore` cannot un-track a file, so a negation is a standing invitation to
commit a build artifact.**

`.gitignore` had `crates/teletype-desktop/binaries/*` then
`!crates/teletype-desktop/binaries/llama-server`. The negation un-ignored
exactly the file the build replaces, which is the file most likely to be 15 MB,
so `git add -A` staged a real binary. Nothing about the negation looked wrong:
it carried a comment explaining a legitimate-looking reason.

**Why:** the reason the placeholder was tracked at all ("the mapped path must
exist") was true but not sufficient, because every build path creates the file
first. A tracked file that a build overwrites is a build artifact that has been
given commit rights.

**How to apply:** when a tracked path is written by a build, untrack it rather
than protecting it with a negation, and add a guard. `scripts/check-no-built-binaries.sh`
checks the *index*, not the working tree, so building locally does not trip it
and only a staged artifact does. Verified by staging the binary and confirming
it fails. Note this cannot catch a file that is both ignored *and* force-added
with `git add -f` without also checking tracked size, so it does both.

### Gotcha G017

**A test comment can be the reason a bug is invisible, and a wrong comment is
worse than no comment.**

`stats.rs` computed the weekday as `(4 + days) % 7`, one day ahead of the correct
`(3 + days) % 7`, and its test passed because the comment said "2026-09-21 is a
Tuesday". It is a Monday. The test asserted the buggy value, so the suite was
green on a defect for as long as it existed.

**Why:** a reviewer reading `assert_eq!(day_label(d), "Tue 21 Sep")` has no way
to tell the code from the comment is wrong, and the comment reads as a fact
rather than a claim.

**How to apply:** where a value comes from an external fact (a calendar, a
protocol, a published constant), assert it against that fact independently, not
against the formula that produces it. Here that meant computing the real date in
Python and pinning "Mon 21 Sep", then deleting the duplicated constant so the two
modules share `insights::weekday_name` and cannot drift again. Same shape as
L003 and the lying `StreamingMock`: a test that documents a false premise is
worse than no test, because it converts a bug into a specification.

### Gotcha G018

**Whole-value read-modify-write via AX assumes replace semantics; terminals
append.**

`insert_into` read the field's entire value, spliced, and wrote the whole
string back. Terminal.app treats a value-set as *type this*: appends to the
display while reporting the set string as its value. Every take re-sent all
previous takes (`t1 | t1t2 | t1t2t3`), and the read-back matched every time, so
the duplication was verified as "ok". A read-back that compares against the
sent string cannot catch an app that parrots the sent string.

**Why:** the verification checked "the app accepted the string", not "the
field now contains old+new". Against a parroting app those differ, and the
check passed on the wrong one.

**How to apply:** insertion primitives must send only new text
(`AXSelectedText` replacement), never re-send existing content. Then an
appending app can produce at most one copy. Classify a changed-but-unexpected
read-back as landed (Normalized), and reserve fallback for byte-identical
(silent discard). Never cascade from selection-set back to value-set: an app
that discards the former but appends on the latter re-opens the bug. Pinned by
`whole_value_resend_duplicates_in_a_terminal_and_selection_does_not`, which
asserts the old strategy reproduces the exact reported shape.

### Gotcha G019

**Committing from a tree with someone else's uncommitted work needs hunk
provenance, not file provenance.**

Two sessions' edits shared `dictation.rs`/`commands.rs`/`SettingsScreen.tsx`.
File-level `git add` would have committed unfinished work under the wrong
name and message. The procedure that worked: classify hunks by keyword sets,
hand-split mixed hunks, scan for orphan lines (a dropped block can leave
keyword-less stragglers that still belong to it), `--check` the patch,
re-scan the staged diff for the other party's keywords before committing.

**Why it bit:** a trivial one-line follow-up fix was staged via a fresh
whole-file `git diff` patch, which silently re-included the other party's
hunks and contaminated the commit. The fix for the fix: reset and re-stage
from the saved per-file patches, applying the one-liner directly to the index
blob (`hash-object -w` + `update-index --cacheinfo`).

**How to apply:** keep per-file mine-patches as artifacts until the commit
lands; never derive a staging patch from a dirty worktree without
re-classifying every hunk in it.

### Gotcha G021

**A macOS pasteboard is a stack for normal pastes: Cmd+V reads the *last*
item, not item 0.**

**Symptom:** after dictating, every ⌘V pasted the *previous* clipboard
history instead of the new dictation. The dictation was on the pasteboard the
whole time, unreachable without Paste Special.

**Why:** the 2026-09-28 fix ("the dictation is pasteboard item 0") was built
on the false premise that `NSPasteboard` pastes item 0. Item 0 is what Paste
Special iterates first; a normal paste reads the most recent item, which is
the **last** one on the stack. The premise was pinned in a test comment
(`clipboard_safety.rs`: "NSPasteboard pastes item 0"), so the suite was green
on the defect — same shape as G017 (a comment documenting a false fact that
the test then asserts).

**How to apply:** in `ClipboardSnapshot::restored_with` (core `injector.rs`),
the user's items are written first in their original order and the dictation
goes **last**, so it is the current entry. `clipboard_safety.rs` pins the
order through `pasted_item`, which now takes the *last* item. Do not "fix"
this back to item 0 without re-measuring against a real pasteboard: the
symptom is only observable in a live app, not in unit tests.

**Verification:** `cargo test -p teletype-core --test clipboard_safety`
(13 pass) + `-p teletype-desktop --lib clipboard` (4 pass). Live in-app
verification still recommended (dictate twice, ⌘V must give the latest
take, ⌘⇧V / Paste Special must still reach the user's old copy).

### Gotcha G020

**Tiny instruct models cannot serve as discriminative judges until measured.**

Qwen3-0.6B-Instruct looked ideal on paper (600M params, 100+ languages,
Apache 2.0, 51 ms per judgment) and failed the golden gate decisively:
flag rate 0.400 with clean preservation 0.833. Zero-shot was pure yes-bias
(0.000). Few-shot barely dented it. A judge below ~0.98 clean preservation
actively destroys dictation, so "small but powerful" needs a number behind
it, not a benchmark table from another task.

**How to apply:** the golden set (`evals/wordjudge_golden.py`, gate
0.98/0.90) runs before any judge wires into the pipeline. Model identity,
quant, prompt template, and gate numbers are recorded with the result, so a
future swap re-proves rather than re-argues.

### Gotcha G022

**`skip_serializing_if` on a struct the UI maps directly is a wire-shape
regression bought for one line of JSON savings.**

**Symptom (production, v0.2.6):** Dictionary screen crashed for users whose
saved words had no sound-alikes:
`undefined is not an object (evaluating 's.aliases.length')`. Intermittent by
looking, deterministic per word.

**Why:** `DictionaryWord.aliases` carried
`#[serde(default, skip_serializing_if = "Vec::is_empty")]`. The skip defaulted
in *files* correctly, but on the *IPC* path it omitted the key for every word
without aliases, so `list_dictionary` returned rows with `aliases: undefined`
and `w.aliases.length` (DictionaryScreen) threw. The roundtrip tests only ever
checked words that *had* aliases, and ipc_contract.rs pinned `learnedFrom`'s
absent-key behaviour but never `aliases` — the exact gap that let this ship.

**How to apply:** for any struct that crosses the Tauri IPC into screens that
index fields directly, never use `skip_serializing_if`; pay the few bytes per
row and always serialise. When you DO rely on absent-key semantics, add an
ipc_contract.rs assertion pinning the key's presence/absence — the contract
test only protects what it explicitly pins. Fixed 2026-10-11: serde attribute
dropped, DictionaryScreen normalizes `aliases/pronunciation/usageCount` on
read, and contract_10 asserts every word row carries an `aliases` array.

**Verification:** `cargo test -p teletype-core` (401+13+11+62+15 pass),
`npm run typecheck` clean.

### Gotcha G023

**A bare-modifier `CGEventTap` silently dies after macOS disables it; the
hotkey stops working with no error in the log.**

**Symptom:** The Mod hotkey (e.g. double-tap Fn) works for a while, then
stops responding entirely. No crash, no error log — the tap just stops
delivering `kCGEventFlagsChanged` events.

**Why:** macOS disables event taps that it considers unresponsive
(`kCGEventTapDisabledByTimeout`) or after certain user-input patterns
(`kCGEventTapDisabledByUserInput`). The tap object still exists, but it no
longer receives events. The callback never fires, so the app has no idea the
tap is dead.

**How to apply:** in `modTapCallback`, handle `kCGEventTapDisabledByTimeout`
and `kCGEventTapDisabledByUserInput` *before* the `kCGEventFlagsChanged`
branch. If `g_tap` is non-NULL, call `CGEventTapEnable(g_tap, TRUE)` and log
`"tap re-enabled after disable"`. This makes the tap self-healing: the next
modifier press works again. Fixed 2026-10-13 in `crates/teletype-desktop/src/mod_tap.m`.

**Verification:** `cargo check -p teletype-desktop` clean (no bundled
llama-server required for the C file). Manual test: hold the Mod key, wait
for the tap to disable (or trigger it via system settings), release, press
again — the hotkey fires and the log shows the re-enable line.

### Gotcha G024

**SIGINT does NOT stop Teletype — the app ignores it outright; use SIGTERM or `app.exit()`. A probe that fires INT and waits will hang, look like a hang, and cost minutes.**

**Symptom:** `kill -INT <pid>` against the running app produces no exit, no log line, no crash report; the process is fully alive (sample it: `teletype-dictation` parked in `run_loop`, ~5 threads, no teardown in flight). Observed live for 45+ s on 2026-10-18.

**Why:** no signal handler is registered anywhere — the clean-exit path is Tauri `core:app` exit (window close / tray Quit / updater restart hooks), not a handler. SIGINT is unhandled → ignored. SIGTERM *is* handled (the runtime/library path) and exits clean in ≈0.35 s. D020 makes this a contract.

**How to apply:** any kill/restart/smoke-test path — dev loop skills, `scripts/e2e/*`, CI, ad-hoc agent work — uses `kill -TERM <pid>` (or `pkill -TERM teletype`) and waits for exit; `-9` is never a substitute (it skips shutdown hooks, `DeadOnExit`, clipboard restoration — the same class of damage as G014). If someone adds a SIGINT handler, update D020 with a superseding ADR first.

### Gotcha G025

**"STALE BINARY / GHOST BUILD" traps across multiple won't-should worktrees sharing one target dir: before diagnosing a UI/state mismatch, prove *which* binary is actually executing -- the tree you're editing and the process can legitimately diverge three different ways.**

**Symptom (2026-10-18, real):** a session deployed the `ahsorathiya7-fuzzy-happiness` worktree build while the *other* checkout's `target/debug/teletype` was newer-looking (timestamp was misleading); launchd was holding a stale pty; a later `kill` with wrong signal (INT, see G024) made it look like the app was a zombified ghost (window visible, AXQueryable,MainUI 0 s, no crash log). Cost: 8 minutes to 2 episodes of the wrong diagnosis.

**How to apply (one-liner audit, run before any "my change isn't showing" debugging):**

```bash
WT=$(git rev-parse --show-toplevel)                      # where am I?
EXE=$(ps -A -o pid,comm -x | awk '$2 ~ /teletype$/ {print $1}' | head -1)   # running pid
lsof -p $EXE 2>/dev/null | awk '$4=="txt"' | head -1     # ACTUAL executable inode path
git -C $(dirname $(dirname $(dirname $(&file -b $EXE 2>/dev/null)))) status --porcelain | head   # that tree's dirtiness
ls -la $WT/target/debug/teletype                         # does the tree I edit even have a binary?
```

The 3 ways the trees diverge: (1) you're editing worktree A, the process runs B; (2) the process runs A via an old binary (A wasn't rebuilt since its edits — `target` older than source = build stale, not binary stale); (3) same binary serve is ELF rewritten under a dataroot (rare, but the G014 inode trap shape). If (1): stop the process (TERM), `cargo build` the right tree, relaunch. If (2): rebuild. If (3): you're in G014 territory, not a binary-freshness issue. Cross-check that the binary and its worktree match via the binary's embedded `git describe` (if present) or the build timestamp vs `git log -1 --format=%ci`.

**Verification (when the fix is claimed):** one full dictation round-trip through the app you believe is running — if the fixed behavior does NOT appear, the diagnosis (and the "fix") is wrong regardless of what the source diff says.

### Gotcha G026

**"CONTROLLER WEDGE: joining the recovery spool writer while capture still holds a `SpoolWriter` clone" — a dictation take ends, `Session::stop()` deadlocks on `Spool::complete() -> JoinHandle::join()`, and the dictation controller thread freezes forever. Every subsequent hotkey, command, and ESC input dies after that. Cancel unresponsive. No crash log (the app is ALIVE, just frozen).**

**Symptom (2026-10-19, real, user-visible):** after one dictation take, the pill is stuck on "Listening — waiting for speech…" and the Cancel button does nothing. All subsequent Fn presses produce no reaction. PID alive, no crash report.

**Root cause (three-thread circular wait, verified by code + thread sample):**

```
Session::stop() [dictation.rs]
  1. RECORDING -> take()            (lines ~2860)
  2. spool.complete()  [recovery.rs]   <-- BLOCKS FOREVER
     -> tx.take()  (drops controller-side mpsc Sender)
     -> writer.join()
        Writer thread: mpsc::Receiver::recv() blocks until channel DISCONNECTS
        Disconnect requires ALL SpoolWriter clones to be dropped — but a clone
        lives inside the capture thread's on_frame closure, which is still
        RUNNING because the capture thread does not stop until recording.finish()
        ... and finish() runs in the worker that the stop() block returns.
```

- `teletype-dictation`: parked at `spool::complete -> JoinHandle::join -> thread::park -> __ulock_wait`
- `teletype-recovery-writer`: parked at `mpmc::list::Receiver::recv`
- `teletype-audio` (capture): alive, holding `SpoolWriter` in its `on_frame` closure

**Why both VAD and Hold are affected:** both move a `spool_cb` clone into `on_frame` (the `start_with_vad_df` non-VAD drop path in `dictation.rs:2270`, and the VAD callback closure from ~line 2375). Whether the first frame arrives before or after the worker spawn is irrelevant to the stop ordering — the wedge occurs at stop time either way.

**Introducing commit:** `9a1969d` (p3.7/p3.9/p2.3: AutoText placeholder + dictionary import/export + recovery spool) wired `spool.complete()` into `stop()` without considering the live capture holder. Never once fixed on feat/beat-wispr; must not be. (The "lost-fix" narrative was a prior-session thesis, unverified.)

**Evidence (2026-10-19):**
- Thread sample of stuck app PID 66446 (see stack above; writer parked in recv, controller parked in join)
- Three residual spool files in `~/Library/Application Support/com.teletype.app/recovery/` from wedged stops (20:03:30, 23:11:38, 23:41:21) — `complete()` never reached `remove_file`
- Regression test `recovery::tests::complete_returns_with_live_writer_clone_held` — RED before fix (threw, `recv_timeout` inside the test harness), GREEN after fix (returned under 500 ms)
- After fix, live app PID 29984: two consecutive takes (01:03:35 and 01:03:59) completed, controller thread sample parked at `Controller::spawn -> mpmc::Receiver::recv` (normal message loop), recovery directory empty after clean stop, startup recovery cleaned up a prior orphan spool (`deleted abandoned tiny spool .../spool-1792355450663.pcm`)

**The fix (verified live):**
1. **Order**: a new non-blocking `Recording::stop_capture()` is called **before** the spool join in `Session::stop()` (sends on `stop_tx`, does not join). Capture stops -> `on_frame` dropped -> the clone is gone -> channel disconnects -> writer drains -> join returns in <10 ms.
2. **Budget (defence in depth)**: `Spool::complete()` and `Spool::abandoned()` join via `join_writer_budgeted(handle, WRITER_JOIN_BUDGET=500ms)` (side thread + `recv_timeout`); on budget expiry the spool file is left on disk (recovery retains it) and a Warn is logged — the controller can never wedge here again.
3. `recording.finish()` inside the worker spawned by `stop()` still joins and collects the final `Captured` audio in a loop — no behavior change beyond the ordering.

**How to apply:** anything that joins threads potentially waiting on channels/resources held by other still-running threads must get the shutdown ordering right — stop the producers of held resources first, then join. In Rust, prefer BOUNDED joins: a free thread + `recv_timeout`, never a raw `JoinHandle::join` on shared-ownership threads. If you ever see `JoinHandle::join -> thread::park -> __ulock_wait` on `teletype-dictation`, don't touch the code — sample every thread first and hunt the circular wait. Symmetric audit: when reading `spawn`ed a thread that holds a captured `Option<Sender>` or closure-owned `Sender<T>` alive until `drop` or explicit `take()`, the shutdown owner must guarantee all senders are dropped before anyone joins the receiver end.

### Gotcha G027

**A `[[bench]]` target without `harness = false` is a libtest binary, so any criterion flag reaches the wrong CLI.**

**Symptom (2026-10-23, CI red):** the `Benches` job ran
`cargo bench -p teletype-core --bench audio --bench itn --bench pipeline -- --save-baseline pr`
and died with `error: Unrecognized option: 'save-baseline'`. Nothing was measured;
the criterion baselines the `critcmp` step then compares were never written.

**Root cause:** `crates/teletype-core/Cargo.toml` declared the bench targets by
name only. Without `harness = false` cargo still links the libtest harness, and
the `criterion_main!` generated `main` never takes over the binary, so
`--save-baseline` is parsed by libtest, which has no such option. The message
names no file and no target, so it reads like a flag typo rather than a manifest
omission.

**Fix:** `b4b646c` added `harness = false` to each of `audio`, `itn`,
`pipeline`; verified by a local criterion run (rc=0, baselines written).

**How to apply:** when adding a criterion bench, the manifest entry is part of
the feature, not packaging polish. When a `cargo bench -- --<flag>` step fails
with "Unrecognized option", check for `harness = false` before questioning the
flag. And keep the explicit `--bench a --bench b` target list: a bare
`cargo bench -p X` also runs the libtest unit tests, which reject criterion flags
(the comment on the CI step records exactly this).

---

### Gotcha G028

**A delegated agent in this tree is a shell pointed at work that only exists in
the working tree. Instructions do not restrain it; the command does.**

**Symptom (twice):** on 2026-10-21 a pi worker ran `git stash` to get a clean
baseline for a check, and on 2026-10-25 worker `states-runtime-status-ui` ran
`git checkout -- ui/src/App.tsx ui/src/screens/{Home,Models,Settings,Transforms}Screen.tsx`.
The second one had the prohibition verbatim in its dispatch prompt. Five UI
files reverted to HEAD, nine state-suite tests failed, and nothing could be
recovered from git because those changes had never been committed. The worker's
own `git diff --stat` still reported 81 changed files, so its evidence looked
healthy.

**Why:** the agent reaches for a stable baseline when a verification command
fails, and this repo's baseline is HEAD, which is not the code under test.

**How to apply:** do not hand a delegated agent a shell in a hot tree. Commit a
checkpoint first, or run the unit in-session. Fences in the task file and in the
dispatch prompt have both been tried and both failed. If a worker reports a
pre-existing failure, verify it yourself; never let it prove the failure by
resetting. Full record:
`learnings/2026-10-21-agent-git-stash-tree-wipe.md` (verified, 2 occurrences).

---

### Gotcha G029

**A background worker that dies without a terminal event strands the UI; and in
this codebase the AutoText helpers return CHAR indices that must not be used as
BYTE offsets.**

**Symptom (2026-10-27, live):** the dictation pill stuck on a stale line
("Too short to polish...") forever, in the previous release too. Triggering it
needed only a non-ASCII transcript (Polish/Cyrillic) before or inside an
AutoText spoken snippet.

**Two coupled root causes:**

1. **Char index vs byte slice.** `autotext::match_snippet_at` and the snippet
   scanners are built on `Vec<char>` and return CHAR indices, but `&str` slicing
   is by BYTE offset — they coincide only for ASCII. `usage::count_phrase_occurrences`,
   `protect::protect_snippets`, `expand::expand_snippets`, and
   `disambiguate::{word_after,is_symbol_request}` all sliced with a char index
   and panicked (`byte index 1 is not a char boundary; inside 'З'`). Fix:
   `autotext::byte_offset(text, char_idx)` at every site, and advance by a whole
   char (`char::len_utf8`) when skipping.
2. **No pill reset when a worker dies.** `Event::PipelineWorkerDone` is a no-op
   for the newest session and `PipelineDone` only comes from the controller
   after `PipelineReady`; the panic landed between them, so `overlay::update(Idle)`
   never ran. Fix: a `WorkerExitGuard` RAII guard in both dictation workers sends
   `Event::WorkerAbandoned { session }` on drop-without-terminal; the controller
   resets the pill when the guard's session is the newest.

**How to apply:** never use a char index to slice a `&str` — convert through a
byte-offset helper, and advance by `char::len_utf8`. Any long-lived worker that
drives a UI must arm an RAII guard so a panic or early return cannot strand a
busy indicator. Full record:
`learnings/2026-10-27-stuck-pill-char-index-panic.md` (verified).

### Gotcha G030

**A panic inside the controller's event handler aborts the take with no
terminal state; and rphonetic's Double Metaphone panics on any non-ASCII
input.**

**Symptom (2026-10-28, live):** after one or two dictations the pill stayed
visible at its idle size showing clipped text, and every later hotkey press
was ignored until restart. The app log carried `event handler panicked` with
`byte index 4 is not a char boundary ... 'É'` at
`rphonetic-4.0.0/src/double_metaphone.rs:234`.

**Two coupled root causes:**

1. **rphonetic is byte-indexed.** `char_at` slices `value[index..]` with a
   byte index, so accented words panic the phonetic rescue pass
   (`rescoring.rs` pass 2) and `phon_sim` in the learning judge. Guard before
   the call: only ASCII reaches Double Metaphone; everything else scores on
   Jaro-Winkler, which is char-safe.
2. **The event loop's `catch_unwind` only logged.** A panicking
   `session.handle(event)` left the phase busy (later hotkeys swallowed) and
   never called `overlay::update(Idle)`, so the pill stayed visible. G029's
   `WorkerExitGuard` covers workers, not the controller's own handler. The
   catch arm now calls `session.recover_after_panic()`, itself wrapped in
   `catch_unwind`.

**How to apply:** treat third-party string algorithms as ASCII-only until
proven safe; and any panic guard on a long-lived event loop must include an
explicit UI-state recovery, not just a log line. Full record:
`learnings/2026-10-28-rphonetic-panic-stranded-pill.md` (verified).

**Addendum 2026-10-29:** returning the phase to Idle is not enough. The
abandoned take's worker keeps running and still emits `PipelineReady`, which
passes the staleness check once the phase is Idle and pastes a dead take's text
into whatever the user is editing. `recover_after_panic` now calls
`cancel_session(self.next_id)` before `go_idle()`; any future path that
abandons a take must tag it cancelled too. Full record:
`learnings/2026-10-29-panic-recovery-must-cancel-session.md` (L085).

### Gotcha G031

**Title:** `NSPasteboard` is one process-wide singleton and is not thread-safe

**What happens:**
Concurrent pasteboard access aborts the process (`EXC_BAD_ACCESS` in
`-[NSPasteboard _updateTypeCacheIfNeeded]` via `objc_msgSend`), or corrupts the
type cache so a later read returns nothing. Separately, a value written to the
pasteboard by any code path, including a unit test, lands in the user's real
clipboard and can be delivered by the quick-tap paste during their next
dictation.

**Why:**
`generalPasteboard` is shared per process; `arboard`/objc2 expose it without
serialising it. Teletype touches it from the `teletype-inject` thread, the
detached `teletype-restore` thread, the `{{clipboard}}` placeholder reader, the
tray, transform and command writers, and the clipboard guard.

**How to avoid it:**
Hold `teletype_core::injector::pasteboard_lock()` around every pasteboard read
or write. The mutex is deliberately a `static`, not a field: a guard object
created per call guards nothing. It is non-reentrant, so take it once at the
leaf of the operation or once at the top of a sequence, never both. Never write
the real pasteboard from a test; inject the clipboard value as a closure
argument instead (`expand_with(text, app, &clipboard_source)`), and read the
pasteboard only when a template actually contains `{{clipboard}}`.

**Source / evidence:** `learnings/2026-10-29-concurrent-nspasteboard-aborts-process.md`
(L086); 4 crashes in 6 core test runs before, 10/10 clean after;
`pasteboard_lock_has_one_holder_at_a_time`.

### Gotcha G032

**Title:** `DESIGN.md` is stale — it documents the pre-"Letters" design system, not what ships

**What happens:**
An agent that reads `DESIGN.md` (root) will design, audit, or "fix" the UI
against a system that no longer exists: system fonts, 12px card radii, violet
`#702fd2` accent, flat shadows, `bg: #f5f6f8`. The shipped UI (since the
2026-10-29 tab-by-tab redesign, commit `8e392c1`) is the "Letters" world:
bundled **Open Runde** (display) + **Inter** (body) web fonts, 18px radii,
obsidian-filled primary actions, sky-gradient hero on Home, blue-tinted
shadows, white `#ffffff` bg. The doc's frontmatter token values disagree with
`ui/index.html` tokens in most fields. Verified 2026-11-09 by rendering the
Vite dev server in Chromium (browser-preview shim) and comparing against the
doc: the drift is total, not partial.

**Why:**
`DESIGN.md` was written 2026-10-26 (`dbc2272`); the redesign landed 2026-10-29
(`8e392c1`) and the doc was never updated.

**How to avoid it:**
Treat `ui/index.html` (the `:root`/`[data-theme="dark"]` token blocks + the
`.tt-*` classes) as the design-system source of truth, not `DESIGN.md`.
Before any design work or audit that cites `DESIGN.md`, re-verify its claims
against the shipped CSS. (The 2026-11-09 `/impeccable audit` also found
related open items: lost `:focus-visible` ring on `.tt-btn-primary`,
`role="button"` history rows with nested buttons and no activation handler,
light-theme contrast failures — see the audit report for details.)

**Source / evidence:** `git log` dates (`dbc2272` 2026-10-26 vs `8e392c1`
2026-10-29); rendered screenshots of all 13 nav screens + dark mode captured
2026-11-09; `ui/index.html` token block vs `DESIGN.md` frontmatter.

---

### Decision D046

**Title:** "Wow" model pair is the accelerated default; Windows gets Parakeet Ultra via sherpa-onnx

**Date:** 2026-11-20

**Status:** accepted (implemented; catalog + shortlist defaults, uncommitted in main tree)

**Decision:**
On macOS 14+ Apple Silicon builds with the FluidAudio bridge, the default pair
is **Parakeet Ultra 0.6B CoreML** for ASR and **Qwen3.5 2B IQ4_XS** for polish.
Qwen3.5 2B leads the accelerated polish shortlist; S1-mini remains the measured
CPU cleanup default and SpeakoFlow Mini/Qwen3.5 0.8B remain low-end options.
Windows and other non-Apple hosts use **Parakeet Ultra int8 via sherpa-onnx**
(official `sherpa-onnx-nemo-parakeet-tdt-0.6b-ultra-int8` asset, SHA-256
`d216b71d7f628b3f2f2a20ee7ead39ff0b075984959eb4bf6ddf8dc8da737c09`); v3 stays
as fallback. Windows hosts with a GPU can also run Qwen3.5 2B GGUF; CPU-only
Windows stays on the cleanup shortlist.

Qwen3.5 2B **Core ML / Core AI ports exist** (`mlboydaisuke/qwen3.5-2B-CoreML`,
`mlboydaisuke/qwen3.5-2B-CoreAI`), but are not adopted: the Core AI `.aimodel`
needs macOS/iOS 27 APIs, the chunked CoreML port is ~2.8 GB and ~27 tok/s on
iPhone, and on macOS 26.3 `computeUnits=ALL` routes to GPU, not ANE. The shipped
GGUF/llama.cpp path is simpler, portable and faster on Apple GPU.

**Alternatives considered:**
Keep S1-mini as the accelerated lead (rejected: cleanup-only, cannot honor
Natural/Structured/Transform); adopt Qwen CoreML now (rejected: new runtime and
slower than existing GGUF/Metal path); leave Windows on Parakeet v3 (rejected:
Ultra has better published WER and an official pinned artifact).

**Evidence / source:**
`cargo test -p teletype-inference` (131 passed), `teletype-speech` (81 passed),
`teletype-desktop` (624 passed), tsc clean, vitest 599 passed. Parakeet Ultra
local benchmark in `evals/runs/bench-2026-10-28/SUMMARY.md`;
https://huggingface.co/moondream/parakeet-ultra;
https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models;
https://huggingface.co/Qwen/Qwen3.5-2B;
https://huggingface.co/mlboydaisuke/qwen3.5-2B-CoreML;
https://huggingface.co/mlboydaisuke/qwen3.5-2B-CoreAI.

### Decision D047

**Title:** Screen-confirmed terms are the safe path for learning names; polished words are never auto-added blindly

**Date:** 2026-11-20

**Status:** accepted (implemented in the main working tree, uncommitted)

**Decision:**
A correction is promoted immediately to the lexicon/dictionary when the corrected term exactly matches a term captured from the focused app at hotkey-down (`screen_context::ephemeral_terms`). Screen confirmation waives the common-first-name skip and lowers the phonetic floor to 0.45; all other edits keep the strict ≥0.6 path, two-observation rule, and tombstone/learn-memory guards. Screen terms are persisted on each dictation row so the later observation moment can confirm them.

Polish-originated words are **not** added just because the model wrote them. They are learned only when screen-confirmed, already known, or explicitly protected through “Never change this”, which now feeds the polish guard as a protected term via `screen_terms`. Word-only learning now emits its own “Learned: …” notice with a working Undo (offer-id sentinel for stale-toast safety), Insights learning no longer depends on the language-coach switch, and “Ready to apply” candidates are shown but never applied automatically.

**Alternatives considered:**
Auto-add every kept polished word (rejected: teaches hallucinations); persist raw screen text (rejected: privacy contract keeps only extracted terms and counts); keep word-only learning silent (rejected: the feature was invisible to users).

**Evidence / source:**
`cargo test -p teletype-core` (1390), `cargo test -p teletype-desktop` (627), tsc clean, vitest 58 files / 601 tests. `crates/teletype-core/src/screen_context.rs`, `learning/{store,judge,promote}.rs`, `personalization/{mod,learn}.rs`, `crates/teletype-desktop/src/{dictation.rs,commands/history.rs,commands/polish_feedback.rs,commands/personalization.rs,tray.rs}`, `ui/src/screens/InsightsScreen.tsx`.

### Decision D048

**Title:** Personalized vocabulary biases the post-ASR text, not the ASR decode

**Date:** 2026-11-20

**Status:** accepted (implemented; D029 remains in force for native boost)

**Decision:**
`boost_capacity` stays 0 for every engine. Instead, learned lexicon rows (`source = learned`, non-tombstoned, max 64, app-scoped terms only in their own category) are converted into `PackTerm`s and fed to the existing post-ASR correction tiers: `correct_with_dictionary` in the text-only path and `rescore_with_confidence` when the engine reports word confidences. Manual words still come from the dictionary, screen terms and “Never change this” terms still use the separate `screen_terms` path, and `dictionary_enabled` gates the confidence-aware path.

**Context:**
D029's measured bakeoff showed native boosting hurts Core ML WER/entity accuracy and latency, is a no-op for ggml Parakeet, and harms Whisper entity accuracy. The user chose the post-ASR-only path instead of a new bakeoff or a default-off toggle. This closes the practical personalization gap without re-arming the measured regression.

**Alternatives considered:**
Re-enable native boost (rejected: D029 has no measured win); add an opt-in toggle (rejected: dead control with known harm); do nothing (rejected: learned terms had no output effect).

**Evidence / source:**
`cargo test -p teletype-core` (1390), `cargo test -p teletype-desktop` (628), tsc clean, vitest 58 files / 601 tests. `crates/teletype-desktop/src/dictation.rs` (`learned_terms_for_post_asr` and its filter test), `crates/teletype-core/src/{pipeline.rs,rescoring.rs}`. See ADR-018 and D029 for the native-boost evidence.

### Decision D049

**Title:** Model mirroring will be manifest-driven, GitHub-hosted, and permissive-only

**Date:** 2026-11-21

**Status:** planned (roadmap §29A; not implemented)

**Decision:**
When model mirroring is implemented, `models/manifest.json` in this repo will be the source of truth. A reviewed manifest merge runs `sync-model-mirrors.yml`, which pulls pinned upstream artifacts, verifies sha256 and exact bytes, and uploads them to `alihusains/teletype-models@models-v1`. Use a dedicated non-`v*` tag; never publish `latest.json` or mark a model release latest, because the Tauri updater reads `releases/latest/download/latest.json`. Mirror only permissive, pinned assets under 2 GiB; Qwen3-ASR 1.7B, Gemma/Llama/OpenMDW, and unverified-license models stay upstream. Existing release assets are immutable; new models can be added to `models-v1`, but changed bytes require a new tag. The app consumes generated static catalog constants, not a runtime manifest.

**Alternatives considered:**
Same repo (rejected in favor of the existing `teletype-models` repo precedent); rolling `models-latest` with clobber (rejected: breaks pinning/reproducibility); runtime manifest fetch (rejected: catalogs are `&'static` and this adds a startup dependency); include all models (rejected: license and 2 GiB limits).

**Evidence / source:**
GitHub Releases docs: 1,000 assets/release, <2 GiB per asset, no total bandwidth cap. Existing NeuDecide release precedent in `alihusains/teletype-models`. Roadmap `ROADMAP.md` §4 (formerly `teletype_complete_roadmap.md` §29A).

### Decision D050

**Title:** Polish always runs by default; zero-change takes are explained, not faked

**Date:** 2026-11-21

**Status:** accepted (implemented in the main working tree, uncommitted)

**Decision:**
`Settings.polish_skip_when_clean` now defaults to `false`, including legacy settings that omit the key. The clean-skip behavior remains available as an explicit Advanced toggle. Every take therefore reaches the polish path unless a different gate (short take, intent, no model) legitimately skips it.

The result card now carries honest proof: `ran`, `model`, and `original` (raw ASR with filler words removed). When polish ran but changed nothing, the card says "Polish ran · 0 changes · already clean" instead of silently looking like no polish happened. A "View original" control shows the filler-cleaned original, and a "Rewrite stronger" button calls `rewrite_with_transform` with the Transform profile; the returned text is display-and-copy only, never injected and never overwritten over the delivered text.

**Alternatives considered:**
Force a rewrite on every take (rejected: over-editing and fabricated changes); keep the silent zero-change card (rejected: users cannot tell polish ran); auto-inject the stronger rewrite (rejected: focus/undo safety). This supersedes only the default of the clean-skip gate, not the Clean profile's byte-identical contract when a user explicitly chooses it.

**Evidence / source:**
`cargo test -p teletype-core` (1390), `cargo test -p teletype-desktop` (630), tsc clean, vitest 58 files / 610 tests, eval self-test PASS. `crates/teletype-desktop/src/{dictation.rs,commands/models.rs,commands.rs}`, `ui/src/{pill.tsx,pillMachine.ts,settings/DictationPolishSections.tsx}`.

### Decision D051

**Title:** Sentry carries crash, hang and error reports — not telemetry — and is on by default with an in-app switch

**Date:** 2026-11-22

**Status:** accepted (implemented, not yet released)

**Decision:**
The one network path out of the app besides model downloads and the user's own LLM provider is crash reporting, `crates/teletype-desktop/src/telemetry.rs` → Sentry project `duas-and-aamal/teletype` (platform rust, team `teletype`). It sends exactly four things: a panic (SDK panic integration, reached by chaining to it from the local crash hook), a main-thread hang the watchdog measured, this app's own `Warn`/`Error` log lines (as breadcrumbs, plus one event per error line so a failure that never panics is still visible), and app/device context (version, release, environment, arch, OS, locale, CPU count, uptime). It never sends dictated text, transcripts, clipboard or screen content, audio, the log ring, or identity: `send_default_pii(false)`, no breadcrumbs of `Info` lines, and `user`/`request`/`server_name` deleted in `before_send`. Consent is `Settings.send_crash_reports` (default on, Settings → Privacy); `before_send` re-checks it so turning it off stops the next event; `TELETYPE_TELEMETRY=off` is the developer kill switch and `TELETYPE_SENTRY_DSN` (empty = off) overrides the endpoint. `--e2e` never starts a client.

**Alternatives considered:**
No reporting (rejected: v0.2.21's freeze was invisible in the field, and `crash.rs` only helps the machine it happened on); opt-in default-off (rejected by the owner: too few reports to be useful); a second SaaS for hang data (rejected: one project covers both); sending the log ring and Session Replay (rejected: the ring can contain dictated text).

**Evidence / source:**
Verified end to end 2026-11-22: an error line from the built binary produced `TELETYPE-1`, a panic produced `TELETYPE-3` with `release teletype@0.2.21`, `environment production`, OS `macOS 26.6.2`, device `Mac14,6`. Three smoke issues remain in the project (the handoff token can resolve but not delete them). `docs/architecture.md` §Security and privacy updated. Open: dSYM upload in `release.yml` needs `SENTRY_AUTH_TOKEN` before production stack traces are readable.

### Decision D052

**Title:** The speech model is never unloaded automatically; only a model switch or delete frees it

**Date:** 2026-11-25

**Status:** accepted (implemented in the main working tree, uncommitted)

**Decision:**
Every take end hands the speech managers `None`, so no unload deadline is ever armed and the idle tick therefore never finds one to fire. `dictation::take_end_unload_delay()` is the single source of that `None` and `release_take_session()` the single call site family; `idle_unload_delay_for`, `warm_window_secs` and `Session::idle_unload_delay` are deleted. `Settings.model_unload_delay_secs` and its Settings row are deleted outright: both gates (`settings_reachability`, `ipc_contract` contract_07/09) reject a persisted setting with no reader, and a legacy settings file's key is simply ignored on load (`tests/migration.rs`). `warm_engine_policy` now only chooses *when* the model loads: `off` loads it when a take is transcribed, the legacy `10`/`30`/`60` windows load it on the first hotkey press, `always` loads it at launch. The UI offers those three ("Only when I dictate" / "On first press" / "At launch") and writes `30` for "On first press". The only unloads left are manual: switching the selected speech model and `delete_speech_model`.

**Context:**
The first take after the idle unload paid a full model reload while the pill showed a recording animation, which is indistinguishable from a dead hotkey — the symptom the owner reported after v0.2.21. The owner's rule: never unload at all costs until the user does it manually in the app.

**Alternatives considered:**
Keep the retention windows and only fix the pill (rejected by the owner: the reload should not happen at all); hide the settings but keep the timer (rejected: the reported bug returns on any config that still carries a window); add a memory-pressure unload (rejected: same symptom, no evidence it is needed).

**Evidence / source:**
`cargo test -p teletype-desktop --lib` 648 passed (adds `a_finished_take_never_arms_an_unload`), `cd ui && npm test` 624 passed, `tsc --noEmit` clean. `crates/teletype-desktop/src/dictation.rs` (`take_end_unload_delay`, `release_take_session`, `press_warms_visibly`), `crates/teletype-desktop/src/commands.rs` (field dropped from `Settings`/`SettingsPatch`, `ui/src/screens/SettingsScreen.tsx` and the fixtures), `ui/src/settings/{MicrophoneSoundsSections,DictationPolishSections}.tsx`, `ui/src/test/warmEnginePolicy.test.ts`. Supersedes the unload half of BUG-003; `SpeechModelManager::{begin_dictation,end_dictation,tick}` stay (every take still marks the session, and plans/009's `active` guard still applies).

### Decision D053

**Title:** Revalidate the recorded target immediately before injection

**Date:** 2026-11-27

**Status:** accepted (implemented in the main working tree, uncommitted)

**Decision:**
Keep the existing delivery-time gate and its one activation attempt, but also
recheck the take's recorded app/window immediately before each actual paste,
typed injection, or accessibility write. A proven mismatch refuses delivery;
unreadable identity remains non-blocking, matching `resolve_delivery`.

**Context:**
The ASR/polish pipeline leaves time for focus to change after the earlier gate.
Checking only before the slow pipeline does not prevent the final keystroke or
AX write from reaching a different app/window.

**Alternatives considered:**
Rely on the earlier gate (rejected: leaves a race window); reactivate the
recorded app at the last moment (rejected: it can override a deliberate user
switch); refuse when identity is unreadable (rejected: missing evidence has
historically been allowed so inaccessible apps remain usable).

**Evidence / source:**
`FieldReader::target_is_current` in `crates/teletype-core/src/delivery.rs`,
the macOS adapter in `crates/teletype-desktop/src/delivery_io.rs`, and
regressions for switches before paste, during optimistic paste, and before
typed/set-value fallback. Full `cargo test -p teletype-core` and
`cargo test -p teletype-desktop --lib`.

### Decision D054

**Title:** One Polish home and four Settings tabs; the Cleanup level is a ceiling; hide, do not delete

**Date:** 2026-11-29

**Status:** accepted (implemented in the working tree on top of `v0.3.0`, uncommitted)

**Decision:**
1. Polish has one home: the Polish screen (id `transforms`) with tabs Style,
   Cleanup, Try it, Learning, Advanced. The Style and Personalization sidebar
   items and screens are gone; their routes are aliases
   (`ui/src/screens/polish/polishRoutes.ts`).
2. Settings is four tabs: General, System, Privacy, Experimental. Each tab
   keeps rarely changed rows in a collapsed Advanced area.
3. The Cleanup level (Off, Light, Standard) is a view over
   `remove_filler_words`, `filler_strength` and `polish_profile`, not a new
   persisted field (`teletype-core/src/cleanup.rs`). It is a **ceiling**: the
   category table and the learning bandit resolve first, then `cap_profile`
   clamps the result, so Off cannot be overridden by a per-app row or a
   learned profile. Off stops only fillers, backtrack and the model;
   dictionary, number formatting and spoken punctuation stay on.
4. Default polish is Standard with an Auto style ("Match my tone") rather
   than a fixed Formal or Casual.
5. Hide, never delete: every `Settings` field has one row in
   `commands/settings_registry.rs` (Visible, Merged, FeatureScreen, Advanced,
   Internal, Auto). A hidden field keeps its saved value and is still read;
   Polish Advanced and Settings Advanced show "N hidden settings differ from
   the defaults" with a reset. The on-disk format is unchanged
   (`tests/migration.rs`, `settings-v0.3.0-all-keys.json`).
- **D061** (App Store record, owner-requested), **D062** (local MCP server
  scope), 2026-12-25.
6. Flow parity is measured, not claimed. Product copy must not say "Flow
   parity" until `evals/flow-parity/` and a recorded side-by-side run exist.

**Context:**
Settings was one flat scroll and polish controls lived on three screens, with
five settings that had two controls each. A global polish profile of Off did
not stop polish (spec finding F1). Owner decisions Q1 to Q5 are in
`docs/polish-settings-spec.md`.

**Alternatives considered:**
Keep Style as its own sidebar item like Flow does (rejected by the owner, Q5;
re-adding it is a one-line nav change). Write Off as a plain
`polish_profile = off` (rejected: F1). Delete unused fields (rejected: users
would silently lose saved values, and the guards reject a field with no
reader anyway).

**Evidence / source:**
`docs/polish-settings-spec.md` (sections A to H). Verified 2026-11-29:
`npx vitest run` 742 passed, `npx tsc --noEmit` clean,
`cargo test -p teletype-desktop --test settings_reachability --test migration`
(1 + 23 passed), `cargo test -p teletype-core --test ipc_contract` (11 passed),
`cargo test -p teletype-desktop --lib settings_registry` (8 passed). Still open: Windows
UI parity, model-quality evals G8/G9, a real Flow comparison.

### Decision D055

**Title:** Signed distribution plus a paid Pro tier; the app stays MIT

**Date:** 2026-12-25

**Status:** accepted by owner instruction ("proceed ahead autonomously" in
answer to the plan); amended by D056 on 2026-12-25 (subscription, not a licence
key). Phases A and B are verified; the entitlement crate and the paywall exist.

**Decision:**
1. D001's "never commercial" clause no longer applies. Teletype may sell a
   **Pro** tier. The licence stays **MIT**, and publisher model weights are
   still never re-hosted or bundled.
2. Pro is an **account subscription** plus services, not a source
   restriction: signed installers, updates, premium local polish models,
   per-app style routing and learning, Command Mode, batch file transcription,
   priority support, and an optional metered cloud polish (text only, never
   audio). See D056 for the prices; the licence-key idea is dropped.
3. Core dictation, deterministic cleanup, dictionary, AutoText, history and
   insights stay free forever. No word meter.
4. The free tier makes **zero** network calls and needs no account. A paid
   account makes one entitlement call (session token, build number), documented
   in the README before release.
5. RevenueCat is the entitlement record; RevenueCat Web Billing (Stripe) is
   the checkout, run in the app's own webview with the **public** web key. No
   Teletype server sits in front of it (D057, 2026-12-25).
6. Windows keeps the NSIS `.exe`; no MSI. macOS uses Developer ID plus
   notarization, not the Mac App Store (the sandbox forbids AX injection and
   the `llama-server` subprocess).

**Context:**
The owner asked for a two-phase expansion (signed distribution, then a business
model with RevenueCat) and approved the plan on 2026-12-25. D001 conflicted and
was surfaced before any code was written.

**Alternatives considered:**
Relicense to FSL/BUSL (rejected: kills the auditability claim). Charge for
dictation with word limits (rejected: every rival gives local dictation away).
Skip RevenueCat and sell with Paddle or Lemon Squeezy (kept open; RevenueCat
supports Paddle as a billing engine).

**Known cost:**
a local gate is soft — a determined user can patch it out. That is accepted.

**Evidence / source:**
`docs/plans/2026-12-25-commercial-expansion.md` (phases A-F),
`docs/plans/2026-12-25-market-research.md`,
`docs/plans/2026-12-25-revenuecat-integration.md`, `ROADMAP.md` §17.
Verified while writing: macOS signing wiring already exists
(`crates/teletype-desktop/Entitlements.plist`, the Apple preflight and
notarize step in `.github/workflows/release.yml`); the Windows installer is
already NSIS `.exe`; OCR is the only Windows context piece with no code.
Phase B assertions were added to `release.yml` on 2026-12-25 and checked for
YAML and Python syntax only — the workflow has not been run.
On 2026-12-25 the Apple path was proven end to end on this Mac: a Developer ID
Application certificate (team `3477R2P24R`, expires 2027-02-01) with its private
key in the login keychain signed a probe app with the hardened runtime and a
trusted timestamp, and Apple's notary service returned `Accepted`. See
`docs/signing-evidence-2026-12-25.md`. The real bundle has not been signed yet.

### Decision D056

**Title:** SaaS subscription at the bottom of the market; entitlement belongs to
an account

**Date:** 2026-12-25

**Status:** accepted by owner instruction ("go with the lowest price packages
and this will be SaaS based product") and frozen

**Decision:**
1. Sold as a **subscription (SaaS)**. There is no lifetime licence, and the
   licence-key design in D055 is dropped.
2. Prices, frozen: **Pro $2.99/month or $23.99/year**; **Pro + Cloud $5.99/month
   or $49.99/year**. Yearly is the default on the pricing card.
3. The cheapest subscription competitor is Oreen at $2.99/month (cloud only,
   metered) and $24.99/year. Pro matches the monthly price and is $1 under the
   yearly one, while staying local-first.
4. ~~Entitlement is account state on our own service (Cloudflare Worker + D1 +
   RevenueCat webhook)~~ — superseded by D057: the app talks to RevenueCat's
   Web SDK directly with the public web key and a random per-install app user
   id, and keeps a cached grant for offline use.
5. Fourteen days of offline grace. A clock that went backwards, a corrupt
   cache or a store error falls back to Free and never locks the app.

**Context:**
The owner asked for the lowest packages in the market and confirmed the product
is SaaS. Market research on 2026-12-25 found the cheap end of the category
(Oreen $2.99, KeycoBoard $3.99, Ratschn €4, WhisperJot $5) undercuts every
headline app, so pricing above $8.49 would have lost on price with no story to
defend it.

**Alternatives considered:**
Match Superwhisper at $8.49/month (rejected: 2.8x the cheapest rival). Charge
once, like VoiceInk at $39 (rejected by the owner: not SaaS, and it funds no
updates, notarization or cloud minutes). Anonymous device UUID instead of an
account (rejected: cannot survive a reinstall or cover two machines).

**Known cost:**
At $2.99 a card fee near $0.36 per charge takes about 12% of monthly revenue.
The yearly plan is the default for that reason. Never discount below $2.99.

**Evidence / source:**
`docs/plans/2026-12-25-market-research.md` §3.1-3.2 (prices checked
2026-12-25), `docs/plans/2026-12-25-revenuecat-integration.md` §1,
`crates/teletype-entitlements` (tier table, grant, grace, 11 tests passing),
`crates/teletype-desktop/src/commands/entitlements.rs`,
`ui/src/settings/ProSection.tsx`.

### Decision D057

**Title:** Billing is client-side RevenueCat Web SDK; there is no Teletype server

**Date:** 2026-12-25

**Status:** accepted by owner instruction ("simply use revenuecat webview
paywall"), implemented

**Decision:**
1. The app talks to RevenueCat directly, from its own webview, with
   `@revenuecat/purchases-js` and the **public** Web Billing key (`rcb_...`).
   `purchases.purchase({ rcPackage, htmlTarget })` draws the checkout into an
   element inside Settings → System, so the user never leaves the app.
2. No Cloudflare Worker, no D1, no webhook, no session token. Delete the plan
   for one rather than build it.
3. The app user id is a random `teletype_<uuid>` created once and kept in
   `<data dir>/account.json`. There is no sign-in.
4. Two entitlements in the RevenueCat dashboard: `pro` and `cloud` (cloud
   implies pro). Package ids are `<plan>_<period>`: `pro_monthly`,
   `pro_yearly`, `pro_cloud_monthly`, `pro_cloud_yearly`.
5. The key is read from `TELETYPE_REVENUECAT_WEB_KEY` or
   `<data dir>/billing.json` (`{"revenuecatWebKey": "rcb_..."}`). A key that
   does not start with `rcb_` is refused and billing stays off — this makes a
   pasted secret key a visible no-op instead of a leak.
6. Billing off is a normal state: the screen shows the cached grant and Free.

**Context:**
The owner asked why a hosting account was needed at all. The answer: a server
was only there to keep the RevenueCat *secret* key off the client and to gate
something a server delivers. Teletype gates its own local features, so the
public key and the Web SDK cover the whole flow. See
https://www.revenuecat.com/docs/web/web-billing/web-sdk (read 2026-12-25).

**Alternatives considered:**
Cloudflare Worker + D1 + webhook (the earlier plan; rejected by the owner as
needless hosting and an extra failure mode). RevenueCat-hosted paywall via
`presentPaywall()` (kept as a one-line switch; not used, because the designed
paywall already exists and is tested).

**Known cost:**
the gate is enforced on the user's machine, so a local edit can unlock Pro.
Accepted: the app is MIT and ships all its code. Nothing is served from a
server, so there is no server-side value to protect.

**Live catalog (created 2026-12-25 with `rc`, verified by `rc offerings verify`):**
project `proj4ee1e759`, app `app186cdd5612` (`rc_billing`, USD, claimable Stripe
account `acct_1T92BpGle4ZqgTGD`), entitlements `pro` = `entl3cfe4f7659` and
`cloud` = `entl7b30f85d7f`, offering `default` = `ofrng87d5ebc5eb` (current)
with packages `pro_monthly` $2.99/P1M, `pro_yearly` $23.99/P1Y,
`pro_cloud_monthly` $5.99/P1M, `pro_cloud_yearly` $49.99/P1Y. Public keys:
production `rcb_XfTdjYZsJISCNyofCTgCeXjlkxWY`, sandbox
`rcb_sb_TuNQflxBsyTYmrwzYdPAETxIE` (both public by design). All four products
are on `pro`; the two cloud products are also on `cloud`. A browser with the
sandbox key read the offering and its four packages from `getOfferings()`.

**Evidence / source:**
`ui/src/lib/revenuecat.ts`,
`crates/teletype-desktop/src/commands/entitlements.rs` (`get_billing_config`,
key + app-user-id rules, 4 tests), `ui/src/test/proSection.test.tsx` (9 tests
incl. store entitlement, in-app checkout, cancel).
Not verified: a live purchase — no RevenueCat project or web key exists yet.

### Decision D058

**Title:** The gate is the FEATURE_TABLE, checked in the worker as well as the screen

**Date:** 2026-12-25

**Status:** accepted by owner instruction ("why would i purchase paid where i'm
getting features in free version? accordingly set the app features lock and
unlock with purchase"), implemented

**Decision:**
1. Free keeps the whole daily loop: dictation, cleanup, dictionary, AutoText,
   history, insights, manual learning, one file, the small local polish model.
   A Free user must not feel they are running a demo.
2. Pro sells the three things Free cannot have, and nothing else yet: Command
   Mode, the learning loop, and (when it lands) per-app styles and the larger
   local models. Pro + Cloud adds cloud polish.
3. One answer, one place. `FEATURE_TABLE` in `teletype-entitlements` decides;
   `get_feature_access` (desktop) applies it and returns
   `{tier, status, allowed: {feature: bool}}`. The UI asks by feature name
   (`ui/src/lib/featureAccess.ts`) and never compares tiers.
4. The gate is also checked where the feature would run: the dictation worker
   calls `feature_allowed(&data_dir, Feature::CommandMode)` before executing a
   spoken command, because a lapsed install can still have the switch on. A
   UI-only gate would be decoration.
5. Fail closed in the UI: a failed `get_feature_access` locks the features.
   The backend still falls back to Free and never blocks dictation.
6. The lock is a panel, not a wall (`ui/src/components/ProLock.tsx`): what the
   feature does, then one `See plans` button to Settings → System, then a short
   free/paid line. No countdown, no dark pattern, nothing destructive hidden.
7. The paywall lists only features the code actually gates. "Batch file
   transcription", "per-app style routing" and "premium local models" were
   removed from the bullets until they are gated, so no bullet is a promise.

**Context:**
The owner's objection was the honest one: with everything free, the plan has no
reason to exist. The four built-but-unlocked features were already in
`FEATURE_TABLE`; nothing enforced them, so a buyer got an identical app.

**Alternatives considered:**
Word/second limits on Free (rejected: contradicts D056's "no word meter" and
the privacy story). Time-limited trial (rejected: adds clock logic and a
second failure mode next to the grace window). Server-side gate (impossible:
D057 has no server).

**Known cost:**
The gate lives on the user's machine (D057), so a local edit unlocks Pro. The
buttons for features that are not gated yet (per-app styles in Polish → Style,
the larger models in Models) are the next lock points.

**Evidence / source:**
`crates/teletype-entitlements/src/tier.rs` (`Feature::name`, `FEATURE_TABLE`),
`crates/teletype-desktop/src/commands/entitlements.rs` (`get_feature_access`,
`feature_allowed`, 11 tests), `crates/teletype-desktop/src/dictation/session/transcribe.rs`
(worker gate), `ui/src/lib/featureAccess.ts`,
`ui/src/components/ProLock.tsx`, `ui/src/screens/CommandModeScreen.tsx`,
`ui/src/screens/polish/learning/LearningSwitches.tsx`,
`ui/src/test/proLock.test.tsx` (7 tests). Seen in the running app: the Pro lock
on Command Mode and `See plans` landing on Settings → System; seen in the
browser preview: the same panel, the unlocked screen at `?pro=active`, and the
new paywall bullets. Not seen: a purchase unlocking the features, because no
sandbox purchase has been made yet.

### Decision D059

**Title:** The Teletype Pro page is the one destination for "see plans"

**Date:** 2026-12-25

**Status:** accepted by owner instruction ("make sure our app highlights all
the USP... in a premium way... a section for subscription and a nice cta")

**Decision:**
1. `ui/src/screens/ProScreen.tsx` (sidebar group "Plan", id `pro`) is the paywall
   page. Every "see plans" path now ends there: the `ProLock` panel, the Home
   plan card (shown only on Free) and the sidebar entry. This supersedes
   D058 item 6, which sent `See plans` to Settings → System.
2. Order is fixed: Free first and in full (six rows), then the two features Pro
   actually gates with a small CSS demo and a "How" line each, then a Free/Pro
   table, then the plans. A paywall that hides what Free keeps reads as a
   ransom note.
3. Rows that are not built (per-app styles, larger local models) say "In
   development" in the table and are not on a plan card until they are gated.
4. Checkout is not duplicated: the page embeds `ProSection`, so Settings →
   System and the Pro page share one set of plan cards and one checkout.
5. The page uses only `useFeatureAccess` for locked/unlocked badges; it never
   compares tiers itself (D058 item 3).

**Evidence / source:**
`ui/src/screens/ProScreen.tsx`, `ui/src/screens/proScreen.css`,
`ui/src/test/proScreen.test.tsx` (6 tests), `ui/src/App.tsx` (nav + route),
`ui/src/screens/HomeScreen.tsx` (plan card). Seen in the browser preview:
hero, Free grid, both Pro cards with their demos, compare table, plan cards
($23.99 / $49.99). Not seen in the real window: that check was cut short when
`tauri dev` exited during the rebuild.

### Decision D060

**Title:** The Rewriter calls the spread of tones a bug, not a tuning knob

**Date:** 2026-12-25

**Status:** accepted by owner instruction ("check rewriter prompt and fix it")

**Decision:**
1. `REWRITER_INSTRUCTION` no longer asks for "formal" English. Tone comes from
   `CORE_RULES`, user preferences and the per-run instruction only.
2. The per-run instruction is user data: `one_line_instruction` collapses it to
   one quoted line, strips `<>` and quotes, drops control characters and caps it
   at 400 chars. Blank means `DEFAULT_REWRITER_INSTRUCTION`.
3. A stored row still carrying the old text is migrated by
   `migrate_rewriter()` at startup; a customised row is left alone.

**Evidence / source:**
`crates/teletype-core/src/transforms/mod.rs` (`REWRITER_INSTRUCTION`,
`rewriter_instruction_legacy`, `migrate_rewriter`),
`crates/teletype-core/src/transforms/prompt.rs` (`one_line_instruction`, 5 new
tests; 519 `transforms::` tests pass), `crates/teletype-desktop/src/lib.rs`.
Learning: `.agents/brain/learnings/2026-12-25-rewriter-prompt-tone-conflict.md`.
Not run: an eval bakeoff of the new text against the old one.

### Decision D061

**Title:** A Teletype App Store Connect record exists; direct distribution still ships

**Date:** 2026-12-25

**Status:** accepted by owner instruction ("use asc linked account for apple mac
os app"), amending D055 item 6

**Decision:**
1. D055 item 6 said "Developer ID plus notarization, not the Mac App Store".
   The owner asked for the App Store, so that clause is narrowed: the app
   **record** is now registered in App Store Connect, and a Mac App Store build
   is allowed. Developer ID plus notarization stays the shipping path until a
   sandboxed build exists and passes review.
2. Bundle ID `com.teletype.app` (Apple id `T7U7UXC2G4`, platform `UNIVERSAL`,
   team `3477R2P24R`) is registered through the official API.
3. The sandbox constraints in D055 remain facts, not opinions: App Sandbox
   forbids the Accessibility paste helper and the `llama-server` subprocess. A
   Mac App Store build is therefore a reduced build (no AX injection, no local
   LLM), and the plan for it must say so before submission.

**Context:**
The owner asked twice for App Store registration. `asc` is authenticated with
an App Store Connect API key (`AR2QHDY26Y`) that can manage bundle IDs but
**cannot create an app record** through the official API — Apple offers no API
for that. App creation needs a signed-in Apple web session. The owner logged in
via Blitz, and the record was created on 2026-12-25: App Store Connect ID
`6852103025`, name `Teletype - app` (`Teletype` was taken), platform `IOS`
(web create default; bundle ID is universal so macOS can be added later),
primary locale `en-US`, category `PRODUCTIVITY`, pricing free, version `1.0`.
Availability is still unset (web availability create returned 404).

**Alternatives considered:**
Ignore the request and keep D055 as written (rejected: the owner asked twice).
Ship only to the Mac App Store and drop direct download (rejected: the sandbox
would remove the paste helper and the local models, which are the product).

**Evidence / source:**
`asc bundle-ids create --identifier com.teletype.app --name Teletype --platform
MAC_OS` returned id `T7U7UXC2G4`; `asc apps list --bundle-id com.teletype.app`
returns no app; `asc web auth status` → `{"authenticated":false}`.
Remaining steps: `docs/plans/2026-12-25-appstore-record.md`.

### Decision D062

**Title:** The MCP server is local, read-only, and text-only

**Date:** 2026-12-25

**Status:** accepted (implemented in `crates/teletype-mcp`, 9 tests pass)

**Decision:**
1. `teletype-mcp` is a separate crate and binary that speaks MCP over stdio,
   JSON-RPC 2.0, one message per line. It is not started by the app.
2. Five read tools: `history_list`, `history_search`, `history_get`,
   `insights_summary`, `dictionary_list`. No write tool exists, so a client
   cannot edit or delete anything through this surface.
3. The server opens SQLite read-only and reads `dictionary.json`; it never
   writes a file and makes no network call.
4. **Audio never leaves the machine.** No tool returns `recording_path`, and
   the `initialize` instructions tell the client that dictation text is
   personal.
5. Scope is fixed at these three data sets for now. Adding a tool that writes,
   reaches the network, or exposes audio needs a new decision.

**Context:**
The owner asked for a local MCP server and left the scope to the agent.
History, insights and the dictionary are the data a local assistant can use
without new privacy surface.

**Alternatives considered:**
Expose the whole command surface, including dictation control (rejected for
now: a write tool would let a client start or delete takes, and that needs its
own threat model). Run as part of the app (rejected: a separate binary keeps
the app free of a listening server).

**Evidence / source:**
`crates/teletype-mcp/` (lib, data, tools, main; 9 unit tests),
`docs/mcp-server.md`. Smoke-tested on the real data dir on 2026-12-25:
`history_list` returned two rows, `history_search` matched, `insights_summary`
returned the Insights payload, `dictionary_list` returned words from
`dictionary.json`. The lexicon table was empty on this Mac, which is why the
merge reads both sources.

## 8. Known constraints

Record constraints that future agents must know.

| Constraint | Why it exists | Evidence / source |
|---|---|---|
| Web Billing products cannot be created by the RevenueCat API | `POST /v2/projects/{id}/products` states: "This endpoint does not allow to create Web Billing products"; they come from the billing provider (Stripe) and are imported by `store_identifier` / `price_identifier` | `revenuecat.com/docs/api-v2/product` (read 2026-12-25); D057 |
| No RevenueCat CLI or MCP on this host | `command -v revenuecat` is empty, no npx package, and no MCP entry in `~/.claude.json` or `~/.codex/config.toml` (checked 2026-12-25). The installed RevenueCat assets are skills only, so catalog work needs a pasted v2 key | verified 2026-12-25 |
| Never link llama.cpp in-process | ggml duplicate symbols vs whisper.cpp | `ROADMAP.md` §14 (formerly `checkpoint.md`), D002 |
| `llama-server` must be one self-contained binary (static, `LLAMA_OPENSSL=OFF`) | `tauri.conf.json` bundles that single file: a shared build needs ~10 sibling dylibs via an absolute `/tmp` LC_RPATH, and the default link pulls Homebrew `libssl` | G009, L004, `scripts/build-llama-server.sh` |
| Never re-host or bundle publisher model weights | EG-1 Community Model License 1.0 clause 2 (the `eg-1` entry itself was removed in P3.9, 2026-10-15) | `roadmap.md` license analysis; commit `1ebd339` |
| S1-mini attribution: "S1-mini by Superwhisper" | Apache-2.0 naming term | `roadmap.md` |
| ~13 MB release binary, no bundled model assets | Performance/privacy non-negotiable | `roadmap.md` section 0 |
| `teletype-core` stays platform-free | Cross-platform boundary; tested via mocks | `docs/architecture.md` |
| English-first; Parakeet is English-only, `"auto"` resolves to `"en"` | Model capability; prevents mis-transcription | `ROADMAP.md` §14 (formerly `checkpoint.md`) language guard |
| macOS 14+, Rust 1.88+, Node 18+, CMake required | Build/toolchain floor | `README.md` (the old `README-github.md` is gone) |
| Windows platform layer partly implemented | UIA `FieldReader`, typing, Ctrl+V, and text-only clipboard restore have shipped; OCR, hotkey, tray, and real-Windows validation remain | `docs/windows-from-mac.md`, ROADMAP §16 item 5 |
| No telemetry / analytics ever on by default | Product stance + EW contrast | `roadmap.md`, D003 |
| Never log transcripts, AutoText values, or keys | Privacy contract | `docs/architecture.md`, `prompt.md` |
| Never edit `S1_SYSTEM_PROMPT` without retraining | The prompt text and the S1-mini artifact are one contract (transcribed from the published card at the pinned revision); only the generic `CORE_RULES`/`build_prompt` path may absorb new rules | `crates/teletype-core/src/transforms/prompt.rs` header comment |
| Provider kinds must all be handled in `commands::rehydrate_provider` | Settings persist the provider *choice* only; a new provider type that is not rehydrated at startup silently disables transforms after every restart | this pass (G006) |

---

## 9. Gotchas

Record non-obvious behavior that frequently causes mistakes.

### Gotcha G001

**Title:** Linking llama.cpp alongside whisper.cpp breaks the build

**What happens:**
Hundreds of duplicate ggml symbol errors at link time (release and debug).

**Why:**
Both libraries embed their own copy of ggml.

**How to avoid it:**
Use the subprocess `ServerProvider` (or any out-of-process runtime). Keep
`LlamaProvider` stubbed; do not add `llama_cpp` as a linked dependency.

**Source / evidence:** `checkpoint.md` 2026-09-20 fix pass; D002.

### Gotcha G002

**Title:** `eprintln!` in the dictation controller can abort the app

**What happens:**
App process aborts when stderr is closed (e.g. after a relaunch).

**Why:**
Rust panics on write failure to a closed stderr in `eprintln!`.

**How to avoid it:**
Use `log_line()` in `dictation.rs` paths instead of `eprintln!`.

**Source / evidence:** `checkpoint.md` Insights Added, crash fix.

### Gotcha G003

**Title:** Weekday label epoch math

**What happens:**
Day labels render one day off (Sunday shows as Monday).

**Why:**
1970-01-01 was a Thursday; correct formula is `(3+days)%7`, not `(4+days)%7`.

**How to avoid it:**
Keep `(3+days)%7` in `stats.rs`/`insights.rs` day_label.

**Source / evidence:** `checkpoint.md` Insights Added, weekday fix.

### Gotcha G004

**Title:** Tauri events under React StrictMode

**What happens:**
Duplicate/missed event listeners in dev.

**Why:**
StrictMode double-invokes effects.

**How to avoid it:**
Always register Tauri listeners through `ui/src/lib/useTauriEvent.ts`.

**Source / evidence:** `checkpoint.md` pill fix.

### Gotcha G005

**Title:** Pill state phase ordering

**What happens:**
Pill appears before state updates, causing phase mismatches.

**Why:**
Show/hide raced ahead of the typed `PillState` emit.

**How to avoid it:**
`overlay.rs` must emit the typed `PillState` before show/hide.

**Source / evidence:** `checkpoint.md` pill fix.

### Gotcha G006

**Title:** The LLM provider instance is memory-only and used to start empty

**What happens:**
After an app restart, `AppState.inference` was `None` even though settings
still showed a selected model: every transform silently fell back to
AutoText-only output until the user re-picked the model in Settings.

**Why:**
Only the in-session `select_model` / `select_openai_provider` commands
installed a provider. `settings.selected_llm_provider` records the *choice*,
not an instance, and nothing rehydrated it in `lib.rs::run()`.

**How to avoid it:**
`commands::rehydrate_provider` runs on a background thread at startup and
rebuilds the provider (local-server: warm_up the child; openai-compat: rebuild
from the keyring key, no probe). Any newly added provider kind must be added to
that match too. The pipeline also flags the skip via
`PipelineResult.transform_skipped_no_model`, logged by `dictation.rs`.

**Source / evidence:** this pass (2026-09-22); `commands.rs`
`rehydrate_provider`, `pipeline.rs`, `dictation.rs`.

### Gotcha G007

**Title:** Hitting `max_tokens` is a silent no-transform, not a truncated result

**What happens:**
Medium-length dictations were passed through unchanged even though the model
and provider were loaded and healthy; only very short inputs transformed.

**Why:**
Both providers return `Err("stopped at max_tokens (truncated output)")` when
generation hits the cap, and the engine treats any `Err` as fallback-to-input.
The generic path used `GenerationParams::default()` (300 tokens), so once
prompt + output exceeded 300 tokens the transform silently vanished.

**How to avoid it:**
The generic path now scales `max_tokens` with input length
(`clamp(300, 2048)`), sized so prompt + output still fit the local server's
4096-token context. Never lower it blindly; check both providers' stop-at-cap
behavior first.

**Source / evidence:** this pass (2026-09-22); `openai_compat.rs:201`,
`server.rs:227`, `engine.rs` generic path.

### Gotcha G008

**Title:** Restarts can orphan `llama-server` child processes

**What happens:**
After one or more app restarts (especially `cargo tauri dev` rebuild cycles),
multiple `target/debug/llama-server` processes accumulate, reparented to PID 1,
each holding a full EG-1 model in RAM. Observed: 6 orphans at once
(2026-09-22).

**Why:**
Not fully root-caused (candidate): abrupt app termination (rebuild kill)
appears to skip `ServerProvider`'s `Drop`, so the child is never reaped. The
in-session `inference.replace()` path does kill its child correctly.

**How to avoid it:**
After restarting the dev app, check `pgrep -fl llama-server` and kill any
process that is not a child of the live `Teletype` PID. Also note
`cargo tauri dev` itself exits when the app quits, so a restart means
relaunching the whole dev stack, not just the binary.

**Source / evidence:** this restart pass (2026-09-22); cause unconfirmed.

### Gotcha G009

**Title:** A 0-byte `llama-server` stub silently wins binary lookup and fails as "Permission denied"

**What happens:**
Selecting a local LLM model (S1-mini, Qwen3) errors with
`failed to spawn .../target/debug/llama-server: Permission denied (os error 13)`
under the misleading "Download failed:" UI label.

**Why:**
`tauri.conf.json` declares `bundle.resources.binaries/llama-server`, so a placeholder
file must exist for `cargo tauri build`; a 0-byte mode-644 stub was left at both
`crates/teletype-desktop/binaries/llama-server` and `target/debug/llama-server`.
`find_llama_server()` used `is_file()` only, so it picked the stub and `spawn()` returned
`EACCES`.

**How to avoid it:**
`is_runnable_binary()` (non-empty + exec bit) now gates every candidate in
`server.rs`, and `scripts/build-llama-server.sh` must have been run to install a real
binary. The build script passes `-DBUILD_SHARED_LIBS=OFF -DLLAMA_OPENSSL=OFF`: a shared
build resolves through an absolute `/tmp/llama.cpp-teletype/...` LC_RPATH and needs ~10
sibling dylibs the bundle does not ship, and the default OpenSSL link pulls Homebrew
`libssl.3.dylib`. Verify a candidate with `otool -L` (only `/usr/lib` + `/System`) and by
running it after moving the build dir aside.

**Source / evidence:** `learnings/2026-09-25-empty-llama-server-stub-shadowed-lookup.md` (L004).

### Gotcha G010

**Title:** VAD (and any sample-count-to-time math) must use the device's native sample rate, not the engine's

**What happens:**
"Stop after a pause" (VAD auto-stop) required ~2.4 s of real silence to fire
instead of the configured 800 ms. A 1+ second pause did not stop the take.

**Why:**
The capture stream runs at the device's native rate (`config.sample_rate()`,
commonly 48 kHz on Mac), and the VAD frame callback is fed audio at that rate.
But `VadDetector::silence_elapsed()` divided sample counts by a hardcoded
16 000 Hz. At 48 kHz each 512-sample chunk is 10.67 ms, not 32 ms, so the
detector counted 3x too few chunks per second and the 800 ms window stretched
to ~2.4 s of wall-clock silence.

**How to avoid it:**
`Recording::start_with_vad_rate` publishes the device rate to a shared slot
*before the stream plays* (no race with the first frame); the VAD frame
callback latches it via `VadDetector::set_sample_rate`. Any future code that
converts sample counts to time must take the actual feed rate, never assume
16 kHz. Regression test: `vad::tests::silence_timing_uses_actual_feed_rate_not_16k`.

**Source / evidence:** this fix pass (2026-09-26); `vad.rs` (`set_sample_rate`,
`silence_elapsed`), `audio/mod.rs` (`start_with_vad_rate`), `dictation.rs`
(rate slot).

### Gotcha G011

**Title:** Tauri IPC returns camelCase, but several UI screens read snake_case settings fields

**What happens:**
Clicking the "remove filler words" checkbox in Settings blanked the entire app
window (sidebar included). Other settings toggles (notetaker routing, transforms,
styles) silently failed to persist.

**Why:**
The `Settings` struct is `#[serde(rename_all = "camelCase")]`, so the
`get_settings` / `save_settings` IPC carries camelCase keys (`removeFillerWords`,
`fillerWords`, `recordingMode`, ...). But `SettingsScreen`, `NotetakerScreen`,
`TransformsScreen`, `StylesScreen`, `OnboardingScreen`, `App.tsx` and `pill.tsx`
read/wrote the **snake_case** names. On load every underscored field was
`undefined` (checkboxes showed unchecked, selects showed their first option by
coincidence); toggling "remove filler words" on then called
`settings.filler_words.map(...)` on `undefined`, which threw and unmounted the
whole React tree (no error boundary) -> blank window. `ModelsScreen` already
used camelCase correctly, which is why only some screens were broken.

**How to avoid it:**
UI settings field names MUST match the IPC casing (camelCase), not the Rust
struct field names. `InputDevice` has no `rename_all`, so its `is_default`
stays snake_case in the UI. A root `ErrorBoundary` in `main.tsx` now catches
render errors and shows a message instead of a blank window.

**Source / evidence:** this fix pass (2026-09-26); `ui/src/screens/*`,
`ui/src/pill.tsx`, `ui/src/App.tsx`, `ui/src/main.tsx` (new ErrorBoundary).

---

### Gotcha G012

**Cross-compiling macOS to Intel breaks in three arch-naming places, and one
host-probe trap.** All four were hit while building the Intel job, and three of
them are silent-looking.

1. `GGML_NATIVE` (on by default) probes the **host** CPU and writes the answer
   into the compile flags. Cross-building from an M4 wrote `-mcpu=apple-m4` into
   an x86_64 compile: `error: unknown target CPU 'apple-m4'`. `ggml-metal`
   itself cross-compiles fine; it is the CPU backend only. Fix: `-DGGML_NATIVE=OFF`
   plus an explicit baseline (`-DGGML_AVX2=ON`; every Mac that runs macOS 15 is
   2018-or-newer). **Scope it to cross-builds**: the arm64 build is native, its
   probe is correct, and changing its flags would change the shipped binary.
2. clang's `-arch` flag takes `arm64`, not Rust's `aarch64`:
   `clang: error: invalid arch name '-arch aarch64'`.
3. `CMAKE_OSX_ARCHITECTURES` is turned into `-arch <value>` verbatim, so it needs
   the clang spelling, not the Rust one.
4. `set -u` with `"${EMPTY_ARRAY[@]}"` is an unbound-variable error on bash 3.2,
   which is what macOS ships and what the GitHub macOS runners use. This one
   would have passed locally in a zsh-run shell and failed in CI.

Also: a failed CMake run leaves the bad flags in `CMakeCache.txt`, and a cached
value survives a reconfigure, so the fix appears not to work. Clear the cache
**before** configuring, not after.

**Why:** each of these produces either a build failure with a message that
points somewhere else, or worse, a build that succeeds and is the wrong
architecture.

**How to apply:** for any macOS cross-arch build, set the arch through
`CLANG_ARCH` (one variable, mapped from the Rust triple) and use it for the
`-arch` flag, `CMAKE_OSX_ARCHITECTURES` and the exported `CFLAGS*`. Then assert
on the artifact: `file <binary> | grep -q x86_64`.

### Gotcha G013

**Two payloads with the same filename turn a `glob(...)[0]` into a coin flip,
and two release assets with the same name silently ship one architecture.**

**Why:** the updater manifest picked the first `*.app.tar.gz` under `dist/`. With
one macOS artifact that was fine. Adding a second one, both named
`Teletype.app.tar.gz`, made the choice arbitrary, and a wrong choice advertises
`darwin-x86_64` pointing at the arm64 tarball.

**How to apply:** scope every glob to one artifact directory and treat more than
one match as an error. Have each build job write an `ARCH` marker next to its own
binary and have the manifest **refuse to publish** unless the marker matches the
platform key. Note the naming split: `file` prints `arm64`, but the Rust target
triple, `CMAKE_OSX_ARCHITECTURES` and the Tauri key all say `aarch64`. Before
uploading, check asset basenames for duplicates. Give the second architecture
distinct asset names (`Teletype-x86_64.app.tar.gz`) rather than renaming the
existing ones, so the primary platform's release does not change.

### Gotcha G014

**A tray app that hides its main window on close must handle
`tauri::RunEvent::Reopen`, or clicking the Dock icon does nothing at all.**

**Why:** `on_window_event` turns `CloseRequested` on the `main` window into
`prevent_close()` + `hide()`, so the app keeps running with no visible window.
macOS then reports the Dock-icon click as `applicationShouldHandleReopen` →
Tauri `Reopen`, and with no branch for it the event is dropped. The app is
healthy but refuses to show itself, which reads to a user exactly like a hang:
"the app never comes to the foreground". `single_instance` does not cover this —
it fires on a second launch, not on clicking a running app's icon.

**How to apply:** every hide-instead-of-close path needs a `Reopen` branch that
`unminimize()`s, `show()`s and `set_focus()`es the window (the same sequence the
single-instance handler uses). Treat it as the user's manual recovery moment and
repair anything the automatic watchers rate-limit — the reopen handler now
re-registers a hotkey whose liveness sample says `Some(false)`. See L100.

---

## 10. Verified learnings

Do not duplicate the full learning files here.

Keep only the most important summaries and links to detailed learnings.

| ID | Learning | Area | Status | File |
|---|---|---|---|---|
| L001 | Transforms silently did nothing: empty inference provider at startup + 300-token cap treated as fallback | transforms / inference | candidate (code-verified; app end-to-end run pending) | `learnings/2026-09-22-silent-transform-fallback.md` |
| L002 | Builtin dictionary seeds falsely rewrote ordinary words ("apt" -> "API", "its" -> "iOS") because they entered the edit-distance-2 sweeper; seeds are now exact-only via `DictionaryWord.fuzzy: false` with a version-2 migration | dictionary / pipeline | verified | `learnings/2026-09-22-dictionary-fuzzy-seed-collision.md` |
| L004 | Selecting a local LLM model failed with "Permission denied (os error 13)": a 0-byte stub kept for `bundle.resources` shadowed `find_llama_server()` (`is_file()` only); the shared llama-server build also depended on an absolute `/tmp` rpath + Homebrew OpenSSL | inference / build | verified | `learnings/2026-09-25-empty-llama-server-stub-shadowed-lookup.md` |
| L005 | Individual settings are half-wired: read once at startup (log in) + apply side effect (no reposition, no live-update) | settings / pattern | candidate (code-verified; app end-to-end run pending) | `learnings/2026-09-26-settings-individual-halves.md` |
| L006 | EG-1 model "Download failed: SIGKILL" was actually a macOS code-signing kill, not a timeout. The `llama-server` binary in `target/debug/` had an invalid ad-hoc signature (`codeSigningFlags=0x1000000`, `spctl` rejected). macOS killed it at launch before it could serve `/health`. Fix: `codesign --force --sign - target/debug/llama-server`. After re-signing, `codesign --verify` passes and fresh launches work. The 120s `READY_TIMEOUT` in `server.rs` is still useful as a cold-cache safety net but was NOT the root cause. **Always re-sign `llama-server` after a fresh `cargo build`** — the linker-signed ad-hoc signature from cargo is not accepted by macOS code-signing monitor. | inference / macOS code-signing | verified | — |
| L007 | "Expand autotext while typing" is implemented and verified: `crates/teletype-desktop/src/typing.rs` (306 lines) + `typing_tap.m` (passive `kCGSessionEventTap`/`ListenOnly` CGEventTap on the main run loop, mirrors `fn_tap.m`). The tap reports key-downs to a Rust buffer; on space/enter it looks up the trigger in `AutoTextStore` and expands via enigo backspace+type. Requires Accessibility permission (app already needs it). Research (pi, `tasks/pi-tasks/learnings/typing-autotext-research.md`) confirmed: slashanyware.com is a closed-source Chrome extension (no code to reuse); espanso is GPL-3.0 (incompatible with our MIT project, reference-only); the best optional refactor is swapping `typing_tap.m` for the `rdev` crate (MIT, 0.5.3, pure-Rust CGEventTap, layout-aware chars) to drop the hand-written ObjC. Current design ships as-is; no GPL exposure. | typing / autotext / macOS | verified | `tasks/pi-tasks/learnings/typing-autotext-research.md` |
| L008 | T1.1 streaming LLM + live pill preview is built and tested, now with **true network-level streaming (T1.1b done)**: `InferenceProvider::generate_with_system_stream` (default falls back to batch) + `ServerProvider::chat_stream` that opens a **raw TCP connection**, hand-writes the HTTP/1.1 request (`Connection: close`), and reads the SSE body **incrementally** via `SseFrameParser` (buffers partial frames, yields `data:` contents as they arrive, stops at `[DONE]`). `on_token` fires per token while the model is still generating, so the pill shows words landing progressively. Verified live against llama-server: frames arrive over the wire progressively (2 at 0.11s, 5 by 0.18s), not in a burst. Helpers `parse_localhost_base_url`, `read_status_and_headers`, `read_to_eof` are pure/testable. Tests: 235 core / 33 inference (incl. `sse_frame_parser_streams_across_chunk_boundaries`) / 19 desktop all pass. | streaming / inference / pill | verified | — |
| L009 | **Blank white window after a fresh build = the binary is loading `devUrl` (http://localhost:1420), not `frontendDist`, and vite is not running.** Root cause: plain `cargo build --release` (or `cargo build -p teletype-desktop`) does NOT set Tauri's production-mode internal flag, so the resulting binary serves the frontend from `devUrl` instead of `frontendDist`. With vite down, the webview gets nothing and the window is blank white. The fix is to build with the Tauri CLI, which sets the flag and embeds `frontendDist`: `cargo tauri build` for release (no vite needed) or `cargo tauri dev` for development (auto-starts vite on 1420). **Never launch a plain-`cargo build` binary expecting it to show the UI** without vite running. Also: `tauri.conf.json` `frontendDist` must stay the portable relative path `../../ui/dist` (an absolute machine path and a `dist` symlink are non-portable and were a dead-end). | build / Tauri / frontend serving | verified | — |
| L013 | S1-mini (Qwen3 fine-tune) returns empty output for every polish unless the Qwen3 thinking mode is disabled: llama-server must be spawned with `--jinja` + `--chat-template-kwargs '{"enable_thinking":false}'` (or `--reasoning off`), else the assistant turn opens inside a live think block and the model emits an empty think block and stops. Applied at spawn AND per-request in `ServerProvider` (model-id keyed); status chip now reports "model server stopped" via `InferenceProvider::is_alive()`. | inference / s1-mini | verified | `learnings/2026-10-05-s1-mini-needs-enable-thinking-false.md` |
| L014 | S1-mini control axes (Styling/Structure/Context) verified live against the local q4_k_m weights with the exact app request shape: all three axes produce visibly different, correct output (email addresses, list structure, styling shifts match the Better Stack video behavior). Known model-level limits (not app bugs): `casual` register keeps lowercase "i" and skips punctuation; ITN can drop digits ("two point one point three" → "2.13"). Candidate product decision: post-S1 deterministic pass for casual output. | transforms / s1-mini | verified | `learnings/2026-10-05-s1-mini-live-behavior-verified.md` |
| L015 | Tray quit SIGABRT in `ggml_metal_rsets_free`: whisper.cpp parks its Metal GPU device in a C++ function-local static; at `exit()` (called directly by NSApplication's `terminate:` on the tray-Quit path) the static destructor asserts residency-set buffers are empty and aborts. Fix: `RunEvent::Exit` unloads both speech managers **before** `mark_teardown()`, and `mark_teardown()` now calls `exit(0)` so the static destructors run immediately while Metal is still up. Verified: quit via `kAEQuitApplication` AppleEvent with both models warm → clean exit, no crash report. Tried-and-reverted alternatives (NSApplication `setTerminate:`, `NSAppleEventManager` selector) are documented in the learning. **Amended 2026-10-22 by L038:** "unloading here empties the residency sets" is true of whisper.cpp's static device, **not** of parakeet.cpp, which parks its device in a process-global `pk::Backend` that no `unload()` frees - that engine needs an explicit `shutdown_backend()` call in the same hook, and `mark_teardown()` is terminal (`exit(0)`), so nothing may be ordered after it. | lifecycle / macOS / Metal | verified (parakeet.cpp case superseded by L038) | `learnings/2026-10-05-teletype-quit-crash-metal-static-destructors.md` |
| L016 | Dictation "Choose file" button did nothing: the dialog plugin is registered in Rust but `dialog:allow-open` was missing from `capabilities/default.json`, so Tauri v2 denied the `open` IPC command silently (rejected promise swallowed by `.catch(console.error)`). Fix: add `"dialog:allow-open"` to the capability. Verified: native NSOpenPanel now opens with the audio filter. Reusable: in Tauri v2, registering a plugin is not enough — every plugin command used from the webview needs a capability permission; denied IPC is just a rejected promise. | dictation / tauri capabilities | verified | `learnings/2026-10-05-dictation-choose-file-dialog-permission.md` |
| L017 | A "premium UI" revamp means richer use of the **existing** `ui/index.html` design tokens (`--shadow-1/2/3`, `--text-tertiary`, `--border-subtle`, `--accent-soft`, `--tracking-tight`, `--ease`) — multi-layer gradient heroes, elevated cards, icon-chip headers, tabular-nums figures, section eyebrows — **not** a new color palette, and **without** changing the data model, IPC calls, `dictation-state` refresh, or empty-state copy. Proven by the 2026-10-06 Insights rebuild. | frontend / design | verified | `learnings/2026-10-06-insights-premium-revamp-design-tokens.md` |
| L018 | Two coupled lessons from the tab-by-tab battle test. (1) Tauri's global `confirm()` invokes the dialog plugin's `message` command, so a destructive action's native OK/Cancel dialog silently fails to appear (no error) when the capability lacks **`dialog:allow-message`** — the deprecated `dialog:allow-confirm` does NOT cover it. Fixed in `capabilities/default.json`; verified the native NSAlert appears. (2) AX-press / synthetic clicks do **not** reliably trigger React `onClick`: a button that "does nothing" under AX-press is not proof of an app bug — confirm via the Developer log for the expected IPC call, or drive from the DevTools console. | frontend / tauri / testing | verified | `learnings/2026-10-06-ax-press-does-not-trigger-react-synthetic-clicks.md` |
| L019 | A stray installed `/Applications/Teletype.app` can run in parallel with the dev build, each spawning its own EG-1 `llama-server` (violates the "no duplicate copies" goal invariant). The stray's PID changes between kills (manual relaunch, not a watchdog; no launchd/login-item). Fix: kill the installed app **and** its llama-server child; re-check. Before any live-app check, `ps -eo pid,command | grep -E "teletype|llama-server" | grep -v grep` and kill anything that is not `./target/debug/teletype` / vite. | dev environment / process hygiene | verified | `learnings/2026-10-06-stray-installed-app-duplicates-dev-build.md` |
| L020 | Tauri bakes the app version into DMG/EXE filenames and the reported version from `tauri.conf.json` + workspace `Cargo.toml`, **not** from the git tag. A `v0.2.4` tag shipped `Teletype_0.2.2_aarch64.dmg` because the two files had drifted. Fix (2026-10-06): every job in `release.yml` rewrites both files to `${GITHUB_REF_NAME#v}` right after checkout, so artifact names and the app version always match the tag. | release / CI | verified | `8ff97ae` (release.yml) |
| L010 | **A `teletype_desktop_lib` test is flaky.** During the 2026-09-28 ground-truth test-state re-run, `cargo test -p teletype-desktop` showed `58 passed; 2 failed` once and `59 passed; 1 failed` once in early runs, then **never reproduced across 6 consecutive clean runs** (including 3× dedicated `-p teletype-desktop`). The failing test's name was not captured before it turned green. Steady state is green (578 pass / 0 fail / 1 ignored workspace-wide). **Not yet root-caused** — candidate causes: a timing/ordering-dependent desktop test, or an environment race (AX permission, a live llama-server child, or the re-sign state from L006). How to apply: if a desktop test fails in one run and passes on re-run, do not trust either result — re-run the single test in isolation (`cargo test -p teletype-desktop <name>`) 5× to confirm flakiness, capture the name the first time it fails, and check for environment races before blaming the code. | desktop / testing / flaky | candidate (observed 2×, not reproduced since) | — |

| L022 | A chain of `git reset --soft` on the shared `main` branch silently dropped a sibling teammate's unpushed commit (`91c838c`): the reset rewound HEAD past it, so it vanished from the branch while the tree stayed clean and tests passed. Recovered from `git reflog` (`git show <sha>`), content re-applied as `7a399b3`. Rule adopted: no reset/amend/history rewrite on a shared branch without lead approval; when a reported commit is missing, check reflog before assuming it was never made. | git / multi-agent coordination | verified | `learnings/2026-09-25-shared-branch-reset-drops-sibling-commits.md` |
| L023 | Take kind was tagged BEFORE the state machine decided (`input_with_kind` set `self.take_kind` unconditionally), so a Hold-mode release (`HotkeyUp` → Dictation) re-tagged an in-flight command take as dictation and `transcribed()` silently misrouted it; swallowed cross-kind presses did the same. Fix (P2.4–2.8, commit `c601f65`): tag only on `Action::Start` (in `start()`); keep a per-session kind and never pass a fresh default to a stop path. Pinned by `swallowed_press_does_not_retag_take_kind`. Reusable: session mode/kind fields must be written at the single transition INTO the active state, never on the way into `decide`. | dictation / state machine | verified | `learnings/2026-10-15-take-kind-retag-before-decide.md` |
| L024 | The eval harness produced no numbers until it was run on real data: the first real Gate 0 run surfaced three separate panics/aborts (wer backtrace underflowed on the DP's left edge — 384/14,641 exhaustive pairs trigger it; one `NoSpeech` case killed a 500-case run; the polish judge sliced an empty token list and indexed short references past their length). All three are index/length arithmetic that assumed invariants the 17-clip synthetic smoke corpus never violated. Fixed in `9b54c2c` + `34df465` with red-pass-proven regression tests. Reusable: exercise any measurement tool on the real corpus before trusting a number; when one slice/index bug is found, grep the file for the same pattern (they came in threes). | evals / measurement / testing | verified | `learnings/2026-10-15-eval-harness-real-data-bugs.md` |
| L025 | `Earnings22-Cleaned-AA-chunked` ships VAD-segment audio + timings but NO per-chunk transcripts; the old builder apportioned parent words to chunks by duration fraction, which fabricates WER wherever the local speech rate departs from the call average (hypothesis = middle/tail of the window; 0.82 per-chunk). PCM equality proved the file mapping was never the bug; the chunks tile each parent losslessly, so scoring the reassembled whole call against the parent transcript is exact (0.1218, in line with published Parakeet numbers). Fix `429e860`. Reusable: verify a dataset ships the reference *alignment*, not just audio+timings; systematic hypothesis shifts point at the reference, not the model. | evals / datasets | verified | `learnings/2026-10-15-earnings22-chunk-reference-misalignment.md` |
| L026 | bash reads a running script lazily by byte offset; editing the file mid-run (here: committing a change to `fetch_datasets.sh` while two fetch jobs executed it) makes bash re-read shifted bytes and abort with a phantom "unexpected EOF while looking for matching quote" at the script's end. The script was fine (`bash -n` passes; job side effects were complete). Rule: never edit a shell script while a background job runs it — copy it to a temp path for jobs that must survive edits; verify side effects, not exit status. | dev workflow / background jobs | verified | `learnings/2026-10-15-bash-lazy-read-mid-run-edit.md` |
| L027 | P3.7 (§3.7) made `correct_with_dictionary` a thin wrapper over `rescoring.rs`: pass 1 (exact/alias) runs first with confidence 1.0 (phonetic pass provably dormant in the text-only path), then the preserved per-token near-miss tiers (edit-distance fuzzy + pack fuzzy) run over unconsumed tokens. Findings: rescoring pass 1 is a HashMap, NOT Aho-Corasick (dep retained for the future wrapper — do not "fix"); the old near-miss tiers are not subsumed and stay. Gate: `correct_with_dictionary_old` preserved verbatim under `cfg(test)` + `p3_7_wrapper_is_byte_identical_to_the_old_fixer` (27-case corpus incl. the documented apt/its/pie hazard rejections). | dictionary / pipeline | verified | `learnings/2026-10-15-p37-dictionary-wrapper-identity-gate.md` (commit `562c34f`) |
| L028 | P3-F (§3.5): `whistle.cact` (16.9 MB) exists in the app models dir — matches the plan's "tiny engine". `needle3.cact` (35 MB) is the text model loaded by `teletype-inference`'s `NeedleProvider` (NEEDLE_TEXT slot); `whistle.cact` loads into the speech slot (NEEDLE_SPEECH) — they coexist in different slots. `needle-sys` has no `unload`; `reset()` keeps the model resident (known limitation of the process-global C API — document it). `needle_transcribe` FFI has no safe wrapper; call via `unsafe`. `needle_sys::set_audio` safe wrapper handles CString lifecycle. `WhistleProvider` is optional-only (weights license unverified per plan §15): never a default, no catalog `Engine` variant, nothing downloaded. Keywords: top-50 terms (plan §7.5), each ≤ 64 chars, total ≤ 4096 chars, newline-separated. `split_on_pause()` is a pure, tested VAD-pause splitter with 0.3 s overlap + 30 s cap. | speech / whistle | verified | `crates/teletype-speech/src/whistle.rs` (commit `796370e`) |
| L029 | P3.7a (§3.7 pipeline wiring): replaced `use_parakeet` bool with `SpeechEngineKind` enum (Whisper/Parakeet/Fluid/Sherpa/Whistle) derived from catalog `Engine`. Third `SpeechModelManager` ('neural') holds Fluid/Sherpa/Whistle providers. Model path semantics: Fluid → `<models_dir>/fluid` base dir (provider appends repo folder, downloads on load); Sherpa → `<models_dir>/sherpa/<model-id>`; Whisper/Parakeet → `<models_dir>/<file>`. `transcribe()` returns `(String, Option<Vec<Word>>)` — `transcribe_detailed` when `word_timings` capability, else `transcribe` + `None`. Words feed `rescore_with_confidence()` (P3-G) over dictionary + pack terms before the pipeline; engines without timings skip rescoring (byte-identical). `build.rs` emits `-Wl,-rpath,/usr/lib/swift` for the app binary (required by P3-A FluidAudio Swift runtime). Callers updated: commands.rs (transcribe_word, get_runtime_status, transcribe_file), recovery.rs (recover). Whistle catalog wiring deferred (weights license unverified). | dictation / pipeline | verified | `crates/teletype-desktop/src/dictation.rs`, `lib.rs`, `commands.rs`, `recovery.rs`, `build.rs`, `Cargo.toml` (commit `af63e2c`) |
| L030 | pi worker `bw-p43` exited with ZERO edits: 30 read-only commands + 12 ranged reads (mostly the ~4000-line `dictation.rs`), 0 edit calls, 138k input tokens, final message a malformed `<function=todo>` pseudo-call, then settle. Sibling workers edited normally in the same wave — this is an exploration-budget failure, not transport and not task vagueness. Mitigation being validated: put hard budget rules in the kickoff prompt (grep then ranged reads ≤300 lines, ≤10 ops then edit, restate owned files). A pi "success" exit proves nothing: always check the event log's final message AND the worktree diff for the owned files. | dev workflow / pi dispatch | candidate | `tasks/pi-tasks/logs/bw-p43-events.jsonl`; `learnings/2026-10-16-pi-worker-exploration-budget-exhaustion.md` (retry `bw-p43r` in flight) |
| L031 | Every HF Common Voice repo is dead for programmatic fetch: `mozilla-foundation/common_voice_17_0` and all other `common_voice_*` repos 401 (license tightened to Mozilla-Data-Commons-only; verified 2026-10-19). The plan's `cv` set slot is therefore filled by a substitute: Common Spoken Language Surveys EN v5.0 (MDC id `cmu5nqn1h00vwmi07b4dbk085`, CC0, 2026-09-11, synthetic TTS answers to survey prompts, all clips ~10s). Pipeline: download the MDC tarball manually (no verified programmatic MDC loader), then `CV_TARBALL=/path/to/tarball bash scripts/eval/fetch_datasets.sh cv` — extracts, keeps the 357 validated `test`-split clips, drops 52 degenerate quality-tagged rows (`short-audio`/`transcription-length`/`non-allowed-script`), samples 200 with the standard seed via `subset.py`. Verified 2026-10-19: rebuild md5 `9798a84…` bit-identical across runs; `parakeet-ultra-coreml` smoke `cases=200` verbatim micro WER 5.89% / report-normalized 8.37%, 0 case_errors, 64s (synthetic clips → pipeline validation only, per the harness's own warning). The `cv` row of the bake-off baseline awaits the full bake-off re-run. | evals / datasets / Common Voice | verified | `learnings/2026-10-19-cv-slot-mdc-substitute.md` |
| L032 | Product-quality claims come from a cross-tab/layer/theme **QA battery**: every screen × running raw / keypass / Polish × on-demand theme, reading **real DOM values** as the assertion (not rendered values), fresh-read-after-write to defeat async read races. The 2026-10-16/19 batteries surfaced bug classes units miss: stale async setting-read, duplicate spawn, layout contamination, policy leaks. Unit: one screen per layer. DOM reads: fresh-read-after-write is the guard for deferred-write read. | desktop / QA practice | verified (batteries 2026-10-16, 2026-10-19) | sessions 2026-10-16 / 2026-10-19 |
| L033 | Phase 7 personalization is wired into production (2026-10-21, `release/v0.2.7`). **Reachability gotcha:** the store-observation layer (`observe_learning_store`, `poll_learning_observer`) used to `clear()` the `EditWatch` after observing, which silently killed the preference/dictionary hint path for every real paste. Rule: that layer writes the final `ObserverState` back via `set_observer()` and **never** clears the pending; `observe_pending_edit` is the only consumer of `take()`. Reusing a final observer cannot double-record. **Promotion:** `consider_observed_edit` runs only when `learn_from_edits && learn_terminology`, and `created_terms` (only terms the take added) flows into `LearnedOffer.lexicon_terms`; undo checks the row is live before tombstoning so it counts real undos only. Known gap: a lexicon-only promotion (no preference) creates no undo offer, because offers key on preference ids. **Boost (P7.5):** per-take list = lexicon + ephemeral screen terms, one-entry cache keyed by lexicon fingerprint + app category + screen hash; capacities Fluid 100 / Sherpa 50 / Whisper 30 / Whistle 50 / ggml Parakeet 0 (no native boost; post-ASR rescoring covers it). Applied to the streaming provider before the first segment and to the whole-take provider **after `load()`** (Fluid refuses terms until ready). Whisper's `unload()` clears terms but `load()` preserves them; an empty list is still applied so stale terms are cleared. | personalization / Phase 7 / dictation | verified (desktop filtered suites 13 + 3 + 24 green; core 768 green) | `crates/teletype-desktop/src/{dictation.rs,edit_watch.rs,commands/personalization.rs}`, `crates/teletype-core/src/learning/{promote.rs,boost.rs}` |
| L034 | Speech-model selection is platform-aware and honest about what can run (2026-10-21). `pick_engine(pinned, platform, language)` never returns an entry the host cannot load: a pin is honoured only if `available_on(platform)`, then non-Parakeet languages route to Whisper where it ships, macOS 14+ Apple Silicon defaults to `parakeet-ultra-coreml` (`parakeet-v2-coreml` when English-preferred), Windows defaults to sherpa-onnx int8, Intel/older macOS keeps ggml Parakeet v3. `Engine::available_on` is the single gate (Whisper/ggml Parakeet = macOS only; CoreML = macOS 14+; sherpa = all). Downloads verify the catalog `sha256` when pinned and **discard** a mismatched temp file; unpinned entries fall back to the rounded `size_mb` bound (1% slack), because a truncated transfer used to install and report Done. | speech / catalog / downloads | verified (speech 53 green; desktop check clean) | `crates/teletype-speech/src/catalog.rs`, `crates/teletype-desktop/src/commands/models.rs` |
| L035 | All three parallel `pi --mode json` dispatches exited 0 yet made ZERO edits: every model request hit "Request timed out" (auto-retries exhausted before the first tool call); a single cheap `pi --no-session -p` probe reproduced it, so it was endpoint unavailability, not contention. Detection rule: pi exit 0 proves nothing — grep the events JSONL for `auto_retry_end success:false`/`aborted` and confirm work exists via `find <scope> -newermt <dispatch-time>` + diff. Fallback validated: the self-contained task files (`tasks/pi-tasks/*.md`) ran unchanged through in-session general-purpose agents. | dev workflow / pi dispatch | candidate | `learnings/2026-10-21-pi-endpoint-timeout-zero-work.md`; `tasks/pi-tasks/logs/*-events.jsonl` (2026-10-21) |
| L036 | A delegated agent's "failed" notification is a claim about its **output channel**, not its lifetime: two background agents kept writing for 6+ minutes after their notifications (mtimes 21:03/21:04/21:06 vs a ~21:01 failure), and the lead nearly re-implemented one of them before a failing `0 occurrences found` Edit exposed the work already on disk. Rule before reproducing an agent's work: `find <owned paths> -newermt <dispatch time>` + grep its distinctive symbols to prove absence, and attribute a diff to an agent by mtime, never by a whole-tree `git diff --stat` (that produced a false scope-creep accusation here). Mirror image of L035. | agent team / delegation | candidate | `learnings/2026-10-21-agent-wrote-after-failure-signal.md` |
| L037 | Post-dictation learning is gated by four chokepoints that are invisible from the UI: (1) `ObserverEvent::FocusLost`/`EnterPressed`/`Keystroke` are never dispatched in production (only `NextDictationStarted` and `Canceled` from `dictation.rs`, plus a 20s poll), so an edit settled by Enter/Send in a client that clears the field is lost unless the last-good-read fallback has it (fixed 2026-10-22: memory-only `LastGoodRead` + `FLUSH_MIN_QUIET_MS`, passed on both `NextDictationStarted` and the idle poll); (2) promotion re-reads `state.platform.focused_text()` blind at the promote site and silently drops when the field moved; (3) `JudgeContext::default()` leaves `min_conf: None`, which makes `judge.rs` require `proper_noun_like(to)`, so ordinary vocabulary can never promote (fixed 2026-10-22: the production site opts into `allow_lowercase_terms`, capped at 1-2 word corrections); (4) `promote::undo` cleared candidates by term, but candidate rows are keyed by `(alias, term)`, so stale candidates survived an undo (fixed + regression-tested); (5) the boost loop IS wired (`build_boost_terms` → `set_boost_terms`), but `boost_capacity` is 0 for ggml Parakeet and the rescore fallback reads only the Dictionary, so a lexicon-only promotion is inert there (both recommended defaults, Fluid 100 / Sherpa 50, boost fine). Also: Windows focused-field reading **does** work (`uia::focused_control_text()`); only the non-mac/non-Windows fallback is `Unreadable`. | learning / personalization | verified | `learnings/2026-10-21-learn-pipeline-settle-and-gates.md` |
| L038 | **L015's unload-before-teardown rule is engine-specific and does not cover parakeet.cpp.** `pk::Backend` is a process global (`parakeet.cpp/src/ggml_graph.cpp:27`); the C API's `parakeet_capi_free` only deletes the context, so the Metal device and its non-empty residency sets survive every `unload()` and `ggml_metal_rsets_free` asserts at `exit()` (crash report `teletype-2026-10-22-144615.ips`, reproduced deterministically at exit 134 by the ignored real-engine test and by `examples/parakeet_cpp_proof.rs`). Fix: call `pk::shutdown_backend()` after the last provider unload and before `mark_teardown()`; `GGML_METAL_NO_RESIDENCY=1` also silences it (58 s audio: 1.04-1.05 s vs 1.12-1.19 s with residency) and is kept only as a documented fallback. Two adjacent gotchas: (a) **macOS `dlsym` wants ONE leading underscore** on a C++ mangled name - `nm` prints the table form `__ZN2pk16shutdown_backendEv`, which resolves to null and makes a correct teardown hook look inert; the working name is `_ZN2pk16shutdown_backendEv`. (b) `mark_teardown()` calls `exit(0)` and **never returns**, so the llama-server reaper that sat below it was dead code on macOS and every quit orphaned the child - the Exit hook is now ordered persist -> 3× unload -> `shutdown_backend()` -> inference shutdown -> `mark_teardown()` last. Also: `kill -TERM` exits status 0 **without running `RunEvent::Exit`** (verified: pid 30085 alive and its pid file unchanged afterwards); only the tray/AppleEvent quit reaches the hook. Live tray-quit click not verified (tauri-pilot is not wired into this app). | lifecycle / macOS / Metal / speech engines | verified | `learnings/2026-10-22-parakeet-cpp-quit-crash-shutdown-backend.md`; `crates/teletype-speech/src/parakeet_cpp.rs`, `crates/teletype-desktop/src/lib.rs`, `crates/teletype-speech/tests/real_parakeet_cpp.rs` |
| L039 | **`tauri::AppHandle` is not `Send` on macOS** (it wraps tao's `Rc<EventLoopWindowTarget>`), so a SIGTERM handler cannot store it in a `static Mutex<Option<AppHandle>>` or move it into a `std::thread`; both fail with E0277. The t7-sigterm design stores it in an `AtomicPtr<AppHandle>` (raw pointers are `Send+Sync`) and the handler calls `AppHandle::exit(0)`, routing SIGTERM through the same `RunEvent::Exit` teardown the tray Quit uses (persist -> unloads -> `shutdown_backend()` -> provider `shutdown()` -> `mark_teardown()` last), which fixes the L038(b) gap where `kill -TERM` bypassed the hook. **Three things that design got wrong, found by review, not by the compiler:** (1) `install(&app.handle().clone())` stored a pointer to a *temporary* that dies at the semicolon, so every later SIGTERM dereferenced freed memory; the handle must be taken by value and leaked (`Box::leak`) for the pointee to outlive the signal. (2) The claim "macOS delivers signals to the main thread" is false for this process: with a tokio runtime alive, the kernel may run the handler on a worker thread, where touching a non-`Send` `AppHandle` is UB regardless of the pointer being valid. (3) `exit(0)` is not async-signal-safe: `runtime_handle.request_exit` -> tao 0.37.1 `EventLoopProxy::send_event` (`tao-0.37.1/src/platform_impl/macos/event_loop.rs:343-355`) does a channel send that may allocate, then `CFRunLoopSourceSignal`/`CFRunLoopWakeUp`; and its error path (`tauri-2.12.0/src/app.rs:581-587`) calls `cleanup_before_exit()` + `std::process::exit()`. So a SIGTERM landing while the main thread holds the malloc/CF lock can hang instead of exiting; the residual risk is documented in `sigterm.rs` rather than papered over. A strictly correct version blocks SIGTERM with `sigprocmask` and reads it with `sigwait` on a thread holding a `Send` handle. Companion: a startup `reap_orphan(pid_file)` (bounded SIGTERM+5s then SIGKILL+2s, `ps`-gated to only kill a recorded pid whose `ps -o command=` still shows `llama-server` and `-m`) reaps orphans from prior killed runs. Also: **`kill -0` is not a liveness probe for a child you are reaping** - it succeeds for zombies; use `ps -p <pid> -o state=` and treat `Z`/empty as gone (this bit the first `bounded_kill`, which waited the full 5s and called the dead process alive). And the `lib.rs:878` E0277 that blocked the build was **not** pre-existing: it was the new orphan-reap block calling `app.state::<AppState>()` (a `&mut tauri::App`, `!Send`) *inside* the already-spawned warmup thread; using the closure's own `handle` clone is the fix. | lifecycle / macOS / signals / tauri | verified (compiler evidence for the `&mut App` capture; `nm`/source evidence for the tao proxy path; **runtime A/B on the live dev app**: `kill -TERM <app>` -> child llama-server gone and pid file removed in 1.1 s, while the `kill -9` control left llama-server reparented to launchd (ppid 1) with a stale pid file, proving no external reaper does it; the startup `reap_orphan` was isolated by pointing the pid file at a decoy (a `python3` sleep whose `ps` line contains `llama-server -m`, in its own process group) - it died within 5 s of launch and the pid file was replaced by the app's own server) | `learnings/2026-10-22-apphandle-not-send-macos.md`; `crates/teletype-desktop/src/sigterm.rs`, `crates/teletype-desktop/src/lib.rs` (warmup thread + `sigterm::install`), `crates/teletype-inference/src/server.rs` (`reap_orphan` + `bounded_kill`) |
| L040 | **A judge that cannot be satisfied by a correct answer is worse than no judge.** Several `behavior-cases.jsonl` cases listed a `forbidden` signal that sits *inside* the only rendering their own `must_contain` requires, so a perfect model output graded as critical; `contains_phrase`'s boundary lookahead also let `$450` match inside `$450,000`, contradicting its own docstring. Repaired with expected-win suppression, case/separator-sensitive identifier matching, and a load-time satisfiability linter (exit 2 on an unsatisfiable case) that now runs on every corpus load, plus a committed correct-output fixture the `--self-test` uses against the real corpus. | evals / polish gate | verified | `learnings/2026-10-22-polish-gate-selfintercepting-corpus-traps.md` |
| L041 | **Untracked files that tracked code already import break the *next* commit, not HEAD.** 22 Oct 2026 audit: `crates/teletype-desktop/src/sigterm.rs` (imported by tracked `lib.rs:65 mod sigterm;`) and `ui/src/lib/dialogs.ts` (imported by tracked `App.tsx`, `AutoTextScreen.tsx`, `DictionaryScreen.tsx`) plus the polish-gate script/corpus/fixture a tracked `ci.yml` step invokes were all `??`. `git show HEAD:<file>` proved HEAD was clean, so the hazard was prospective - a `cargo build` or `tsc` on a fresh clone would have failed. Recipe: list `git status --porcelain \| awk '$1=="??"'`, keep source extensions, then `git grep -l <basename>` restricted to tracked files; a hit means the file must be staged with its importer. Do not infer breakage from the working tree alone (the file exists locally, so everything compiles). | release integrity / git | verified | `learnings/2026-10-22-untracked-importers-break-next-commit.md` |
| L042 | The polish rail's "Recommended" badge and list order read **only** `CatalogEntry::recommended` / `sort_order` (`commands/models.rs:67,78` -> `ModelsScreen.tsx:632,723`), and nothing validated that pair, so a non-polish entry could wear the badge and lead the list. It did: `needle3` had `recommended: true, sort_order: 0, verdict: NotTested` while its own description says "NOT for polish (use S1-mini)". Fixed (badge off, `sort_order: 10`) and locked by `s1_mini_is_the_recommended_head_of_the_list` + `sort_orders_are_unique`. **Closed 22 Oct 2026, one level deeper than the badge:** `neudecide-q4` (the Command Mode decider) also carried `recommended: true`, so the repair is a **role** flag, not a copy edit. `CatalogEntry::polish_capable` (false for `needle3` and `neudecide-q4` only) now gates three things from one source: the catalog tests (`badge_requires_a_measured_verdict`, `only_polish_engines_are_offered_as_polish_models`), `select_model` (refuses a non-polish id; safe because Command Mode loads NeuDecide straight from `state.models_dir` and never through `select_model`), and the rail (`ModelsScreen` splits on `polishCapable` into a "Command Mode tools" section that offers Download but no Select, and its detail chip reads "Command Mode tool"). The flag is mirrored onto `ModelStatus` rather than re-derived in the UI, so the two cannot drift. `migrate_removed_models` also moves a saved non-polish pick to `speakoflow-mini`: a decider sitting in `selected_llm_model` loads without error and returns every preset's input untouched, which the user reads as "polish is broken", and it was reachable because the badge told people to pick it. Note the speech catalog enforces exactly-one-recommended (`teletype-speech/catalog.rs:916`); the LLM catalog has no such rule **by design**, because three polish rows are legitimately badged. | models UI / catalog invariants | verified | `cargo test -p teletype-inference --lib catalog` (10 passed), `ui/src/test/modelsRailSplit.test.tsx` (4), `crates/teletype-desktop/src/commands.rs` (`migrate_removed_models_moves_a_decider_out_of_the_polish_slot`) |
| L043 | **Most of the project brain is unshippable and the pointers are already dead.** `.gitignore:58` ignores `.agents/*` and re-includes only `state/` and `workflows/`, so `.agents/brain/` is ignored - yet 17 brain files are tracked (added before the rule, and git keeps tracking what is in the index despite a later ignore). Result measured 22 Oct 2026: 56 learning files on disk, 14 in git; `PROJECT_BRAIN.md` references 26 of them and **21 resolve to nothing on a fresh clone**, including every recent one. The tracked index is therefore AGENTS.md precedence level 2-3 pointing at files only this machine has. Candidate fix (not applied - a `.gitignore` change alters what every future commit includes, so it needs Ali's call): add `!.agents/brain/` and commit the 42 untracked learnings, or stop citing `learnings/...` in the tracked index and inline the lesson instead. | knowledge system / repo config | candidate (needs a decision) | `.gitignore:54-60`, `git ls-files .agents/brain \| wc -l` (17) vs `ls .agents/brain/learnings \| wc -l` (56) |
| L044 | **A blanket `*.txt` ignore rule silently drops corpus data that committed code opens.** `.gitignore:103` (`*.txt`, filed under "local scratch, exports, and generated artifacts") matched `evals/human-corpus/scripted/ref/*.verbatim.txt` and `*.clean.txt`, so the 24 reference transcripts that `scripts/eval/human_take.py` and the FORMAT.md scorer open never entered the commit that added the script, and `git add <dir>` reported success without mentioning the skips. Same class as L041 but worse: the importer is committed, so HEAD itself is incomplete. Found by comparing `git show --stat` against the intended file count, then `git check-ignore -v` on one missing path. Fixed with a narrow `!evals/human-corpus/**/*.txt` exception (the `.agents` case in L043 is deliberately left unfixed pending Ali's call). Lesson: after staging a data directory, diff the intended list against the commit's file list and treat a shorter result as an ignore-rule question, not as "nothing else to add". | release integrity / repo config | verified | `git check-ignore -v evals/human-corpus/scripted/ref/case-01.clean.txt` -> `.gitignore:103`, commit `b286c37` |
| L045 | **Split a large dirty tree with `git commit --only -- <paths>`, never with stash or reset.** An earlier `git checkout` in this repo destroyed ~220 lines of uncommitted work, so destructive index and worktree commands are off the table here. `git commit --only -F msg -- path…` commits the content of exactly those paths and leaves the rest of the index staged, so a dirty tree can be partitioned into reviewable commits using `git add` plus pathspec commits alone, and files already staged for another unit survive untouched (verified: 5 staged files stayed staged across 9 commits). Two constraints: a file lands in exactly one commit (`git add -p` is interactive, so split at file granularity on the dominant theme), and a manifest that declares a dependency must land in the same commit as, or before, its first use (the `tar`/`bzip2` deps went with the code that extracts sherpa archives so no intermediate commit fails to build). Prove the split preserved content with `git diff <base>..HEAD --shortstat` plus an empty `git diff HEAD`: together they show the commits equal the tree the tests ran on. | git workflow / repo safety | verified | commits `5098409..f953a3d`, `git diff cee77e6..HEAD --name-only` (144 files) |
| L046 | **Two Models-screen defects survived `tsc`, 170 vitest tests and a green `cargo test`, because both live in rendered state.** (1) The rail div carried `width: 216` *and* `flexBasis: "100%"`; in a row flex container `flex-basis` wins for the main size, so the rail ate the whole row and the sibling `flexWrap: wrap` pushed the "right detail pane" 1100px down the page, below every model. `flexBasis` appears exactly once in `ui/src` (it arrived in `b402100`, a commit whose message is about other screens), and the JSX comment `{/* Left rail */}` plus `<div style={{ flex: 1, minWidth: 0 }}>{/* Right detail pane */}` describe the layout the code no longer produced. (2) The default-selection effect ended in `return "openai"` and, above it, `if (cur === "openai") return cur`. On the first tick both catalogs are still `[]`, so it resolved to `"openai"`; the guard then made that permanent, and the screen opened on the cloud API form for every user regardless of what they had installed. Fix: the fallthrough returns `cur` (the placeholder covers the loading tick), and `refresh()` resolves both catalogs through one `Promise.all` before storing them, because two independent `.then(setState)` chains let whichever IPC lands first decide the pane. Generalise as two checks for any effect that defaults UI state from async data: does a "keep the current value" guard run before the fallback, and does the fallback fire on an empty not-yet-loaded list? And in a row flex container, a `flex-basis` beside a `width` is not decoration. | UI layout / React state | verified | `ui/src/screens/ModelsScreen.tsx` (rail style, `refresh`, default-selection effect), `ui/src/test/modelsRailSplit.test.tsx` (`opens the detail pane on a model, not on the cloud form`), screenshots at 1440/900/620 via `http://localhost:1420/?demo` |
| L047 | **Vocabulary boost: sentence-initial capitals and function words are not vocabulary.** `extract_vocab_terms` only dropped the first word of the file's first sentence (`m.start() == 0`), so every later sentence contributed its opening capital; the lone-word pass added any capitalized token. Earnings22 `vocab.json` carried `The`, `Today`, `Please`, `Thank`, and the CTC/native boost budget was spent on grammar. Fixed with `_at_sentence_start()` (back-scan over whitespace/quotes to the previous `.?!:;\n`), `STOPWORDS` trimming at phrase edges, sentence-start/stopword skips in the single-word pass, and a doctest. Re-ran all six earnings22 cells at `981900e` with pre-fix reports preserved: Ultra 6.88 -> 10.61 verbatim (was 14.42), TDT 12.18 -> 12.18 (was the 100.00 harness bug, now confirmed inert), Whisper 69.62 -> 68.94 (was 65.98; the old gain was common-word overlap). Entity accuracy drops under boost in every engine; no boost default changes. Lesson: a heuristic term list is a label, so re-run boosted cells whenever the extractor changes, and never compare recall across two different term lists. | evals / vocabulary boost | verified | `python3 -m doctest scripts/eval/subset.py`; `learnings/2026-10-22-vocab-boost-sentence-initial-trap.md`; `.agents/brain/asrs.md` |
| L048 | **The release workflow is a third copy of catalog facts, and v0.2.7 failed on all three jobs because of it.** (1) The macOS smoke curl'd the ggml Parakeet file from `ggerganov/whisper.cpp` (404, exit 56); the catalog base is `ggml-org/parakeet-GGUF`, and the smoke also needed `TELETYPE_SELF_TEST_MODEL=parakeet-tdt-v3` because the Apple Silicon default resolves to the Core ML row the staged dir never holds (local `--self-test` with the pin: `{"ok":true,"transcript":"Hello."}`, exit 0). (2) Intel: `parakeet-cpp-sys/build.rs` linked with plain `clang++` (no `-arch`) on an arm64 runner, so every x86_64 object was skipped and the 16 KB arm64 dylib exported no capi symbols; `-arch` now comes from `CARGO_CFG_TARGET_ARCH`, and the cross-built dylib is x86_64 exporting `parakeet_capi_load`. (3) Windows: `LNK1143` in `needle.cpp.obj`. The upstream `windows-x86_64/libneedle.a` is an LLVM-MinGW/libc++ (Itanium ABI) archive, not an MSVC library; `link.exe` rejects its COMDATs, and a cold cache reproduces it (`v0.2.11` had no cache). `v0.2.12` stops linking it on Windows: `needle-sys` compiles a pure-Rust stub (`cfg(needle_stub)`) and Needle/Whistle report unavailable (L054). `scripts/check-artifact-pins.sh` now pins the workflow URL to `PARAKEET_BASE_URL`+file and requires the smoke pin; a doctored workflow exits 1. Lesson: a fact copied outside its source of truth needs a check, a native prebuilt is only portable to its build ABI, and every cross-compile binary invocation needs an explicit arch. Also: the v0.2.7 tag predates all of this and still has no GitHub release. | release / CI | verified (all three blockers fixed; v0.2.12 released green 2026-10-23, run 39924951925) | `learnings/2026-10-23-release-workflow-three-blockers.md`; `scripts/check-artifact-pins.sh`; `gh run view 39296620665` |
| L049 | **ThinLTO is not an escape hatch from the `__bitcode` link failure: only LTO off links.** `cargo build --release -p teletype-desktop --bin teletype` failed identically under `lto = true` and `lto = "thin"` because the app links clang/Swift archives (parakeet/ggml, Nemo `libtext_processing_rs.a`) that carry native code, not bitcode. `lto = false` linked and `nm` confirmed `_nemo_tn_fst`/`_nemo_free_string` defined. This supersedes L036's "workspace keeps `lto = true`" scope guess: the shipping binary is affected, so a per-crate override cannot save it. Rule: any LTO proposal is settled by that one command, which `link-macos` already runs on every push. | release profile / linking | verified | `learnings/2026-10-23-shipping-link-lto-foreign-archives.md`, commits `0b9029d`, `ADR-016`, run 39893783804 |
| L050 | **A green job is only evidence about the command that actually ran.** Three lies found in one round: (1) `cd ui && npx vitest run` was `continue-on-error` *and* ran zero tests because CI pinned Node 20 while vitest 5 needs `>=22.12`, jsdom 30 `>=22.22.2`, undici 8 `>=22.19` (every fork worker died on "reading 'bind'"); fixed by six Node 24 pins plus removing the mask, and note the `checks` job's vitest was the only *blocking* UI gate. (2) a `cargo build` whose output is piped through `tail` reports `tail`'s status, so a dead build looked fine; redirect full output to a file and echo `EXIT=$?`, and remember this failure class prints a bare `error:`, never `error[E0xxx]`. (3) `cargo test -p teletype-desktop` cannot catch a shipping-link break, which is why `link-macos` exists. Open hole recorded: `windows-compile` is `cargo check` only, so a Windows *link* error still surfaces at the tag. | CI / verification integrity | verified (fixes await a CI run) | `learnings/2026-10-23-gates-that-lie-node-floors-and-masked-steps.md`, commit `64da707`, `gh run view 39893783804 --log-failed` |
| L051 | **A `Z+` zombie under a pty made `bounded_kill` burn its whole budget.** CI runs the step under a pty, where `ps -p <pid> -o state=` prints `Z+` for a foreground zombie; the old exact `== "Z"` check read that as alive, so the 5 s SIGTERM and 2 s SIGKILL polls both expired and the two t7 tests failed ~7 s in. Reproduced with `script -q /dev/null cargo test -p teletype-inference`; a terminal-less run prints `Z` and passes, which is why it never reproduced locally. Fix: parse only the leading state letter (`is_live_state`, treating `Z`/`z`/`X`/`x` as gone) and unit-test the raw strings. The earlier shell-out→`libc::kill` change (`308cdeb`) was already in the failing run and did not fix it; keep it as hardening, now with a `pid_t::try_from` guard because a wrapped-negative pid would signal a whole process group. | process handling / flaky tests | verified locally (pty), CI pending | `learnings/2026-10-23-fork-per-signal-dies-under-runner-load.md` |
| L052 | **A scheduled workflow that never completes is not a passing workflow.** The Nightly job `E2E (self-hosted macOS)` targeted an unregistered self-hosted label, so GitHub held it `queued` until the 24 h limit (run `39744047918`: ~21 h) instead of failing, and every scheduled run looked in-progress. It is now gated with `if: vars.TELETYPE_SELF_HOSTED_E2E == 'true'`. The eval job had also exited 1 on every run: `--asr none` is replay mode and requires `--hypotheses` (now `evals/hypotheses.jsonl`; native ASR still needs a model staging step). Two build-side blockers in the same job: the detached `fuzz/` workspace resolved `ort` rc.15 (fixed with `=2.0.0-rc.13`), and nightly Cargo writes `build/parakeet-sys/<hash>/out` where stable writes `build/parakeet-sys-<hash>/out`, so `teletype-speech/build.rs` now scans both. Nightly `39910266509` then ran 9/9 jobs green (E2E skipped) after the L053 fuzz-harness fix. | CI / nightly / fuzz | verified (nightly 39910266509 green) | `learnings/2026-10-23-nightly-never-ran-queued-runner-and-replay-eval.md` |
| L053 | **A fuzz target's red can be the harness, not the product.** `Fuzz (hotwords_file)` panicked on the four-byte input `[0,0,0,4]` because the target asserted "lossy decode must not yield NULs". NUL is valid UTF-8, so `from_utf8_lossy` preserves it; only invalid sequences become U+FFFD. The app never parses hotwords contents (it passes a path to sherpa), so nothing in production was wrong. Fixed by asserting the real invariant (valid UTF-8 passes through unchanged) and seeding the input into `fuzz/corpus/hotwords_file/`. Also: the fuzz matrix is `continue-on-error`, so the run still concluded `success` with a red job — read job conclusions, not the run dot. | fuzz / test harness | verified (exact input clean; 30 s / 133,954 runs exit 0) | `learnings/2026-10-23-fuzz-target-false-invariant-nul.md` |
| L054 | **The Windows Needle prebuilt is an LLVM-MinGW/libc++ object, not an MSVC library.** `windows-x86_64/libneedle.a` is one COFF object with Itanium/libc++ symbols (`_ZNSt3__1...`, `__cxa_*`), `.llvm_addrsig`, and a 120 KB `.drectve` with 1,150 `-exclude-symbols:` entries (an lld-link option). MSVC `link.exe` rejects its COMDATs with `LNK1143`; `lld-link` parses it but still needs the MinGW libc++/libc++abi runtime. The earlier stale-cache diagnosis was wrong: `v0.2.11`'s cold build (`Cache not found`) reproduced the failure with `Removed 0 cached needle-sys path(s)`. `v0.2.12` skips the archive on Windows and compiles a pure-Rust `needle-sys` stub (`cfg(needle_stub)`); Needle/Whistle report unavailable there. macOS/Linux still link the real archive. | release / CI / FFI | verified (v0.2.12 released green 2026-10-23: Windows job log shows the `needle_stub` warning, no libneedle link, NSIS build + smoke pass) | `learnings/2026-10-23-windows-needle-prebuilt-is-mingw-libcxx.md` |
| L055 | **Personalization is reachable and tested, but not measured.** Three paths are live and on by default: edit watch -> D006 dictionary alias, dictionary -> text correction, and learned preferences -> polish prompt. Two are weaker than they look: `boost_capacity` is 0 for every engine (D029), so the learning-store lexicon never reaches a decode and contacts import (`contacts_cmd.rs:107`) writes only that lexicon, changing nothing in the output today; and `AccuracyPoint` has no writer anywhere, so the Insights "Error rate - check" card never renders. No eval axis covers dictionary or personalization. Treat "personalization works" as reachable + tested (123 unit tests), not effective, until a replay writer and a dictionary eval axis exist. | personalization / learning / eval | verified live for the dictionary path (L057); accuracy still unmeasured | `learnings/2026-10-23-personalization-measured-or-not.md` |
| L056 | **AutoText gained the dictionary's export/import, and the new Export button exposed the third missing dialog permission.** `capabilities/default.json` granted `dialog:allow-open` and `dialog:allow-message` but not `dialog:allow-save`, so Export (new here, and the dictionary's existing one on a packaged build) would be denied as a rejected promise. The three verbs are separately gated; `confirm()` rides on `message`, not `confirm` (L018). Fixed by adding `dialog:allow-save` and building the desktop crate to validate the identifier. The feature mirrors the dictionary envelope: `{"version":1,"entries":[...]}`, parse the whole file before mutating (a bad file leaves the store untouched), skip system rows, invalid triggers/snippets and empty replacements, dedupe case-insensitively, and on a trigger conflict the file's content wins while the stored `id` and `created_at` survive so editors and usage counters keep pointing at the same row. `export_autotext` returns the written count so the UI reports the file, not stale screen state; `import_autotext` returns `{imported, updated, skipped}`. | AutoText / tauri capabilities | verified (core 11 tests, desktop 325, UI 193 incl. 4 interaction tests, `tsc` clean, `cargo build` green) | `learnings/2026-10-24-autotext-export-import-and-save-capability.md` |
| L057 | **Learn-from-edits has a live proof after four independent breaks were fixed.** `scripts/e2e/learn_from_edits_macos.sh` now drives a real take into TextEdit, types the correction, waits for the 15 s watcher, and asserts both the learning-store observation and the D006 dictionary alias (PASS: `Shavano` -> `Shivon`). The four breaks: (1) `Controller::spawn` looked up the e2e slot through `AppState` before the state was managed, so the hook was always `None`; pass the slot in instead. (2) e2e file input replaced only the streaming source, so the final decode read the real mic; e2e takes now use `Recording::synthetic()` and feed the release buffer too. (3) `go_idle` cleared the watch the paste had just armed, so every check found nothing; it no longer clears it. (4) append-vs-in-place was inferred from `replacement.len()`, so any correction that shortens the text (`Shavano` 7 -> `Shivon` 6) was concatenated with the old take and produced no aligned swap; `EditDiff::InPlace` + `edited_text` now make the case explicit. Fixture limits: `hello` is an everyday word, `Siobhan` scores 0.476 against `Shavano` (below the 0.6 band), `Shivon` scores 0.913, and apostrophe names are skipped by `is_word`. | personalization / edit watch / e2e | verified (live harness PASS, desktop 330, core green, fmt clean) | `learnings/2026-10-24-learn-from-edits-live-proof.md` |
| L058 | **A "prose" style setting silently disabled cleanup on Qwen3.5-2B until cleanup became unconditional.** Giving the 2B the S1 control line produced 8/48 clean cells: every `[Structure: prose]` cell echoed the transcript, lost `example.com` and kept no capitalization or terminal period. The prompt listed the axes as independent settings, so the model read `prose` as "do not restructure" and dropped the normalizer rules with it. The system prompt now opens with "Always clean the transcript ... the settings change register and shape, never whether the text is cleaned" and defines list items as complete sentences; prose went to 24/24 and lists to 24/24 on the applicable rubric (the 12 remaining checker flags are missing terminal periods on bullets, which is correct Markdown). A `Preferences:` line was probed and rejected: it made casual prose echo and lose `example.com`. Lesson: a style toggle on a normalizer must not be allowed to imply "skip cleanup". | Polish prompt / Qwen3.5-2B | verified (48-cell matrix, core tests green) | `learnings/2026-10-24-qwen35-prose-axis-echo.md` |
| L059 | **A 2B will follow five numbered edits, but it shortens by deleting facts and ignores capitalization advice in the casual register.** The Round 5 editor prompt (concise, clear, reorder, structure, tone) took 19/24 cells clean. Naming the fact categories in the concise rule, "never delete a fact, name, date, time, source or recipient", recovered `readme`, `Tuesday` and `2 pm` at all four tones (24/24). A terminal-punctuation rule fixed missing periods on clean casual input and casual bullets. The model would not capitalize a lowercase "hey" under any phrasing (middle, last-line, or rule 5), so `capitalize_leads` does it in code, alongside `prose_from_bullets` for the prose toggle. `validate_editor` uses a 0.15 OffTopic floor so aggressive compression is not mistaken for an off-topic answer; an unrelated answer still scores near zero and is rejected. Lesson: phrase-level rules work on a 2B, formatting guarantees that repeat must be code. | Polish prompt / Qwen3.5-2B | verified (24-cell matrix, 790 core tests, live UI read-back) | `learnings/2026-10-24-qwen35-editor-prompt.md` |
| L060 | **The Insights learning card was dead in production because `get_insights` never filled `insights.learning`.** `insights::compute_learning` had only test callers; the `?demo` preview injected the field, so every visual check looked healthy while a real install always showed the empty state. `history.rs` now opens `<app_data>/learning/learning.sqlite` only when it exists, reads the last 300 dictations, the lexicon and the last 10 accuracy points, and assigns the result; a store that will not open logs a warning instead of failing the request. Lesson: a preview fixture can hide a dead backend field; when a card is permanently empty, grep for writers of the field, not just its renderer. | insights / learning store / desktop IPC | verified (`cargo check`, UI 223 tests, `tsc`, live preview wide/narrow light/dark) | `learnings/2026-10-25-insights-learning-was-never-populated.md` |
| L061 | **A stricter polish rejection exposed an unscrubbed NUL in the fallback.** The old journey test passed because the mock model's output replaced the NUL-bearing input; once the ceiling rejected that output, the raw transcript reached delivery. `Pipeline` step 0.0 now drops control characters except tab/newline. Lesson: a validator that falls back to the input makes every input hazard a delivery hazard; sanitize at the pipeline boundary. | transforms / validator / pipeline | verified (`cargo test -p teletype-core`, 808 lib + journey_smoke 62, clippy clean) | `learnings/2026-10-25-polish-ceiling-exposed-nul.md` |
| L062 | **`StylesScreen.refresh` depended on the `useResource` container, so the mount effect re-fired 30,000 `get_settings` calls in 12 s and pushed the renderer into "Maximum update depth exceeded".** `useResource` memoises its return, but its identity still changes on every response, and a container in a `useCallback`/`useEffect` dep array turns that into a reload loop. Fix: depend on `profileList.reload` (a stable `useCallback`), not on `profileList` itself. A new `stylesModelCapability.test.tsx` guard uses a fresh-object IPC mock (the shared `mockInvokeResponses` returns the same reference every call, so `setData(sameRef)` bails out and the loop is invisible in the existing suite). Lesson: an object whose identity changes with its contents is not safe in a dependency array, even when it is memoised. | ui / writeGuard / StylesScreen | verified (20/20 touched UI tests, `tsc --noEmit`, live boot console 0 errors) | `learnings/2026-10-25-use-resource-dep-reload-storm.md` |
| L063 | **`App.tsx` keeps all 13 screens mounted with `display: none`; only `SettingsScreen` passes `active` and gates its own background work.** The other 12 run their `useEffect` mount and polling loops on every app launch. Measured boot trace (12 s, `?demo` preview): `plugin:event|listen` 39, `get_logs` 25, `get_runtime_status` 20, `get_settings` 20, `unlisten` 12, `stop_hotkey_capture` 10. Fixing the `StylesScreen` storm (L062) removed the worst offender; the remaining pattern is a design choice, not a bug: always-mounted screens keep state alive across tab switches, but the `active` gate on `SettingsScreen` is the precedent for doing background work only when the tab is in view. Options: propagate `active` to all screens (matches the `SettingsScreen` precedent, minimal risk); or leave it, accepting the IPC cost at boot. **Resolved 2026-11-28:** ten screens now pass/take `active`; the shared `useRuntimeStatus(active)` and `ReadinessPanel active` gate the 5 s poll and 1 s clock, and `useTauriEvent` gained `enabled` so hidden screens unsubscribe. | ui / App.tsx / IPC | verified (boot trace measured) → resolved 2026-11-28 (628 UI tests, `tsc --noEmit`) | `learnings/2026-10-25-all-screens-stay-mounted.md` |
| L064 | **The `ui/src/dev/browserPreview.ts` fixture and the `Settings` TS interface had both drifted from the real `get_settings` response.** The fixture was typed `Record<string, unknown>`, so an omitted key was invisible until runtime. A screen doing `setX(s.field)` then assigned `undefined` over a defined initial value, which React reports as a controlled input going uncontrolled. Fixing the fixture's type to `Settings` exposed that the interface itself was missing `scratchpadEnabled` / `openaiBaseUrl` / `openaiModel`, and the three test fixtures that build a complete `Settings` were silently missing the same fields. Lesson: type a dev-preview IPC fixture against the same interface the real response uses, and make the interface exhaustive enough to be worth typing against, so drift becomes a `tsc` error instead of a runtime warning. When the typed-fixture fix does not compile, the missing property is the finding about the interface, not an obstacle to the fix. | ui / dev preview / settings contract | verified (`tsc --noEmit` exit 0, 20/20 touched tests, preview boot console 0 errors) | `learnings/2026-10-25-preview-fixture-settings-drift.md` |
| L065 | **`useWrites().run(...)` always resolves to a truthy object, so `if (await writes.run(...))` takes the success branch on every failure.** `runWrite` catches instead of throwing and returns `{ ok: false; error: string }`; that is a non-empty object and therefore truthy. All 20 call sites in `ui/src/screens/*.tsx` now use `const res = await writes.run(...); if (!res.ok)`. Lesson: a guard function that never throws must signal failure through a field, and every consumer must read that field; a bare truthiness check compiles, passes review, and is dead code for the error path. | ui / writeGuard | verified (`grep` confirms no truthiness-branch `writes.run` call sites) | `learnings/2026-10-25-writes-run-truthiness.md` |
| L066 | **`learning.accuracy` (`personal_accuracy_history`) is permanently empty in production, so an accuracy-over-time UI would be dead.** The reader is wired (`history.rs` calls `store.personal_accuracy_history(10)`) and the field has a populated shape, which is why it looks usable; the only writer is `run_replay` (`learning/replay.rs`), and `grep -rn run_replay crates/` outside `replay.rs` returns nothing. Every caller is inside that file's `#[cfg(test)]` module, so no runtime path ever records a row, and a fresh store asserts empty history. The `?demo` fixture injects fake accuracy points, masking it. Decision during the bolder Insights pass: do NOT build an accuracy-trend section; use fields with a production writer (streak, heatmap, words, per-active-day, best streak, pace multiplier). Lesson: before building UI on a field, verify it has a production writer, not just a reader and a demo fixture. Re-check before any accuracy work, since `run_replay` could gain a runtime caller later. | insights / learning replay / ui | candidate (grep proves no runtime caller; needs human confirm) | `learnings/2026-10-26-accuracy-history-dead-in-prod.md` |
| L069 | **The stuck dictation pill was a char-index-as-byte-slice panic that killed the pipeline worker.** A non-ASCII transcript (Polish/Cyrillic) before or inside an AutoText snippet made `usage::count_phrase_occurrences`, `protect::protect_snippets`, `expand::expand_snippets`, and `disambiguate::{word_after,is_symbol_request}` slice a `&str` with a CHAR index → panic, because `match_snippet_at` is built on `Vec<char>` and the slices are BYTE offsets. The panic landed after the no-op `PipelineWorkerDone` and before `PipelineReady`, so `PipelineDone` never fired and `overlay::update(Idle)` never hid the pill. Fix: `autotext::byte_offset`; plus a `WorkerExitGuard` RAII guard that sends `Event::WorkerAbandoned` on drop-without-terminal so ANY worker death resets the pill. Core 851 / desktop 401 green; live restart shows the pill hidden at idle (a live non-ASCII mic dictation was not synthesized). See gotcha G029. | autotext / dictation / pill | verified (tests at the panic site + end-to-end; live restart) | `learnings/2026-10-27-stuck-pill-char-index-panic.md` |
| L070 | **Streaming commit never folded in production: four independent defects.** (1) `stop()` took the streaming slot into a local for trace marks, then the worker re-took `self.streaming` (None), so the worker always ran the whole-take fallback; (2) the release gate read `committed_count() > 0`, a counter only `poll_completed()` advances, and that call existed only inside the branch the gate guarded (unreachable by construction); (3) `streaming_for_take` built a Whisper provider for Fluid models ("bad magic" every take); (4) providers return word times relative to their own audio while `merge_transcripts` compares them across segments, so all segments after the first were dropped as overlap. Also fixed: `finish()` now blocks for segments queued behind the tail jump and returns them in id order; `feed_frame` appends the frame to `buf16` before slicing; jobs carry a take offset and the worker shifts words to take-absolute time. Regression tests: gate-without-poll, segment-relative timings, tail-jump ordering, neural-provider check. Live e2e long-01: `2 segments committed mid-take, tail 11059 ms - 96 ms`, 648 chars matching the 653-char reference (was a full 3641 ms re-decode). | dictation / streaming / committer | verified (406 desktop lib tests; e2e long + short takes) | `learnings/2026-10-27-streaming-fold-never-ran.md` |
| L080 | **The 700 ms release-to-paste budget was never measured in-app, and it sits under two conditions, not one.** First real traces over 200 takes: release-to-paste p50 882 / p95 3648 ms, and injection is innocent (58 / 198 ms) so transcribe owns the gap. Splitting by length gives 1399 ms p95 under 5 s of audio; splitting that further by engine gives **892 ms p95 on `parakeet-ultra-coreml`** (the selected model, 41 takes) against 1618 ms on `parakeet-tdt-v3`, so the honest overrun is 1.27x, not 2.2x. Shipped as `LatencySummary.short_take_p95_ms` + `short_take_engine`, scoped to the newest short take's engine only when 20+ short takes back it. Measurement trap: a hand-written probe that sorted the dated files ascending and the lines forward produced a plausible wrong "newest 200"; `read_recent_traces` reverses **both**, so call the real aggregator instead of reimplementing it. | trace / insights / performance | verified (20 trace tests; panel read back as pixels in 4 preview states) | `learnings/2026-10-27-release-to-paste-budget-conditions.md` |
| L081 | **A worker's bulk `s.replace()` over struct literals creates two defects that lib-only tests cannot see.** Adding `Pipeline::filler_strength` meant ~30 literals across 6 test/bench files; the U7c worker did it with whole-file Python replaces, which inserted the same text into a field **declaration** and a value slot (`journey_smoke.rs:189` declared its type as the variant path `FillerStrength::Fillers`: `expected type, found variant`) and hardcoded the value in `dictate()` instead of reading the new `Fixture` field (`field filler_strength is never read`, dead config one layer below what U1's reachability guard catches). Both passed the worker's and the lead's lib runs: core 926 and desktop 409 green, corpus 1.0000, all guard tests green. Only `cargo clippy --all-targets` compiles the benches and integration binaries, and only it went red. Gate after any worker that adds a struct field: `--all-targets`, then check new fixture fields are **read** and not just set. Dispatch files must enumerate struct-literal fallout or say "run `cargo check --all-targets` and fix every literal"; and a new enum mapping needs an assertion on every arm, since U7c tested only the `Unknown` fallback and a swapped Light/Strict arm would have shipped silent. | worker verification / teletype-core tests / clippy | verified (all-targets clean after fix; 12 core + desktop test binaries green; control read back in pixels) | `learnings/2026-10-28-worker-bulk-replace-struct-literals.md` |
| L084 | **The quick-tap paste was misread as a dictation because the hold was measured when the controller dequeued the release.** `tap_paste_due` used `now_ms() - started_at_ms`, which inflates past 1000 ms whenever the controller is busy (observed: a 300 ms tap with the Committer Encoder compiling for 10.8 s), so the take was transcribed instead of the clipboard pasted. Fix: both physical edges are stamped in `mod_tap`/`fn_tap`/string-hotkey callbacks (`mark_hotkey_down`/`mark_hotkey_up`), the hold is consumed once by `tap_paste_due`, and the enqueue-time estimate remains only as a fallback for injected events. Verified cold and warm taps pasting text and a PNG into Notes, plus a TextEdit tap. | dictation controller / input taps | verified (live tap matrix + 97/97 dictation tests) | `learnings/2026-10-28-quick-tap-judged-by-dequeue-time.md` |
| L082 | **The pill broke after 1-2 dictations because rphonetic panicked on a non-ASCII word and the controller's `catch_unwind` only logged.** A take whose transcript contained `É` reached `DoubleMetaphone::double_metaphone` (byte-indexed, slices `value[index..]`) from `rescoring.rs` pass 2 and `judge::phon_sim`, panicking at `double_metaphone.rs:234`. The catch in `Controller::spawn` logged and continued but left the phase busy, so later hotkeys were swallowed and `overlay::update(Idle)` never hid the pill (stuck at 58x24 showing clipped "Tr..."). Fix: `metaphone_code()` guards the call to ASCII-only and non-ASCII scores on Jaro-Winkler; the panic arm now calls `recover_after_panic()` (go_idle for a busy session) inside its own `catch_unwind`. G029's `WorkerExitGuard` covers workers, not the controller's own handler. Core 928 / desktop 410 green; two consecutive live takes worked and the pill hid after each. See gotcha G030. | rescoring / learning judge / dictation controller / pill | verified (exact panic reproduced in unit tests, live repro before, two live takes after) | `learnings/2026-10-28-rphonetic-panic-stranded-pill.md` |
| L085 | **`recover_after_panic` only called `go_idle()`, so an abandoned take could inject seconds later.** The mid-flight transcribe/pipeline worker keeps running on its own thread after the handler panics and still emits `PipelineReady`; because the phase was already Idle, the `next_id` staleness check passed and the dead take's polished text pasted into whatever the user was editing (silent, rare, high blast radius). Fix: `self.cancel_session(self.next_id)` before `go_idle()`, and the regression test asserts `cancelled_sessions.contains(&orphaned)`, not just the phase. General rule: any path that abandons a take must tag it cancelled, because the phase check alone cannot see an orphaned worker. | dictation controller / panic recovery / injection | candidate (unit test asserts the tag; repro is a panic mid-pipeline, not yet observed live) | `learnings/2026-10-29-panic-recovery-must-cancel-session.md` |
| L086 | **Two failures, one cause: `NSPasteboard` is a process-wide singleton and nothing serialised it.** (a) Ali's clipboard kept containing `teletype-placeholder-test-1234`, sometimes pasted mid-dictation: a unit test in `autotext/placeholders.rs` wrote that literal to the *real* pasteboard, and the quick-tap paste then delivered it. (b) `cargo test -p teletype-core --lib` crashed ~1 run in 2 with SIGSEGV in `-[NSPasteboard _updateTypeCacheIfNeeded]` via `objc_msgSend`; `--test-threads=1` was clean, proving concurrent read/write, not a logic bug. `MacClipboardGuard`'s mutex could not help: it was a **field**, and callers build a fresh guard per operation, so each instance guarded nothing. Fix: `teletype_core::injector::pasteboard_lock()` (a `static Mutex<()>`, non-reentrant: take it at the leaf or once at the top of a sequence, never both) wrapped by every read/write in injector, placeholders, clipboard guard, delivery_io, tray, transforms and command_executor; the clipboard-writing test replaced with an injected-source test; `{{clipboard}}` now reads the pasteboard only when the token is present, so an `{{app}}`-only entry never touches it. Lesson: a mutex guarding an OS shared resource cannot live on a per-call object, and a unit test that mutates shared user state is a defect even when it passes. | clipboard / injection / autotext placeholders / test hygiene | verified (10/10 clean core runs after, vs 4 crashes in 6 before; repo-wide grep shows no test writes the pasteboard) | `learnings/2026-10-29-concurrent-nspasteboard-aborts-process.md` |
| L087 | **The persist actor lost queued history on quit and died silently on a transient open failure.** `PersistHandle::shutdown()` was fire-and-forget, so `AppState::drop` guessed with `sleep(500ms)` and anything still in the 250 ms coalescing window was dropped; two tests worked around it with 10 s wall-clock polling loops, which is why `coalescing_lands_all_messages` failed only under load. Also `run()` logged the first `PersistStores::open` error and returned, so one busy WAL/lock at launch meant history would not persist for the whole session with no visible failure. Fix: `shutdown()` takes the writer thread's exit `Receiver` out of an `Arc<Mutex<Option<_>>>` and joins with `SHUTDOWN_WAIT` (2 s, warn on timeout), a second call returns at once (the quit path calls it twice: Exit hook then `Drop`); `run()` retries the open `OPEN_ATTEMPTS`=3 with `OPEN_RETRY_WAIT`=200 ms and logs `error!` on giving up; `Drop` no longer sleeps; the polling loops became direct post-barrier assertions. Lesson: an async writer needs a join signal, not a sleep, and a test that polls the clock instead of the contract hides the defect it is guarding. | persistence / desktop teardown / test hygiene | verified (425 desktop tests green incl. `a_second_shutdown_does_not_wait_again`; full workspace + clippy `--all-targets` clean) | `learnings/2026-10-29-persist-shutdown-join-barrier.md` |
| L088 | **A delegated worker reported "done" with two failing tests, the wrong platform gate, and a 307 MB size pin for a 2.16 GB model.** The catalog worker set `available_on` to include Windows (the Windows release llama-server omits `-DLLAMA_BUILD_TOOLS=ON`, so it has no mtmd/audio route), recorded the main GGUF as 307,018,165 bytes (actual: 2,165,034,944), and left `is_language_tag`'s `t.len() > 4` early-return short-circuiting the `LANGUAGE_WORDS` lookup. The three defects were found by re-running the worker's commands and reading the real diff, not by trusting its exit 0. Fix: macOS-only gate, re-pinned from the HF API (LFS oid = sha256 of the resolved bytes), marker-first `strip_language_prefix` with a strict allowlist. Lesson: exit 0 is not verification; re-run the worker's test commands, read the diff, and cross-check any numeric pin against a primary source before it ships in a download path. | speech / catalog / worker verification | verified (726 tests green across 4 crates; live transcription of 5 corpus clips WER 0; both downloaded files hash-match the pins) | `learnings/2026-10-29-qwen3-asr-worker-defects.md` |
| L089 | **`--ctx-size 2048` is required for Qwen3-ASR: the default context allocates 9.6 GB RSS, 2048 tokens allocates 2.8 GB, for the same transcript and decode time.** llama-server allocates the full KV cache at load; the model's trained context is far larger than any dictation needs. Measured 2026-10-29 on M4 Pro 24 GB: default context 9,582 MB load RSS; `-c 2048` 2,795 MB; `-c 4096` 3,020 MB. All three produced the same 120-word transcript of the 33 s clip in ~2.16 s. The `min_ram_gb` catalog field is 4 (measured 2.8 GB, rounded up for comfortable use). | speech / llama-server / memory | verified (probe script, 3 context sizes, same clip) | `learnings/2026-10-29-qwen3-asr-ctx-size.md` |
| L094 | **Backtrack recall comes from the deletions, so a spoken correction is retracted as a fact, not a suffix.** `is_content_word` + `extend_clause_over_quantified_object` + `replacement_head` walk the clause left over the number and its unit but stop at names and verbs; a replaced pronoun is dropped only when the replacement is a noun phrase; a repeated leading connector is skipped; applying a resolution twice is idempotent. 172 transform tests green. | transforms / backtrack | verified | `learnings/2026-11-22-backtrack-recall-is-deletion-only.md` |
| L095 | **`CFRunLoopWakeUp` is dropped when the target run loop is not running yet, so an unbounded `pthread_join` in tap teardown froze the main thread for good.** v0.2.21 shipped it: `register_hotkey` → `unregister_hotkey` → `teletype_fn_tap_stop` → `pthread_join` on a worker asleep in its 3600 s `CFRunLoopRunInMode` timeout (`spindump` Event: hang, 11 s). Fix: the tap thread publishes `g_thread_alive` and broadcasts on exit, stop waits at most 1 s (`kStopTimeoutMs`), and a live Fn tap is kept instead of rebuilt on every permission-watcher retry. | desktop / fn_tap.m, mod_tap.m, dictation::register_hotkey | verified (spindump + gate cycles) | `learnings/2026-11-22-fn-tap-teardown-froze-the-main-thread.md` |
| L097 | **A Sentry panic hook replaces yours, so chain instead of re-registering — and mute the hook's own log lines.** `sentry::init` (with the `panic` feature) installs its hook; calling `std::panic::set_hook` after it silently discards the remote report, so `run()` calls `set_hook` once and ends with `previous_panic_hook(info)`. The hook then logged `PANIC: …`, `  at …` and `  thread: …` through `log_entry`, which the new error-log bridge turned into three separate issues for one crash; `telemetry::mute_error_events()` (breadcrumb only, no standalone event) fixes it, and only the SDK's own `panic:` issue remains. Also: a smoke test must go through the built binary's real `init` (a `capture_message` in a scratch bin proves nothing about the app), and a client that only starts at `run()` cannot report a panic before `before_send` consent is set — the consent flag starts `false` and is applied after the settings file loads. | desktop / telemetry / panic | verified | `learnings/2026-11-22-sentry-panic-hook-chaining.md` |
| L096 | **A frozen main thread is invisible to stack sampling, so the app now proves it is alive.** `main_thread_watchdog.rs` queues a no-op closure via `run_on_main_thread` every 5 s and waits 5 s for it; a miss is written straight to stderr as `teletype-watchdog: main thread unresponsive for <ms> ms` (never through `log_entry`, whose mutex the wedged main thread may hold), the recovery summary lands in the Developer tab. `scripts/check-main-thread-responsive.sh` (qa.sh stage 7, release.yml after the bundle build) launches the built bundle with a temp `HOME`, cycles `open -a Finder` / `open -a <bundle>`, and fails on that line, on app death, or on a stalled heartbeat; skips when it cannot observe, `--strict` makes a skip a failure. Gate cadence is sped up through `TELETYPE_MAIN_THREAD_PROBE_MS` / `_TIMEOUT_MS` / `_HEARTBEAT_PROBES`. Verified: PASS over 3 real cycles, FAIL when the main thread was blocked 8 s. A hang also persists one `hang-*.json` next to the panic reports (no log tail: the main thread may hold that mutex), so the next launch says "stopped responding for Ns" instead of the generic crash banner; the panic and hang stores share the 10-file cap. Gotcha: the single-instance plugin keys on the *compiled-in* identifier, so a launch while Teletype runs exits instantly | desktop / main thread / release gate | verified | `learnings/2026-11-22-main-thread-watchdog-gate.md` |
| L098 | **The pill's "click-through, no room for a button" comment is stale; the result-card plumbing already supports an interactive learned-word pill.** `overlay.rs::show_result`/`dismiss_result` already flip `set_ignore_cursor_events` and `resize_to` sizes the window from a frontend measurement; `set_pill_size` carries a card id that gates the pending show and late dismiss. `dictionary.rs::LearnedChange` already distinguishes added vs. updated, and `LearnedOffer.matches` accepts the `offer:<id>` sentinel for any offer. The learned word is saved but only appears as a tray Undo item and a main-window toast; the plan is `docs/learned-word-pill-plan.md`. | desktop/overlay, dictation edit-watch, ui/pill | verified (source read at HEAD 49ad13b) | `learnings/2026-11-23-learned-pill-overlay-plumbing-already-exists.md` |

| L099 | **Polish formatting is a code layer, not a prompt promise.** Small models ignore generic capitalization advice (L059) and card-locked cleanup prompts cannot be reprompted, so transforms/capitalization.rs and transforms/agreement.rs run at the engine exit for accepted Polish results: sentence-start capitals after .?!, ellipsis, newlines and quotes (protecting abbreviations/initials/decimals/domains), plus a closed set of unambiguous subject-verb fixes (she don't -> she doesn't, I has -> I have). The 2B/0.8B prompts now name tense/agreement with inline examples; fallback stays byte-for-byte. All bindings moved into one Shortcuts section inside Settings, with read-only links elsewhere. | polish / transforms / settings | candidate (unit + integration tests, no live model A/B yet) | learnings/2026-11-24-polish-formatting-is-a-code-layer.md |
| L100 | **A tray app that hides its window on close must handle `tauri::RunEvent::Reopen`, or the Dock icon does nothing.** `CloseRequested` on `main` is `prevent_close()` + `hide()`, so the app keeps running with no window; macOS reports the Dock-icon click as `Reopen`, and with no branch for it the click was dropped — the app looked hung ("never comes to the foreground") while being perfectly healthy. `single_instance` only fires on a *second launch*. Fix: `Reopen` unminimizes/shows/focuses `main` and, when `hotkey_liveness::hotkey_live(&configured_hotkey)` is `Some(false)`, calls `permission_watch::reregister_hotkey_now`, so returning to the app also repairs a hotkey the watcher rate-limits to one recovery per episode. Context: the reported pre-release (v0.2.21) also carries L095's main-thread freeze, whose fix is contained in `v0.2.22` only. | desktop / lib.rs windows + run hook | verified (code read, compiles, 649 lib tests; Dock click not exercised) | `learnings/2026-11-25-hidden-window-dock-click-did-nothing.md` |
| L102 | **To reach a Settings screen in the running app, finish onboarding in the settings file first, and prefer tests over screenshot automation.** Onboarding gates every screen behind `hasCompletedOnboarding`, which lives in `~/Library/Application Support/com.teletype.app/settings.json` (`{"hasCompletedOnboarding":true}`, then relaunch; serde defaults fill the rest, and `--e2e`-only `TELETYPE_E2E_CONFIG_DIR` does not apply to a normal run). Driving the window with `osascript … click at` / `keystroke` is not reliable on this host: another app's window takes focus between the `set frontmost` and the event, so clicks and keys land in the wrong app (one stray Escape became the Prompt Engineer hotkey). Verify UI state with a vitest render of the component and the `?demo` browser preview; treat a native-window screenshot as optional evidence, and say so when it was not taken. | verification / dev loop / GUI automation | verified (2026-12-25: app reached Settings, clicks misrouted) | — |
| L101 | **A contract-test row can go silently vacuous when the UI file it names moves.** `ipc_contract.rs` contract_03 skips a row whose TS file exists but does not declare the interface (`continue`), so repointing a row at the wrong file keeps the suite green while checking nothing. Repoint each row to the file that declares the type, replace rows whose type has no UI consumer left, and prove each touched row with one mutation. | tests / ipc_contract | verified (mutation run 2026-11-29) | `learnings/2026-11-29-guard-rows-can-go-vacuous-when-files-move.md` |

---

## 11. Open questions

Questions that affect future implementation.

| ID | Question | Why it matters | Owner | Status |
|---|---|---|---|---|
| Q001 | Is the uncommitted P0 batch (ServerProvider, OpenAiCompat, keyring, catalog) verified end-to-end, and should it be committed? | Blocks clean baseline for roadmap Sprint A; user flagged it "needs review/verification" | user + agent | resolved 2026-09-25: batch in `3fa2793`, P0 fixes on main in `9163631` + `e2a9ec9` (worktree commits `0e8b94e..1658caf` are NOT on main); baseline verified at `8765f05` (build clean, 246 tests pass) |
| Q002 | llama-server distribution: download on first local-model use vs optional installer? | Affects packaging and the 13 MB binary constraint | user | open (roadmap open decision #2) |
| Q003 | Default provider priority chain when Apple Intelligence and local server both exist (order + UI copy)? | Roadmap P1.4 / open decision #3 | user | open |
| Q004 | Windows: which seam lands first given "equal priority" (hotkey, injection, tray, mic)? | D005 says equal priority but no Windows plan exists yet | user | open |
| Q006 | "Detected <Lang>. Lock it?" chip after auto-detect (EW's LanguageChipView pattern)? | Follow-up to the 2026-09-25 language picker work; needs detected-language signal from ASR (P2-35) | user | open |
| Q005 | Repo hygiene: multiple root docs compete for "current plan" (`PROGRESS.md`, `checkpoint.md`, `teletype_complete_roadmap.md`, plus the local-only `roadmap.md`), and stray untracked files exist | Confusing for contributors and agents | user | **resolved 2026-11-25**: all scattered root docs consolidated into `ROADMAP.md`; `PROGRESS.md`, `checkpoint.md`, `teletype_complete_roadmap.md`, `mobile-app-plan.md`, `ponytail.md`, `agvity.md`, `humanqa.md`, `design-changes.md`, `voice-command-testing-library.md`, `windows-testing.md`, `BRIDGE-PROGRESS.md`, `polish-feature-update.md`, both style-reference files, and `bugs/` (20 files) deleted. The local-only `roadmap.md` is still gitignored and absent from a fresh clone |

Agents may answer an open question from reliable evidence.
When evidence is insufficient, ask the user rather than inventing an answer.

---

## 12. External sources

Track important external sources that shaped the project.

| Source | What we learned | Last checked | Notes |
|---|---|---|---|
| `github.com/karansinghgit/speaktype` (MIT) | Base patterns: audio, state machine, paste injection, hotkey, tray, model downloads | 2026-09-22 (via docs) | Attribution required; Phase 0 audit in `docs/architecture.md` |
| `github.com/saurabhav88/EnviousWispr` (macOS, GPLv3; **not** `enviouswispr/EnviousWispr`, which is where the 2026-09 clone came from) and `github.com/Envious-Labs-LLC/enviouswispr-windows` (Windows, pre-release) | Where EW is as of 2026-11-22: v2.6.1 shipped 2026-11-20 with EnviousMeet (Beta) meeting recorder, EG-1 in 3 MLX sizes, SQLite History catalog with playback/re-polish, Live Preview, remote-refreshed cloud model list. Windows app is .NET 10/WinUI 3, pre-release, Store-only, 377 production tests, measured 390/696/3,786 ms Parakeet CPU on 10/20/91.5 s fixtures. Their instruction: a reference claim is a prior, not Teletype evidence. **No code may be copied (GPLv3)**. Parity call and gap order: `docs/research/competitor-enviouswispr-teardown-2026-11-22.md` | 2026-11-22 | Repo owners moved: macOS under `saurabhav88`, Windows + Android under the Envious-Labs-LLC org |
| EnviousWispr source clone (persistent 2026-09-23 to 2026-11-22 at `enviouswispr/EnviousWispr`, gitignored; older temp path in `roadmap.md`) | EW feature map, EG-1/S1 delivery, paste cascade, VAD, splitter, keychain. **The `enviouswispr/enviouswispr-windows/` subfolder is the reference's real Windows port (23 documented phases with measured evidence)** and is the source for `docs/roadmap-windows.md` (thread-pinning, per-frame decode-loop hazard, Win32 single-item clipboard, UIPI/RDP, model residency, native-build requirement). Key files: `notes/spike-s1.md` (ASR latency by tier), `notes/load-bearing-constraints.md` (the two promises + threats), `notes/windows-native-stack.md` (M-series -> WinML/NPU mapping), `docs/plans/windows-master-plan.md` (24 phases), `docs/performance/windows-laptop-readiness.md` (measured budgets), `docs/phase-zero/porting-ledger.md` (retain/adapt/leave-behind). Spoken-lists implementation: prompt rules only, no deterministic pass. | 2026-09-26 | Reference only; a reference claim is a prior, not Teletype evidence |
| `https://models.enviouslabs.co/eg1/EG-1-MODEL-LICENSE.txt` | EG-1 usage/redistribution terms (entry removed from the catalog 2026-10-15, P3.9) | 2026-09-22 (HTTP 200 verified per roadmap) | Drove D001 |
| S1-mini download URL + SHA-256 (the EG-1 catalog entry and mirror were removed 2026-10-15, P3.9) | Catalog entry and checksum — now the Superwhisper Hugging Face repo | 2026-09-22 (verified live per roadmap); HF-primary re-verified 2026-10-15 | In `roadmap.md` and `catalog.rs` |
| `prompt.md` (original spec) | Product requirements, quality bar, privacy rules | 2026-09-22 | In-repo primary spec |
| LiveKit Agents UI (`github.com/livekit/components-js`, `packages/shadcn`, Apache-2.0) | Dot-matrix grid visualizer ported as the `dotGrid` pill style. Component is plain React+CSS (no WebGL); the LiveKit coupling is only `useMultibandTrackVolume`/`useAgent` wrappers, and the official `volumeBands` prop is the clean injection seam. Aura/Wave visualizers ARE WebGL shaders and are not cheap ports | 2026-09-26 | Vendored with attribution in `ui/src/pill.tsx` |
| `github.com/jaredpalmer/kev` (Apache-2.0) + `logicrw/awesome-jev-projects` + pinggy.io JEV-alternatives benchmark (2026-09-23) | Jev = TypeSafe's closed "System One" decision model: state + typed questions (Choice/Score/Noul) → probability per option in one parallel pass, no token generation, 50-100ms hosted. Open clones (Laya 421M BERT, Kev 0.8-27B Qwen+LoRA, SemIf frozen-logit wrapper, NanoJev 0.6B, jevlike trainer) reproduce the interface, NOT zero-shot accuracy: independent jabr 49-task benchmark = Jev 0.966 vs best-open 0.704. Kev-0.8B MLX on Apple Silicon: 47ms warm / 77ms fresh per multi-question request. Teletype fit: NOT a drop-in for polish (text generation, wrong job); plausible use = fast intent classifier (polish vs raw insertion), context-app detection, transform routing. Blocked on: Python sidecar vs Rust-only + llama-server D002 precedent, 13MB binary + no-bundled-weights constraint, zero-shot accuracy gap | 2026-09-26 | Research only, no code written; user asked "useful or not" before any implementation |
| `github.com/yijunyu/jev-rs` (Apache-2.0/MIT) + `jev-sdk` crate (docs.rs) | Rust-native Jev-class engine: reads next-token logprobs from any llama-server GGUF (Qwen3-4B: 75ms p50 warm, zero output tokens), wire-compatible `POST /v1/systemone`, `jev ask`/`serve`/`mcp`/`eval`/`calibrate`. Accuracy on dev_tasks: 0.71 overall (choice 0.92, noul 0.64, score 0.56) — same 0.70 open-class ceiling. Reuses the llama-server Teletype ALREADY bundles (D002 subprocess, no new runtime, no Python). `jev-sdk` = hosted-TypeSafe-only client (network, violates D003). Fit: strictly better than Python Kev for a future agent layer (same accuracy, Rust, no new sidecar), but still not useful for current deterministic pipeline | 2026-09-26 | Follow-up to Kev research; no code written |
| Root planning docs: `ROADMAP.md` (consolidated 2026-11-25 from `Teletype Agent Plan Beat Wispr Flow.md` + `Teletype Agent Plan NeuDecide Addendum.md` + `teletype_complete_roadmap.md` + `PROGRESS.md` + others) | Governing plan: gates 0–7, P0.1–P7.1, baseline-ways rule, never-break-delivery rule, NeuDecide hybrid decider shape (tool from audio, arguments from transcript, Apache-2.0), refactoring roadmap, long-term agent plan, bug-fix records (BUG-001–020), QA audits | 2026-11-25 | Plan of record (Decision D017); executes on `feat/beat-wispr`; state = that branch's `PROGRESS.md` (now §2 of `ROADMAP.md`) |
| `huggingface.co/AuroraAI-Research/AuroraASR-1M` (published 2026-10-18, Apache-2.0; 0 downloads at check) | Sub-1M (949,073-param) weight-shared Conformer-CTC dictation: 4 unique Conformer-lite blocks ×2 passes, d_model=128, 256-piece BPE, greedy CTC, no LM; trained on LibriSpeech-960h only, English-only, 16 kHz; **no punctuation/casing in output**. Self-reported WER (greedy): test-clean 11.43 / test-other 26.50 — within ~0.5 of Femto-ASR (2.39M, 10.95/25.36), far above Citrinet-256 (10M; 3.8/9.8), Moonshine Tiny (27M; 4.58 clean), Whisper tiny.en (39M; 5.6/14.6). Speed claims (unverified by us): RTF 0.0023 = 436× real-time on 1 CPU core; 3.81 MB FP32 / 1.06 MB INT8, claims near-lossless to INT8. Verdict 2026-10-21: admirable extreme-minimal model, but NOT a replacement for Parakeet TDT 0.6B v3 as our primary ASR — higher WER (parakeet class beats it by roughly 1/3 on clean and ~5× on test-other), no punctuation, read-speech-only training with no noise augmentation, no production track record. Plausible only as a cheap pre-screen/embedded path or an `evals/` baseline for tiny models | 2026-10-21 (HF API + model card; numbers self-reported) | Research only, no code written; user asked "is this a good ASR" before any implementation |

---

## 13. User decisions that should not be lost

Record explicit user decisions that are likely to matter later.

| Date | Decision | Context |
|---|---|---|
| 2026-09-22 | Personal open-source project, never commercial | Brain initialization |
| 2026-09-22 | `ROADMAP.md` is plan of record (consolidated 2026-11-25 from scattered root docs); the project brain is the source for verified decisions | Brain initialization; docs consolidation 2026-11-25 |
| 2026-09-22 | Windows is equal priority with macOS | Brain initialization |
| 2026-09-22 | Uncommitted P0 batch needs review/verification before commit | Brain initialization |
| 2026-09-22 | Approved three-part transform fix: provider rehydration at startup, surfacing the silent pipeline fallback, EW-derived generic prompt rules + builtin dictionary seed ("yes please") | Transform quality pass |
| 2026-09-22 | Spoken enumerations must render as points: "first, second, third" narration and colon-announced lists ("Bring the following ...: apple, grapes, banana and onion") each become `- ` bullet lines, matching the EW website "Spoken lists" demo | User request, dictation + screenshot |
| 2026-09-23 | List format fixed to match EW exactly: lead-in line ending `:`, one `- ` item per line, capitalized, trailing period (their runtime prompt examples; judge treats punctuation as an allowed variant). Inline one-line hyphen runs from EG-1 are a bug fixed deterministically, not left to the model. EW clone kept persistent at `enviouswispr/` and gitignored | User, after live dictation produced a one-line hyphen run |
| 2026-09-25 | Port EW's Transcription-tab settings in this order: (1) language auto-detect + full picker, (2) stop-on-silence VAD + pause-duration slider, (3) spoken emoji + spoken punctuation toggles, (4) engine picker cards + tabbed Settings (Transcription/AI Polish/General), (5) unload-model-after timer. Skip streaming ASR and live preview (P2) | User, after EW vs Teletype settings gap analysis |
| 2026-09-28 | QA audit: 19 verified bugs filed in `bugs/` (now consolidated in `ROADMAP.md` §11). Headline: a class of EW-parity features advertised in this brain / README had no engine path — items (3) and (5) of the EW settings port above (spoken emoji/punctuation toggles = BUG-002, unload-model-after timer = BUG-003) and the live autotext toggle (BUG-010) were advertised but absent or dead. Fixed 2026-09-28: BUG-001 (personalization mishearing judge + count-1 injection gate + in-place edit diff), BUG-004 (ITN second→2nd noun guard), BUG-005 (splitter partial-echo duplication), BUG-006 (AX allowlist URL bars/search fields), BUG-007 (select_model kill-before-spawn), BUG-008 (full whisper.cpp language table, UI label derived from list length), BUG-009+010 (dead toggles now live-apply on save), BUG-011 (interim preview in Hold mode), BUG-012 (personalization nav), BUG-019 (`contract_06` in ipc_contract.rs: every persisted setting must have a production caller). Remaining: BUG-002+003 build-or-remove (the honesty block — needs a product decision), BUG-013..018 deferred (task files in tasks/). Do not treat items (3)/(5) of the EW port as done until BUG-002/003 close. | QA audit, `bugs/` tickets (now `ROADMAP.md` §11), `tasks/` |
| 2026-09-25 | Language setting: `"auto"` now passes through to Whisper (auto-detect); Parakeet ignores the language arg in its wrapper. Settings picker is model-aware (Auto + the selected model's language list) | Item (1) of the EW settings port; `effective_language` in `dictation.rs`, `SettingsScreen.tsx`, `SpeechModelStatus.languages` |
| 2026-09-25 | Pill style picker with 4 choices: Teletype (default, original), Classic Capsule, Level Rail, Reading Well (ported from EW). `pill_style` setting (default `"default"`). Reading Well's live-preview well is chrome-only until streaming ASR (P2-29) | Item (pill port) of the EW settings port; `pill.tsx` (ClassicPill/LevelRailPill/ReadingWellPill + RainbowLips/RainbowMeter/RainbowHairline), `SettingsScreen.tsx`, `Settings.pill_style` in `commands.rs` |
| 2026-09-25 | VAD auto-stop: pure-Rust `silero-vad-pure` engine (no ONNX), stop policy in `teletype-core::vad` (fire only on silence after speech, default 800 ms, leading silence never stops). Settings `vad_auto_stop` (default off) + `vad_silence_ms` slider (300..2000). Active ONLY in hands-free hold mode (double-tap start): plain hold stops on key release and push-to-talk stops on the second tap, so both would preempt VAD. Capture thread feeds an `Arc<Mutex<Option<VadDetector>>>` slot via `Recording::start_with_vad`; on `UtteranceComplete` the slot is dropped (one-shot) and `Event::VadFired { session }` stops the take; session check is the second gate. VAD engine init failure falls back to manual stop. Latency gate: test asserts < 10 ms per 32 ms chunk (roadmap P2.2). **Sample-rate fix (2026-09-26):** the detector once hardcoded 16 kHz when converting silent chunks to wall-clock time, but the capture stream feeds the device's native rate (commonly 48 kHz on Mac), so an 800 ms pause took ~2.4 s of real silence to fire ("1+ second pause not working"). `VadDetector::set_sample_rate` + `Recording::start_with_vad_rate` now publish the device rate (stored before the first frame, no race) and the frame callback latches it; regression test `silence_timing_uses_actual_feed_rate_not_16k` | Item (2) of the EW settings port; `vad.rs` (`set_sample_rate`/`silence_elapsed`), `audio/mod.rs` (`start_with_vad_rate`, rate published pre-play), `dictation.rs` (`vad_enabled_for`/`start_with_vad`/`VadFired` + rate slot), `Settings.vad_auto_stop`/`vad_silence_ms` in `commands.rs`, `SettingsScreen.tsx` |
| 2026-09-26 | 5th pill style "Dot Matrix" (`dotGrid`): ported from LiveKit Agents UI `AgentAudioVisualizerGrid` (Apache-2.0, attribution + modified notice in `pill.tsx`). Vendored as inline-style React (no Tailwind/shadcn/livekit deps); LiveKit's FFT bands replaced by the scalar `pill-level` history (newest at right), agent states mapped warming→connecting (ring sweep), recording→speaking/listening (volume rows grow from middle row), processing→thinking (row scan). 24x3 strip inside the existing 520x84 window (no Rust resize); idle keeps the default bars. 100ms interval only runs while mounted. Verified by headless-Chrome screenshots of all three phases via a temporary `pill-preview.html` harness (deleted after) | User request after LiveKit Agents UI compatibility analysis; `pill.tsx` (DotGrid* block), `SettingsScreen.tsx` PILL_STYLES, `commands.rs` doc comment |
| 2026-09-26 | Windows CI gate = native `windows-latest` job (not macOS cross-compile), after the cross-compile gate failed on runners (ring/whisper.cpp C code needs a native MSVC toolchain). Removed W1's stub speech providers. | User chose "Native windows-latest job (Recommended)" via AskUserQuestion; D007 |
| 2026-09-28 | "yes please do both": ship the deterministic symbol-disambiguation rule (no settings switch) **and** add the Intel build job. The no-switch part departs from the earlier recommendation; D008 records why | After the QA audit showed "the payment period ends in March" typing `the payment. ends in March`; D008 |
| 2026-09-28 | Intel macOS: separate x86_64 build rather than universal, built but **not supported** and slower, non-blocking in CI so it can never gate an arm64 release; D009 | User asked for universal-or-separate, and whether a working Intel build is possible |
| 2026-09-28 | `TYPING_WPM` is 52, not 40. Dhakal et al. CHI '18 (168k volunteers, 136M keystrokes) gives 40 as a low bound. `words_per_minute`/`times_faster` became `Option`, clamped to `MAX_PLAUSIBLE_WPM = 300`, measured on a monotonic `Instant`, and the UI shows no rate when unmeasured | User: "check the 40 wpm baseline, from the internet and the ew folder"; `docs/research/speaking-speed-and-time-saved-claims.md` |
| 2026-09-28 | Clipboard: never `clear()`; unreadable clipboard left untouched; dictated text published as an extra `NSPasteboard` item so it is **added on top of** clipboard history. New setting `keepTextOnClipboard` (default on) beside the existing `restoreClipboard` | User: "add a setting; we don't wipe their files or images strictly; add on top of clipboard history" |
| 2026-09-28 | Clipboard: the **dictation** is pasteboard item 0 and the user's own items follow it. `NSPasteboard` pastes item 0, so appending the dictation last left the old clipboard at the front, which is "it keeps pasting the previous clipboard text". Each restore also re-adds the dictation, so the pasteboard grew by one item per dictation forever; items we add carry a `org.teletype.dictation` marker and are dropped from the next snapshot, with a 16-item cap | User report, called critical; `clipboard_safety.rs` (13 tests) — **order premise was wrong, corrected 2026-10-02: see G021** |
| 2026-09-28 | A built binary must be `mv`-ed into place, never `cp`-ed over the path an app executes. `cp` onto a running binary's inode leaves a file macOS kills with SIGKILL / "Code Signature Invalid", 0-byte log, surfaced to the user as "Polish skipped: no model loaded" | User report: EG-1 selected but never polishing; G014 |
| 2026-09-28 | Model bullets: leave the model's own formatting alone. `format_spoken_lists` only rewrites *spoken* markers, so EG-1's `- apple` stays lowercase. Open question raised with the user rather than decided: should the deterministic pass capitalise and punctuate a model's bullets | Asked directly, "go ahead with all of it", and recorded as an open question in `docs/manual-test-2026-09-28.md` section 8 rather than silently decided |
| 2026-09-28 | All work moved onto branch `qa-audit-fixes` (from `main` at `ab53b08`) as 9 reviewable commits, directory-at-a-time. Intermediate commits were not each independently CI-verified; only the slice tips for `teletype-core`, `teletype-desktop` and `teletype-inference` were | User: "go ahead with all of it", after being shown the 86-path uncommitted tree |
| 2026-09-28 | `.agents/` stays gitignored ("kept locally, not published"), so PROJECT_BRAIN.md and the learnings are local-only. Do not force-add them | `.gitignore:53`; the comment there is deliberate |
| 2026-09-26 | Create two platform roadmaps (Windows + macOS) in Project Brain, using the reference's `enviouswispr` folder (both the Windows port and the macOS app) as the source for learnings | User request; produced `docs/roadmap-windows.md` + `docs/roadmap-macos.md` |
| 2026-10-21 | Platform-aware speech defaults: `catalog::pick_engine` returns `parakeet-ultra-coreml` on Apple Silicon macOS >=14 (with the Fluid bridge built), `sherpa-parakeet-v3-int8` on Windows/Linux, `parakeet-tdt-v3` on Intel/older macOS; the UI "Recommended" badge and first-launch default must come from the same function AND only ever name a model the host can actually load and list | User: "run by default Parakeet Ultra... recommend Ultra for Mac and whichever is best for Windows"; audits found badge/list divergence (`commands/models.rs:703` vs filter `:709`) |
| 2026-10-22 | Keep a standing ASR/audio eval register at `.agents/brain/asrs.md`; keep Needle 3 in it for evaluation even though its catalog row was removed (keep NeuDecide, remove needle3). Run evaluations on a regular cadence; after each round the measured top 3 per host class become the recommended models and Teletype's ranking follows the results. A recommendation requires a measured run, a loadable catalog row, and a confirmed weights license | User: "keep needle3 in brain for evaluations, we will keep evaluating a lot of asrs and audio models on a regular basis... once we do the runs, we will use that to improve the model ranking on teletype and accordingly the top 3 will be recommended"; `.agents/brain/asrs.md` |

---

## 14. Brain maintenance notes

### Freshness contract (2026-11-19)

The brain must describe the checkout it sits in, not a historical snapshot.

- The `<!-- brain-freshness: version=… head=… updated=… -->` marker near the top
  is the machine-readable "last verified" point. Update it whenever the release
  line, HEAD, or verified facts change.
- Run `bash scripts/check-brain-freshness.sh` before starting meaningful work
  and again before reporting done. It is read-only and always exits 0: it
  reports marker/tag drift, duplicate decision IDs, and untracked brain files.
- A tracked `post-commit` hook (`.githooks/post-commit`, enabled via
  `core.hooksPath = .githooks`) prints a **non-blocking** reminder when a commit
  changes code but not `.agents/brain/`. The reminder is a prompt to decide,
  not an automatic edit.
- If a task changed no durable knowledge, say so explicitly in the final report
  ("no brain change needed"). Do not manufacture entries, and do not leave a
  known-stale section standing because it was not in the diff.
- Recorded IDs are unique: D001–D043 plus D044 (Notetaker), D045 (fetched
  model weights), D046–D060 (Sentry, no-unload rule, the Pro tier and the
  Rewriter tone; D054 is the Polish and Settings consolidation, D055 the Pro
  tier, D060 the Rewriter tone. D044 is not a polish decision, whatever older
  briefs say), D061 (App Store record) and D062 (local MCP server).
  A duplicate ID or a
  reference to a decision that does not match its block is a defect to fix on
  sight (see the D011/D016/D017/D020 corrections made 2026-11-19).

### When an agent should update this file

Update when:
- durable project context is learned
- architecture changes
- a decision is made
- a constraint is discovered
- a recurring gotcha is confirmed
- an existing entry becomes stale

### When not to update

Do not add:
- temporary thoughts
- ordinary implementation details
- one-off debugging noise
- guesses
- secrets
- duplicated information

---

| 2026-11-01 | `ali-agent-health` audit (6 checks) + `to-tickets` for the Beat-Wispr plan: registry 8/8 ACTIVE; all learning files status-tailed; fixed duplicate section number (`## 10. QA audit` → unnumbered); fixed stale `typing_windows.rs` path (now `typing/` since `8f86c5c`); added current-work topology (3-branch + plan authority), Decisions **D016** (EG-1 removal, `1ebd339`) and **D017** (commit-while-you-go streaming, `fcae04b`, plan of record) — IDs corrected 2026-11-19 against the actual decision blocks; learning **L032** (QA battery practice), planning-docs source row; added ADR-013/ADR-014 files (local-only — see drift notes). Left for Ali: (a) brain is mostly gitignored (`.gitignore: .agents/*`) and the two tracked lineages (main `caa90f4`, refactor `ae98488`) will conflict on merge — prefer the refactor lineage and salvage from there; (b) ADR-013/014 and most learnings are untracked locally — track or resign if they must survive between checkouts; (c) an older, uncommitted brain revision (v0.2.5-era: "State here?" 31-item list, QA-battery bug list) existed in a prior working tree and was never committed anywhere in git — durable items from it have been re-verified and re-recorded above (L023); the rest is treated as lost. |
| 2026-11-25 | Docs consolidation: 37 scattered root-level files (roadmaps, plans, audits, bug records, style refs) merged into `ROADMAP.md` and deleted. Brain updated: freshness marker → `8746c1c`; §5 repo map root-docs row → `ROADMAP.md`; §11 Q005 → resolved; §12 planning-docs source row → `ROADMAP.md`; §13 plan-of-record row → `ROADMAP.md`; §13 QA-audit row → `ROADMAP.md` §11; §14 decision-ID range → D001–D052. References in `README.md`, `PRODUCT.md`, `plans/README.md`, `.agents/agents/teletype-product-manager.md`, and 4 `tasks/` files updated to point at `ROADMAP.md`. Untracked learning `2026-11-25-hidden-window-dock-click-did-nothing.md` (L100) still needs to be committed or resigned. |
| 2026-11-26 | Plans 001–021 all DONE (17 commits on main @ `11a2dc7`). Cherry-picked batch 1 (001–007) from `advisor/*` branches. Batch 3 (014–018): engine pins in notices + pin check (11 checks), updater aligned to 2.13.3 + plugin version check, `@tauri-apps/cli` exact-pinned, `eprintln!` → `tracing` in audio callbacks. Batch 4 (019–021): FTS5 history search (use `bundled` not `bundled-full` — the latter breaks FTS5 DDL), last-dictation timing panel in Developer tab, Windows `DeliveryIo` seam (enigo + arboard; cross-compile unverified). Freshness marker → `11a2dc7`. |
| 2026-11-27 | Full health review after critical-fix work: current branch is `main` @ `08fb3dd` (ahead of origin by one commit), one primary checkout plus 11 additional local worktrees; generated agent adapters 24/24 current; decision IDs unique through D053. Added D053: recorded delivery target must be revalidated at the injection seam. Per-entry history removal now awaits durable SQLite acknowledgment before memory/recording cleanup. Updated L038/L087 with regression evidence; nine existing candidate learnings remain candidates because their stated live/human promotion evidence is outstanding. |
| 2026-11-29 | P3-3 to P3-5 of the Polish and Settings consolidation: added **D054**, learning **L101**; freshness marker → `v0.3.0` / `c92da8b`; status update, current-work topology (2026-11-29) and §5 repo map (Polish tabs, Settings tabs, settings visibility registry) refreshed; §14 decision-ID range → D001–D054. |
| 2026-12-25 | Version 0.4.0; added **D061** (App Store Connect record allowed by owner instruction, amending D055 item 6; bundle ID `com.teletype.app` = `T7U7UXC2G4`, app record created (App Store Connect ID `6852103025`, name `Teletype - app`, platform `IOS`, universal bundle ID)) and **D062** (new `crates/teletype-mcp` read-only MCP server). §5 repo map: workspace member count corrected to 13 and the MCP crate row added. App record created: `6852103025` (`Teletype - app`, platform `IOS`, universal bundle ID). Remaining App Store work and two submission blockers (sandbox; guideline 3.1.1 vs web billing) in `docs/plans/2026-12-25-appstore-record.md`. |

## 15. Future company brain hook

This project intentionally keeps company-wide knowledge separate.

Future configuration may reference a shared company brain here:

```yaml
company_brain:
  enabled: false
  location: ""
  version: ""
```

When enabled:
- project knowledge remains authoritative for project-specific facts
- company knowledge provides shared guidance and reusable patterns
- conflicts must be surfaced, not silently merged
- company knowledge must not require changing this file's schema

## 16. Session preferences

- **Auto-compaction threshold: 10% minimum** (2026-09-26). Do not let context
  auto-compact below 10% remaining. If context is getting tight, compact
  proactively at ~20% remaining, not at the last moment. This prevents
  mid-task compaction that loses working state.

## 17. Project skills (.agents/skills/)

The eight Teletype team roles are generated into this directory from
`.agents/agents/*.md`; invocation and drift checks are in
`.agents/agents/REGISTRY.md`. The `/ali-*` entries below are historical
pointers, not committed files (see AGENTS.md):

| Skill | Trigger | Purpose |
|---|---|---|
| `ali-pi-team` | `/ali-pi-team` | The build team: decompose a task, delegate MECH units to pi (background), do QUICK units inline, verify before done. |
| `ali-verify-pi-work` | `/ali-verify-pi-work` | Verify a pi "done" claim: re-run its commands, read the real diff, check for crash artifacts. Never trust a pi report alone. |
| `ali-app-dev-loop` | `/ali-app-dev-loop` | Start/restart the Tauri dev app correctly (vite 1420 + binary + llama-server re-sign L006) and confirm the window serves. |
| `ali-agent-health` | `/ali-agent-health` | Validate the agent system + brain for drift: registry/reality mismatch, dead brain references, stale decisions, orphaned or overlapping specialists. A report, not a fixer. |
| `ali-evolve-agents` | `/ali-evolve-agents` | After meaningful work, decide whether the brain, a specialist, or the team needs an evidence-based update. Promote a learning to a gotcha/rule when it recurs; add a specialist only for a genuinely new recurring domain. |

**Convention:** the `/ali-*` skills above are historical, not loadable in this repo.
Route real work through the roles in `.agents/agents/REGISTRY.md`: hand a multi-part
build to `teletype-engineering-manager` and verify with `teletype-qa-engineer`.
Run the checks in `.agents/workflows/task-classification.md` by hand after meaningful
work.

---

## QA audit (2026-09-27; historical section — see learning L023 for the current battery practice)

108 prioritized findings with file:line evidence: `docs/qa-audit-2026-09-27.md`.
Read that before planning work; this section records only what is not obvious
from it.

**The three that matter most are not subtle.** Every dictated price is
corrupted (`itn::normalize("it will cost fifty dollars")` returns
`"it will cost$50"`), saying the word "period" or "comma" or "star" in a
sentence types a symbol instead, and `insights::compute` on a full 1000-entry
history takes **64 s** while holding the mutex that the dictation worker needs
before it injects. All three were invisible to 446 unit tests and to `tsc`
because each corrupts text in a way that keeps the words present.

**Smoke test convention.** `crates/teletype-core/tests/journey_smoke.rs`
(54 journey tests + 4 `#[ignore]`d defect repros), `text_integrity.rs`
(11 regression pins + 6 `#[ignore]`d acceptance tests), `ipc_contract.rs`
(5), and `crates/teletype-desktop/tests/edit_watch_index.rs` (4). 519 pass.

**Two test shapes, and the choice matters.**
- A test that pins today's *wrong* output is a ratchet: green, and it fails the
  day someone fixes the bug, which is the signal to promote the case. Use it
  when the tree is known-dirty and you need CI green without losing the signal.
- A test that pins the *invariant* belongs `#[ignore]`d with a `BUG-nn` reason,
  so it is the acceptance test for the fix and cannot be quietly rewritten to
  match a bug.
Never write a passing test that asserts a defect is correct. That makes the
defect a specification.

**`ipc_contract.rs` reads both sides of the wire** because `tsc` cannot: a
camelCase/serde regression of the kind that broke four shipped features merged
green. It parses `invoke()` call sites out of `ui/src`, `#[tauri::command]` out
of the backend, `generate_handler!` out of `lib.rs`, and Rust struct fields out
of source, then diffs them. Verified by injecting a casing bug and confirming
the test caught it.

**CI was not running any of this.** `ci.yml` used `cargo test -p
teletype-core --lib`, and `--lib` skips `tests/`, so all 71 integration tests
ran only locally. Now whole-crate, plus `cargo fmt --check` and `cargo clippy`,
plus a non-blocking job that reports whether the confirmed defects still
reproduce. "445 tests pass" in section 1 was a local number, not a CI fact.

**Fixed on 2026-09-28** (see the Fix log at the end of the audit doc): all
six ITN text-corruption bugs, the personalization-loop panic, the
off-topic-model-output hole in the validator, the serde-default upgrade data
loss, the cross-host API key leak, the 64 s Insights lock, the Windows build
break, and the two dead diagnostic flags. 519 tests pass, 3 ignored defects
remain (System AutoText, the Insights headline, and the weekday-label
disagreement).

**The mocks lie too.** Four existing tests had mocks whose output was not a
rewrite, so when the new `Failure::OffTopic` check landed they failed, and the
tempting move would have been to loosen the check. In every case the mock was
wrong. `EchoLlm` interleaved style instructions into the sentence;
`StreamingMock` returned the bare string "Hello" for a seven-word sentence;
`ScriptedLlm` returned a fixed line. Lesson for this codebase: when a new
validation rule rejects a test, first ask whether the *mock* or the *rule* is
wrong, and prefer capturing the real artifact (the prompt) over inferring it
from `final_text`.

**Round 2, 2026-09-28.** Clipboard: new `ClipboardGuard` trait in core plus an
`NSPasteboard` implementation in `teletype-desktop/src/clipboard.rs` that
round-trips every representation; `clipboard.clear()` is never called again; the
dictation is added as an extra pasteboard item so it lands in the system
clipboard history; new `keepTextOnClipboard` setting. Speaking rate:
`DictationEntry.duration_ms` measured on a monotonic `Instant`; `TYPING_WPM` is
now 52 (Dhakal et al. CHI '18, 168k volunteers), not the 40 lower bound;
`words_per_minute` is `Option` and clamped to 300; time saved is monotone by
construction. Research in `docs/research/speaking-speed-and-time-saved-claims.md`.

**Jev / Kev evaluated 2026-09-28** (`docs/research/jev-kev-for-symbol-disambiguation.md`).
The user is right that a discriminative decision model is the right shape:
Jev (Typesafe) and Kev (jaredpalmer/kev, Apache-2.0, 7.4k stars) take text
plus questions with answer options and return *calibrated probabilities*, never
generating text. Kev-0.8B is 149 ms on an M5 (28 ms cached), which fits the
1.65 s p50 dictation. But Kev's runtime is **Python + torch/MLX**, and its
models are Qwen3.5/3.8 with Gated DeltaNet layers, for which no llama.cpp path
exists yet. Shipping it would add a Python runtime, contradicting D002 (never
link a second ggml) and D003 (no cloud, no Python). Take the architecture, not
the runtime: put the rule behind a `SymbolDisambiguator` trait returning a
confidence, collect labelled overrides, and revisit when a GGUF path appears.

**macOS floor is 15.0 and Intel is effectively out.** `CMAKE_OSX_DEPLOYMENT_TARGET`
and `RUSTFLAGS` are both 15.0 because ggml-metal's device checks use
`@available(macOS 15.0)` and clang dangles the symbol below that. macOS 15 does
still run on 2018-2020 Intel Macs (macOS 26 is the one that drops them), so a
universal build is technically possible, but Intel has no Neural Engine so
Parakeet is unavailable there and the dictation engine would be a different
one. The README claimed "macOS 14+ (Apple Silicon or Intel) - fully supported",
which was false on both counts; corrected to macOS 15 / Apple Silicon.

**System AutoText is 5 words, not 79 entries.** Only `comma`, `period`, `quote`,
`star`, `plus` (arguably `colon`, `minus`) collide with prose; the other 20
single-word entries are not things people say. Do not "fix" this with an LLM
call: the polish gate returns `short_clean` for every breaking sentence, so a
model-based fix is a new 500 ms-3 s call on the fastest path. A deterministic
rule (expand a single ambiguous word only when the utterance is 1-2 words, or a
naming cue is within two words before it, or it starts/ends the utterance) was
prototyped at 13/13. `use` must never be a naming cue.

**The pattern worth naming.** A dozen of these findings are a guard that exists,
is documented, and does not evaluate the condition it was written for: six ITN
passes match a leading `\s` and drop it; the validator's `Failure` taxonomy has
no variant for off-topic output; section 6 of this brain documents serde
defaults that five structs do not have; `transform_skipped_no_model` is
documented as "the UI must surface this" and cannot be true on its own path;
`Insights::polish_status`, documented as the polish-state message, is
hardcoded to `None`. **A guard that cannot be observed failing is not a
guard.** When reviewing, do not accept a doc comment as evidence, and trace the
value that actually reaches each check.

**Verified clean, do not re-audit.** UTF-16 splicing in `ax_text.rs` is
surrogate-safe and clamped; `selected_range` cannot underflow;
`resample_to_target` is safe at every device rate; VAD chunking cannot panic or
drop samples; the cpal downmix cannot divide by zero; mutex poisoning is
handled uniformly via `into_inner`; SHA-256 verification works on every path
that has a hash and an empty-string hash does not pass vacuously; the local
llama-server is confined to loopback with `--api-key` on every request and the
model path passed as a separate `.arg()`; the EG-1 license gate is
backend-enforced; the child-process pipe deadlock does not exist (stdout is
`/dev/null`, stderr is a file); the Windows release job does a real
`cargo tauri build`; there is no ReDoS (search boxes are literal `includes`) and
no path traversal in the archive; D006's pack-privacy contract holds; the
recovery spool is correctly bounded and `recover_last_dictation` does not
inject.

**Not bugs, verified.** `correct_with_dictionary` turning "ten" into "10" is ITN
working. `AutoTextScope::Application` matching is correct.
`validate_snippet("")` returning `Ok` is deliberate. `get_insights` with no
`range` argument correctly yields `None` for the `Option`.

**Brain action item.** Gotcha G003 says to keep `(3+days)%7` in
`stats.rs`/`insights.rs`, but only `insights.rs` was fixed and
`stats.rs:57` still has `(4 + days) % 7`, so the gotcha reads as satisfied when
it is not. Same shape as L003, inverted. `stats::dashboard` has no production
caller today, so it is latent. **Left unfixed**: it is outside the two items the
user approved, and there is no user-visible impact while the function has no
caller. It has a `BUG-21` acceptance test in `stats.rs` that fails with
`left: "Tue 21 Sep", right: "Mon 21 Sep"`, plus a `regression_*` pin.

What made this survive a re-read is worth keeping: the old test's comment said
"2026-09-21 is a Tuesday", and 2026-09-21 is a **Monday**. The test agreed with
the bug, so it passed. A test that documents the bug's own false premise is
worse than no test.

**Round 3 (2026-09-28), the two user decisions.** BUG-12 (System AutoText
rewriting ordinary English) is **fixed**, so its `regression_*` pin was deleted
and its `#[ignore]` promoted to green, per the convention above. That leaves
`stats.rs`'s weekday labels as the only known-live defect with an executable
reproduction. 557 tests pass, 2 ignored.

**Verified test state, 2026-09-28 (re-run, not assumed).** `cargo test
--workspace` on `qa-audit-fixes`: **578 passed, 0 failed, 1 ignored** (verified
6× — the count grew +21 from the 557 above as tests landed across rounds).
The single ignored test is `itn_parity.rs:41` (`itn_parity_fixtures`,
"phase-2: 405/2416 rows failing… TODO remove when phase-2b lands") — it is the
suite's only slow part (~42 s/run). BUG-21 (stats weekday) is **fixed**
(`stats.rs:224` "BUG-21, fixed"; `day_labels_use_the_real_weekday` runs green),
so its repro is no longer ignored. Clippy is now **0 real lints** — the "74
pre-existing warnings" noted below is stale; the only 10 `warning:` lines are
macOS clang linker noise (`-framework Cocoa unused`), not code. `tsc --noEmit`
clean. One caveat: a `teletype_desktop_lib` test failed transiently in 2 early
runs (2 failed, then 1 failed) and never reproduced across 6 clean runs — a
**flaky desktop test**, name not captured; watch it, not currently blocking.

**The rule needed three fixes the prototype did not have**, all found by
running it against the real `DEFS` table rather than against the 13 hand-written
cases: the ambiguous set is **not** derivable from "is this a common English
word" (that puts `at sign` and `new line` in the same class when they are
opposites, and `at sign` is required for "email at sign example dot com"); a
rejected two-word phrase used to leave its own one-word prefix expanded
(`two + sign two = four`); and `INSERTION_MARKERS` starting with `in`/`on`/
`after` made ordinary continuations count as requests, which brought the
original bug straight back. Recorded because the tempting version of this rule
is the one that does not work. See D008 and G012.

**`ci.yml`'s clippy step cannot fail.** It runs
`cargo clippy --workspace --all-targets` with no `-D warnings`, and the tree
carried 74 pre-existing warnings at the time, so the step is informational. A
warning I
introduced this round (four `unsafe_op_in_unsafe_fn` hits in `clipboard.rs`) was
not caught by it and had to be found by reading a cross-compile log. **Updated
2026-09-28:** the tree is now at **0 real clippy lints** (the 74 were cleared in
later rounds), so the step *could* now be tightened to `-D warnings` with no
pre-existing debt to clear first — that is still its own task, but the blocker
is gone. The only 10 `warning:` lines are macOS clang linker noise, not lints.

**`binaries/llama-server` is tracked and the working tree now holds a real
14.6 MB arm64 binary, because running `scripts/build-llama-server.sh` is what
a local dev loop requires.** `.gitignore` ignores `binaries/*` but then
un-ignores `binaries/llama-server`, which is exactly the file the build
replaces, so the real binary is committable. The 74-byte placeholder is what is
committed on purpose (`tauri.conf.json` maps that path, and the Windows job
fails the build if the placeholder is still under 1 MB). **Do not stage the
built binary.** The clean fix is to commit the placeholder under a different
name and let the script write the real one, which needs the Windows fail-check
changed to "missing or real" as well; not done here because it is a design
change, not a bug fix.
