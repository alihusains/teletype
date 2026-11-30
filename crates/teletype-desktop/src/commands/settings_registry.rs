//! Settings visibility registry.
//!
//! Every field on `commands::Settings` must have exactly one row here that
//! says whether a customer ever sees it, and where. The source of truth for
//! the dispositions is `docs/polish-settings-spec.md` section A. Nothing is
//! deleted from the on-disk format: hiding a field only changes the UI, so a
//! saved value is still read and honoured.
//!
//! The guard tests at the bottom fail the build when a field is added to
//! `Settings` without a row, when a row names a field that no longer exists,
//! or when the tally drifts from the spec. That is the point: a new setting
//! is a product decision, not a free addition.

// Read in production by `hidden_settings.rs` (the hidden-settings diff and
// reset commands walk `REGISTRY` and match on `Visibility`), and by the guard
// tests below.

/// How a setting is exposed to the customer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// Has its own control on a main tab.
    Visible,
    /// No control of its own: one visible control (for example the Cleanup
    /// level) writes it.
    Merged,
    /// Stays on the screen that owns the feature (Models, Dictionary,
    /// AutoText, Command Mode, Notetaker).
    FeatureScreen,
    /// Inside a collapsed Advanced area, closed by default.
    Advanced,
    /// No control anywhere. A saved non-default value is still honoured.
    Internal,
    /// State or a value the app derives. Never a control.
    Auto,
}

/// One registry row.
#[derive(Clone, Copy, Debug)]
pub struct SettingMeta {
    /// The Rust field name on `Settings` (snake_case).
    pub field: &'static str,
    pub visibility: Visibility,
    /// Where the control lives after the consolidation. Empty for
    /// `Internal` and `Auto`.
    pub home: &'static str,
}

const fn row(field: &'static str, visibility: Visibility, home: &'static str) -> SettingMeta {
    SettingMeta {
        field,
        visibility,
        home,
    }
}

use Visibility::{Advanced, Auto, FeatureScreen, Internal, Merged, Visible};

/// All 79 `Settings` fields, in struct order.
pub const REGISTRY: &[SettingMeta] = &[
    row("hotkey", Visible, "settings/general"),
    row("recording_mode", Visible, "settings/general"),
    row("selected_speech_model", FeatureScreen, "models"),
    row("speech_engine", Auto, ""),
    row("language", Visible, "settings/general"),
    row("input_device", Visible, "settings/general"),
    row("restore_clipboard", Advanced, "settings/system"),
    row("keep_text_on_clipboard", Advanced, "settings/system"),
    row("auto_apply_transform", Advanced, "polish/advanced"),
    row("show_tray_icon", Visible, "settings/system"),
    row("has_completed_onboarding", Auto, ""),
    row("selected_llm_model", FeatureScreen, "models"),
    row("typing_autotext_enabled", FeatureScreen, "autotext"),
    row("autotext_timing", FeatureScreen, "autotext"),
    row("remove_filler_words", Merged, "polish/cleanup"),
    row("filler_words", Advanced, "polish/advanced"),
    row("filler_strength", Merged, "polish/cleanup"),
    row("pill_position", Visible, "settings/system"),
    row("always_show_pill", Visible, "settings/system"),
    row("active_style_profile", Merged, "polish/style"),
    row("scratchpad_enabled", FeatureScreen, "notetaker"),
    row("app_icon", Advanced, "settings/system"),
    row("transcripts_dir", Visible, "settings/privacy"),
    row("save_recordings", Visible, "settings/privacy"),
    row("selected_llm_provider", Auto, ""),
    row("openai_base_url", FeatureScreen, "models"),
    row("openai_model", FeatureScreen, "models"),
    row("enable_developer_tab", Visible, "settings/experimental"),
    row("send_crash_reports", Visible, "settings/privacy"),
    row("command_mode_enabled", Visible, "settings/experimental"),
    row("command_decider_model", FeatureScreen, "command-mode"),
    row("pill_style", Visible, "settings/system"),
    row("vad_auto_stop", Advanced, "settings/general"),
    row("vad_silence_ms", Advanced, "settings/general"),
    row("polish_gate_enabled", Internal, ""),
    row("polish_gate_threshold_words", Internal, ""),
    row("polish_max_change_percent", Advanced, "polish/advanced"),
    row("polish_profile", Merged, "polish/cleanup"),
    row("polish_app_profiles", Advanced, "polish/advanced"),
    row("app_language_overrides", Advanced, "settings/general"),
    row("restore_emoji", Internal, ""),
    row("spoken_emoji", Internal, ""),
    row("spoken_punctuation", Internal, ""),
    row("enabled_packs", FeatureScreen, "dictionary"),
    row("theme", Visible, "settings/system"),
    row("reduce_motion", Auto, ""),
    row("live_preview_enabled", Advanced, "settings/system"),
    row("play_recording_sounds", Visible, "settings/system"),
    row("recording_sound", Advanced, "settings/system"),
    row("cancel_hotkey", Advanced, "settings/general"),
    row("smart_insertion", Internal, ""),
    row("warm_engine_policy", Internal, ""),
    row("match_strictness", FeatureScreen, "dictionary"),
    row("dictionary_enabled", FeatureScreen, "dictionary"),
    row("polish_rules", Advanced, "polish/advanced"),
    row("list_style", Advanced, "polish/advanced"),
    row("polish_custom_instructions", Advanced, "polish/advanced"),
    row("polish_prompt_override", Advanced, "polish/advanced"),
    row("date_format", FeatureScreen, "autotext"),
    row("quick_add_hotkey", FeatureScreen, "dictionary"),
    row("show_language_coach", Advanced, "settings/system"),
    row("command_hotkey", FeatureScreen, "command-mode"),
    row("paste_last_hotkey", Advanced, "settings/general"),
    row("command_wake_phrase", FeatureScreen, "command-mode"),
    row("noise_reduction_enabled", Advanced, "settings/general"),
    row("pending_notice", Auto, ""),
    row("crash_notice", Auto, ""),
    row("polish_whole_text_at_end", Internal, ""),
    row("polish_skip_when_clean", Internal, ""),
    row("instant_start", Visible, "settings/experimental"),
    row("prefer_builtin_mic_with_bt", Internal, ""),
    row("audio_conditioning", Internal, ""),
    row("learn_from_edits", Visible, "polish/learning"),
    row("learn_undo_secs", Internal, ""),
    row("learn_names_from_screen", Internal, ""),
    row("keep_audio_for_self_tests", Internal, ""),
    row("duck_other_audio", Advanced, "settings/general"),
    row("duck_level", Internal, ""),
    row("pause_media_while_dictating", Advanced, "settings/general"),
];

/// Look up a field's row. Test-only: production code walks `REGISTRY`.
#[cfg(test)]
pub fn meta_for(field: &str) -> Option<&'static SettingMeta> {
    REGISTRY.iter().find(|m| m.field == field)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Field names of `pub struct Settings { .. }`, honouring `#[serde(skip..)]`
    /// the same way `tests/settings_reachability.rs` does.
    fn settings_fields(src: &str) -> Vec<String> {
        struct_fields(src, "pub struct Settings {")
    }

    /// Field names of the struct whose header line is `needle`.
    fn struct_fields(src: &str, needle: &str) -> Vec<String> {
        let start = src
            .find(needle)
            .unwrap_or_else(|| panic!("`{needle}` in commands.rs"));
        let body_start = start + needle.len();
        let end = body_start
            + src[body_start..]
                .find("\n}")
                .unwrap_or_else(|| panic!("end of `{needle}`"));
        let mut pending_skip = false;
        let mut out = Vec::new();
        for line in src[body_start..end].lines() {
            let l = line.trim();
            if let Some(attr) = l
                .strip_prefix("#[serde(")
                .and_then(|a| a.strip_suffix(")]"))
            {
                pending_skip = attr.split(',').any(|p| {
                    let p = p.trim();
                    p == "skip" || p.starts_with("skip_")
                });
                continue;
            }
            if let Some(rest) = l.strip_prefix("pub ") {
                let skipped = std::mem::take(&mut pending_skip);
                if skipped {
                    continue;
                }
                if let Some((name, _)) = rest.split_once(':') {
                    out.push(name.trim().to_string());
                }
            }
        }
        out
    }

    fn real_fields() -> Vec<String> {
        settings_fields(include_str!("../commands.rs"))
    }

    #[test]
    fn parser_reads_a_synthetic_struct() {
        let src = "pub struct Settings {\n    pub a: u8,\n    #[serde(skip)]\n    pub b: u8,\n    /// doc\n    pub c: String,\n}\n";
        assert_eq!(settings_fields(src), vec!["a".to_string(), "c".to_string()]);
    }

    #[test]
    fn every_settings_field_has_exactly_one_registry_row() {
        let fields: BTreeSet<String> = real_fields().into_iter().collect();
        let rows: Vec<&str> = REGISTRY.iter().map(|m| m.field).collect();
        let row_set: BTreeSet<String> = rows.iter().map(|s| s.to_string()).collect();

        assert_eq!(rows.len(), row_set.len(), "duplicate registry rows");
        let missing: Vec<_> = fields.difference(&row_set).collect();
        let stale: Vec<_> = row_set.difference(&fields).collect();
        assert!(
            missing.is_empty(),
            "Settings field(s) with no row in settings_registry.rs: {missing:?}. A new \
             setting is a product decision: add a row saying whether and where a customer \
             sees it (docs/polish-settings-spec.md section A)."
        );
        assert!(
            stale.is_empty(),
            "registry row(s) for fields that no longer exist on Settings: {stale:?}"
        );
    }

    /// B4 guard: `update_settings_patch` can only write what `SettingsPatch`
    /// carries. A persisted field without a patch counterpart used to be
    /// dropped silently by serde while the command still reported success.
    #[test]
    fn every_settings_field_has_a_patch_counterpart() {
        let src = include_str!("../commands.rs");
        let fields: BTreeSet<String> = settings_fields(src).into_iter().collect();
        let patch: BTreeSet<String> = struct_fields(src, "pub struct SettingsPatch {")
            .into_iter()
            .collect();
        assert!(fields.len() > 50, "Settings parser found too few fields");
        let missing: Vec<_> = fields.difference(&patch).collect();
        assert!(
            missing.is_empty(),
            "Settings field(s) with no SettingsPatch counterpart: {missing:?}. Add each \
             one to `pub struct SettingsPatch` (as `Option<T>`) AND to the `apply!` list in \
             `SettingsPatch::apply_to` in crates/teletype-desktop/src/commands.rs, or the UI's \
             update_settings_patch write for it is rejected as an unknown key."
        );
        let stale: Vec<_> = patch.difference(&fields).collect();
        assert!(
            stale.is_empty(),
            "SettingsPatch field(s) that are not Settings fields: {stale:?}"
        );
    }

    /// The `apply!` list must name every patch field, or a carried value is
    /// parsed and then dropped.
    #[test]
    fn every_patch_field_is_applied() {
        let src = include_str!("../commands.rs");
        let patch = struct_fields(src, "pub struct SettingsPatch {");
        let missing: Vec<_> = patch
            .iter()
            .filter(|f| !src.contains(&format!("apply!({f});")))
            .collect();
        assert!(
            missing.is_empty(),
            "SettingsPatch field(s) never applied in SettingsPatch::apply_to: {missing:?}. \
             Add `apply!(<field>);` for each."
        );
    }

    #[test]
    fn registry_follows_struct_order() {
        let fields = real_fields();
        let rows: Vec<&str> = REGISTRY.iter().map(|m| m.field).collect();
        assert_eq!(fields.iter().map(String::as_str).collect::<Vec<_>>(), rows);
    }

    #[test]
    fn homes_are_set_exactly_when_a_control_exists() {
        for m in REGISTRY {
            let hidden = matches!(m.visibility, Internal | Auto);
            assert_eq!(
                m.home.is_empty(),
                hidden,
                "{}: Internal and Auto rows have no home, every other row needs one",
                m.field
            );
        }
    }

    #[test]
    fn tally_matches_the_spec() {
        let count = |v: Visibility| REGISTRY.iter().filter(|m| m.visibility == v).count();
        assert_eq!(REGISTRY.len(), 79);
        assert_eq!(count(Visible), 17, "Visible");
        assert_eq!(count(Merged), 4, "Merged");
        assert_eq!(count(FeatureScreen), 15, "FeatureScreen");
        assert_eq!(count(Advanced), 22, "Advanced");
        assert_eq!(count(Internal), 15, "Internal");
        assert_eq!(count(Auto), 6, "Auto");
    }

    #[test]
    fn meta_for_finds_rows() {
        assert_eq!(
            meta_for("polish_gate_enabled").map(|m| m.visibility),
            Some(Internal)
        );
        assert!(meta_for("no_such_field").is_none());
    }
}
