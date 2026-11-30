//! B4: the hidden-settings line and its reset button.
//!
//! Settings the registry marks `Internal` are internal constants with no
//! control anywhere, so a non-default saved value can change behaviour with
//! nothing on screen to explain it. Two commands expose and undo that:
//!
//! - `get_hidden_settings_diff()` lists every `Internal` field whose current
//!   value differs from `Settings::default()`, as
//!   `[{ field, visibility, scope, current, default }]` (`field` is the
//!   camelCase wire key; `visibility` is always `"internal"` and is kept for
//!   wire compatibility);
//! - `reset_hidden_settings({ scope })` resets exactly those fields in one
//!   scope (`"polish"` or `"settings"`) under the settings lock, fires the
//!   usual side effects and `settings-changed`, and returns the new diff.
//!
//! `Advanced` rows are never listed and never reset here: the user can see
//! and edit them in Advanced, and many are user-authored (prompt override,
//! custom instructions, filler words, per-app profiles, hotkeys), so a reset
//! would destroy work (docs/polish-settings-spec.md section A). `Visible`,
//! `Merged`, `FeatureScreen` and `Auto` rows are never listed either.

use serde::Serialize;
use serde_json::{Map, Value};
use tauri::{AppHandle, State};

use super::settings_registry::{SettingMeta, Visibility, REGISTRY};
use super::{CommandError, CommandResult, Settings};
use crate::AppState;

/// `Internal` fields that belong to the Polish screen even though they have
/// no home (docs/polish-settings-spec.md section A).
const POLISH_INTERNAL_FIELDS: &[&str] = &[
    "polish_gate_enabled",
    "polish_gate_threshold_words",
    "polish_whole_text_at_end",
    "polish_skip_when_clean",
    "restore_emoji",
    "spoken_emoji",
    "spoken_punctuation",
    "learn_undo_secs",
];

/// Which reset button owns a hidden field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HiddenScope {
    /// Registry homes under `polish/` plus [`POLISH_INTERNAL_FIELDS`].
    Polish,
    /// Every other `Internal` field.
    Settings,
}

impl HiddenScope {
    /// Parses the wire value, rejecting anything else.
    pub fn parse(raw: &str) -> CommandResult<Self> {
        match raw {
            "polish" => Ok(Self::Polish),
            "settings" => Ok(Self::Settings),
            other => Err(CommandError::user(format!(
                "Unknown hidden-settings scope \"{other}\". Use polish or settings."
            ))),
        }
    }
}

/// One row of `get_hidden_settings_diff`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HiddenSettingDiff {
    /// The camelCase wire key, as `get_settings` emits it.
    pub field: String,
    /// Always `"internal"`; kept on the wire for compatibility.
    pub visibility: &'static str,
    /// The reset button that owns the field.
    pub scope: HiddenScope,
    pub current: Value,
    pub default: Value,
}

/// The scope of a registry row, or `None` when the row is not an internal
/// constant. `Advanced` rows have a control in Advanced and are not hidden.
fn hidden_scope(meta: &SettingMeta) -> Option<HiddenScope> {
    match meta.visibility {
        Visibility::Internal => {
            if meta.home.starts_with("polish/") || POLISH_INTERNAL_FIELDS.contains(&meta.field) {
                Some(HiddenScope::Polish)
            } else {
                Some(HiddenScope::Settings)
            }
        }
        Visibility::Advanced
        | Visibility::Visible
        | Visibility::Merged
        | Visibility::FeatureScreen
        | Visibility::Auto => None,
    }
}

fn visibility_label(v: Visibility) -> &'static str {
    match v {
        Visibility::Advanced => "advanced",
        Visibility::Internal => "internal",
        Visibility::Visible => "visible",
        Visibility::Merged => "merged",
        Visibility::FeatureScreen => "featureScreen",
        Visibility::Auto => "auto",
    }
}

/// `snake_case` field name to the camelCase key serde emits.
fn wire_key(snake: &str) -> String {
    let mut out = String::with_capacity(snake.len());
    let mut upper = false;
    for c in snake.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

fn to_object(settings: &Settings) -> CommandResult<Map<String, Value>> {
    match serde_json::to_value(settings) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(CommandError::internal(
            "Settings did not serialise to an object",
        )),
        Err(e) => Err(CommandError::internal(format!(
            "Settings did not serialise: {e}"
        ))),
    }
}

/// Every hidden field whose value differs from `Settings::default()`, in
/// registry (struct) order.
pub(crate) fn hidden_settings_diff(current: &Settings) -> CommandResult<Vec<HiddenSettingDiff>> {
    let now = to_object(current)?;
    let defaults = to_object(&Settings::default())?;
    let mut out = Vec::new();
    for meta in REGISTRY {
        let Some(scope) = hidden_scope(meta) else {
            continue;
        };
        let key = wire_key(meta.field);
        let (Some(cur), Some(def)) = (now.get(&key), defaults.get(&key)) else {
            return Err(CommandError::internal(format!(
                "registry field {} has no wire key {key}",
                meta.field
            )));
        };
        if cur != def {
            out.push(HiddenSettingDiff {
                field: key,
                visibility: visibility_label(meta.visibility),
                scope,
                current: cur.clone(),
                default: def.clone(),
            });
        }
    }
    Ok(out)
}

/// `current` with every differing hidden field in `scope` put back to its
/// default. Nothing else changes.
pub(crate) fn reset_hidden_settings_in(
    current: &Settings,
    scope: HiddenScope,
) -> CommandResult<Settings> {
    let diff = hidden_settings_diff(current)?;
    let mut doc = to_object(current)?;
    for row in diff.into_iter().filter(|r| r.scope == scope) {
        doc.insert(row.field, row.default);
    }
    serde_json::from_value(Value::Object(doc))
        .map_err(|e| CommandError::internal(format!("reset settings did not parse: {e}")))
}

/// The locked read-modify-write behind `reset_hidden_settings`. Returns
/// `(new, old)` like the other settings writers.
pub(crate) fn reset_hidden_in_state(
    state: &AppState,
    scope: HiddenScope,
) -> CommandResult<(Settings, Settings)> {
    let mut failure: Option<CommandError> = None;
    let (new, old) =
        state.update_settings_with(|settings| match reset_hidden_settings_in(settings, scope) {
            Ok(next) => *settings = next,
            Err(e) => failure = Some(e),
        })?;
    match failure {
        Some(e) => Err(e),
        None => Ok((new, old)),
    }
}

/// Hidden fields that differ from their defaults.
#[tauri::command]
pub fn get_hidden_settings_diff(
    state: State<'_, AppState>,
) -> CommandResult<Vec<HiddenSettingDiff>> {
    hidden_settings_diff(&state.settings())
}

/// Resets the differing hidden fields in `scope` (`"polish"` or
/// `"settings"`) and returns the new diff across both scopes.
#[tauri::command]
pub async fn reset_hidden_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    scope: String,
) -> CommandResult<Vec<HiddenSettingDiff>> {
    let scope = HiddenScope::parse(&scope)?;
    let (new, old) = reset_hidden_in_state(&state, scope)?;
    super::settings::apply_settings_side_effects(&app, &state, &old, &new);
    hidden_settings_diff(&new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::settings_registry::meta_for;

    fn fields(diff: &[HiddenSettingDiff]) -> Vec<&str> {
        diff.iter().map(|d| d.field.as_str()).collect()
    }

    #[test]
    fn diff_is_empty_on_defaults() {
        assert!(hidden_settings_diff(&Settings::default())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn every_registry_field_has_a_wire_key() {
        let map = to_object(&Settings::default()).unwrap();
        for meta in REGISTRY {
            assert!(
                map.contains_key(&wire_key(meta.field)),
                "{} serialises under a different key than {}",
                meta.field,
                wire_key(meta.field)
            );
        }
    }

    #[test]
    fn diff_lists_a_changed_internal_field_but_never_an_advanced_one() {
        let s = Settings {
            polish_gate_enabled: false, // Internal, polish
            restore_clipboard: false,   // Advanced: visible in Advanced
            ..Settings::default()
        };
        let diff = hidden_settings_diff(&s).unwrap();
        assert_eq!(fields(&diff), vec!["polishGateEnabled"]);
        let gate = &diff[0];
        assert_eq!(gate.visibility, "internal");
        assert_eq!(gate.scope, HiddenScope::Polish);
        let wire = serde_json::to_value(gate).unwrap();
        assert_eq!(
            wire,
            serde_json::json!({
                "field": "polishGateEnabled",
                "visibility": "internal",
                "scope": "polish",
                "current": false,
                "default": true,
            })
        );
    }

    #[test]
    fn diff_ignores_visible_merged_feature_and_auto_rows() {
        let s = Settings {
            hotkey: "Ctrl+Shift+D".into(), // Visible
            remove_filler_words: !Settings::default().remove_filler_words, // Merged
            dictionary_enabled: false,     // FeatureScreen
            has_completed_onboarding: true, // Auto
            ..Settings::default()
        };
        assert!(hidden_settings_diff(&s).unwrap().is_empty());
    }

    /// User-authored values the user can see and edit in Advanced. Spec
    /// section A: "Reset hidden settings" never touches them.
    fn advanced_user_values() -> Settings {
        let d = Settings::default();
        let mut profiles = d.polish_app_profiles.clone();
        profiles.insert(
            "com.example.notes".into(),
            teletype_core::profile::PolishProfile::Structured,
        );
        let mut langs = d.app_language_overrides.clone();
        langs.insert("com.example.chat".into(), "de".into());
        let mut rules = d.polish_rules.clone();
        rules.insert("my-rule".into(), true);
        let mut filler = d.filler_words.clone();
        filler.push("basically".into());
        Settings {
            polish_prompt_override: Some("Keep it short.".into()),
            filler_words: filler,
            polish_app_profiles: profiles,
            polish_rules: rules,
            auto_apply_transform: !d.auto_apply_transform,
            app_language_overrides: langs,
            cancel_hotkey: "Ctrl+Alt+X".into(),
            paste_last_hotkey: "Ctrl+Alt+V".into(),
            polish_max_change_percent: 90,
            restore_clipboard: false,
            ..d
        }
    }

    #[test]
    fn diff_never_lists_advanced_user_values() {
        assert!(hidden_settings_diff(&advanced_user_values())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn reset_in_either_scope_leaves_advanced_user_values_untouched() {
        let before = Settings {
            polish_gate_enabled: false, // Internal, polish
            duck_level: 0.7,            // Internal, settings
            ..advanced_user_values()
        };
        let after = reset_hidden_settings_in(&before, HiddenScope::Polish).unwrap();
        let after = reset_hidden_settings_in(&after, HiddenScope::Settings).unwrap();
        assert!(hidden_settings_diff(&after).unwrap().is_empty());
        assert_eq!(
            after,
            advanced_user_values(),
            "only the Internal rows were reset"
        );
    }

    fn scattered() -> Settings {
        Settings {
            polish_gate_enabled: false,    // Internal, polish
            polish_max_change_percent: 90, // Advanced, polish/advanced
            restore_clipboard: false,      // Advanced, settings/system
            duck_level: 0.7,               // Internal, settings
            hotkey: "Ctrl+Shift+D".into(), // Visible
            dictionary_enabled: false,     // FeatureScreen
            ..Settings::default()
        }
    }

    #[test]
    fn reset_polish_restores_only_polish_internal_fields() {
        let after = reset_hidden_settings_in(&scattered(), HiddenScope::Polish).unwrap();
        let d = Settings::default();
        assert_eq!(after.polish_gate_enabled, d.polish_gate_enabled);
        assert_eq!(after.polish_max_change_percent, 90, "Advanced untouched");
        assert!(!after.restore_clipboard, "Advanced untouched");
        assert!((after.duck_level - 0.7).abs() < f32::EPSILON);
        assert_eq!(after.hotkey, "Ctrl+Shift+D", "Visible untouched");
        assert!(!after.dictionary_enabled, "FeatureScreen untouched");
        assert_eq!(
            fields(&hidden_settings_diff(&after).unwrap()),
            vec!["duckLevel"]
        );
    }

    #[test]
    fn reset_settings_then_polish_restores_every_internal_default() {
        let mid = reset_hidden_settings_in(&scattered(), HiddenScope::Settings).unwrap();
        assert!((mid.duck_level - Settings::default().duck_level).abs() < f32::EPSILON);
        assert!(!mid.polish_gate_enabled, "polish scope untouched");
        let after = reset_hidden_settings_in(&mid, HiddenScope::Polish).unwrap();
        assert!(hidden_settings_diff(&after).unwrap().is_empty());
        let expected = Settings {
            hotkey: "Ctrl+Shift+D".into(),
            dictionary_enabled: false,
            polish_max_change_percent: 90,
            restore_clipboard: false,
            ..Settings::default()
        };
        assert_eq!(after, expected, "only the Internal fields were reset");
    }

    #[test]
    fn reset_goes_through_the_locked_store() {
        let state = AppState::for_tests();
        state
            .update_settings_with(|s| *s = scattered())
            .expect("seed");
        let (new, old) = reset_hidden_in_state(&state, HiddenScope::Settings).unwrap();
        assert!((old.duck_level - 0.7).abs() < f32::EPSILON);
        assert!((new.duck_level - Settings::default().duck_level).abs() < f32::EPSILON);
        assert!(!new.restore_clipboard, "Advanced untouched");
        assert_eq!(state.settings(), new, "the reset was persisted");
        assert_eq!(new.hotkey, "Ctrl+Shift+D");
    }

    #[test]
    fn scope_parse_rejects_unknown_values() {
        assert_eq!(HiddenScope::parse("polish").unwrap(), HiddenScope::Polish);
        assert_eq!(
            HiddenScope::parse("settings").unwrap(),
            HiddenScope::Settings
        );
        assert_eq!(HiddenScope::parse("all").unwrap_err().code, "E_REQUEST");
    }

    #[test]
    fn polish_internal_list_names_internal_rows() {
        for f in POLISH_INTERNAL_FIELDS {
            assert_eq!(
                meta_for(f).map(|m| m.visibility),
                Some(Visibility::Internal),
                "{f}"
            );
        }
    }

    #[test]
    fn every_polish_home_lands_in_the_polish_scope() {
        for meta in REGISTRY {
            if let Some(scope) = hidden_scope(meta) {
                let polish = meta.home.starts_with("polish/")
                    || POLISH_INTERNAL_FIELDS.contains(&meta.field);
                assert_eq!(scope == HiddenScope::Polish, polish, "{}", meta.field);
            }
        }
    }
}
