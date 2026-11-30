//! Cleanup level: one user-facing setting over three existing fields.
//!
//! The level is a view, not a new persisted value (spec
//! `docs/polish-settings-spec.md` section D). Picking a level writes
//! `remove_filler_words`, `filler_strength` and the global `polish_profile`;
//! reading it back derives the level from those fields, and reports
//! [`CleanupLevelState::Custom`] when they match no level.
//!
//! Owner decision Q1: Off stops only fillers, backtrack and the polish model.
//! Dictionary corrections, number formatting (ITN) and spoken punctuation keep
//! running at every level, so nothing here touches them.
//!
//! Every function in this module is total: any stored combination maps to a
//! level state, a ceiling and a backtrack flag, never to a panic or to "no
//! output". That is what keeps the raw-transcript rule intact (spec D3).

use serde::{Deserialize, Serialize};

use crate::fillers::tiers::FillerStrength;
use crate::profile::PolishProfile;
use crate::style::model_style;

/// The three levels a user can pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CleanupLevel {
    /// Types what was said: no filler removal, no backtrack, no model.
    Off,
    /// Removes ums and false starts and fixes punctuation (Clean contract).
    Light,
    /// Also fixes grammar and verb tense, rewords for clarity, reorders for
    /// readability and adds structure, keeping the speaker's tone.
    #[default]
    Standard,
}

/// What the stored fields read back as. `Custom` means the fields were set
/// individually (Advanced, or an older build) and match no level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CleanupLevelState {
    Off,
    Light,
    Standard,
    Custom,
}

/// The persisted fields a level reads and writes, in core types. The desktop
/// layer maps its `Settings` to and from this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CleanupFields {
    pub remove_filler_words: bool,
    pub filler_strength: FillerStrength,
    pub polish_profile: PolishProfile,
}

impl CleanupLevel {
    /// Stable wire key.
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Light => "light",
            Self::Standard => "standard",
        }
    }

    /// Parses a wire key. Unknown keys return `None` so a bad request is
    /// rejected instead of silently picking a different level.
    pub fn parse(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "off" => Some(Self::Off),
            "light" => Some(Self::Light),
            "standard" => Some(Self::Standard),
            _ => None,
        }
    }

    /// The fields this level writes onto `current`. Off leaves
    /// `filler_strength` as it was (removal is off, so the strength is moot
    /// and a later Light or Standard resets it anyway).
    pub fn apply(self, current: CleanupFields) -> CleanupFields {
        match self {
            Self::Off => CleanupFields {
                remove_filler_words: false,
                filler_strength: current.filler_strength,
                polish_profile: PolishProfile::Off,
            },
            Self::Light => CleanupFields {
                remove_filler_words: true,
                filler_strength: FillerStrength::Fillers,
                polish_profile: PolishProfile::Clean,
            },
            Self::Standard => CleanupFields {
                remove_filler_words: true,
                filler_strength: FillerStrength::Fillers,
                polish_profile: PolishProfile::Natural,
            },
        }
    }
}

impl CleanupLevelState {
    /// Stable wire key.
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Light => "light",
            Self::Standard => "standard",
            Self::Custom => "custom",
        }
    }

    /// Reads the level back from the stored fields (spec D1).
    pub fn from_fields(fields: CleanupFields) -> Self {
        let standard_strength = fields.filler_strength == FillerStrength::Fillers;
        match (fields.remove_filler_words, fields.polish_profile) {
            (false, PolishProfile::Off) => Self::Off,
            (true, PolishProfile::Clean) if standard_strength => Self::Light,
            (true, PolishProfile::Natural | PolishProfile::Structured) if standard_strength => {
                Self::Standard
            }
            _ => Self::Custom,
        }
    }
}

/// The highest profile any take may run under the user's global choice. This
/// is what makes the level a real ceiling (finding F1): the per-app category
/// table and the learning bandit resolve first, then [`crate::profile::cap_profile`]
/// clamps the result to this.
///
/// Off caps at Off, Clean caps at Clean, Natural and Structured do not cap
/// (Standard allows Structured for email and long documents).
pub fn ceiling_for(global: PolishProfile) -> PolishProfile {
    match global {
        PolishProfile::Off => PolishProfile::Off,
        PolishProfile::Clean => PolishProfile::Clean,
        PolishProfile::Natural | PolishProfile::Structured | PolishProfile::Transform => {
            PolishProfile::Structured
        }
    }
}

/// Whether the deterministic backtrack pass runs. Off disables it; every
/// other state (including Custom) keeps it on, which is today's behaviour.
pub fn backtrack_enabled(fields: CleanupFields) -> bool {
    CleanupLevelState::from_fields(fields) != CleanupLevelState::Off
}

/// User-visible notice for cleanup-only models (finding F4). No em dash.
pub const CLEANUP_ONLY_NOTICE: &str =
    "Your current model does Light cleanup. Pick a larger model for Standard.";

/// Payload for `get_cleanup_info`. Keys are camelCase on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupInfo {
    /// "off" | "light" | "standard" | "custom".
    pub level: CleanupLevelState,
    /// The active polish model id ("" when none is selected).
    pub model_id: String,
    /// True for S1-mini and SpeakoFlow Mini, which can only run the Clean
    /// contract.
    pub cleanup_only_model: bool,
    /// True when Light and Standard give the same result on this model.
    pub light_equals_standard: bool,
    /// Whether the backtrack pass runs at the current level.
    pub backtrack_enabled: bool,
    /// Notice the Cleanup tab shows, `None` when there is nothing to say.
    pub notice: Option<String>,
}

/// Builds the info payload. Total: any fields and any model id produce one.
pub fn cleanup_info(fields: CleanupFields, model_id: &str) -> CleanupInfo {
    let cleanup_only_model = model_style(model_id).cleanup_only;
    CleanupInfo {
        level: CleanupLevelState::from_fields(fields),
        model_id: model_id.to_string(),
        cleanup_only_model,
        light_equals_standard: cleanup_only_model,
        backtrack_enabled: backtrack_enabled(fields),
        notice: cleanup_only_model.then(|| CLEANUP_ONLY_NOTICE.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use FillerStrength::*;
    use PolishProfile::*;

    const ALL_STRENGTHS: [FillerStrength; 4] = [None, Hesitations, Fillers, Full];
    const ALL_PROFILES: [PolishProfile; 5] = [Clean, Natural, Structured, Transform, Off];
    const ALL_LEVELS: [CleanupLevel; 3] = [
        CleanupLevel::Off,
        CleanupLevel::Light,
        CleanupLevel::Standard,
    ];

    fn fields(remove: bool, strength: FillerStrength, profile: PolishProfile) -> CleanupFields {
        CleanupFields {
            remove_filler_words: remove,
            filler_strength: strength,
            polish_profile: profile,
        }
    }

    /// Every stored combination of the three fields.
    fn every_combination() -> Vec<CleanupFields> {
        let mut out = Vec::new();
        for remove in [false, true] {
            for strength in ALL_STRENGTHS {
                for profile in ALL_PROFILES {
                    out.push(fields(remove, strength, profile));
                }
            }
        }
        out
    }

    #[test]
    fn default_level_is_standard() {
        assert_eq!(CleanupLevel::default(), CleanupLevel::Standard);
    }

    #[test]
    fn off_writes_fillers_off_and_profile_off_and_keeps_strength() {
        let out = CleanupLevel::Off.apply(fields(true, Full, Natural));
        assert_eq!(out, fields(false, Full, Off));
    }

    #[test]
    fn light_writes_fillers_on_standard_strength_and_clean() {
        let out = CleanupLevel::Light.apply(fields(false, Full, Off));
        assert_eq!(out, fields(true, Fillers, Clean));
    }

    #[test]
    fn standard_writes_fillers_on_standard_strength_and_natural() {
        let out = CleanupLevel::Standard.apply(fields(false, Hesitations, Off));
        assert_eq!(out, fields(true, Fillers, Natural));
    }

    #[test]
    fn shipped_defaults_read_back_as_standard() {
        // Settings defaults: fillers on, strength standard, profile natural.
        assert_eq!(
            CleanupLevelState::from_fields(fields(true, Fillers, Natural)),
            CleanupLevelState::Standard
        );
    }

    #[test]
    fn read_back_follows_the_spec_table() {
        use CleanupLevelState as S;
        assert_eq!(S::from_fields(fields(false, Fillers, Off)), S::Off);
        assert_eq!(S::from_fields(fields(false, Full, Off)), S::Off);
        assert_eq!(S::from_fields(fields(true, Fillers, Clean)), S::Light);
        assert_eq!(S::from_fields(fields(true, Fillers, Natural)), S::Standard);
        assert_eq!(
            S::from_fields(fields(true, Fillers, Structured)),
            S::Standard
        );
        // Fillers off with a polishing profile is a hand-made mix.
        assert_eq!(S::from_fields(fields(false, Fillers, Natural)), S::Custom);
        // Strict strength is honoured but no longer offered.
        assert_eq!(S::from_fields(fields(true, Full, Natural)), S::Custom);
        // Fillers on with polish off.
        assert_eq!(S::from_fields(fields(true, Fillers, Off)), S::Custom);
        // Transform is never a global level.
        assert_eq!(S::from_fields(fields(true, Fillers, Transform)), S::Custom);
    }

    #[test]
    fn every_level_round_trips_from_any_starting_point() {
        for start in every_combination() {
            for level in ALL_LEVELS {
                let state = CleanupLevelState::from_fields(level.apply(start));
                assert_eq!(state.key(), level.key(), "{level:?} from {start:?}");
            }
        }
    }

    #[test]
    fn ceiling_by_global_profile() {
        assert_eq!(ceiling_for(Off), Off);
        assert_eq!(ceiling_for(Clean), Clean);
        assert_eq!(ceiling_for(Natural), Structured);
        assert_eq!(ceiling_for(Structured), Structured);
        assert_eq!(ceiling_for(Transform), Structured);
    }

    #[test]
    fn ceiling_per_level() {
        let base = fields(true, Fillers, Natural);
        assert_eq!(
            ceiling_for(CleanupLevel::Off.apply(base).polish_profile),
            Off
        );
        assert_eq!(
            ceiling_for(CleanupLevel::Light.apply(base).polish_profile),
            Clean
        );
        assert_eq!(
            ceiling_for(CleanupLevel::Standard.apply(base).polish_profile),
            Structured
        );
    }

    #[test]
    fn backtrack_is_off_only_at_level_off() {
        let base = fields(true, Fillers, Natural);
        assert!(!backtrack_enabled(CleanupLevel::Off.apply(base)));
        assert!(backtrack_enabled(CleanupLevel::Light.apply(base)));
        assert!(backtrack_enabled(CleanupLevel::Standard.apply(base)));
        // Custom keeps today's behaviour: backtrack on.
        assert!(backtrack_enabled(fields(false, Fillers, Natural)));
        assert!(backtrack_enabled(fields(true, Fillers, Off)));
    }

    #[test]
    fn level_keys_parse_and_reject_unknown() {
        for level in ALL_LEVELS {
            assert_eq!(CleanupLevel::parse(level.key()), Some(level));
        }
        assert_eq!(
            CleanupLevel::parse(" Standard "),
            Some(CleanupLevel::Standard)
        );
        assert_eq!(CleanupLevel::parse("custom"), Option::None);
        assert_eq!(CleanupLevel::parse("medium"), Option::None);
        assert_eq!(CleanupLevel::parse(""), Option::None);
    }

    #[test]
    fn level_serde_uses_lowercase_keys() {
        assert_eq!(
            serde_json::to_value(CleanupLevel::Light).unwrap(),
            serde_json::json!("light")
        );
        let parsed: CleanupLevel = serde_json::from_value(serde_json::json!("off")).unwrap();
        assert_eq!(parsed, CleanupLevel::Off);
        assert_eq!(
            serde_json::to_value(CleanupLevelState::Custom).unwrap(),
            serde_json::json!("custom")
        );
    }

    #[test]
    fn cleanup_only_models_report_light_equals_standard_with_a_notice() {
        for model in ["s1-mini", "speakoflow-mini"] {
            let info = cleanup_info(fields(true, Fillers, Natural), model);
            assert!(info.cleanup_only_model, "{model}");
            assert!(info.light_equals_standard, "{model}");
            assert_eq!(info.notice.as_deref(), Some(CLEANUP_ONLY_NOTICE));
            assert_eq!(info.level, CleanupLevelState::Standard);
            assert_eq!(info.model_id, model);
        }
    }

    #[test]
    fn instruction_models_have_no_notice() {
        for model in ["qwen3.5-2b", "qwen3.5-0.8b", "gpt-4o-mini", ""] {
            let info = cleanup_info(fields(true, Fillers, Natural), model);
            assert!(!info.cleanup_only_model, "{model}");
            assert!(!info.light_equals_standard, "{model}");
            assert_eq!(info.notice, Option::None);
        }
    }

    #[test]
    fn info_payload_has_the_camel_case_shape_the_ui_reads() {
        let info = cleanup_info(fields(false, Fillers, Off), "s1-mini");
        let json = serde_json::to_value(&info).unwrap();
        assert_eq!(json["level"], "off");
        assert_eq!(json["modelId"], "s1-mini");
        assert_eq!(json["cleanupOnlyModel"], true);
        assert_eq!(json["lightEqualsStandard"], true);
        assert_eq!(json["backtrackEnabled"], false);
        assert!(json["notice"].is_string());
    }

    /// Hard invariant: every function here is total. Any stored combination,
    /// with any model id, yields a state, a ceiling, a backtrack flag and an
    /// info payload without panicking, and the ceiling never exceeds what the
    /// global profile allows.
    #[test]
    fn every_level_function_is_total() {
        for f in every_combination() {
            let state = CleanupLevelState::from_fields(f);
            assert!(!state.key().is_empty());
            let ceiling = ceiling_for(f.polish_profile);
            assert_ne!(ceiling, Transform, "a ceiling is never Transform");
            let _ = backtrack_enabled(f);
            for model in [
                "",
                "s1-mini",
                "speakoflow-mini",
                "qwen3.5-2b",
                "mock",
                "x y z",
            ] {
                let info = cleanup_info(f, model);
                assert_eq!(info.level, state);
            }
            for level in ALL_LEVELS {
                let _ = level.apply(f);
            }
        }
    }
}
