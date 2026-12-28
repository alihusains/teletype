//! macOS platform implementation.
//!
//! Uses NSWorkspace for frontmost-app detection and TCC checks for
//! permissions. The objc2 calls are minimal and wrapped in `unsafe` blocks
//! with documentation.

use teletype_core::{
    context::{self, ApplicationContext},
    platform::{
        InjectionOutcome, PasteShortcut, Permission, PermissionKind, PermissionState, Platform,
    },
};

pub struct MacosPlatform;

impl Platform for MacosPlatform {
    fn active_application(&self) -> Option<ApplicationContext> {
        // SAFETY: frontmost_app only reads Obj-C objects via msg_send!
        // and returns owned Rust types.
        unsafe { frontmost_app() }
    }

    fn permissions(&self) -> Vec<Permission> {
        // SAFETY: microphone_status is wrapped in catch_unwind so an
        // unrecognized-selector NSException becomes NotDetermined, not an abort.
        let mic = std::panic::catch_unwind(microphone_status).unwrap_or(PermissionState::Denied);
        // accessibility_trusted does a CGEvent tap round-trip; on a busy
        // first launch it can stall, which used to hang get_permissions and
        // leave the onboarding screen blank. Run it off the main thread and
        // give it a hard time limit, so the command always answers.
        let accessibility = accessibility_trusted_bounded();
        vec![
            Permission {
                kind: PermissionKind::Microphone,
                state: mic,
            },
            Permission {
                kind: PermissionKind::Accessibility,
                // macOS exposes no way to tell "never asked" from "refused" for
                // accessibility — there is no record-permission-style enum. So
                // this reports the two states it can actually observe instead
                // of inventing a third the UI would then branch on wrongly.
                state: if accessibility {
                    PermissionState::Granted
                } else {
                    PermissionState::Denied
                },
            },
        ]
    }

    fn request_permission(&self, kind: PermissionKind) {
        match kind {
            PermissionKind::Microphone => {
                // Trigger the system TCC prompt via a C trampoline that calls
                // `[AVAudioApplication requestRecordPermissionWithCompletionHandler:]`.
                // This is what registers Teletype in System Settings > Privacy >
                // Microphone. The C side owns the Obj-C block, which is awkward
                // to construct from pure Rust/objc2 0.6.
                tracing::info!("request_permission: microphone — calling TCC prompt");
                extern "C" {
                    fn teletype_request_mic_permission();
                }
                // SAFETY: pure C function that triggers the OS TCC prompt; no
                // shared mutable state, no lifetime invariants.
                unsafe { teletype_request_mic_permission() }
                tracing::info!("request_permission: microphone — TCC prompt call returned");
            }
            PermissionKind::Accessibility => {
                if !accessibility_trusted() {
                    extern "C" {
                        fn teletype_request_accessibility_permission();
                    }
                    // SAFETY: pure C function that shows the OS accessibility
                    // prompt; no shared mutable state, no lifetime invariants.
                    unsafe { teletype_request_accessibility_permission() }
                }
            }
        }
    }

    fn permission_settings_url(&self, kind: PermissionKind) -> Option<String> {
        Some(match kind {
            PermissionKind::Microphone => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone".into()
            }
            PermissionKind::Accessibility => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
                    .into()
            }
        })
    }

    fn default_hotkey(&self) -> String {
        "Cmd+Shift+Space".into()
    }

    fn paste_shortcut(&self) -> Option<PasteShortcut> {
        Some(PasteShortcut::CommandV)
    }

    fn setup_notes(&self) -> Vec<String> {
        vec![
            "Grant Microphone access in System Settings → Privacy & Security → Microphone.".into(),
            "Grant Accessibility access in System Settings → Privacy & Security → Accessibility."
                .into(),
        ]
    }

    fn insert_text(&self, text: &str) -> InjectionOutcome {
        // Tier 1: write straight into the focused field through the
        // Accessibility API, verified by read-back. No clipboard round trip and
        // no settle sleeps. Falls through to the clipboard when AX refuses or
        // the write cannot be confirmed.
        crate::ax_text::insert_text(text)
    }

    fn focused_text(&self) -> Option<String> {
        crate::ax_text::focused_value()
    }

    fn accessibility_trusted(&self) -> bool {
        // The same two-layer check the permissions path uses: the functional
        // AXUIElement probe first, then the TCC database lookup for ad-hoc
        // signed dev builds. Called live on every delivery, so it must stay
        // cheap: both are C calls with no allocation.
        accessibility_trusted()
    }

    fn active_pid(&self) -> Option<u32> {
        // SAFETY: as in `frontmost_app`: documented NSWorkspace /
        // NSRunningApplication selectors on objects we own.
        unsafe {
            use objc2::{msg_send, rc::Retained, runtime::AnyObject};
            let workspace: Retained<AnyObject> =
                msg_send![objc2::class!(NSWorkspace), sharedWorkspace];
            let frontmost: Option<Retained<AnyObject>> =
                msg_send![&*workspace, frontmostApplication];
            let app = frontmost?;
            let pid: i32 = msg_send![&*app, processIdentifier];
            if pid <= 0 {
                return None;
            }
            Some(pid as u32)
        }
    }

    fn activate_pid(&self, pid: u32) -> bool {
        // SAFETY: `runningApplicationWithProcessIdentifier:` returns a live
        // NSRunningApplication or nil; `activateWithOptions:` 1 raises all of
        // the app's windows. Both are documented selectors.
        unsafe {
            use objc2::{msg_send, rc::Retained, runtime::AnyObject};
            let app: Option<Retained<AnyObject>> = msg_send![
                objc2::class!(NSRunningApplication),
                runningApplicationWithProcessIdentifier: pid as i32
            ];
            let Some(app) = app else {
                return false;
            };
            // Liveness check only: a dead pid yields nil above, and an app
            // without a bundle id is not something to raise. The real
            // recycled-pid guard is the caller's re-verification that the
            // frontmost bundle still matches the recorded one afterwards.
            let bundle: Option<Retained<objc2_foundation::NSString>> =
                msg_send![&*app, bundleIdentifier];
            if bundle.is_none() {
                return false;
            }
            let ok: bool = msg_send![&*app, activateWithOptions: 1u64];
            ok
        }
    }

    fn focused_window_frame(&self) -> Option<[i64; 4]> {
        crate::ax_text::focused_window_frame()
    }
}

/// Returns the frontmost application's (bundle_id, name) via NSWorkspace.
unsafe fn frontmost_app() -> Option<ApplicationContext> {
    use objc2::{msg_send, rc::Retained, runtime::AnyObject};
    use objc2_foundation::NSString;

    // SAFETY: all msg_send! calls below target documented AppKit selectors on
    // objects we own; results are converted to owned Rust types.
    let workspace: Retained<AnyObject> =
        unsafe { msg_send![objc2::class!(NSWorkspace), sharedWorkspace] };
    // SAFETY: NSWorkspace.frontmostApplication returns a retained NSRunningApplication.
    let frontmost: Option<Retained<AnyObject>> =
        unsafe { msg_send![&*workspace, frontmostApplication] };
    let app = frontmost?;

    // SAFETY: NSRunningApplication.bundleIdentifier returns a retained NSString or nil.
    let bundle_id: Option<Retained<NSString>> = unsafe { msg_send![&*app, bundleIdentifier] };
    // SAFETY: NSRunningApplication.localizedName returns a retained NSString or nil.
    let name: Option<Retained<NSString>> = unsafe { msg_send![&*app, localizedName] };

    let id = bundle_id.map(|s| s.to_string()).unwrap_or_default();
    let name = name.map(|s| s.to_string()).unwrap_or_default();
    Some(context::normalize(&id, &name))
}

/// Checks the microphone authorization status via the C helper, which reads
/// `AVAudioApplication.sharedInstance.recordPermission` (macOS 14+).
///
/// The helper's codes are 0 = notDetermined, 1 = granted, 2 = denied, so a
/// denied mic is reported as such rather than as "not asked" — the difference
/// decides whether the settings row offers a prompt or points at System
/// Settings, and telling someone to click "Allow" for a permission the OS
/// will never prompt for is the failure mode this avoids.
fn microphone_status() -> PermissionState {
    extern "C" {
        fn teletype_mic_authorization_status() -> i32;
    }
    // SAFETY: teletype_mic_authorization_status is a pure C function that reads
    // an Obj-C property and returns an int; no shared mutable state.
    match unsafe { teletype_mic_authorization_status() } {
        1 => PermissionState::Granted,
        2 => PermissionState::Denied,
        // 0 = notDetermined, plus any code a future macOS adds. Both mean the
        // OS will still show its prompt, which is what NotDetermined promises.
        _ => PermissionState::NotDetermined,
    }
}

/// Checks whether the app has accessibility access.
///
/// Two-layer check:
/// 1. `teletype_tcc_accessibility_granted()` — functional check via
///    AXUIElementCreateSystemWide. Works when the app is properly
///    authorized.
/// 2. `teletype_tcc_db_accessibility_granted()` — reads the system TCC
///    database by bundle ID. Catches the case where the app IS in the TCC
///    DB as granted but `AXIsProcessTrusted()` returns false due to an
///    ad-hoc code signature hash change (common during development).
///
/// `pub(crate)` so the delivery cascade can read it live on every delivery
/// (F-17): the trust state can change while the app runs, and a cached
/// `permissions()` snapshot can be arbitrarily stale.
pub(crate) fn accessibility_trusted() -> bool {
    extern "C" {
        fn teletype_tcc_accessibility_granted() -> i32;
        fn teletype_tcc_db_accessibility_granted() -> i32;
        fn teletype_accessibility_trusted() -> i32;
    }
    // SAFETY: all are pure C functions with no shared mutable state.
    let functional = unsafe { teletype_tcc_accessibility_granted() } == 1;
    let tccdb = unsafe { teletype_tcc_db_accessibility_granted() } == 1;
    // Canonical in-process check (AXIsProcessTrusted).
    if unsafe { teletype_accessibility_trusted() } == 1 {
        return true;
    }
    // Functional fallback (focused app present + accessibility granted).
    if functional {
        return true;
    }
    // Last resort: TCC database (only readable with Full Disk Access).
    if tccdb {
        return true;
    }
    // Reliable fallback: a helper launched via LaunchServices (`open`) is its
    // own responsible process, so its AXIsProcessTrusted() reflects this app's
    // own grant instead of the launching process's. Cached for 3 seconds to
    // avoid spamming launches.
    static CACHE: std::sync::Mutex<Option<(std::time::Instant, bool)>> =
        std::sync::Mutex::new(None);
    if let Ok(guard) = CACHE.lock() {
        if let Some((t, v)) = *guard {
            if t.elapsed() < std::time::Duration::from_secs(3) {
                return v;
            }
        }
    }
    let result = subprocess_accessibility_check();
    if let Ok(mut guard) = CACHE.lock() {
        *guard = Some((std::time::Instant::now(), result));
    }
    result
}

/// Runs [`accessibility_trusted`] with a time limit.
///
/// The AX round trip and the `open`-launched probe can both stall (a busy
/// first launch, the system still settling a fresh grant, or a TCC prompt on
/// screen). A bare `join()` then waits forever and `get_permissions` never
/// answers, which traps the permission step on "Loading permissions…".
/// A timeout reports "not granted" instead: the UI then shows the Grant and
/// Open System Settings buttons, which is the correct next action anyway, and
/// the next poll re-reads the real state.
fn accessibility_trusted_bounded() -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(accessibility_trusted());
    });
    match rx.recv_timeout(std::time::Duration::from_millis(AX_CHECK_TIMEOUT_MS)) {
        Ok(granted) => granted,
        Err(_) => {
            tracing::warn!(
                timeout_ms = AX_CHECK_TIMEOUT_MS,
                "accessibility check did not finish; reporting not granted"
            );
            false
        }
    }
}

/// Upper bound for one accessibility check, in milliseconds. Generous enough
/// for the `open`-launched probe (which polls for ~2 s) but short enough that
/// the UI never looks frozen.
const AX_CHECK_TIMEOUT_MS: u64 = 4000;

/// Launch a detached helper that evaluates AXIsProcessTrusted() as its own
/// responsible process and writes the result to a temp file.
fn subprocess_accessibility_check() -> bool {
    use std::process::Command;
    // Use a path inside the app's (possibly sandboxed) home so the file is
    // writable under the Mac App Store sandbox; /tmp is not.
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let out_path = format!("{}/teletype_axprobe.txt", home);
    let _ = std::fs::remove_file(&out_path);
    // Launch via `open` so the helper is its own responsible process (not a
    // child of this app/terminal, which would inherit the parent's grant).
    // Use the bundle id + `-n` (force a new instance) form: the plain path
    // form activates the already-running instance and never delivers --args,
    // which left the probe file unwritten and the check timing out.
    let out_arg = out_path.clone();
    let status = Command::new("open")
        .arg("-n")
        .arg("-g")
        .arg("-j")
        .arg("-b")
        .arg("com.teletype.app")
        .arg("--args")
        .arg("--accessibility-trusted")
        .arg("--out")
        .arg(out_arg.as_str())
        .status();
    if status.is_err() {
        return false;
    }
    // Poll for the result file (up to ~2s).
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if let Ok(s) = std::fs::read_to_string(&out_path) {
            let _ = std::fs::remove_file(&out_path);
            return s.trim() == "1";
        }
    }
    let _ = std::fs::remove_file(&out_path);
    false
}
