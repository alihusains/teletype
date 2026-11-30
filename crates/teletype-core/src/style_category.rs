//! Flow-style app categories (spec `docs/polish-settings-spec.md` section C).
//!
//! Four categories: Personal messages, Work messages, Email, Everything else.
//! Each picks a [`StyleTone`]. The default for every category is
//! [`StyleTone::Auto`]: intent-aware polish that keeps the speaker's own tone.
//!
//! A tone has two effects:
//!
//! 1. a model-side instruction (style phrases for general models, the S1
//!    Styling axis for control-line models), sent only when the Cleanup level
//!    lets the model reword (Standard);
//! 2. a deterministic formatting pass ([`crate::transforms::style_format`])
//!    that also runs on cleanup-only models and at Cleanup level Light, so a
//!    style is never an inert control.
//!
//! Code editors and terminals never get a style. Browsers and AI chat apps get
//! the "Everything else" style unless the user turns that off.
//!
//! Every function here is total: any app and any stored value resolve to a
//! style or to "no style", never to a panic or a lost take.

use serde::{Deserialize, Serialize};

use crate::context::{is_ai_chat, is_work_messaging, AppType, ApplicationContext};
use crate::style::{model_style, StyleChannel, StyleProfileStore};
use crate::transforms::prompt::S1Styling;

/// The four user-facing app categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StyleCategory {
    Personal,
    Work,
    Email,
    Other,
}

impl StyleCategory {
    pub const ALL: [StyleCategory; 4] = [Self::Personal, Self::Work, Self::Email, Self::Other];

    /// Stable wire key. These keys are reserved: no per-app override may use
    /// one as its app key (spec risk table, "Two per-app keys for one app").
    pub fn key(self) -> &'static str {
        match self {
            Self::Personal => "personal",
            Self::Work => "work",
            Self::Email => "email",
            Self::Other => "other",
        }
    }

    /// Display label for the Style tab.
    pub fn label(self) -> &'static str {
        match self {
            Self::Personal => "Personal messages",
            Self::Work => "Work messages",
            Self::Email => "Email",
            Self::Other => "Everything else",
        }
    }

    /// Parses a wire key, case-insensitively. Unknown keys return `None`.
    pub fn parse(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "personal" => Some(Self::Personal),
            "work" => Some(Self::Work),
            "email" => Some(Self::Email),
            "other" | "everythingelse" | "everything-else" => Some(Self::Other),
            _ => None,
        }
    }

    /// The tones the Style tab offers for this category (owner decision):
    /// Personal gets Very casual, the other three get Excited. Auto is offered
    /// everywhere and is the default.
    pub fn allowed_tones(self) -> &'static [StyleTone] {
        match self {
            Self::Personal => &[
                StyleTone::Auto,
                StyleTone::Formal,
                StyleTone::Casual,
                StyleTone::VeryCasual,
            ],
            Self::Work | Self::Email | Self::Other => &[
                StyleTone::Auto,
                StyleTone::Formal,
                StyleTone::Casual,
                StyleTone::Excited,
            ],
        }
    }

    pub fn allows(self, tone: StyleTone) -> bool {
        self.allowed_tones().contains(&tone)
    }

    /// Messaging categories, where Casual drops the final period (spec G3).
    pub fn is_messaging(self) -> bool {
        matches!(self, Self::Personal | Self::Work)
    }
}

/// True when `key` is a category key and so cannot be an app key.
pub fn is_reserved_app_key(key: &str) -> bool {
    StyleCategory::parse(key).is_some()
}

/// How a category's text should sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum StyleTone {
    /// Match my tone: intent-aware polish that keeps the speaker's tone.
    #[default]
    Auto,
    Formal,
    Casual,
    VeryCasual,
    /// Only on instruction-following models (spec C3 item 5).
    Excited,
}

impl StyleTone {
    pub const ALL: [StyleTone; 5] = [
        Self::Auto,
        Self::Formal,
        Self::Casual,
        Self::VeryCasual,
        Self::Excited,
    ];

    /// Stable wire key (camelCase, like the serde form).
    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Formal => "formal",
            Self::Casual => "casual",
            Self::VeryCasual => "veryCasual",
            Self::Excited => "excited",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (match my tone)",
            Self::Formal => "Formal",
            Self::Casual => "Casual",
            Self::VeryCasual => "Very casual",
            Self::Excited => "Excited",
        }
    }

    /// Parses a wire key, case-insensitively, accepting `very-casual` and
    /// `very_casual` too, and a built-in style id. Unknown keys return `None`.
    pub fn parse(key: &str) -> Option<Self> {
        let k = key.trim().to_ascii_lowercase().replace(['-', '_', ' '], "");
        match k.as_str() {
            "auto" | "styleauto" => Some(Self::Auto),
            "formal" | "styleformal" => Some(Self::Formal),
            "casual" | "stylecasual" => Some(Self::Casual),
            "verycasual" | "styleverycasual" => Some(Self::VeryCasual),
            "excited" | "styleexcited" => Some(Self::Excited),
            _ => None,
        }
    }

    /// The built-in style profile id that carries this tone's phrases.
    pub fn style_id(self) -> &'static str {
        match self {
            Self::Auto => "style-auto",
            Self::Formal => "style-formal",
            Self::Casual => "style-casual",
            Self::VeryCasual => "style-very-casual",
            Self::Excited => "style-excited",
        }
    }

    /// The tone a built-in style id stands for, `None` for any other id.
    pub fn from_style_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.style_id() == id.trim())
    }

    /// One-line description for the built-in profile.
    pub fn description(self) -> &'static str {
        match self {
            Self::Auto => {
                "Keeps your own tone. Fixes, rewords and structures without changing how you sound."
            }
            Self::Formal => "Full sentences, capitals and punctuation. No slang.",
            Self::Casual => "Relaxed and friendly. Contractions are fine.",
            Self::VeryCasual => "Texting style: lowercase starts, no final period.",
            Self::Excited => "Upbeat, with exclamation marks where you sound enthusiastic.",
        }
    }

    /// The model-side instruction for general (style-phrase) models. Every
    /// tone keeps the facts: a style changes how the text sounds, never what
    /// it says.
    pub fn phrases(self) -> Vec<String> {
        let p: &[&str] = match self {
            Self::Auto => &[
                "keep the speaker's own tone; do not make it more formal or more casual",
                "add a list or paragraphs only where the speech implies them",
            ],
            Self::Formal => &[
                "use a formal, professional tone",
                "write full sentences with standard capitalization and punctuation",
                "avoid slang",
            ],
            Self::Casual => &["keep a relaxed, friendly tone", "contractions are fine"],
            Self::VeryCasual => &[
                "use a very casual texting tone",
                "lowercase sentence starts are fine, but keep names, acronyms and I capitalized",
                "skip the final period",
            ],
            Self::Excited => &[
                "use an upbeat, excited tone",
                "use an exclamation mark where the speaker sounds enthusiastic; do not add words",
            ],
        };
        p.iter().map(|s| (*s).to_string()).collect()
    }

    /// The S1 Styling value for control-line models. `None` keeps the user's
    /// own control line: Auto has no fixed register and Excited has no S1
    /// value.
    pub fn s1_styling(self) -> Option<S1Styling> {
        match self {
            Self::Formal => Some(S1Styling::Formal),
            Self::Casual | Self::VeryCasual => Some(S1Styling::Casual),
            Self::Auto | Self::Excited => None,
        }
    }
}

/// Whether a model can honour a tone. Excited needs a general instruction
/// follower: control-line and fixed-behaviour models have no way to express
/// it and there is no safe deterministic rule for it (spec C3 item 5). Every
/// other tone is honoured by every model through the deterministic pass.
pub fn model_supports_tone(model_id: &str, tone: StyleTone) -> bool {
    match tone {
        StyleTone::Excited => model_style(model_id).channel == StyleChannel::StylePhrases,
        _ => true,
    }
}

/// The category to tone table, persisted in the style store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CategoryStyles {
    pub personal: StyleTone,
    pub work: StyleTone,
    pub email: StyleTone,
    pub other: StyleTone,
}

impl CategoryStyles {
    pub fn get(&self, category: StyleCategory) -> StyleTone {
        let tone = match category {
            StyleCategory::Personal => self.personal,
            StyleCategory::Work => self.work,
            StyleCategory::Email => self.email,
            StyleCategory::Other => self.other,
        };
        // A hand-edited file can hold a tone the category does not offer;
        // that degrades to Auto rather than to a surprise.
        if category.allows(tone) {
            tone
        } else {
            StyleTone::Auto
        }
    }

    /// A copy with one category changed. Rejects a tone the category does
    /// not offer.
    pub fn with(self, category: StyleCategory, tone: StyleTone) -> Result<Self, String> {
        if !category.allows(tone) {
            return Err(format!(
                "{} is not offered for {}",
                tone.label(),
                category.label()
            ));
        }
        let mut next = self;
        match category {
            StyleCategory::Personal => next.personal = tone,
            StyleCategory::Work => next.work = tone,
            StyleCategory::Email => next.email = tone,
            StyleCategory::Other => next.other = tone,
        }
        Ok(next)
    }
}

/// What kind of surface the focused app is, for style routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AppSurface {
    /// An ordinary app with a category.
    App,
    Browser,
    AiChat,
    CodeEditor,
    Terminal,
}

/// Classifies the focused app's surface. AI chat is checked first because
/// most AI clients have no `AppType` of their own.
pub fn app_surface(app: &ApplicationContext) -> AppSurface {
    if is_ai_chat(app) {
        return AppSurface::AiChat;
    }
    match app.application_type {
        AppType::Coding => AppSurface::CodeEditor,
        AppType::Terminal => AppSurface::Terminal,
        AppType::Browser => AppSurface::Browser,
        AppType::Email | AppType::Chat | AppType::Social | AppType::Document | AppType::Unknown => {
            AppSurface::App
        }
    }
}

/// Maps the focused app to a category, or `None` for no style.
///
/// - Code editors and terminals: never a style.
/// - Browsers: "Everything else" when `apply_in_browsers`, else none.
/// - AI chat apps: "Everything else" when `apply_in_ai_chat`, else none.
/// - Email apps: Email. Chat and social apps: Work for Slack, Teams and
///   LinkedIn, Personal for every other messenger.
/// - Documents and unknown apps: "Everything else".
pub fn category_for_app(
    app: &ApplicationContext,
    apply_in_browsers: bool,
    apply_in_ai_chat: bool,
) -> Option<StyleCategory> {
    match app_surface(app) {
        AppSurface::CodeEditor | AppSurface::Terminal => None,
        AppSurface::Browser => apply_in_browsers.then_some(StyleCategory::Other),
        AppSurface::AiChat => apply_in_ai_chat.then_some(StyleCategory::Other),
        AppSurface::App => Some(match app.application_type {
            AppType::Email => StyleCategory::Email,
            AppType::Chat | AppType::Social if is_work_messaging(app) => StyleCategory::Work,
            AppType::Chat | AppType::Social => StyleCategory::Personal,
            _ => StyleCategory::Other,
        }),
    }
}

/// Which rung decided a take's style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StyleSource {
    /// A style chosen for this one dictation.
    Explicit,
    /// The user's per-app override.
    AppOverride,
    /// The category table.
    Category,
    /// A user-made style picked as the global style, used for "Everything
    /// else" while that row is Auto.
    CustomGlobal,
    /// Nothing applies (code editor, terminal, or a surface turned off).
    NoStyle,
}

/// The style one take runs with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TakeStyle {
    pub category: Option<StyleCategory>,
    /// The effective built-in tone, `None` for a user-made style (phrases
    /// only, no deterministic pass) and for no style.
    pub tone: Option<StyleTone>,
    /// Style profile id whose phrases the model sees ("" for none).
    pub style_id: String,
    /// What a general model is told.
    pub phrases: Vec<String>,
    pub source: StyleSource,
    /// True when the picked tone was swapped for Auto because the model
    /// cannot honour it (Excited on a cleanup or control-line model).
    pub downgraded: bool,
}

impl TakeStyle {
    pub fn none() -> Self {
        Self {
            category: None,
            tone: None,
            style_id: String::new(),
            phrases: Vec::new(),
            source: StyleSource::NoStyle,
            downgraded: false,
        }
    }
}

fn phrases_for(store: &StyleProfileStore, id: &str) -> Vec<String> {
    if let Some(p) = store.get(id) {
        return p.style_phrases.clone();
    }
    StyleTone::from_style_id(id)
        .map(StyleTone::phrases)
        .unwrap_or_default()
}

fn is_builtin_id(id: &str) -> bool {
    crate::style::built_ins().iter().any(|p| p.id == id)
}

/// Resolves the style for one take.
///
/// Order: an explicit per-dictation style, then a per-app override (bundle
/// id, then display name), then the category table. A code editor, a
/// terminal, or a surface the user turned off gets no style unless the user
/// set an explicit override for that app. A user-made `active_style` stands
/// in for "Everything else" while that row is Auto; built-in ids there (the
/// shipped `style-concise`) are ignored so Auto stays the default.
///
/// `model_id` is the polish model, when one is loaded: Excited on a model
/// that cannot honour it is downgraded to Auto.
pub fn resolve_take_style(
    store: &StyleProfileStore,
    app: &ApplicationContext,
    explicit_style: &str,
    active_style: &str,
    model_id: Option<&str>,
) -> TakeStyle {
    let category = category_for_app(app, store.apply_in_browsers, store.apply_in_ai_chat);
    let explicit = explicit_style.trim();
    let (id, source) = if !explicit.is_empty() {
        (explicit.to_string(), StyleSource::Explicit)
    } else if let Some(id) = [&app.application_id, &app.application_name]
        .iter()
        .find_map(|k| store.app_style_override(k).filter(|s| !s.trim().is_empty()))
    {
        (id.to_string(), StyleSource::AppOverride)
    } else if let Some(cat) = category {
        let tone = store.category_styles.get(cat);
        let custom = active_style.trim();
        if cat == StyleCategory::Other
            && tone == StyleTone::Auto
            && !custom.is_empty()
            && !is_builtin_id(custom)
            && store.get(custom).is_some()
        {
            (custom.to_string(), StyleSource::CustomGlobal)
        } else {
            (tone.style_id().to_string(), StyleSource::Category)
        }
    } else {
        return TakeStyle::none();
    };

    let mut tone = StyleTone::from_style_id(&id);
    let mut id = id;
    let mut downgraded = false;
    if let (Some(t), Some(model)) = (tone, model_id) {
        if !model_supports_tone(model, t) {
            tone = Some(StyleTone::Auto);
            id = StyleTone::Auto.style_id().to_string();
            downgraded = true;
        }
    }
    TakeStyle {
        category,
        tone,
        phrases: phrases_for(store, &id),
        style_id: id,
        source,
        downgraded,
    }
}

#[cfg(test)]
#[path = "style_category_tests.rs"]
mod tests;
