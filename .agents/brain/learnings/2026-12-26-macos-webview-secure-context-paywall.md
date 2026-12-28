# A loadable paywall is not a payable one: WebKit secure context

- **ID:** L-2026-12-26-tauri-secure-context
- **Date:** 2026-12-26
- **Agent:** Buffy (Freebuff)
- **Area:** `crates/teletype-desktop` (window origin), `ui/src/lib/revenuecat.ts`
- **Status:** verified (measured in a real WKWebView and in Chrome)

## Problem

The RevenueCat paywall opened inside the Mac app but showed no card fields, so
no purchase could be completed.

## Symptoms

Clicking a plan card ran the SDK, the sheet mounted, and then nothing that could
be paid with appeared. Nothing in the app's own code raised an error.

## Investigation

1. Chrome, same SDK build, same key, same offering: the paywall drew Stripe
   payment fields. So the code path and the RevenueCat project were fine.
2. A WKWebView probe (Swift, `WKWebView` + `evaluateJavaScript`) loaded the same
   page over `http://localhost`: `isSecureContext: true`, seven Stripe iframes,
   30 KB of checkout markup.
3. The same probe over a plain http origin: the page did not load at all
   (`origin: null`), which is App Transport Security, a different gate.
4. The app's window loaded `tauri://localhost`. Published measurements for
   Tauri on macOS report `isSecureContext === false` for that scheme.

## Root cause

Stripe runs in live mode here (`pk_live_...`). Live mode refuses to draw the
card form outside a secure context, and macOS WebKit does not treat the
`tauri://` custom scheme as one. The gap is invisible in `tauri dev`, where the
window loads the dev server on `http://localhost:1420`, which *is* secure.

## Fix

Serve the bundled UI from `http://localhost:43117` with
`tauri-plugin-localhost`, and point both windows at it. The port must match in
three places: `LOCAL_UI_PORT` in `lib.rs`, `app.windows[*].url` in
`tauri.conf.json`, and `remote.urls` in `capabilities/default.json` (without the
last one the webview loads but every IPC call is denied).

## Verification

- Probe: `isSecureContext` true, Stripe frames present over `localhost`.
- Built app: `http://localhost:43117/index.html` and `/pill.html` answer 200;
  no IPC denial in the unified log.

## Reusable lesson

A third-party checkout that "does not render" inside a desktop webview is often
an origin problem, not a code problem. Test the same page in a normal browser
first: if it works there, the webview's origin is the suspect. Check
`isSecureContext`, not just that the page loaded.
