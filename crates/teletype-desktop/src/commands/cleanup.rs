//! B1: the Cleanup level commands.
//!
//! The level is a view over three existing `Settings` fields
//! (`remove_filler_words`, `filler_strength`, `polish_profile`); the logic
//! lives in `teletype_core::cleanup`. This module maps `Settings` to and from
//! the core types and exposes three commands:
//!
//! - `get_cleanup_level` returns `"off" | "light" | "standard" | "custom"`;
//! - `set_cleanup_level { level }` writes the level through the
//!   non-clobbering patch path (F7) and returns the new level;
//! - `get_cleanup_info` returns the level plus whether the current model is
//!   cleanup-only (F4), for the Cleanup tab's notice.
//!
//! `polish_skip_when_clean` is not written: it is an internal constant that
//! stays false (brain D050).

use tauri::{AppHandle, State};
use teletype_core::cleanup::{
    backtrack_enabled, cleanup_info, CleanupFields, CleanupInfo, CleanupLevel, CleanupLevelState,
};
use teletype_core::fillers::tiers::FillerStrength;

use super::{CommandError, CommandResult, FillerStrengthSetting, Settings, SettingsPatch};
use crate::AppState;

/// The fields the level reads, in core types.
pub(crate) fn cleanup_fields(settings: &Settings) -> CleanupFields {
    CleanupFields {
        remove_filler_words: settings.remove_filler_words,
        filler_strength: settings.filler_strength.to_core(),
        polish_profile: settings.polish_profile,
    }
}

/// Whether the backtrack pass runs for these settings. Every `Pipeline`
/// built from `Settings` takes its `backtrack_enabled` from here.
pub(crate) fn settings_backtrack_enabled(settings: &Settings) -> bool {
    backtrack_enabled(cleanup_fields(settings))
}

/// Inverse of `FillerStrengthSetting::to_core` for the strengths a level can
/// write. Total: `None` (no removal) is never written by a level and maps to
/// the shipped default.
fn strength_setting(core: FillerStrength) -> FillerStrengthSetting {
    match core {
        FillerStrength::Hesitations => FillerStrengthSetting::Light,
        FillerStrength::Fillers | FillerStrength::None => FillerStrengthSetting::Standard,
        FillerStrength::Full => FillerStrengthSetting::Strict,
    }
}

/// The patch that moves `current` to `level`. Only the three level fields can
/// appear in it, and a field is only set when its value changes, so a stale
/// caller can never revert anything else.
pub(crate) fn patch_for_level(current: &Settings, level: CleanupLevel) -> SettingsPatch {
    let before = cleanup_fields(current);
    let after = level.apply(before);
    SettingsPatch {
        remove_filler_words: Some(after.remove_filler_words),
        filler_strength: (after.filler_strength != before.filler_strength)
            .then(|| strength_setting(after.filler_strength)),
        polish_profile: Some(after.polish_profile),
        ..SettingsPatch::default()
    }
}

/// The level the stored settings read back as.
pub(crate) fn level_for(settings: &Settings) -> CleanupLevelState {
    CleanupLevelState::from_fields(cleanup_fields(settings))
}

/// The polish model id the info payload is computed for.
pub(crate) fn active_model_id(settings: &Settings) -> String {
    match settings.selected_llm_provider.as_str() {
        "openai-compat" => settings.openai_model.clone(),
        _ => settings.selected_llm_model.clone(),
    }
}

/// Builds the `get_cleanup_info` payload from settings.
pub(crate) fn info_for(settings: &Settings) -> CleanupInfo {
    cleanup_info(cleanup_fields(settings), &active_model_id(settings))
}

/// `"off" | "light" | "standard" | "custom"`.
#[tauri::command]
pub fn get_cleanup_level(state: State<'_, AppState>) -> CommandResult<CleanupLevelState> {
    Ok(level_for(&state.settings()))
}

/// Writes the level in one locked read-modify-write and returns the new
/// level. Rejects an unknown level instead of guessing.
#[tauri::command]
pub async fn set_cleanup_level(
    app: AppHandle,
    state: State<'_, AppState>,
    level: String,
) -> CommandResult<CleanupLevelState> {
    let level = CleanupLevel::parse(&level)
        .ok_or_else(|| CommandError::user("Unknown cleanup level. Use off, light or standard."))?;
    // Read and write under one lock: the patch is computed from the
    // snapshot it is applied to, so a half-applied level cannot be saved.
    let (new, old) = state.update_settings_with(|settings| {
        patch_for_level(settings, level).apply_to(settings);
    })?;
    super::settings::apply_settings_side_effects(&app, &state, &old, &new);
    Ok(level_for(&new))
}

/// The level plus the model facts the Cleanup tab needs.
#[tauri::command]
pub fn get_cleanup_info(state: State<'_, AppState>) -> CommandResult<CleanupInfo> {
    Ok(info_for(&state.settings()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::settings_registry::{Visibility, REGISTRY};
    use teletype_core::profile::PolishProfile;

    const LEVELS: [CleanupLevel; 3] = [
        CleanupLevel::Off,
        CleanupLevel::Light,
        CleanupLevel::Standard,
    ];

    fn with_level(level: CleanupLevel) -> Settings {
        let mut s = Settings::default();
        patch_for_level(&s, level).apply_to(&mut s);
        s
    }

    #[test]
    fn shipped_defaults_are_standard() {
        let s = Settings::default();
        assert_eq!(level_for(&s), CleanupLevelState::Standard);
        assert!(!s.polish_skip_when_clean);
        assert!(settings_backtrack_enabled(&s));
    }

    #[test]
    fn each_level_writes_the_existing_fields() {
        let off = with_level(CleanupLevel::Off);
        assert!(!off.remove_filler_words);
        assert_eq!(off.polish_profile, PolishProfile::Off);
        assert!(!settings_backtrack_enabled(&off));

        let light = with_level(CleanupLevel::Light);
        assert!(light.remove_filler_words);
        assert_eq!(light.filler_strength, FillerStrengthSetting::Standard);
        assert_eq!(light.polish_profile, PolishProfile::Clean);
        assert!(settings_backtrack_enabled(&light));

        let standard = with_level(CleanupLevel::Standard);
        assert!(standard.remove_filler_words);
        assert_eq!(standard.filler_strength, FillerStrengthSetting::Standard);
        assert_eq!(standard.polish_profile, PolishProfile::Natural);
        assert!(settings_backtrack_enabled(&standard));
    }

    #[test]
    fn levels_round_trip_and_never_touch_skip_when_clean() {
        for level in LEVELS {
            let s = with_level(level);
            assert_eq!(level_for(&s).key(), level.key());
            assert!(!s.polish_skip_when_clean, "{level:?}");
        }
    }

    #[test]
    fn hand_set_fields_read_back_as_custom_and_a_level_replaces_them() {
        let mut s = Settings {
            remove_filler_words: false,
            polish_profile: PolishProfile::Natural,
            ..Settings::default()
        };
        assert_eq!(level_for(&s), CleanupLevelState::Custom);
        s.remove_filler_words = true;
        s.filler_strength = FillerStrengthSetting::Strict;
        assert_eq!(level_for(&s), CleanupLevelState::Custom);
        patch_for_level(&s.clone(), CleanupLevel::Light).apply_to(&mut s);
        assert_eq!(level_for(&s), CleanupLevelState::Light);
        assert_eq!(s.filler_strength, FillerStrengthSetting::Standard);
    }

    #[test]
    fn off_keeps_the_saved_filler_strength() {
        let mut s = Settings {
            filler_strength: FillerStrengthSetting::Strict,
            ..Settings::default()
        };
        let patch = patch_for_level(&s, CleanupLevel::Off);
        assert!(patch.filler_strength.is_none());
        patch.apply_to(&mut s);
        assert_eq!(s.filler_strength, FillerStrengthSetting::Strict);
    }

    /// The patch carries only the three level fields, so it can never revert
    /// a field another screen saved in the meantime (F7).
    #[test]
    fn the_patch_names_only_the_level_fields() {
        for level in LEVELS {
            let patch = patch_for_level(&Settings::default(), level);
            let json = serde_json::to_value(&patch).unwrap();
            let set: Vec<String> = json
                .as_object()
                .unwrap()
                .iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, _)| k.clone())
                .collect();
            for key in &set {
                assert!(
                    ["removeFillerWords", "fillerStrength", "polishProfile"]
                        .contains(&key.as_str()),
                    "{level:?} patch touches {key}"
                );
            }
        }
    }

    #[test]
    fn a_level_change_leaves_every_other_field_alone() {
        let mut s = Settings {
            polish_max_change_percent: 12,
            auto_apply_transform: false,
            ..Settings::default()
        };
        s.polish_app_profiles
            .insert("slack".into(), PolishProfile::Structured);
        let before = s.clone();
        patch_for_level(&s.clone(), CleanupLevel::Off).apply_to(&mut s);
        assert_eq!(
            s.polish_max_change_percent,
            before.polish_max_change_percent
        );
        assert_eq!(s.auto_apply_transform, before.auto_apply_transform);
        assert_eq!(s.polish_app_profiles, before.polish_app_profiles);
        assert_eq!(s.filler_words, before.filler_words);
        assert_eq!(s.polish_rules, before.polish_rules);
    }

    /// The level writes exactly the registry rows marked Merged under
    /// `polish/cleanup`, so the registry and the level cannot drift.
    #[test]
    fn level_fields_match_the_merged_cleanup_rows_in_the_registry() {
        let mut merged: Vec<&str> = REGISTRY
            .iter()
            .filter(|m| m.visibility == Visibility::Merged && m.home == "polish/cleanup")
            .map(|m| m.field)
            .collect();
        merged.sort_unstable();
        assert_eq!(
            merged,
            ["filler_strength", "polish_profile", "remove_filler_words"]
        );
    }

    #[test]
    fn info_reports_cleanup_only_models() {
        let mut s = Settings {
            selected_llm_provider: "local-server".into(),
            selected_llm_model: "s1-mini".into(),
            ..Settings::default()
        };
        let info = info_for(&s);
        assert!(info.cleanup_only_model);
        assert!(info.light_equals_standard);
        assert!(info.notice.is_some());
        assert_eq!(info.level, CleanupLevelState::Standard);

        s.selected_llm_model = "qwen3.5-2b".into();
        let info = info_for(&s);
        assert!(!info.cleanup_only_model);
        assert!(info.notice.is_none());

        s.selected_llm_provider = "openai-compat".into();
        s.openai_model = "gpt-4o-mini".into();
        assert_eq!(info_for(&s).model_id, "gpt-4o-mini");
    }

    #[test]
    fn unknown_levels_are_rejected_by_parse() {
        assert!(CleanupLevel::parse("custom").is_none());
        assert!(CleanupLevel::parse("medium").is_none());
    }
}
