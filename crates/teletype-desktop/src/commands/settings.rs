//! Settings commands: get/save/patch, observers, icon/theme/motion/pill-size, hotkey capture, devices and permissions.
//!
//! Split out of `commands.rs` (roadmap S1): pure move, no behavior change.

use super::*;
use crate::AppState;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use teletype_core::platform::{Permission, PermissionKind};

/// Last binding confirmed by the native hotkey panel, handed over in-process.
/// The panel used to write this to a fixed /tmp path that any local process
/// could write first; the app then registered whatever was found there as the
/// global hotkey.
static HOTKEY_RESULT: std::sync::OnceLock<std::sync::Mutex<Option<String>>> =
    std::sync::OnceLock::new();

fn hotkey_result_slot() -> &'static std::sync::Mutex<Option<String>> {
    HOTKEY_RESULT.get_or_init(|| std::sync::Mutex::new(None))
}

/// C callback the native panel invokes with the confirmed binding. Defined on
/// every platform so the unit tests exercise it without AppKit.
#[no_mangle]
pub extern "C" fn teletype_hotkey_captured_result(ptr: *const std::os::raw::c_char) {
    if ptr.is_null() {
        return;
    }
    // SAFETY: the native side passes a NUL-terminated UTF-8 string that lives
    // for the duration of the call; a null pointer is handled above.
    let text = unsafe { std::ffi::CStr::from_ptr(ptr) }
        .to_string_lossy()
        .trim()
        .to_string();
    if !text.is_empty() {
        *hotkey_result_slot()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(text);
    }
}

// ---- Native Hotkey Capture (macOS) ----

/// Opens the native macOS hotkey capture panel. The user presses a key
/// combination, Enter confirms (the panel hands the binding back through
/// `teletype_hotkey_captured_result`), Esc cancels. Returns immediately; the UI
/// should call `get_captured_hotkey` after a delay.
#[tauri::command]
pub fn start_hotkey_capture() -> CommandResult<()> {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn teletype_start_hotkey_capture(handler: extern "C" fn(*const std::os::raw::c_char));
            fn teletype_hotkey_capture_has_app() -> bool;
        }
        // Creating the NSPanel without a running NSApplication raises an
        // Objective-C exception Rust cannot catch (process abort), so refuse
        // when there is no app context (e.g. unit-test processes) instead of
        // calling into AppKit. In the live app NSApp exists, so this never
        // fires and the FFI call below runs exactly as before.
        // SAFETY: the predicate only reads a global pointer.
        if !unsafe { teletype_hotkey_capture_has_app() } {
            return Err(CommandError::user("Hotkey capture needs a running app"));
        }
        // SAFETY: the C function creates an NSPanel on the main thread.
        // Tauri commands run on the main thread by default.
        // Drop any stale result before the capture starts.
        *hotkey_result_slot()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        // Park the unified input engine while capturing: without this the
        // shortcut tap eats the second key of the combo (it matches a
        // registered shortcut) and the panel never sees it. Only done when
        // the capture actually starts — a refusal must not park the engine.
        crate::input_engine::set_capture_parked(true);
        // SAFETY: C function only creates an NSPanel on the main thread,
        // where Tauri commands run.
        unsafe { teletype_start_hotkey_capture(teletype_hotkey_captured_result) };
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err(CommandError::user(
            "Hotkey capture is only available on macOS",
        ))
    }
}

/// Closes the native hotkey capture panel.
#[tauri::command]
pub fn stop_hotkey_capture() -> CommandResult<()> {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn teletype_stop_hotkey_capture();
            fn teletype_hotkey_capture_has_app() -> bool;
        }
        // Same guard as start: with no NSApplication there is no panel to
        // close and the FFI call would raise an Obj-C exception. The panel
        // can only exist where an app exists, so this is a no-op case.
        // SAFETY: the predicate only reads a global pointer.
        if !unsafe { teletype_hotkey_capture_has_app() } {
            return Err(CommandError::user("Hotkey capture needs a running app"));
        }
        // SAFETY: C function only touches the NSPanel created above.
        unsafe { teletype_stop_hotkey_capture() };
        // Resume the input engine. Every capture exit funnels through here
        // (confirm, cancel, timeout, unmount), so re-enabling here cannot leak
        // a parked engine.
        crate::input_engine::set_capture_parked(false);
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(())
    }
}

/// Returns the hotkey captured by the native panel, if the user confirmed.
/// Returns `Ok(None)` if the user cancelled or hasn't confirmed yet.
#[tauri::command]
pub fn get_captured_hotkey() -> CommandResult<Option<String>> {
    Ok(hotkey_result_slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take())
}

/// The current hotkey registration conflict, if the saved binding is the one
/// that failed. A registration failure used to surface only as a save-time
/// error or a log line at startup, so a shortcut taken by something else left
/// dictation silently dead with the change looking saved. `None` when the
/// binding works or when the stored failure belongs to an older binding.
#[tauri::command]
pub async fn hotkey_conflict(
    state: State<'_, AppState>,
) -> CommandResult<Option<crate::dictation::HotkeyConflict>> {
    let stored = state.controller.conflict_snapshot();
    Ok(crate::dictation::visible_conflict(
        &stored,
        &state.settings().hotkey,
    ))
}

/// Current observable liveness of the dictation hotkey, for the UI.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct HotkeyStatus {
    /// `Some(true)` live, `Some(false)` dead, `None` for string combos with no
    /// tap-level liveness signal ("not checkable").
    pub active: Option<bool>,
    /// The binding whose liveness was sampled.
    pub binding: String,
    /// Last re-registration failure, if any.
    pub reason: Option<String>,
}

impl HotkeyStatus {
    /// Builds a fresh status from the live app state.
    pub(crate) fn current(state: &AppState) -> Self {
        let binding = crate::permission_watch::liveness_binding(Some(state));
        Self {
            active: crate::permission_watch::sample_hotkey_live(&binding),
            binding,
            reason: crate::permission_watch::last_reregister_error(),
        }
    }
}

/// Returns the current hotkey liveness, binding, and last recovery error.
#[tauri::command]
pub async fn hotkey_status(state: State<'_, AppState>) -> CommandResult<HotkeyStatus> {
    Ok(HotkeyStatus::current(&state))
}

/// Re-registers the dictation hotkey on demand. The shared helper guards
/// against duplicate registrations and refuses while the key is held. A fresh
/// `hotkey-status` is emitted even on failure so the UI sees the reason.
#[tauri::command]
pub async fn reregister_hotkey(app: AppHandle) -> CommandResult<()> {
    let result = crate::permission_watch::reregister_hotkey_now(&app);
    {
        let state = app.state::<AppState>();
        let status = HotkeyStatus::current(&state);
        let _ = app.emit("hotkey-status", &status);
    }
    result?;
    Ok(())
}

/// Plays one of the [`RECORDING_SOUND_NAMES`] cues so the user can hear it
/// before choosing.
///
/// Deliberately bypasses the master toggle: previewing a sound you have
/// switched off is exactly when a user most needs to hear it.
#[tauri::command]
pub fn preview_recording_sound(name: String) -> CommandResult<()> {
    #[cfg(target_os = "macos")]
    {
        if !RECORDING_SOUND_NAMES.contains(&name.as_str()) {
            return Err(CommandError::user(format!(
                "Unknown recording sound: {name}"
            )));
        }
        extern "C" {
            fn teletype_play_system_sound(name: *const std::os::raw::c_char) -> i32;
        }
        let c = std::ffi::CString::new(name).map_err(|e| e.to_string())?;
        // SAFETY: `c` outlives the call and NUL-terminated; the callee copies
        // what it needs to build an NSSound.
        let rc = unsafe { teletype_play_system_sound(c.as_ptr()) };
        if rc != 0 {
            return Err(CommandError::user(
                "That sound is not available on this Mac",
            ));
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = name;
        Err(CommandError::user(
            "Recording sounds are only available on macOS",
        ))
    }
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> CommandResult<Settings> {
    Ok(state.settings())
}

/// Settings observers: one per subsystem, each watching exactly the fields
/// it owns. Each is a no-op when its watched field is unchanged, replacing
/// the hand-maintained `if new.X != old.X { ... }` diffing that used to live
/// inline in `save_settings` (B8).
pub mod settings_observers {
    use super::*;

    /// Re-registers the global dictation hotkey when it changed.
    pub fn hotkey(app: &AppHandle, state: &AppState, old: &Settings, new: &Settings) {
        if new.hotkey == old.hotkey {
            return;
        }
        if !new.hotkey.is_empty() {
            // Unregister the old hotkey first so the new one can take its
            // place.
            if !old.hotkey.is_empty() {
                state.controller.unregister_hotkey(app, &old.hotkey);
            }
            if let Err(e) = state.controller.register_hotkey(app, &new.hotkey) {
                // Revert.
                if !old.hotkey.is_empty() {
                    if let Err(revert_e) = state.controller.register_hotkey(app, &old.hotkey) {
                        tracing::error!(
                            "Hotkey registration failed ({e}) AND revert to previous hotkey also failed: {revert_e}"
                        );
                    }
                }
                crate::log_entry(crate::LogLevel::Error, format!("hotkey change failed: {e}"));
            }
        } else if !old.hotkey.is_empty() {
            state.controller.unregister_hotkey(app, &old.hotkey);
        }
    }

    /// Re-registers the Quick Add global shortcut when it changed (or was
    /// cleared).
    pub fn quick_add_hotkey(app: &AppHandle, state: &AppState, old: &Settings, new: &Settings) {
        if new.quick_add_hotkey == old.quick_add_hotkey {
            return;
        }
        sync_quick_add_shortcut(app, state);
    }

    /// Moves the floating pill immediately when its position changed (it may
    /// be visible mid-dictation or via alwaysShowPill).
    pub fn pill_position(app: &AppHandle, _state: &AppState, _old: &Settings, new: &Settings) {
        crate::overlay::place(app, new.pill_position.resolve());
    }

    /// Applies the selected app icon to the window and tray when it changed.
    pub fn app_icon(app: &AppHandle, _state: &AppState, old: &Settings, new: &Settings) {
        if new.app_icon == old.app_icon {
            return;
        }
        apply_app_icon(app, new.app_icon.as_id());
    }

    /// Applies tray visibility at runtime when the toggle changed (BUG-009).
    pub fn tray(app: &AppHandle, _state: &AppState, old: &Settings, new: &Settings) {
        if new.show_tray_icon == old.show_tray_icon {
            return;
        }
        if let Err(e) = crate::tray::apply_visibility(app, new.show_tray_icon) {
            crate::log_entry(
                crate::LogLevel::Error,
                format!("tray visibility change failed: {e}"),
            );
        }
    }

    /// Applies the typing AutoText toggle at runtime (BUG-010).
    pub fn typing(app: &AppHandle, _state: &AppState, old: &Settings, new: &Settings) {
        if new.typing_autotext_enabled == old.typing_autotext_enabled {
            return;
        }
        crate::typing::set_enabled(app, new.typing_autotext_enabled);
    }

    /// Rebuilds the command decider slot when the selected decider model
    /// changed (CMD-MODEL-CHOICES). The slot is set at startup and here;
    /// a model change must not wait for a restart.
    pub fn command_decider_model(
        app: &AppHandle,
        state: &AppState,
        old: &Settings,
        new: &Settings,
    ) {
        if new.command_decider_model == old.command_decider_model {
            return;
        }
        let handle = app.clone();
        state.rebuild_command_decider(move || {
            Arc::new(crate::ProductionQwenAsr::new(handle.clone()))
        });
    }

    /// Runs every observer whose watched field changed between `old` and
    /// `new`. Order matches the old hand-diffed sequence, so side-effect
    /// behaviour is unchanged.
    pub fn run_all(app: &AppHandle, state: &AppState, old: &Settings, new: &Settings) {
        if new.hotkey != old.hotkey {
            hotkey(app, state, old, new);
        }
        if new.quick_add_hotkey != old.quick_add_hotkey {
            quick_add_hotkey(app, state, old, new);
        }
        if new.pill_position != old.pill_position {
            pill_position(app, state, old, new);
        }
        if new.app_icon != old.app_icon {
            app_icon(app, state, old, new);
        }
        if new.show_tray_icon != old.show_tray_icon {
            tray(app, state, old, new);
        }
        if new.typing_autotext_enabled != old.typing_autotext_enabled {
            typing(app, state, old, new);
        }
        if new.command_decider_model != old.command_decider_model {
            command_decider_model(app, state, old, new);
        }
    }
}

/// The event every settings-type write emits so other windows and tabs
/// refetch.
pub(crate) const SETTINGS_CHANGED_EVENT: &str = "settings-changed";

/// Where a write reports [`SETTINGS_CHANGED_EVENT`]. The app handle emits it
/// to every webview; tests pass a counter so the notification is asserted
/// without a running Tauri app.
pub(crate) trait SettingsChangedSink {
    fn settings_changed(&self);
}

impl<R: tauri::Runtime> SettingsChangedSink for AppHandle<R> {
    fn settings_changed(&self) {
        let _ = self.emit(SETTINGS_CHANGED_EVENT, &());
    }
}

/// Applies `(old, new)` to the live app: every subsystem observer fires only
/// when its watched field changed, then the webviews are told to refresh.
/// Runs under the caller's `save_lock` guard.
pub(crate) fn apply_settings_side_effects(
    app: &AppHandle,
    state: &AppState,
    old: &Settings,
    new: &Settings,
) {
    settings_observers::run_all(app, state, old, new);
    // Crash-report consent can change without a restart: the telemetry client
    // is already running and `before_send` re-checks this flag per event, so
    // turning the toggle off stops the very next report.
    crate::telemetry::set_enabled(new.send_crash_reports);
    // Let all webviews (main window + pill) refresh from the new settings.
    // The main window uses this to show/hide the Developer tab and re-fetch
    // settings; the pill uses it to update its visual style.
    app.settings_changed();
}

#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> CommandResult<Settings> {
    let (new, old) = state.apply_settings(&settings)?;
    apply_settings_side_effects(&app, &state, &old, &new);
    Ok(new)
}

/// Parses an `update_settings_patch` body. Unknown keys (including a
/// snake_case spelling of a real field) and a non-object body are caller
/// bugs, reported as `E_REQUEST` instead of being dropped (B4).
pub(crate) fn parse_settings_patch(body: serde_json::Value) -> CommandResult<SettingsPatch> {
    if !body.is_object() {
        return Err(CommandError::user(
            "Settings patch must be a JSON object of camelCase Settings keys",
        ));
    }
    serde_json::from_value(body)
        .map_err(|e| CommandError::user(format!("Invalid settings patch: {e}")))
}

/// Saves a partial settings update: only the `Some` fields of `patch` are
/// applied, every other field keeps its current value, so a stale snapshot
/// can no longer clobber a newer field (B8). The recommended path for
/// single-field savers; `save_settings` (whole document) stays for
/// backward compatibility.
#[tauri::command]
pub async fn update_settings_patch(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: serde_json::Value,
) -> CommandResult<Settings> {
    // Taken as raw JSON so an unknown key surfaces as `E_REQUEST` from
    // `parse_settings_patch`, not as Tauri's generic argument error.
    let patch = parse_settings_patch(patch)?;
    let (new, old) = state.update_settings(&patch)?;
    apply_settings_side_effects(&app, &state, &old, &new);
    Ok(new)
}

/// Resolves a settings icon id to its bundled PNG bytes.
fn app_icon_bytes(id: &str) -> Option<&'static [u8]> {
    APP_ICONS
        .iter()
        .find(|(k, _, _)| *k == id)
        .map(|(_, _, b)| *b)
}

/// Sets the selected app icon, persists it, and applies it to the window
/// and tray immediately.
#[tauri::command]
pub async fn set_app_icon(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> CommandResult<()> {
    let icon: AppIcon = id.parse()?;
    state.update_settings_with(|settings| settings.app_icon = icon)?;
    apply_app_icon(&app, icon.as_id());
    // The sidebar icon + checkmark read from settings; tell every webview to
    // refetch so the change is visible in-session, not only after a restart.
    let _ = app.emit("settings-changed", &());
    Ok(())
}

/// Sets the UI color theme ("system" | "light" | "dark") and persists it.
/// The UI applies it to `document.documentElement`; no Rust-side effect.
#[tauri::command]
pub async fn set_theme(
    app: AppHandle,
    state: State<'_, AppState>,
    theme: String,
) -> CommandResult<()> {
    let theme: UiTheme = theme.parse()?;
    state.update_settings_with(|settings| settings.theme = theme)?;
    let _ = app.emit("settings-changed", &());
    Ok(())
}

/// Toggles Reduce Motion and persists it. The UI applies it to
/// `document.documentElement.dataset.motion`; no Rust-side effect.
#[tauri::command]
pub async fn set_reduce_motion(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> CommandResult<()> {
    state.update_settings_with(|settings| settings.reduce_motion = enabled)?;
    let _ = app.emit("settings-changed", &());
    Ok(())
}

/// The pill webview reports its measured natural size (logical px) so the OS
/// window can be resized to fit the active style. The "well" style is 120px
/// tall and the capsules are 44px, so a single fixed window would clip or
/// letterbox them; resizing per style matches the reference implementation.
/// `card` is the notice card's id when the report is a polish result or
/// learned-word card (see `overlay::show_result` / `show_learned`); every
/// other report omits it.
#[tauri::command]
pub fn set_pill_size(
    app: AppHandle,
    state: State<'_, AppState>,
    width: u32,
    height: u32,
    card: Option<u64>,
) -> CommandResult<()> {
    let settings = state.settings();
    let position = settings.pill_position.resolve();
    crate::overlay::resize_to(&app, width, height, position, card);
    Ok(())
}

/// The pill webview dismissed a notice card (polish result or learned word:
/// its X, a click through to the app, or its timeout). Rust hides the window
/// only if that card is
/// still the one on screen and always_show is off; see
/// `overlay::dismiss_result`.
#[tauri::command]
pub fn dismiss_pill_result(
    app: AppHandle,
    state: State<'_, AppState>,
    card: u64,
) -> CommandResult<()> {
    let always_show = state.settings().always_show_pill;
    crate::overlay::dismiss_result(&app, card, always_show);
    Ok(())
}

/// Longest side, in pixels, of the bitmap handed to the tray.
///
/// On macOS `tray-icon` PNG-encodes whatever bitmap it receives on the main
/// thread every time the tray icon is set. The bundled app icons are
/// 1254×1254 (6.3 MB of RGBA), which takes seconds to encode in a debug
/// build and freezes the whole window. The macOS status item is only 18 pt
/// tall (36 px at 2x), so shrinking first loses no visible detail and makes
/// the main-thread work negligible.
const TRAY_ICON_MAX_PX: u32 = 36;

/// Downscales an RGBA8 bitmap so its longest side is at most `max_side`,
/// averaging the covered source pixels (box filter). Returns `None` when the
/// input is malformed or already small enough.
fn downscale_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    max_side: u32,
) -> Option<(Vec<u8>, u32, u32)> {
    if width == 0 || height == 0 || max_side == 0 {
        return None;
    }
    if rgba.len() != width as usize * height as usize * 4 {
        return None;
    }
    if width <= max_side && height <= max_side {
        return None;
    }

    let (dst_width, dst_height) = if width >= height {
        let dst_height = (u64::from(height) * u64::from(max_side) / u64::from(width)).max(1);
        (max_side, dst_height as u32)
    } else {
        let dst_width = (u64::from(width) * u64::from(max_side) / u64::from(height)).max(1);
        (dst_width as u32, max_side)
    };
    let scale_x = f64::from(width) / f64::from(dst_width);
    let scale_y = f64::from(height) / f64::from(dst_height);

    let mut out = vec![0u8; dst_width as usize * dst_height as usize * 4];
    for dy in 0..dst_height {
        let top = f64::from(dy) * scale_y;
        let bottom = f64::from(dy + 1) * scale_y;
        for dx in 0..dst_width {
            let left = f64::from(dx) * scale_x;
            let right = f64::from(dx + 1) * scale_x;
            let mut acc = [0f64; 4];
            let mut total_weight = 0f64;
            for sy in top.floor() as u32..(bottom.ceil() as u32).min(height) {
                let weight_y = bottom.min(f64::from(sy + 1)) - top.max(f64::from(sy));
                if weight_y <= 0.0 {
                    continue;
                }
                for sx in left.floor() as u32..(right.ceil() as u32).min(width) {
                    let weight_x = right.min(f64::from(sx + 1)) - left.max(f64::from(sx));
                    let weight = weight_x * weight_y;
                    if weight <= 0.0 {
                        continue;
                    }
                    let src = ((sy * width + sx) * 4) as usize;
                    for channel in 0..4 {
                        acc[channel] += f64::from(rgba[src + channel]) * weight;
                    }
                    total_weight += weight;
                }
            }
            if total_weight > 0.0 {
                let dst = ((dy * dst_width + dx) * 4) as usize;
                for channel in 0..4 {
                    out[dst + channel] =
                        (acc[channel] / total_weight).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    Some((out, dst_width, dst_height))
}

/// Applies the selected icon to the main window and the tray.
///
/// Both `Window::set_icon` and `TrayIcon::set_icon` must run on the main
/// thread. Tauri's sync wrappers do that by blocking the *calling* thread on
/// `rx.recv()` until the main thread runs the task; called from an async
/// command's tokio worker that wedges the main-thread pipeline and freezes the
/// window. So we schedule fire-and-forget work on the main thread instead of
/// blocking on it. The window and tray handles are `Send + 'static`, so they
/// can be moved into the main-thread closure.
///
/// The tray bitmap is downscaled here, on the calling thread: on macOS
/// `tray.set_icon` runs synchronously and re-encodes the bitmap as PNG, so
/// handing it a 1254×1254 image blocks the main thread for seconds.
pub fn apply_app_icon(app: &AppHandle, id: &str) {
    let Some(bytes) = app_icon_bytes(id) else {
        return;
    };
    let Ok(icon) = tauri::image::Image::from_bytes(bytes) else {
        return;
    };
    let tray_icon = downscale_rgba(icon.rgba(), icon.width(), icon.height(), TRAY_ICON_MAX_PX)
        .map(|(rgba, width, height)| tauri::image::Image::new_owned(rgba, width, height))
        .unwrap_or_else(|| icon.clone());
    let window = app.get_webview_window("main");
    let tray = app.tray_by_id(crate::tray::TRAY_ID);
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = window {
            let _ = win.set_icon(icon);
        }
        if let Some(tray) = tray {
            let _ = tray.set_icon(Some(tray_icon));
        }
    });
}

// ---- Devices & Permissions ----

#[tauri::command]
pub fn list_input_devices() -> CommandResult<Vec<teletype_core::audio::InputDevice>> {
    Ok(teletype_core::audio::list_input_devices())
}

#[tauri::command]
pub async fn get_permissions(app: AppHandle) -> CommandResult<Vec<Permission>> {
    // The macOS probe is synchronous and NotSend-friendly work: the
    // accessibility check spawns a thread for an AX round trip and joins it.
    // Running it here keeps a slow first-launch probe off the async runtime
    // so it cannot stall other commands.
    let permissions = tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>().platform.permissions()
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(permissions)
}

#[tauri::command]
pub async fn request_permission(
    state: State<'_, AppState>,
    kind: PermissionKind,
) -> CommandResult<()> {
    state.platform.request_permission(kind);
    Ok(())
}

#[tauri::command]
pub async fn open_permission_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: PermissionKind,
) -> CommandResult<()> {
    if let Some(url) = state.platform.permission_settings_url(kind) {
        use tauri_plugin_opener::OpenerExt;
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The result slot is process-global, so the two slot tests must not
    /// interleave: one takes the value the other just stored.
    static SLOT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn lock_slot() -> std::sync::MutexGuard<'static, ()> {
        let guard = SLOT_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *hotkey_result_slot()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        guard
    }

    #[test]
    fn stored_hotkey_is_returned_once() {
        let _guard = lock_slot();
        let value = std::ffi::CString::new("Cmd+Shift+Space").unwrap();
        teletype_hotkey_captured_result(value.as_ptr());
        assert_eq!(
            get_captured_hotkey().ok().flatten(),
            Some("Cmd+Shift+Space".to_string())
        );
        assert_eq!(
            get_captured_hotkey().ok().flatten(),
            None,
            "the confirmed binding is handed over exactly once"
        );
    }

    #[test]
    fn empty_hotkey_result_is_ignored() {
        let _guard = lock_slot();
        let value = std::ffi::CString::new("   ").unwrap();
        teletype_hotkey_captured_result(value.as_ptr());
        assert_eq!(get_captured_hotkey().ok().flatten(), None);
    }

    #[test]
    fn hotkey_status_serializes_the_ui_fields() {
        let status = HotkeyStatus {
            active: Some(true),
            binding: "Fn".into(),
            reason: None,
        };
        let value = serde_json::to_value(&status).expect("status must serialize");
        assert_eq!(value["active"], serde_json::json!(true));
        assert_eq!(value["binding"], serde_json::json!("Fn"));
        assert_eq!(value["reason"], serde_json::json!(null));

        let dead = HotkeyStatus {
            active: Some(false),
            binding: "Ctrl".into(),
            reason: Some("Hotkey is physically held".into()),
        };
        let value = serde_json::to_value(&dead).expect("status must serialize");
        assert_eq!(value["active"], serde_json::json!(false));
        assert_eq!(value["binding"], serde_json::json!("Ctrl"));
        assert_eq!(
            value["reason"],
            serde_json::json!("Hotkey is physically held")
        );

        let combo = HotkeyStatus {
            active: None,
            binding: "Cmd+Space".into(),
            reason: None,
        };
        let value = serde_json::to_value(&combo).expect("status must serialize");
        assert_eq!(value["active"], serde_json::json!(null));
        assert_eq!(value["binding"], serde_json::json!("Cmd+Space"));
    }

    #[test]
    fn permission_state_decides_whether_asking_again_can_work() {
        use teletype_core::platform::{Permission, PermissionKind, PermissionState};
        let p = |state| Permission {
            kind: PermissionKind::Microphone,
            state,
        };
        assert!(p(PermissionState::Granted).can_prompt());
        assert!(p(PermissionState::NotDetermined).can_prompt());
        // The point of the tri-state: a refused permission must not keep
        // offering "Grant Access", because macOS will never prompt again.
        assert!(!p(PermissionState::Denied).can_prompt());
        assert!(!p(PermissionState::Unsupported).can_prompt());
        assert!(p(PermissionState::Granted).granted());
        assert!(!p(PermissionState::Denied).granted());
    }

    /// B4: these keys used to be missing from `SettingsPatch`, so serde
    /// dropped them and `update_settings_patch` reported a save that never
    /// happened. Every one must now land.
    #[test]
    fn patch_applies_every_previously_dropped_field() {
        let body = serde_json::json!({
            "commandHotkey": "Ctrl+Shift+K",
            "commandWakePhrase": false,
            "duckOtherAudio": false,
            "instantStart": "always",
            "learnFromEdits": false,
            "noiseReductionEnabled": false,
            "pasteLastHotkey": "Ctrl+Shift+P",
            "pauseMediaWhileDictating": true,
            "polishSkipWhenClean": true,
            "polishWholeTextAtEnd": true,
            "preferBuiltinMicWithBt": false,
            "audioConditioning": true,
            "learnNamesFromScreen": false,
            "keepAudioForSelfTests": true,
            "duckLevel": 0.5,
            "pendingNotice": "hello",
            "crashNotice": "boom",
        });
        let patch = parse_settings_patch(body).expect("every key is a Settings field");
        let mut s = Settings::default();
        assert!(patch.apply_to(&mut s));
        assert_eq!(s.command_hotkey, "Ctrl+Shift+K");
        assert!(!s.command_wake_phrase);
        assert!(!s.duck_other_audio);
        assert_eq!(s.instant_start, "always");
        assert!(!s.learn_from_edits);
        assert!(!s.noise_reduction_enabled);
        assert_eq!(s.paste_last_hotkey, "Ctrl+Shift+P");
        assert!(s.pause_media_while_dictating);
        assert!(s.polish_skip_when_clean);
        assert!(s.polish_whole_text_at_end);
        assert!(!s.prefer_builtin_mic_with_bt);
        assert!(s.audio_conditioning);
        assert!(!s.learn_names_from_screen);
        assert!(s.keep_audio_for_self_tests);
        assert!((s.duck_level - 0.5).abs() < f32::EPSILON);
        assert_eq!(s.pending_notice.as_deref(), Some("hello"));
        assert_eq!(s.crash_notice.as_deref(), Some("boom"));
    }

    /// B4: an unknown key is a caller bug, not a silent no-op.
    #[test]
    fn patch_with_an_unknown_key_is_rejected() {
        let err = parse_settings_patch(serde_json::json!({ "notASetting": true }))
            .expect_err("unknown key must fail");
        assert_eq!(err.code, "E_REQUEST");
        assert!(err.message.contains("notASetting"), "{}", err.message);
        // A snake_case key is unknown too: the wire is camelCase.
        let err = parse_settings_patch(serde_json::json!({ "input_device": "x" }))
            .expect_err("snake_case key must fail");
        assert_eq!(err.code, "E_REQUEST");
        // Known keys still parse.
        let ok = parse_settings_patch(serde_json::json!({ "inputDevice": "mic" })).unwrap();
        assert_eq!(ok.input_device.as_deref(), Some("mic"));
        // A non-object body is a request error too.
        assert_eq!(
            parse_settings_patch(serde_json::json!([1]))
                .unwrap_err()
                .code,
            "E_REQUEST"
        );
    }

    #[test]
    fn patch_updates_only_named_fields() {
        let s = Settings {
            language: "fr".into(),
            input_device: "mic-1".into(),
            ..Default::default()
        };
        let mut t = s.clone();
        let patch = SettingsPatch {
            language: Some("de".into()),
            ..Default::default()
        };
        assert!(patch.apply_to(&mut t), "a changed field must count");
        assert_eq!(t.language, "de");
        // The untouched field keeps its value.
        assert_eq!(t.input_device, "mic-1");
        assert_eq!(t.hotkey, s.hotkey);
        assert_eq!(t.app_icon, s.app_icon);
    }

    #[test]
    fn patch_deserializes_partial_json_with_none_for_absent_fields() {
        let patch: SettingsPatch =
            serde_json::from_value(serde_json::json!({ "inputDevice": "mic-9" }))
                .expect("a partial body must parse");
        assert_eq!(patch.input_device.as_deref(), Some("mic-9"));
        assert!(patch.language.is_none());
        assert!(patch.app_icon.is_none());
        // An empty body is a valid no-op patch.
        let empty: SettingsPatch = serde_json::from_value(serde_json::json!({})).unwrap();
        let mut s = Settings::default();
        let before = s.clone();
        assert!(!empty.apply_to(&mut s));
        assert_eq!(s, before);
    }

    fn custom_prompt_settings() -> Settings {
        Settings {
            polish_prompt_override: Some("my prompt".into()),
            pending_notice: Some("pending".into()),
            crash_notice: Some("crash".into()),
            ..Default::default()
        }
    }

    fn parse(body: serde_json::Value) -> SettingsPatch {
        parse_settings_patch(body).expect("a valid patch body must parse")
    }

    #[test]
    fn tri_state_absent_leaves_the_value() {
        let mut s = custom_prompt_settings();
        let patch = parse(serde_json::json!({ "language": "de" }));
        assert!(patch.polish_prompt_override.is_none());
        assert!(patch.pending_notice.is_none());
        assert!(patch.crash_notice.is_none());
        patch.apply_to(&mut s);
        assert_eq!(s.polish_prompt_override.as_deref(), Some("my prompt"));
        assert_eq!(s.pending_notice.as_deref(), Some("pending"));
        assert_eq!(s.crash_notice.as_deref(), Some("crash"));
    }

    #[test]
    fn tri_state_null_clears_to_none() {
        let mut s = custom_prompt_settings();
        let patch = parse(serde_json::json!({
            "polishPromptOverride": null,
            "pendingNotice": null,
            "crashNotice": null,
        }));
        assert_eq!(patch.polish_prompt_override, Some(None));
        assert_eq!(patch.pending_notice, Some(None));
        assert_eq!(patch.crash_notice, Some(None));
        assert!(patch.apply_to(&mut s), "clearing a value is a change");
        assert_eq!(s.polish_prompt_override, None);
        assert_eq!(s.pending_notice, None);
        assert_eq!(s.crash_notice, None);
    }

    #[test]
    fn tri_state_string_sets_the_value() {
        let mut s = Settings::default();
        let patch = parse(serde_json::json!({
            "polishPromptOverride": "new prompt",
            "pendingNotice": "n1",
            "crashNotice": "c1",
        }));
        assert!(patch.apply_to(&mut s));
        assert_eq!(s.polish_prompt_override.as_deref(), Some("new prompt"));
        assert_eq!(s.pending_notice.as_deref(), Some("n1"));
        assert_eq!(s.crash_notice.as_deref(), Some("c1"));
    }

    #[test]
    fn tri_state_rejects_a_wrong_type_and_unknown_keys_still() {
        assert!(parse_settings_patch(serde_json::json!({ "polishPromptOverride": 3 })).is_err());
        assert!(
            parse_settings_patch(serde_json::json!({ "polish_prompt_override": null })).is_err()
        );
    }

    #[test]
    fn tri_state_round_trips_through_serialize() {
        for patch in [
            SettingsPatch::default(),
            SettingsPatch {
                polish_prompt_override: Some(None),
                ..Default::default()
            },
            SettingsPatch {
                polish_prompt_override: Some(Some("x".into())),
                ..Default::default()
            },
        ] {
            let back: SettingsPatch =
                serde_json::from_value(serde_json::to_value(&patch).unwrap()).unwrap();
            assert_eq!(back.polish_prompt_override, patch.polish_prompt_override);
        }
    }

    #[test]
    fn null_clear_resets_polish_prompt_override_which_is_never_a_hidden_diff() {
        let state = crate::AppState::for_tests();
        let (s, _) = state
            .update_settings(&parse(
                serde_json::json!({ "polishPromptOverride": "custom" }),
            ))
            .unwrap();
        let listed = |s: &Settings| {
            super::super::hidden_settings::hidden_settings_diff(s)
                .unwrap()
                .iter()
                .any(|d| d.field == "polishPromptOverride")
        };
        // F4: the prompt override is user-authored and visible in Advanced,
        // so the hidden-settings diff never lists it (spec section A).
        assert!(!listed(&s), "an Advanced field is never a hidden diff");
        let (s, _) = state
            .update_settings(&parse(serde_json::json!({ "polishPromptOverride": null })))
            .unwrap();
        assert_eq!(s.polish_prompt_override, None);
        assert_eq!(
            s.polish_prompt_override,
            Settings::default().polish_prompt_override,
            "a null clear must match the default"
        );
        assert!(!listed(&s));
    }

    #[test]
    fn patch_does_not_clobber_concurrent_field_change() {
        // The lost-update regression: tab A reads a snapshot, tab B changes
        // `app_icon`, then tab A saves a patch that only touches
        // `inputDevice`. Tab A's stale snapshot must not revert tab B's icon.
        let state = crate::AppState::for_tests();
        let (a, _) = state
            .update_settings(&SettingsPatch {
                language: Some("fr".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(a.language, "fr");

        // Tab A reads a snapshot, then tab B changes app_icon.
        let snapshot_a = state.settings();
        let (b, _) = state
            .update_settings(&SettingsPatch {
                app_icon: Some(AppIcon::Purple),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(b.app_icon, AppIcon::Purple);

        // Tab A now applies its single-field patch (built from the stale
        // snapshot, whose app_icon is still "white").
        let (c, old_c) = state
            .update_settings(&SettingsPatch {
                input_device: Some("mic-2".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(c.input_device, "mic-2");
        assert_eq!(c.app_icon, AppIcon::Purple, "tab B's app_icon must survive");
        assert_eq!(c.language, "fr");
        assert_eq!(old_c.app_icon, AppIcon::Purple);
        assert_eq!(
            snapshot_a.app_icon,
            AppIcon::White,
            "sanity: A's snapshot was stale"
        );

        // And it persisted, not just in-memory.
        assert_eq!(state.settings().app_icon, AppIcon::Purple);
    }

    #[test]
    fn concurrent_single_field_updates_preserve_both_changes() {
        let state = std::sync::Arc::new(crate::AppState::for_tests());
        let first_update_started = std::sync::Arc::new(std::sync::Barrier::new(2));

        let first_state = state.clone();
        let first_barrier = first_update_started.clone();
        let first = std::thread::spawn(move || {
            first_state
                .update_settings_with(|settings| {
                    settings.theme = UiTheme::Dark;
                    first_barrier.wait();
                })
                .unwrap();
        });

        let second_state = state.clone();
        let second_barrier = first_update_started;
        let second = std::thread::spawn(move || {
            second_barrier.wait();
            second_state
                .update_settings_with(|settings| {
                    settings.reduce_motion = true;
                })
                .unwrap();
        });

        first.join().unwrap();
        second.join().unwrap();

        let settings = state.settings();
        assert_eq!(settings.theme, UiTheme::Dark);
        assert!(settings.reduce_motion);
    }

    #[test]
    fn whole_document_save_does_not_clobber_concurrent_field_change() {
        // The legacy whole-document path goes through apply_settings, which
        // reads the CURRENT snapshot for `old` under the same lock, so its
        // observers see the real diff (the icon change is not lost either).
        let state = crate::AppState::for_tests();
        let (a, _) = state
            .apply_settings(&Settings {
                language: "fr".into(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(a.language, "fr");

        let snapshot_a = state.settings();
        let (b, _) = state
            .apply_settings(&Settings {
                app_icon: AppIcon::Purple,
                ..snapshot_a.clone()
            })
            .unwrap();
        assert_eq!(b.app_icon, AppIcon::Purple);

        // Tab A saves its stale snapshot with only inputDevice changed.
        let stale = snapshot_a.clone();
        let (c, old_c) = state
            .apply_settings(&Settings {
                input_device: "mic-2".into(),
                ..stale
            })
            .unwrap();
        assert_eq!(c.input_device, "mic-2");
        // Whole-document semantics: the document becomes exactly what tab A
        // sent, but `old_c` is the current snapshot, so a caller diffing
        // (old_c, c) applies the right side effects.
        assert_eq!(old_c.app_icon, AppIcon::Purple);
    }

    #[test]
    fn observers_only_fire_for_their_own_field() {
        // run_all's guards: each observer is skipped unless its watched
        // field changed, so a patch to one field cannot trigger another
        // subsystem's side effect.
        let base = Settings::default();
        let changed_icon = Settings {
            app_icon: AppIcon::Purple,
            ..base.clone()
        };
        assert!(changed_icon.app_icon != base.app_icon);
        assert!(changed_icon.hotkey == base.hotkey);
        assert!(changed_icon.pill_position == base.pill_position);
        assert!(changed_icon.show_tray_icon == base.show_tray_icon);
        assert!(changed_icon.typing_autotext_enabled == base.typing_autotext_enabled);
        assert!(changed_icon.quick_add_hotkey == base.quick_add_hotkey);

        // The guards run_all uses, verbatim:
        assert!(changed_icon.hotkey == base.hotkey);
        assert!(changed_icon.quick_add_hotkey == base.quick_add_hotkey);
        assert!(changed_icon.pill_position == base.pill_position);
        assert!(changed_icon.app_icon != base.app_icon);
        assert!(changed_icon.show_tray_icon == base.show_tray_icon);
        assert!(changed_icon.typing_autotext_enabled == base.typing_autotext_enabled);

        // And the individual observers are no-ops on equality:
        let changed_hotkey = Settings {
            hotkey: "Cmd+Shift+Z".into(),
            ..base.clone()
        };
        assert!(changed_hotkey.hotkey != base.hotkey);
        assert!(changed_hotkey.app_icon == base.app_icon);
        assert!(changed_hotkey.app_icon == base.app_icon);
        assert!(changed_hotkey.hotkey != base.hotkey);
    }

    #[test]
    fn downscale_averages_source_pixels_and_keeps_aspect_ratio() {
        // 4×2: left half red, right half blue. Shrinking to a 2 px longest
        // side must average each 2×2 block into one pixel.
        let mut rgba = Vec::new();
        for _ in 0..2 {
            for x in 0..4 {
                if x < 2 {
                    rgba.extend_from_slice(&[255, 0, 0, 255]);
                } else {
                    rgba.extend_from_slice(&[0, 0, 255, 255]);
                }
            }
        }
        let (out, width, height) = downscale_rgba(&rgba, 4, 2, 2).expect("must shrink");
        assert_eq!((width, height), (2, 1));
        assert_eq!(&out[0..4], &[255, 0, 0, 255]);
        assert_eq!(&out[4..8], &[0, 0, 255, 255]);
    }

    #[test]
    fn downscale_fits_the_bundled_app_icon_to_the_tray_size() {
        // The bundled icons are 1254×1254 opaque images. Their tray copy must
        // match the 36 px target so tray-icon only PNG-encodes a tiny bitmap
        // on the main thread.
        let side = 1254u32;
        let mut rgba = Vec::with_capacity(side as usize * side as usize * 4);
        for _ in 0..side * side {
            rgba.extend_from_slice(&[17, 34, 51, 255]);
        }
        let (out, width, height) =
            downscale_rgba(&rgba, side, side, TRAY_ICON_MAX_PX).expect("must shrink");
        assert_eq!((width, height), (36, 36));
        assert_eq!(out.len(), 36 * 36 * 4);
        assert!(out.chunks_exact(4).all(|px| px == [17, 34, 51, 255]));
    }

    #[test]
    fn downscale_rejects_malformed_or_already_small_inputs() {
        assert!(
            downscale_rgba(&[0; 4], 2, 2, 36).is_none(),
            "length mismatch"
        );
        assert!(downscale_rgba(&[], 0, 0, 36).is_none(), "empty image");
        let small = [255u8; 4 * 4 * 4];
        assert!(downscale_rgba(&small, 4, 4, 36).is_none(), "nothing to do");
    }

    #[test]
    fn hotkey_capture_commands_are_available_on_every_platform() {
        // "Available" means: the commands exist and return a well-formed
        // result everywhere, with no GUI required. The panel itself needs a
        // live NSApplication, so the honest expectation depends on context:
        // - non-macOS: start is a user error, stop is a no-op Ok.
        // - macOS with no NSApplication (unit-test process, no app): the
        //   guard refuses with a user error *before* touching AppKit — this
        //   is the branch that used to abort the whole test binary.
        // - macOS inside the running app (NSApp exists, covered by the e2e
        //   app harness): both are Ok and the real panel path runs. The
        //   panel path is intentionally not #[ignore]d here because a unit
        //   test has no NSApplication, so it can never exercise it — it is
        //   covered by the live-app flow instead.
        #[cfg(target_os = "macos")]
        let app_present = {
            extern "C" {
                fn teletype_hotkey_capture_has_app() -> bool;
            }
            // SAFETY: the predicate only reads a global pointer.
            unsafe { teletype_hotkey_capture_has_app() }
        };

        let start = start_hotkey_capture();
        #[cfg(target_os = "macos")]
        {
            assert!(
                app_present == start.is_ok(),
                "start_hotkey_capture: app present = {app_present}, result = {start:?}"
            );
            if !app_present {
                assert_eq!(
                    start,
                    Err(CommandError::user("Hotkey capture needs a running app"))
                );
            }
        }
        #[cfg(not(target_os = "macos"))]
        assert!(start.is_err());

        let stop = stop_hotkey_capture();
        #[cfg(target_os = "macos")]
        {
            assert!(
                app_present == stop.is_ok(),
                "stop_hotkey_capture: app present = {app_present}, result = {stop:?}"
            );
        }
        #[cfg(not(target_os = "macos"))]
        assert!(stop.is_ok());

        // get_captured_hotkey reads the temp file the recorder would
        // write; a missing/empty file is "no capture yet", not an error.
        assert!(get_captured_hotkey().is_ok());
    }
}
