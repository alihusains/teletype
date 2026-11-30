//! B2: Flow-style app category commands.
//!
//! The category to tone table, the browser and AI chat choices, and the
//! per-app overrides all live in the style store (`styles.json`), not in
//! `Settings`. The logic lives in `teletype_core::style_category`; this module
//! builds the payloads the Style tab reads and writes the store.
//!
//! Commands (every payload is camelCase):
//!
//! - `get_style_categories` returns [`StyleCategoriesView`];
//! - `set_category_style { category, style }` sets one row and returns the view;
//! - `set_category_flag { flag, value }` sets `applyInBrowsers` or
//!   `applyInAiChat` and returns the view;
//! - `list_app_style_overrides` returns `AppStyleOverride[]`;
//! - `set_app_style { appKey, style }` sets one app's style (a tone key or a
//!   style profile id) and returns the list;
//! - `remove_app_style_override { appKey }` removes one and returns the list;
//! - `get_app_style_resolution` reports the style the frontmost app gets now.
//!
//! Every successful write emits `settings-changed` so other windows and tabs
//! refetch; a rejected write emits nothing.

use serde::Serialize;
use tauri::{AppHandle, State};
use teletype_core::context::ApplicationContext;
use teletype_core::style::StyleProfileStore;
use teletype_core::style_category::{
    app_surface, is_reserved_app_key, model_supports_tone, resolve_take_style, AppSurface,
    StyleCategory, StyleSource, StyleTone,
};

use super::settings::SettingsChangedSink;
use super::{CommandError, CommandResult};
use crate::AppState;

/// One tone choice on a category row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToneOption {
    /// "auto" | "formal" | "casual" | "veryCasual" | "excited".
    pub tone: StyleTone,
    pub label: String,
    pub description: String,
    /// False when the current model cannot honour this tone (Excited on a
    /// cleanup-only or control-line model). The UI hides it (spec C3).
    pub available: bool,
}

/// One of the four category rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryRow {
    /// "personal" | "work" | "email" | "other".
    pub category: StyleCategory,
    pub label: String,
    /// The stored tone.
    pub tone: StyleTone,
    /// The tone a take actually runs with on the current model (Excited
    /// reads back as Auto on a model that cannot honour it).
    pub effective_tone: StyleTone,
    pub options: Vec<ToneOption>,
}

/// Payload for `get_style_categories` and the category setters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleCategoriesView {
    pub categories: Vec<CategoryRow>,
    /// Browsers follow "Everything else" when true, get no style when false.
    pub apply_in_browsers: bool,
    /// AI chat apps follow "Everything else" when true, none when false.
    pub apply_in_ai_chat: bool,
    /// The polish model the availability flags were computed for.
    pub model_id: String,
    /// Code editors and terminals never get a style; shown as a note.
    pub no_style_note: String,
}

/// One per-app override.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStyleOverride {
    /// Lowercased bundle id or app name.
    pub app_key: String,
    /// The stored style profile id.
    pub style_id: String,
    /// The built-in tone, `null` for a user-made style.
    pub tone: Option<StyleTone>,
    /// Display name ("a style that no longer exists" when the id is stale).
    pub style_name: String,
}

/// Payload for `get_app_style_resolution`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStyleResolution {
    pub app_name: String,
    pub app_id: String,
    /// "app" | "browser" | "aiChat" | "codeEditor" | "terminal".
    pub surface: AppSurface,
    /// `null` when the app gets no style.
    pub category: Option<StyleCategory>,
    pub tone: Option<StyleTone>,
    pub style_id: String,
    /// "explicit" | "appOverride" | "category" | "customGlobal" | "noStyle".
    pub source: StyleSource,
    /// True when Excited was swapped for Auto on this model.
    pub downgraded: bool,
}

const NO_STYLE_NOTE: &str = "Code editors and terminals get no style. Styles apply to English.";

/// Builds the view. Pure, so it is testable without `tauri::State`.
pub(crate) fn view_for(store: &StyleProfileStore, model_id: &str) -> StyleCategoriesView {
    let categories = StyleCategory::ALL
        .into_iter()
        .map(|category| {
            let tone = store.category_styles.get(category);
            let effective_tone = if model_supports_tone(model_id, tone) {
                tone
            } else {
                StyleTone::Auto
            };
            CategoryRow {
                category,
                label: category.label().to_string(),
                tone,
                effective_tone,
                options: category
                    .allowed_tones()
                    .iter()
                    .map(|&t| ToneOption {
                        tone: t,
                        label: t.label().to_string(),
                        description: t.description().to_string(),
                        available: model_supports_tone(model_id, t),
                    })
                    .collect(),
            }
        })
        .collect();
    StyleCategoriesView {
        categories,
        apply_in_browsers: store.apply_in_browsers,
        apply_in_ai_chat: store.apply_in_ai_chat,
        model_id: model_id.to_string(),
        no_style_note: NO_STYLE_NOTE.to_string(),
    }
}

/// The store with one category set. Rejects unknown keys and tones the
/// category does not offer.
pub(crate) fn with_category_style(
    store: &StyleProfileStore,
    category: &str,
    style: &str,
) -> Result<StyleProfileStore, String> {
    let category = StyleCategory::parse(category)
        .ok_or("Unknown category. Use personal, work, email or other.")?;
    let tone = StyleTone::parse(style)
        .ok_or("Unknown style. Use auto, formal, casual, veryCasual or excited.")?;
    let mut next = store.clone();
    next.category_styles = store.category_styles.with(category, tone)?;
    Ok(next)
}

/// The store with one surface flag set.
pub(crate) fn with_category_flag(
    store: &StyleProfileStore,
    flag: &str,
    value: bool,
) -> Result<StyleProfileStore, String> {
    let mut next = store.clone();
    match flag.trim().to_ascii_lowercase().as_str() {
        "applyinbrowsers" | "browsers" | "browser" => next.apply_in_browsers = value,
        "applyinaichat" | "aichat" | "ai_chat" | "ai-chat" => next.apply_in_ai_chat = value,
        _ => return Err("Unknown flag. Use applyInBrowsers or applyInAiChat.".into()),
    }
    Ok(next)
}

/// The per-app overrides, sorted by key.
pub(crate) fn overrides_for(store: &StyleProfileStore) -> Vec<AppStyleOverride> {
    store
        .app_style_overrides
        .iter()
        .map(|(key, id)| AppStyleOverride {
            app_key: key.clone(),
            style_id: id.clone(),
            tone: StyleTone::from_style_id(id),
            style_name: store
                .get(id)
                .map(|p| p.name.clone())
                .or_else(|| StyleTone::from_style_id(id).map(|t| t.label().to_string()))
                .unwrap_or_else(|| "a style that no longer exists".to_string()),
        })
        .collect()
}

/// The store with one app's style set. `style` is a tone key ("formal") or a
/// style profile id; an empty `style` removes the override. Category keys are
/// rejected as app keys.
pub(crate) fn with_app_style(
    store: &StyleProfileStore,
    app_key: &str,
    style: &str,
) -> Result<StyleProfileStore, String> {
    if is_reserved_app_key(app_key) {
        return Err(format!(
            "\"{}\" is a style category, not an app. Pick an app instead.",
            app_key.trim()
        ));
    }
    let style = style.trim();
    let id = match StyleTone::parse(style) {
        Some(tone) => tone.style_id().to_string(),
        None => style.to_string(),
    };
    let mut next = store.clone();
    next.set_app_style_override(app_key, &id)?;
    Ok(next)
}

/// The resolution report for one app. Uses the same resolver the pipeline
/// runs, so it cannot drift from what a take does.
pub(crate) fn resolution_for(
    store: &StyleProfileStore,
    app: &ApplicationContext,
    active_style: &str,
    model_id: &str,
) -> AppStyleResolution {
    let take = resolve_take_style(store, app, "", active_style, Some(model_id));
    AppStyleResolution {
        app_name: app.application_name.clone(),
        app_id: app.application_id.clone(),
        surface: app_surface(app),
        category: take.category,
        tone: take.tone,
        style_id: take.style_id,
        source: take.source,
        downgraded: take.downgraded,
    }
}

fn model_id(state: &AppState) -> String {
    super::cleanup::active_model_id(&state.settings())
}

/// Writes a store derived from the current snapshot. The derivation runs
/// inside the repo update, so a concurrent writer cannot be reverted.
fn write_store(
    state: &AppState,
    derive: impl FnOnce(&StyleProfileStore) -> Result<StyleProfileStore, String>,
) -> CommandResult<StyleProfileStore> {
    let mut outcome: Result<(), String> = Ok(());
    let saved = state.styles.update(|store| match derive(store) {
        Ok(next) => *store = next,
        Err(e) => outcome = Err(e),
    })?;
    outcome.map_err(CommandError::user)?;
    Ok((*saved).clone())
}

#[tauri::command]
pub fn get_style_categories(state: State<'_, AppState>) -> CommandResult<StyleCategoriesView> {
    Ok(view_for(&state.styles.get(), &model_id(&state)))
}

/// Sets one category row, then reports `settings-changed`.
pub(crate) fn set_category_style_in(
    state: &AppState,
    sink: &dyn SettingsChangedSink,
    category: &str,
    style: &str,
) -> CommandResult<StyleCategoriesView> {
    let store = write_store(state, |s| with_category_style(s, category, style))?;
    sink.settings_changed();
    Ok(view_for(&store, &model_id(state)))
}

/// Sets one surface flag, then reports `settings-changed`.
pub(crate) fn set_category_flag_in(
    state: &AppState,
    sink: &dyn SettingsChangedSink,
    flag: &str,
    value: bool,
) -> CommandResult<StyleCategoriesView> {
    let store = write_store(state, |s| with_category_flag(s, flag, value))?;
    sink.settings_changed();
    Ok(view_for(&store, &model_id(state)))
}

/// Sets one app's style (never empty), then reports `settings-changed`.
pub(crate) fn set_app_style_in(
    state: &AppState,
    sink: &dyn SettingsChangedSink,
    app_key: &str,
    style: &str,
) -> CommandResult<Vec<AppStyleOverride>> {
    if style.trim().is_empty() {
        return Err(CommandError::user(
            "Pick a style, or remove the override instead.",
        ));
    }
    let store = write_store(state, |s| with_app_style(s, app_key, style))?;
    sink.settings_changed();
    Ok(overrides_for(&store))
}

/// Removes one app's override, then reports `settings-changed`.
pub(crate) fn remove_app_style_override_in(
    state: &AppState,
    sink: &dyn SettingsChangedSink,
    app_key: &str,
) -> CommandResult<Vec<AppStyleOverride>> {
    let store = write_store(state, |s| with_app_style(s, app_key, ""))?;
    sink.settings_changed();
    Ok(overrides_for(&store))
}

#[tauri::command]
pub fn set_category_style(
    app: AppHandle,
    state: State<'_, AppState>,
    category: String,
    style: String,
) -> CommandResult<StyleCategoriesView> {
    set_category_style_in(&state, &app, &category, &style)
}

#[tauri::command]
pub fn set_category_flag(
    app: AppHandle,
    state: State<'_, AppState>,
    flag: String,
    value: bool,
) -> CommandResult<StyleCategoriesView> {
    set_category_flag_in(&state, &app, &flag, value)
}

#[tauri::command]
pub fn list_app_style_overrides(
    state: State<'_, AppState>,
) -> CommandResult<Vec<AppStyleOverride>> {
    Ok(overrides_for(&state.styles.get()))
}

#[tauri::command]
pub fn set_app_style(
    app: AppHandle,
    state: State<'_, AppState>,
    app_key: String,
    style: String,
) -> CommandResult<Vec<AppStyleOverride>> {
    set_app_style_in(&state, &app, &app_key, &style)
}

#[tauri::command]
pub fn remove_app_style_override(
    app: AppHandle,
    state: State<'_, AppState>,
    app_key: String,
) -> CommandResult<Vec<AppStyleOverride>> {
    remove_app_style_override_in(&state, &app, &app_key)
}

#[tauri::command]
pub fn get_app_style_resolution(state: State<'_, AppState>) -> CommandResult<AppStyleResolution> {
    let app = state.platform.active_application().unwrap_or_default();
    let settings = state.settings();
    Ok(resolution_for(
        &state.styles.get(),
        &app,
        &settings.active_style_profile,
        &super::cleanup::active_model_id(&settings),
    ))
}

#[cfg(test)]
#[path = "style_categories_tests.rs"]
mod tests;
