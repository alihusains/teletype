---
id: L-2026-12-27-tauri-remote-origin-ipc-and-paywall-height
title: Tauri blocks app commands from a localhost page, and a 0 px mount hides the RevenueCat checkout
date: 2026-12-27
agent: Buffy (Freebuff)
area: macos-desktop / billing
status: verified
evidence: app screenshots, Tauri 2.12.0 source, bare WKWebView probe, notarized build
---

## Problem

Two separate failures, one after the other, in the same purchase flow.

1. Onboarding stopped at "Loading permissions…" and never moved.
2. The Teletype Pro button showed "Opening…" forever and no checkout appeared.

## Symptom 1: "get_permissions not allowed. Plugin not found"

After the UI moved to `http://localhost:43117` (needed so Stripe draws its card
form in live mode, see the 2026-12-26 learning), every `invoke()` from the page
was rejected. The UI catches the rejection with `console.error`, so the screen
just waited.

## Root cause 1

Tauri classifies an `http://` page as a **remote** origin. In
`tauri-2.12.0/src/webview/mod.rs` the dispatcher says:

> Check ACL on plugin commands, when the app defined its ACL manifest, or when
> the request comes from a non-local (remote) origin. This ensures remote
> content can never reach custom commands unless an explicit `remote`
> capability has been configured for them.

So a `remote` entry in the capability is necessary but **not sufficient**: the
app must also have an ACL manifest that grants each command. Without one,
`resolve_access` finds no entry and answers
`"<command> not allowed. Plugin not found"`.

## Fix 1

- `scripts/gen-app-permissions.py` reads `generate_handler![...]` in
  `crates/teletype-desktop/src/lib.rs` and writes
  `crates/teletype-desktop/permissions/teletype-ipc.toml` — one permission
  whose `commands.allow` lists all 167 registered commands.
- `capabilities/default.json` lists `"teletype-ipc"` first.

`--check` mode makes drift detectable. Re-run after adding or removing a
command. The failure is silent, so this is worth remembering.

## Symptom 2: markup present, nothing on screen

The debug build's page reported:

```
len=30154 w=882 h=320 ov=hidden | kid=DIV shadow=false kh=0 kdisp=flex
```

30 KB of RevenueCat markup inside our mount element, and the child flex box was
**0 px tall**. The button stayed on "Opening…" because `purchase()` only
resolves after payment.

## Root cause 2

RevenueCat's checkout layout is `height: 100%` of the element passed as
`htmlTarget`. The element had `hidden={busy === null}` plus no height, so the
card had nothing to fill.

## Fix 2

`ui/src/settings/ProSection.tsx` now gives the mount
`height: min(620px, 70vh)` while a purchase runs, awaits two animation frames
so the box has a size before `buy()` runs, and scrolls it into view.

## Verification

- Bare WKWebView probe (`/tmp/rcprobe`) at 620 px height: the form draws —
  "Subscribe to Teletype Pro Yearly / USD 23.99 / Pay now", 7 Stripe iframes.
- Same probe with `min-height: 200px` and no explicit height: child box 0 px,
  nothing visible.
- Installed 0.4.0 rebuild: Home screen shows live status from IPC
  ("Parakeet Ultra", "Checked 1s ago"), so commands are allowed again.
- `npm test`: 781 pass. `tsc --noEmit` clean. DMG notarized, stapled,
  `spctl` = `source=Notarized Developer ID`.

## Not verified

A real card payment, and a click on a plan in the installed app (my synthetic
clicks do not reach the webview).

## Reusable lesson

When a Tauri window loads from `http://`, treat it as remote content: grant the
app commands explicitly, and expect IPC failures to be silent. When a third
party renders into a container you own, give it a real size before you call it;
`display:none`/0 px containers produce "it did nothing" with no error.
