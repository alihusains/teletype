//! Tiers and the feature table.
//!
//! One table, one place. Every [`Feature`] has exactly one row in
//! [`FEATURE_TABLE`], and `feature_table_covers_every_feature` fails the build
//! if a new feature is added without deciding its tier. That mirrors the
//! settings-registry tally test: a new knob cannot slip in ungated.
//!
//! A gate hides a feature. It never breaks a take, never blocks a paste, and
//! never loses text. This crate only answers "is this allowed"; the pipeline's
//! fallback path must stay outside every gate.

use serde::{Deserialize, Serialize};

/// What the account has paid for. Ordered: a higher tier includes every lower
/// one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// No account, or an account with no active subscription.
    #[default]
    Free,
    /// $2.99/mo or $23.99/yr.
    Pro,
    /// $5.99/mo or $49.99/yr. Pro plus metered cloud polish.
    ProCloud,
}

impl Tier {
    /// The wire name used by the service and the RevenueCat product mapping.
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Free => "free",
            Tier::Pro => "pro",
            Tier::ProCloud => "pro_cloud",
        }
    }

    /// Parse a tier from the service, case-insensitively. Unknown strings are
    /// `None` rather than `Free`, so a typo in the service shows up as a bug and
    /// not as a silent downgrade.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "free" => Some(Tier::Free),
            "pro" => Some(Tier::Pro),
            "pro_cloud" | "procloud" | "pro-plus-cloud" => Some(Tier::ProCloud),
            _ => None,
        }
    }
}

/// Every gated or free capability. Add a variant, and the coverage test tells
/// you to give it a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    /// Hold-to-talk dictation. Never gated; the reason the product exists.
    DictationCore,
    /// Deterministic cleanup. Runs before any model; gating it makes Free a demo.
    CleanupDeterministic,
    /// Personal dictionary.
    Dictionary,
    /// AutoText expansions.
    AutoText,
    /// Transcript history.
    History,
    /// Insights over history.
    Insights,
    /// Manual corrections, which stay free.
    LearningManual,
    /// One file transcribed by hand.
    FileTranscriptionSingle,
    /// Small local polish model (S1-mini class).
    PolishLocalBasic,
    /// Larger local polish models, per app.
    PolishLocalPremium,
    /// Per-app style routing.
    StylePerAppRouting,
    /// The automatic learning bandit.
    LearningLoop,
    /// Voice to action.
    CommandMode,
    /// A queue of files.
    FileTranscriptionBatch,
    /// Metered cloud polish. Text only, never audio.
    CloudPolish,
    /// Priority support.
    SupportPriority,
}

/// The tier a feature needs. `Free` means nobody is ever asked to pay for it.
pub const FEATURE_TABLE: &[(Feature, Tier)] = &[
    (Feature::DictationCore, Tier::Free),
    (Feature::CleanupDeterministic, Tier::Free),
    (Feature::Dictionary, Tier::Free),
    (Feature::AutoText, Tier::Free),
    (Feature::History, Tier::Free),
    (Feature::Insights, Tier::Free),
    (Feature::LearningManual, Tier::Free),
    (Feature::FileTranscriptionSingle, Tier::Free),
    (Feature::PolishLocalBasic, Tier::Free),
    (Feature::PolishLocalPremium, Tier::Pro),
    (Feature::StylePerAppRouting, Tier::Pro),
    (Feature::LearningLoop, Tier::Pro),
    (Feature::CommandMode, Tier::Pro),
    (Feature::FileTranscriptionBatch, Tier::Pro),
    (Feature::CloudPolish, Tier::ProCloud),
    (Feature::SupportPriority, Tier::Pro),
];

impl Feature {
    /// All variants, in table order. Used by the coverage test.
    pub const ALL: &'static [Feature] = &[
        Feature::DictationCore,
        Feature::CleanupDeterministic,
        Feature::Dictionary,
        Feature::AutoText,
        Feature::History,
        Feature::Insights,
        Feature::LearningManual,
        Feature::FileTranscriptionSingle,
        Feature::PolishLocalBasic,
        Feature::PolishLocalPremium,
        Feature::StylePerAppRouting,
        Feature::LearningLoop,
        Feature::CommandMode,
        Feature::FileTranscriptionBatch,
        Feature::CloudPolish,
        Feature::SupportPriority,
    ];

    /// The wire name the UI uses to ask about this feature. It matches the
    /// serde `snake_case` form, so a Rust log line and a UI gate agree.
    pub fn name(self) -> &'static str {
        match self {
            Feature::DictationCore => "dictation_core",
            Feature::CleanupDeterministic => "cleanup_deterministic",
            Feature::Dictionary => "dictionary",
            Feature::AutoText => "auto_text",
            Feature::History => "history",
            Feature::Insights => "insights",
            Feature::LearningManual => "learning_manual",
            Feature::FileTranscriptionSingle => "file_transcription_single",
            Feature::PolishLocalBasic => "polish_local_basic",
            Feature::PolishLocalPremium => "polish_local_premium",
            Feature::StylePerAppRouting => "style_per_app_routing",
            Feature::LearningLoop => "learning_loop",
            Feature::CommandMode => "command_mode",
            Feature::FileTranscriptionBatch => "file_transcription_batch",
            Feature::CloudPolish => "cloud_polish",
            Feature::SupportPriority => "support_priority",
        }
    }

    /// The tier this feature needs. Defaults to `ProCloud` for an unlisted
    /// feature so a missing row fails closed (the user keeps Free behaviour)
    /// rather than leaking a paid feature.
    pub fn required_tier(self) -> Tier {
        FEATURE_TABLE
            .iter()
            .find(|(f, _)| *f == self)
            .map(|(_, tier)| *tier)
            .unwrap_or(Tier::ProCloud)
    }
}
