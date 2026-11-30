//! Polish Profiles: the explicit edit contract for one dictation.
//!
//! A profile answers "what may change" before the user speaks. The five states
//! are Clean, Natural, Structured, Transform and Off (see §5 of
//! `docs/research/polish-retention-strategy.md`). This module is the single
//! source of truth for:
//!
//! - budgets and the one-line prompt instruction (§6.3),
//! - per-app resolution from an existing [`ApplicationContext`] and the
//!   category table, with override precedence,
//! - effective max-change-percent precedence,
//! - model-capability fallback, and
//! - the read-only profile info payload the UI consumes.
//!
//! ## How the profile reaches the engine
//!
//! `PromptContext` and `Pipeline` are constructed in many files that T3a does
//! not own, so their field lists are frozen for this change. The resolved
//! profile therefore travels in the existing `user_override` instruction
//! channel, prefixed with a machine marker (see [`encode_instruction`] and
//! [`decode_instruction`]). A `PromptContext` built without the marker behaves
//! exactly as before; only a context built by the pipeline carries a profile.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::context::{AppType, ApplicationContext};
pub use crate::style::is_editor_model;
use crate::style::model_style;
use crate::transforms::validator::DEFAULT_MAX_CHANGE_PERCENT;

/// The user's edit contract for one polish pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PolishProfile {
    /// Fix only what is wrong: fillers, false starts, spelling, punctuation.
    Clean,
    /// Correct and readable, still the speaker's own wording.
    #[default]
    Natural,
    /// Ready to send: paragraphs, lists when enumerated, app-appropriate form.
    Structured,
    /// Explicit, user-requested rewrite (Command Mode / Rewriter). Never auto.
    Transform,
    /// No polish at all. First-class, not a model failure.
    Off,
}

impl PolishProfile {
    /// Stable key used in settings maps and on the wire.
    pub fn key(self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::Natural => "natural",
            Self::Structured => "structured",
            Self::Transform => "transform",
            Self::Off => "off",
        }
    }

    /// Display label (also used in fallback reasons).
    pub fn label(self) -> &'static str {
        match self {
            Self::Clean => "Clean",
            Self::Natural => "Natural",
            Self::Structured => "Structured",
            Self::Transform => "Transform",
            Self::Off => "Off",
        }
    }

    /// Contract edit budget as a percentage of words. `Transform` is explicit
    /// and has no ceiling; `Off` allows no edits.
    pub fn budget_percent(self) -> u8 {
        match self {
            Self::Clean => 15,
            // B2: the Standard bar rewords for clarity (reordering is free
            // in the change accounting), so Natural gets headroom above the
            // old 30 while staying under Structured.
            Self::Natural => 35,
            Self::Structured => 45,
            Self::Transform => 100,
            Self::Off => 0,
        }
    }

    /// The one-line profile instruction from §6.3, emitted first in the
    /// instruction-capable prompt paths. `Transform` carries its own explicit
    /// user instruction and `Off` runs no model, so neither has a fixed line.
    pub fn instruction_line(self) -> Option<&'static str> {
        match self {
            Self::Clean => Some("[Profile: Clean] Fix only errors. Do not reword, reorder, or restructure. Keep every word that is not a filler, false start, or retracted phrase."),
            Self::Natural => Some("[Profile: Natural] Understand what the speaker means and write it the way they would have typed it: remove fillers, fix grammar and verb tense, reword unclear phrasing, reorder for readability, and add paragraphs where the topic changes; use a list only when the speaker counts off items or asks for one. Keep the speaker's tone. Never invent facts, names or numbers."),
            Self::Structured => Some("[Profile: Structured] Produce a sendable message. Lead with the point; group related ideas; use short paragraphs; use bullets only if the speaker enumerates. Keep every fact. Do not add a greeting or sign-off unless dictated."),
            Self::Transform | Self::Off => None,
        }
    }

    /// True when this profile is expressed by a prompt instruction.
    pub fn accepts_instructions(self) -> bool {
        self.instruction_line().is_some()
    }

    /// True when this profile may run the editor model (Layer 3 / §6.1).
    /// Clean and Natural stay on the cleanup path; Structured may use it.
    pub fn uses_editor_model(self) -> bool {
        matches!(self, Self::Structured | Self::Transform)
    }

    pub fn is_off(self) -> bool {
        self == Self::Off
    }

    pub fn is_transform(self) -> bool {
        self == Self::Transform
    }

    /// Parses a stable key; unknown keys return `None` so a bad settings value
    /// can be rejected rather than silently turning into a different contract.
    pub fn parse(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "clean" => Some(Self::Clean),
            "natural" => Some(Self::Natural),
            "structured" => Some(Self::Structured),
            "transform" => Some(Self::Transform),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

/// The marker prefix that carries a resolved profile in the instruction
/// channel. Kept short and unmistakable; it is stripped before the text is
/// sent to any model.
const PROFILE_MARKER_PREFIX: &str = "[polish-profile:";
const PROFILE_MARKER_SUFFIX: &str = "]\n";

/// Encodes `profile` ahead of the user's own override so the engine can read
/// the contract without changing `PromptContext`'s field list. Returns `None`
/// only when there is neither a profile marker nor an override to carry.
pub fn encode_instruction(profile: PolishProfile, user_override: Option<&str>) -> Option<String> {
    let mut out = String::with_capacity(32 + user_override.map_or(0, str::len));
    out.push_str(PROFILE_MARKER_PREFIX);
    out.push_str(profile.key());
    out.push_str(PROFILE_MARKER_SUFFIX);
    if let Some(text) = user_override.map(str::trim).filter(|t| !t.is_empty()) {
        out.push_str(text);
    }
    Some(out)
}

/// Splits the instruction channel into the encoded profile and the user's own
/// override text. A context built without a marker yields `(None, input)`, so
/// all pre-T3a callers keep byte-identical behavior.
pub fn decode_instruction(instruction: Option<&str>) -> (Option<PolishProfile>, Option<&str>) {
    let Some(raw) = instruction else {
        return (None, None);
    };
    let Some(rest) = raw.strip_prefix(PROFILE_MARKER_PREFIX) else {
        return (None, Some(raw));
    };
    let Some((key, tail)) = rest.split_once(PROFILE_MARKER_SUFFIX) else {
        return (None, Some(raw));
    };
    match PolishProfile::parse(key) {
        Some(profile) => {
            let tail = tail.trim();
            (Some(profile), (!tail.is_empty()).then_some(tail))
        }
        None => (None, Some(raw)),
    }
}

/// Convenience: the profile encoded in an instruction, defaulting to Natural
/// (the shipped global default) when no marker is present.
pub fn profile_from_instruction(instruction: Option<&str>) -> PolishProfile {
    decode_instruction(instruction).0.unwrap_or_default()
}

/// Stable category key for an app type. Used both as a settings-map key and
/// as a row key in [`APP_PROFILE_TABLE`].
pub fn category_key(app_type: AppType) -> &'static str {
    match app_type {
        AppType::Email => "email",
        AppType::Chat => "chat",
        AppType::Social => "social",
        AppType::Coding => "coding",
        AppType::Document => "document",
        AppType::Browser => "browser",
        AppType::Terminal => "terminal",
        AppType::Unknown => "other",
    }
}

/// Normalizes a bundle id / app name / category key for table and map lookup.
pub fn normalize_key(key: &str) -> String {
    key.trim().to_ascii_lowercase()
}

/// Words at or above this count make Docs/Notes take the Structured default;
/// shorter takes stay Natural (§5.3 "Structured for long, Natural for short").
pub const LONG_TAKE_WORDS: usize = 60;

/// One profile rule. `ByLength` is the only length-dependent case and exists
/// solely for docs/notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileRule {
    Fixed(PolishProfile),
    ByLength {
        short: PolishProfile,
        long: PolishProfile,
    },
}

impl ProfileRule {
    fn for_length(self, word_count: usize) -> PolishProfile {
        match self {
            Self::Fixed(p) => p,
            Self::ByLength { short, long } => {
                if word_count >= LONG_TAKE_WORDS {
                    long
                } else {
                    short
                }
            }
        }
    }
}

/// One row in the single app → profile mapping table. `key` is a normalized
/// bundle id, app name, or category key. Category rows come first so an app
/// with no explicit row still gets the right default; app-specific rows (AI
/// chat clients, which have no `AppType`) override the category default.
pub struct AppProfileRule {
    pub key: &'static str,
    pub rule: ProfileRule,
    pub note: &'static str,
}

/// The single source of truth for app defaults. Keep it table-driven: adding
/// a per-app default must not duplicate resolution logic elsewhere.
pub const APP_PROFILE_TABLE: &[AppProfileRule] = &[
    AppProfileRule {
        key: "email",
        rule: ProfileRule::Fixed(PolishProfile::Structured),
        note: "a sendable message is the intent",
    },
    AppProfileRule {
        key: "chat",
        rule: ProfileRule::Fixed(PolishProfile::Natural),
        note: "short conversational messages",
    },
    AppProfileRule {
        key: "social",
        rule: ProfileRule::Fixed(PolishProfile::Natural),
        note: "short conversational messages",
    },
    AppProfileRule {
        key: "coding",
        rule: ProfileRule::Fixed(PolishProfile::Off),
        note: "code tokens must never be polished",
    },
    AppProfileRule {
        key: "terminal",
        rule: ProfileRule::Fixed(PolishProfile::Off),
        note: "command text must never be polished",
    },
    AppProfileRule {
        key: "document",
        rule: ProfileRule::ByLength {
            short: PolishProfile::Natural,
            long: PolishProfile::Structured,
        },
        note: "long-form writing benefits from paragraphs",
    },
    AppProfileRule {
        key: "notes",
        rule: ProfileRule::ByLength {
            short: PolishProfile::Natural,
            long: PolishProfile::Structured,
        },
        note: "long notes benefit from paragraphs",
    },
    // Browser and Unknown deliberately have NO row: they fall through to the
    // user's global profile (Natural on a fresh install), which is the safe
    // default for unknown web forms and still honours an explicit choice.
    // AI chat clients have no AppType row in `context`; their names/ids get
    // explicit entries here so the table stays the only place to look.
    AppProfileRule {
        key: "chatgpt",
        rule: ProfileRule::Fixed(PolishProfile::Natural),
        note: "AI chat: clarity helps, facts and code must survive",
    },
    AppProfileRule {
        key: "com.openai.chatgpt",
        rule: ProfileRule::Fixed(PolishProfile::Natural),
        note: "AI chat: clarity helps, facts and code must survive",
    },
    AppProfileRule {
        key: "claude",
        rule: ProfileRule::Fixed(PolishProfile::Natural),
        note: "AI chat: clarity helps, facts and code must survive",
    },
    // Cursor and Copilot-in-editor are code editors (finding F11): they
    // classify as `AppType::Coding` and take the "coding" row above.
];

fn table_profile(key: &str, word_count: usize) -> Option<PolishProfile> {
    let key = normalize_key(key);
    APP_PROFILE_TABLE
        .iter()
        .find(|row| row.key == key)
        .map(|row| row.rule.for_length(word_count))
}

/// Resolve the profile for one dictation.
///
/// Precedence (highest first):
/// 1. a per-app override in `app_overrides`, tried as bundle id, display name,
///    then category key — an explicit user override always wins;
/// 2. the app-specific row in [`APP_PROFILE_TABLE`];
/// 3. the category row (Email → Structured, Chat → Natural, IDE/Terminal →
///    Off, Docs/Notes → length-based, Browser/Unknown → Natural);
/// 4. the user's global `default_profile` (Natural on a fresh install).
///
/// An explicit per-app override therefore beats the category default, and both
/// beat the global default; this mirrors §5.3/§7.1 of the strategy document.
pub fn resolve_profile(
    app: &ApplicationContext,
    app_overrides: &BTreeMap<String, PolishProfile>,
    default_profile: PolishProfile,
    word_count: usize,
) -> PolishProfile {
    let category = category_key(app.application_type);
    let keys = [
        app.application_id.as_str(),
        app.application_name.as_str(),
        category,
    ];
    for key in keys {
        let key = normalize_key(key);
        if key.is_empty() {
            continue;
        }
        if let Some(profile) = app_overrides.get(&key) {
            return *profile;
        }
    }
    for key in keys {
        if key.is_empty() {
            continue;
        }
        if let Some(profile) = table_profile(key, word_count) {
            return profile;
        }
    }
    default_profile
}

/// Order used by [`cap_profile`]: Off < Clean < Natural < Structured.
/// Transform sits outside the order (it is never auto-selected).
fn auto_rank(profile: PolishProfile) -> u8 {
    match profile {
        PolishProfile::Off => 0,
        PolishProfile::Clean => 1,
        PolishProfile::Natural => 2,
        PolishProfile::Structured | PolishProfile::Transform => 3,
    }
}

/// Clamps a resolved profile to `ceiling` (spec D2). Applied AFTER the
/// per-app override, the category table and the learning bandit, so the
/// Cleanup level is a real ceiling (finding F1).
///
/// - A ceiling of Off forces Off for every profile, Transform included: Off
///   stops the model.
/// - Otherwise Transform passes through unchanged: it only exists as an
///   explicit per-app choice and is never learned or defaulted.
/// - Otherwise the lower of `resolved` and `ceiling` in the order Off, Clean,
///   Natural, Structured. A Transform ceiling does not cap.
///
/// Total: every pair maps to a profile.
pub fn cap_profile(resolved: PolishProfile, ceiling: PolishProfile) -> PolishProfile {
    if ceiling.is_off() {
        return PolishProfile::Off;
    }
    if resolved.is_transform() || ceiling.is_transform() {
        return resolved;
    }
    if auto_rank(resolved) <= auto_rank(ceiling) {
        resolved
    } else {
        ceiling
    }
}

/// True when the user set an explicit per-app profile for this app (by
/// bundle id, display name or category key). Only then is the learning
/// bandit skipped; the global default is not an explicit override.
pub fn has_explicit_override(
    app: &ApplicationContext,
    app_overrides: &BTreeMap<String, PolishProfile>,
) -> bool {
    [
        app.application_id.as_str(),
        app.application_name.as_str(),
        category_key(app.application_type),
    ]
    .iter()
    .map(|k| normalize_key(k))
    .any(|k| !k.is_empty() && app_overrides.contains_key(&k))
}

/// The single per-take resolution every desktop call site uses:
///
/// 1. [`resolve_profile`] (per-app override, table, global default);
/// 2. when there is no explicit per-app override, `learned` may swap in a
///    learned profile (the local bandit);
/// 3. unless `explicit_request` is true, the result is capped at
///    [`crate::cleanup::ceiling_for`] of the global profile.
///
/// `explicit_request` is true only when the user asked for a rewrite this
/// take (a selection command or an explicit transform). Such a request is not
/// automatic polish, so the Cleanup ceiling does not apply to it, and a global
/// Off or Clean (which only express the level) resolves as Natural. Per-app
/// rows, such as Off for coding and terminals, still apply.
pub fn resolve_take_profile(
    app: &ApplicationContext,
    app_overrides: &BTreeMap<String, PolishProfile>,
    global: PolishProfile,
    word_count: usize,
    explicit_request: bool,
    learned: impl FnOnce(PolishProfile) -> PolishProfile,
) -> PolishProfile {
    let default_profile =
        if explicit_request && matches!(global, PolishProfile::Off | PolishProfile::Clean) {
            PolishProfile::Natural
        } else {
            global
        };
    let recommended = resolve_profile(app, app_overrides, default_profile, word_count);
    let chosen = if has_explicit_override(app, app_overrides) {
        recommended
    } else {
        learned(recommended)
    };
    if explicit_request {
        chosen
    } else {
        cap_profile(chosen, crate::cleanup::ceiling_for(global))
    }
}

/// The key that actually drove resolution, for the info payload and traces.
pub fn resolved_app_key(
    app: &ApplicationContext,
    app_overrides: &BTreeMap<String, PolishProfile>,
) -> String {
    let category = category_key(app.application_type);
    for key in [
        app.application_id.as_str(),
        app.application_name.as_str(),
        category,
    ] {
        let key = normalize_key(key);
        if !key.is_empty() && app_overrides.contains_key(&key) {
            return key;
        }
    }
    for key in [
        app.application_id.as_str(),
        app.application_name.as_str(),
        category,
    ] {
        let key = normalize_key(key);
        if !key.is_empty() && APP_PROFILE_TABLE.iter().any(|row| row.key == key) {
            return key;
        }
    }
    "global".to_string()
}

/// Effective change ceiling. Precedence:
/// 1. Off → 0, no edits;
/// 2. Transform → 100, the user asked for a rewrite explicitly;
/// 3. a custom ceiling that differs from the shipped default (40) **and** is
///    stricter than the profile budget → the custom value;
/// 4. otherwise the profile budget (15 / 30 / 45).
///
/// A custom limit more lenient than the profile contract never raises it: the
/// profile is the promise. A saved default value of 40 is not an explicit
/// choice, so it does not override any profile.
pub fn effective_max_change_percent(profile: PolishProfile, custom_percent: u8) -> u8 {
    let budget = profile.budget_percent();
    if profile.is_off() || profile.is_transform() {
        return budget;
    }
    if custom_percent != DEFAULT_MAX_CHANGE_PERCENT && custom_percent < budget {
        custom_percent
    } else {
        budget
    }
}

/// Which path a model takes for a given profile. Kept as stable strings so the
/// UI can render a badge without importing the engine.
pub const MODEL_CAPABILITY_CLEANUP: &str = "cleanup-only";
pub const MODEL_CAPABILITY_EDITOR: &str = "editor";
pub const MODEL_CAPABILITY_INSTRUCTION: &str = "instruction-capable";

/// The complete decision for one polish run, shared by the engine and the
/// read-only info command so they cannot disagree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileDecision {
    pub requested: PolishProfile,
    pub effective: PolishProfile,
    pub budget_percent: u8,
    pub model_capability: &'static str,
    /// User-visible reason for a downgrade; empty when no fallback happened.
    pub reason: String,
    /// Advisory note (e.g. editor-model mismatch); not a contract downgrade.
    pub note: String,
}

impl ProfileDecision {
    pub fn fell_back(&self) -> bool {
        self.requested != self.effective
    }
}

/// Applies model capability to a resolved profile.
///
/// A cleanup-only model (S1-mini, SpeakoFlow Mini) can only run Clean or Off.
/// If the resolved profile is Natural or Structured, the contract silently
/// downgrading would be a trust breach, so the effective profile becomes Clean
/// and `reason` names the model limitation for the user. Transform is never
/// auto-selected by this function. Clean/Natural flag the editor model as an
/// advisory mismatch; actual engine routing for this is recorded in the
/// returned `note` and reported by the info command.
pub fn decide_profile(
    requested: PolishProfile,
    model_id: &str,
    custom_percent: u8,
) -> ProfileDecision {
    let style = model_style(model_id);
    let model_capability = if style.cleanup_only {
        MODEL_CAPABILITY_CLEANUP
    } else if is_editor_model(model_id) {
        MODEL_CAPABILITY_EDITOR
    } else {
        MODEL_CAPABILITY_INSTRUCTION
    };

    let mut effective = requested;
    let mut reason = String::new();
    if style.cleanup_only
        && matches!(
            requested,
            PolishProfile::Natural | PolishProfile::Structured
        )
    {
        effective = PolishProfile::Clean;
        reason = format!(
            "{model_id} can only fix errors; used Clean instead of {}.",
            requested.label()
        );
    }

    let mut note = String::new();
    if is_editor_model(model_id)
        && matches!(requested, PolishProfile::Clean | PolishProfile::Natural)
    {
        note = format!(
            "{} does not use the editor model; the {} contract keeps it on the cleanup path.",
            requested.label(),
            requested.label()
        );
    }

    ProfileDecision {
        requested,
        effective,
        budget_percent: effective_max_change_percent(effective, custom_percent),
        model_capability,
        reason,
        note,
    }
}

/// Stable payload for `get_polish_profile_info` (and the `profile` field on
/// `get_polish_prompt_info`). T3b builds the settings screen from this shape;
/// do not rename keys without a UI change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolishProfileInfo {
    /// The profile the app resolved for the current app/context.
    pub profile: String,
    /// Display label, e.g. "Structured".
    pub label: String,
    /// Key of the app/category row that won, or "global".
    pub resolved_by: String,
    /// Contract budget before any custom limit, e.g. 45.
    pub budget_percent: u8,
    /// Budget actually enforced after custom-limit precedence.
    pub effective_max_change_percent: u8,
    /// Whether the current model is cleanup-only / editor / instruction-capable.
    pub model_capability: String,
    /// Model id the decision was made for (empty when no model is selected).
    pub model_id: String,
    /// One-line user-visible fallback/advisory reason (empty when none).
    pub reason: String,
}

impl PolishProfileInfo {
    /// Builds the payload from one decision plus the resolution key.
    pub fn new(decision: &ProfileDecision, resolved_by: String, model_id: &str) -> Self {
        let message = if !decision.reason.is_empty() {
            decision.reason.clone()
        } else {
            decision.note.clone()
        };
        Self {
            profile: decision.effective.key().to_string(),
            label: decision.effective.label().to_string(),
            resolved_by,
            budget_percent: decision.effective.budget_percent(),
            effective_max_change_percent: decision.budget_percent,
            model_capability: decision.model_capability.to_string(),
            model_id: model_id.to_string(),
            reason: message,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(app_type: AppType, id: &str, name: &str) -> ApplicationContext {
        ApplicationContext {
            application_id: id.into(),
            application_name: name.into(),
            application_type: app_type,
            ..Default::default()
        }
    }

    /// Live bug 2026-11-30: "add paragraphs or a list where the speech
    /// implies one" let a small model read every multi-sentence take as a
    /// list. Lists need an explicit enumeration.
    #[test]
    fn natural_line_asks_for_lists_only_on_explicit_enumeration() {
        let line = PolishProfile::Natural.instruction_line().unwrap();
        assert!(!line.contains("where the speech implies one"), "{line}");
        assert!(
            line.contains("a list only when the speaker counts off items"),
            "{line}"
        );
    }

    #[test]
    fn budgets_match_the_contract_table() {
        assert_eq!(PolishProfile::Clean.budget_percent(), 15);
        assert_eq!(PolishProfile::Natural.budget_percent(), 35);
        assert_eq!(PolishProfile::Structured.budget_percent(), 45);
        assert_eq!(PolishProfile::Transform.budget_percent(), 100);
        assert_eq!(PolishProfile::Off.budget_percent(), 0);
        assert_eq!(PolishProfile::default(), PolishProfile::Natural);
    }

    #[test]
    fn instruction_lines_only_for_clean_natural_structured() {
        for p in [
            PolishProfile::Clean,
            PolishProfile::Natural,
            PolishProfile::Structured,
        ] {
            let line = p
                .instruction_line()
                .unwrap_or_else(|| panic!("{} has a line", p.key()));
            assert!(line.starts_with("[Profile: "));
            assert!(p.accepts_instructions());
        }
        assert_eq!(PolishProfile::Transform.instruction_line(), None);
        assert_eq!(PolishProfile::Off.instruction_line(), None);
        assert!(!PolishProfile::Transform.accepts_instructions());
        assert!(!PolishProfile::Off.accepts_instructions());
    }

    #[test]
    fn only_structured_and_transform_may_use_the_editor_model() {
        assert!(!PolishProfile::Clean.uses_editor_model());
        assert!(!PolishProfile::Natural.uses_editor_model());
        assert!(PolishProfile::Structured.uses_editor_model());
        assert!(PolishProfile::Transform.uses_editor_model());
        assert!(is_editor_model("qwen3.5-2b"));
        assert!(!is_editor_model("qwen3.5-0.8b"));
        assert!(!is_editor_model("s1-mini"));
    }

    #[test]
    fn per_app_defaults_email_chat_ide_docs_unknown() {
        let empty = BTreeMap::new();
        assert_eq!(
            resolve_profile(
                &app(AppType::Email, "com.apple.mail", "Mail"),
                &empty,
                PolishProfile::Natural,
                10
            ),
            PolishProfile::Structured
        );
        assert_eq!(
            resolve_profile(
                &app(AppType::Chat, "com.tinyspeck.slackmacgap", "Slack"),
                &empty,
                PolishProfile::Natural,
                10
            ),
            PolishProfile::Natural
        );
        assert_eq!(
            resolve_profile(
                &app(AppType::Coding, "com.microsoft.VSCode", "Code"),
                &empty,
                PolishProfile::Structured,
                10
            ),
            PolishProfile::Off
        );
        assert_eq!(
            resolve_profile(
                &app(AppType::Terminal, "com.apple.Terminal", "Terminal"),
                &empty,
                PolishProfile::Structured,
                10
            ),
            PolishProfile::Off
        );
        assert_eq!(
            resolve_profile(
                &app(AppType::Document, "com.microsoft.Word", "Word"),
                &empty,
                PolishProfile::Natural,
                10
            ),
            PolishProfile::Natural
        );
        assert_eq!(
            resolve_profile(
                &app(AppType::Document, "com.microsoft.Word", "Word"),
                &empty,
                PolishProfile::Structured,
                LONG_TAKE_WORDS
            ),
            PolishProfile::Structured
        );
        assert_eq!(
            resolve_profile(
                &app(AppType::Unknown, "com.example.form", "Form"),
                &empty,
                PolishProfile::Natural,
                10
            ),
            PolishProfile::Natural
        );
    }

    /// F11: Cursor and Copilot-in-editor resolve like any code editor (Off).
    #[test]
    fn cursor_and_copilot_resolve_as_code_editors() {
        let empty = BTreeMap::new();
        for (id, name) in [
            ("com.todesktop.230313mzl4w4u92", "Cursor"),
            ("", "Cursor"),
            ("github.copilot", ""),
        ] {
            let ctx = crate::context::normalize(id, name);
            assert_eq!(
                resolve_profile(&ctx, &empty, PolishProfile::Natural, 10),
                PolishProfile::Off,
                "{id} {name}"
            );
        }
    }

    /// Every real terminal resolves to Off through the same classifier the
    /// delivery layer uses, whatever the global level, unless the user set an
    /// explicit per-app or "terminal" override.
    #[test]
    fn real_terminals_resolve_to_off_without_an_override() {
        let empty = BTreeMap::new();
        for (id, name) in crate::context::tests::REAL_TERMINALS {
            let ctx = crate::context::normalize(id, name);
            for global in [
                PolishProfile::Natural,
                PolishProfile::Structured,
                PolishProfile::Transform,
            ] {
                assert_eq!(
                    resolve_take_profile(&ctx, &empty, global, LONG_TAKE_WORDS, false, |p| p),
                    PolishProfile::Off,
                    "{id} / {name} under {global:?}"
                );
            }
            assert_eq!(resolved_app_key(&ctx, &empty), "terminal", "{id} / {name}");
        }
    }

    /// An explicit "terminal" override is the user's choice and wins over the
    /// Off row (precedence 1). Delivery still flattens line breaks for a
    /// terminal, so an override can change the words but can never submit a
    /// line.
    #[test]
    fn explicit_terminal_override_still_wins() {
        let mut overrides = BTreeMap::new();
        overrides.insert("terminal".to_string(), PolishProfile::Transform);
        let ctx = crate::context::normalize("app.crynta.terax", "Terax");
        assert_eq!(
            resolve_take_profile(&ctx, &overrides, PolishProfile::Transform, 10, false, |p| p),
            PolishProfile::Transform
        );
    }

    #[test]
    fn ai_chat_apps_map_to_natural_by_name() {
        let empty = BTreeMap::new();
        assert_eq!(
            resolve_profile(
                &app(AppType::Unknown, "", "ChatGPT"),
                &empty,
                PolishProfile::Structured,
                10
            ),
            PolishProfile::Natural
        );
        assert_eq!(
            resolve_profile(
                &app(AppType::Unknown, "com.openai.chatgpt", "ChatGPT"),
                &empty,
                PolishProfile::Structured,
                10
            ),
            PolishProfile::Natural
        );
    }

    #[test]
    fn per_app_override_beats_category_default_and_global() {
        let mut overrides = BTreeMap::new();
        overrides.insert("com.apple.mail".to_string(), PolishProfile::Clean);
        assert_eq!(
            resolve_profile(
                &app(AppType::Email, "com.apple.mail", "Mail"),
                &overrides,
                PolishProfile::Structured,
                10
            ),
            PolishProfile::Clean
        );
        // A name-keyed override works when no bundle id is reported.
        let mut by_name = BTreeMap::new();
        by_name.insert("slack".to_string(), PolishProfile::Off);
        assert_eq!(
            resolve_profile(
                &app(AppType::Chat, "", "Slack"),
                &by_name,
                PolishProfile::Natural,
                10
            ),
            PolishProfile::Off
        );
        // With no override and no table row, the global default wins.
        let empty = BTreeMap::new();
        assert_eq!(
            resolve_profile(
                &app(AppType::Unknown, "", "Mystery"),
                &empty,
                PolishProfile::Structured,
                10
            ),
            PolishProfile::Structured
        );
    }

    #[test]
    fn cleanup_only_model_falls_back_to_clean_with_a_reason() {
        for model in ["s1-mini", "speakoflow-mini"] {
            for requested in [PolishProfile::Natural, PolishProfile::Structured] {
                let d = decide_profile(requested, model, 40);
                assert_eq!(
                    d.effective,
                    PolishProfile::Clean,
                    "{model}/{:?}",
                    requested.key()
                );
                assert_eq!(d.budget_percent, 15);
                assert!(d.fell_back());
                assert!(d.reason.contains(model));
                assert!(d.reason.contains("can only fix errors"));
                assert!(d.reason.contains(requested.label()));
                assert_eq!(d.model_capability, MODEL_CAPABILITY_CLEANUP);
            }
            let d = decide_profile(PolishProfile::Clean, model, 40);
            assert!(!d.fell_back());
            assert!(d.reason.is_empty());
        }
    }

    #[test]
    fn off_and_transform_are_never_fallen_back_or_auto_selected() {
        for model in ["s1-mini", "speakoflow-mini", "qwen3.5-2b", "mock"] {
            let off = decide_profile(PolishProfile::Off, model, 40);
            assert_eq!(off.effective, PolishProfile::Off);
            assert!(off.reason.is_empty());
            assert_eq!(off.budget_percent, 0);
            let transform = decide_profile(PolishProfile::Transform, model, 40);
            assert_eq!(transform.effective, PolishProfile::Transform);
            assert_eq!(transform.budget_percent, 100);
        }
    }

    #[test]
    fn editor_model_is_advisory_for_clean_natural_and_allowed_for_structured() {
        let natural = decide_profile(PolishProfile::Natural, "qwen3.5-2b", 40);
        assert_eq!(natural.effective, PolishProfile::Natural);
        assert!(natural.reason.is_empty());
        assert!(natural.note.contains("does not use the editor model"));
        assert_eq!(natural.model_capability, MODEL_CAPABILITY_EDITOR);
        let structured = decide_profile(PolishProfile::Structured, "qwen3.5-2b", 40);
        assert!(structured.note.is_empty());
        assert_eq!(structured.model_capability, MODEL_CAPABILITY_EDITOR);
    }

    #[test]
    fn custom_limit_only_wins_when_stricter_than_the_profile() {
        assert_eq!(effective_max_change_percent(PolishProfile::Natural, 40), 35);
        assert_eq!(effective_max_change_percent(PolishProfile::Natural, 10), 10);
        assert_eq!(
            effective_max_change_percent(PolishProfile::Structured, 40),
            45
        );
        assert_eq!(
            effective_max_change_percent(PolishProfile::Structured, 20),
            20
        );
        assert_eq!(
            effective_max_change_percent(PolishProfile::Structured, 90),
            45
        );
        assert_eq!(
            effective_max_change_percent(PolishProfile::Transform, 5),
            100
        );
        assert_eq!(effective_max_change_percent(PolishProfile::Off, 5), 0);
    }

    #[test]
    fn instruction_marker_round_trips_and_defaults_without_marker() {
        let encoded = encode_instruction(PolishProfile::Structured, Some("Be brief.")).unwrap();
        let (profile, override_text) = decode_instruction(Some(&encoded));
        assert_eq!(profile, Some(PolishProfile::Structured));
        assert_eq!(override_text, Some("Be brief."));
        assert_eq!(
            profile_from_instruction(Some(&encoded)),
            PolishProfile::Structured
        );

        let (none, raw) = decode_instruction(Some("Just an override"));
        assert_eq!(none, None);
        assert_eq!(raw, Some("Just an override"));
        assert_eq!(profile_from_instruction(None), PolishProfile::Natural);
    }

    const ALL_PROFILES: [PolishProfile; 5] = [
        PolishProfile::Clean,
        PolishProfile::Natural,
        PolishProfile::Structured,
        PolishProfile::Transform,
        PolishProfile::Off,
    ];

    #[test]
    fn cap_off_forces_off_for_every_profile() {
        for p in ALL_PROFILES {
            assert_eq!(
                cap_profile(p, PolishProfile::Off),
                PolishProfile::Off,
                "{p:?}"
            );
        }
    }

    #[test]
    fn cap_clean_lowers_natural_and_structured_and_keeps_off_and_transform() {
        use PolishProfile::*;
        assert_eq!(cap_profile(Clean, Clean), Clean);
        assert_eq!(cap_profile(Natural, Clean), Clean);
        assert_eq!(cap_profile(Structured, Clean), Clean);
        assert_eq!(cap_profile(Off, Clean), Off);
        assert_eq!(cap_profile(Transform, Clean), Transform);
    }

    #[test]
    fn cap_structured_never_raises_and_never_lowers() {
        for p in ALL_PROFILES {
            assert_eq!(cap_profile(p, PolishProfile::Structured), p, "{p:?}");
            assert_eq!(cap_profile(p, PolishProfile::Transform), p, "{p:?}");
        }
    }

    #[test]
    fn cap_is_total_and_never_exceeds_the_ceiling() {
        for resolved in ALL_PROFILES {
            for ceiling in ALL_PROFILES {
                let out = cap_profile(resolved, ceiling);
                if ceiling == PolishProfile::Off {
                    assert_eq!(out, PolishProfile::Off);
                }
                if resolved != PolishProfile::Transform && ceiling != PolishProfile::Transform {
                    assert!(
                        auto_rank(out) <= auto_rank(ceiling),
                        "{resolved:?}/{ceiling:?}"
                    );
                    assert!(
                        auto_rank(out) <= auto_rank(resolved),
                        "{resolved:?}/{ceiling:?}"
                    );
                }
            }
        }
    }

    /// F1 regression: a global Off used to lose to the email category row
    /// (Structured) and to a learned profile. With the ceiling it cannot.
    #[test]
    fn global_off_beats_the_category_table_and_the_bandit() {
        let empty = BTreeMap::new();
        let mail = app(AppType::Email, "com.apple.mail", "Mail");
        let take = resolve_take_profile(&mail, &empty, PolishProfile::Off, 10, false, |_| {
            PolishProfile::Structured
        });
        assert_eq!(take, PolishProfile::Off);
        // An explicit per-app row is also capped by Off.
        let mut overrides = BTreeMap::new();
        overrides.insert("com.apple.mail".to_string(), PolishProfile::Structured);
        let take = resolve_take_profile(&mail, &overrides, PolishProfile::Off, 10, false, |p| p);
        assert_eq!(take, PolishProfile::Off);
    }

    #[test]
    fn global_clean_caps_email_and_learned_profiles_at_clean() {
        let empty = BTreeMap::new();
        let mail = app(AppType::Email, "com.apple.mail", "Mail");
        assert_eq!(
            resolve_take_profile(&mail, &empty, PolishProfile::Clean, 10, false, |p| p),
            PolishProfile::Clean
        );
        let unknown = app(AppType::Unknown, "", "Mystery");
        assert_eq!(
            resolve_take_profile(&unknown, &empty, PolishProfile::Clean, 10, false, |_| {
                PolishProfile::Natural
            }),
            PolishProfile::Clean
        );
        // Coding stays Off under every level.
        let code = app(AppType::Coding, "com.microsoft.VSCode", "Code");
        assert_eq!(
            resolve_take_profile(&code, &empty, PolishProfile::Clean, 10, false, |p| p),
            PolishProfile::Off
        );
    }

    #[test]
    fn global_natural_keeps_todays_behaviour() {
        let empty = BTreeMap::new();
        let mail = app(AppType::Email, "com.apple.mail", "Mail");
        assert_eq!(
            resolve_take_profile(&mail, &empty, PolishProfile::Natural, 10, false, |p| p),
            PolishProfile::Structured
        );
        let word = app(AppType::Document, "com.microsoft.Word", "Word");
        assert_eq!(
            resolve_take_profile(
                &word,
                &empty,
                PolishProfile::Natural,
                LONG_TAKE_WORDS,
                false,
                |p| p
            ),
            PolishProfile::Structured
        );
    }

    #[test]
    fn bandit_is_consulted_only_without_an_explicit_override() {
        let mail = app(AppType::Email, "com.apple.mail", "Mail");
        let mut overrides = BTreeMap::new();
        overrides.insert("email".to_string(), PolishProfile::Natural);
        assert!(has_explicit_override(&mail, &overrides));
        let take =
            resolve_take_profile(&mail, &overrides, PolishProfile::Natural, 10, false, |_| {
                panic!("the bandit must not run under an explicit override")
            });
        assert_eq!(take, PolishProfile::Natural);

        let empty = BTreeMap::new();
        assert!(!has_explicit_override(&mail, &empty));
        let take = resolve_take_profile(&mail, &empty, PolishProfile::Natural, 10, false, |_| {
            PolishProfile::Natural
        });
        assert_eq!(take, PolishProfile::Natural);
    }

    #[test]
    fn an_explicit_request_is_not_capped() {
        let empty = BTreeMap::new();
        let notes = app(AppType::Unknown, "", "Mystery");
        // The level's global Off or Clean is a ceiling on automatic polish,
        // not on a rewrite the user asked for: it falls back to Natural.
        assert_eq!(
            resolve_take_profile(&notes, &empty, PolishProfile::Off, 10, true, |p| p),
            PolishProfile::Natural
        );
        assert_eq!(
            resolve_take_profile(&notes, &empty, PolishProfile::Clean, 10, true, |p| p),
            PolishProfile::Natural
        );
        // A per-app Off row (coding, terminal) still holds for explicit requests.
        let code = app(AppType::Coding, "com.microsoft.VSCode", "Code");
        assert_eq!(
            resolve_take_profile(&code, &empty, PolishProfile::Off, 10, true, |p| p),
            PolishProfile::Off
        );
        let mail = app(AppType::Email, "com.apple.mail", "Mail");
        assert_eq!(
            resolve_take_profile(&mail, &empty, PolishProfile::Off, 10, true, |p| p),
            PolishProfile::Structured
        );
    }

    #[test]
    fn info_payload_is_stable_and_reports_the_fallback_reason() {
        let d = decide_profile(PolishProfile::Structured, "s1-mini", 40);
        let info = PolishProfileInfo::new(&d, "email".into(), "s1-mini");
        let json = serde_json::to_value(&info).unwrap();
        assert_eq!(json["profile"], "clean");
        assert_eq!(json["budgetPercent"], 15);
        assert_eq!(json["effectiveMaxChangePercent"], 15);
        assert_eq!(json["modelCapability"], "cleanup-only");
        assert_eq!(json["resolvedBy"], "email");
        assert!(json["reason"]
            .as_str()
            .unwrap_or_default()
            .contains("s1-mini"));
    }
}
