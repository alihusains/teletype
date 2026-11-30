//! B2: Flow-style app categories through the real pipeline.
//!
//! Each test builds the `Pipeline` the way the desktop call sites do: the take
//! profile is resolved with `resolve_take_profile` (category table, learned
//! choice, then the Cleanup ceiling) and encoded into the instruction
//! channel; the style comes from the style store's category table.
//!
//! ```text
//! cargo test -p teletype-core --test style_categories
//! ```

use std::collections::BTreeMap;
use std::sync::Mutex;

use teletype_core::autotext::AutoTextStore;
use teletype_core::context::{normalize, ApplicationContext};
use teletype_core::dictionary::{Dictionary, DictionaryWord, EditDistanceChecker};
use teletype_core::fillers::tiers::FillerStrength;
use teletype_core::llm::{GenerationParams, InferenceProvider};
use teletype_core::personalization::UserProfile;
use teletype_core::pipeline::{InputSource, Pipeline, PipelineResult, UnifiedInput};
use teletype_core::platform::MockPlatform;
use teletype_core::profile::{encode_instruction, resolve_take_profile, PolishProfile};
use teletype_core::style::StyleProfileStore;
use teletype_core::style_category::{StyleCategory, StyleTone};
use teletype_core::transforms::TransformStore;

/// A model that records what it was asked and answers with a fixed text, or
/// fails when `output` is `None`.
struct Llm {
    model_id: &'static str,
    output: Option<&'static str>,
    seen: Mutex<Vec<String>>,
}

impl Llm {
    fn ok(model_id: &'static str, output: &'static str) -> Self {
        Self {
            model_id,
            output: Some(output),
            seen: Mutex::new(Vec::new()),
        }
    }
    fn failing(model_id: &'static str) -> Self {
        Self {
            model_id,
            output: None,
            seen: Mutex::new(Vec::new()),
        }
    }
    fn prompts(&self) -> String {
        self.seen.lock().unwrap().join("\n----\n")
    }
    fn calls(&self) -> usize {
        self.seen.lock().unwrap().len()
    }
}

impl InferenceProvider for Llm {
    fn model_id(&self) -> &str {
        self.model_id
    }
    fn model_name(&self) -> &str {
        self.model_id
    }
    fn generate(&self, prompt: &str, _: GenerationParams) -> Result<String, String> {
        self.seen.lock().unwrap().push(prompt.to_string());
        self.output
            .map(str::to_string)
            .ok_or_else(|| "model crashed".to_string())
    }
    fn generate_with_system(
        &self,
        system: &str,
        user: &str,
        params: GenerationParams,
    ) -> Result<String, String> {
        self.generate(&format!("{system}\n{user}"), params)
    }
    fn generate_with_system_stream(
        &self,
        system: &str,
        user: &str,
        params: GenerationParams,
        on_token: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        let out = self.generate_with_system(system, user, params)?;
        on_token(&out);
        Ok(out)
    }
}

fn messages() -> ApplicationContext {
    normalize("com.apple.MobileSMS", "Messages")
}
fn slack() -> ApplicationContext {
    normalize("com.tinyspeck.slackmacgap", "Slack")
}
fn mail() -> ApplicationContext {
    normalize("com.apple.mail", "Mail")
}

fn store_with(category: StyleCategory, tone: StyleTone) -> StyleProfileStore {
    let mut s = StyleProfileStore::with_built_ins();
    s.category_styles = s.category_styles.with(category, tone).unwrap();
    s
}

/// Runs `text` with the global profile `global` (the Cleanup level's stored
/// profile: Off, Clean for Light, Natural for Standard).
fn run(
    app: ApplicationContext,
    styles: &StyleProfileStore,
    global: PolishProfile,
    text: &str,
    llm: Option<&dyn InferenceProvider>,
) -> PipelineResult {
    let platform = MockPlatform::with_app(app.clone());
    let autotext = AutoTextStore::default();
    let transforms = TransformStore::with_built_ins();
    let profile = UserProfile::default();
    let mut dict = Dictionary::default();
    dict.insert(DictionaryWord::new("Hope", "")).unwrap();
    let checker = EditDistanceChecker;
    let take_profile = resolve_take_profile(
        &app,
        &BTreeMap::new(),
        global,
        text.split_whitespace().count(),
        false,
        |p| p,
    );
    let mut pipeline = Pipeline {
        platform: &platform,
        autotext: &autotext,
        transforms: &transforms,
        profile: &profile,
        inference: llm,
        decision: None,
        force_command: false,
        dictionary: &dict,
        word_checker: &checker,
        styles,
        active_style: "style-concise",
        explicit_style: "",
        auto_apply: true,
        restore_clipboard: true,
        remove_filler_words: !global.is_off(),
        backtrack_enabled: !global.is_off(),
        filler_words: vec!["um".into()],
        filler_strength: FillerStrength::Fillers,
        restore_emoji: false,
        spoken_emoji: false,
        spoken_punctuation: true,
        system_autotext: &[],
        token_sink: None,
        polish_gate_enabled: false,
        polish_skip_when_clean: false,
        polish_gate_threshold_words: 12,
        pack_terms: &[],
        list_style: teletype_core::transforms::ListStyle::default(),
        polish_max_change_percent: 40,
        screen_terms: &[],
        date_format: "",
        polish_prompt_override: encode_instruction(take_profile, None),
    };
    pipeline.run(
        UnifiedInput {
            source: InputSource::Voice,
            text: text.to_string(),
        },
        None,
    )
}

#[test]
fn defaults_are_auto_and_keep_the_speakers_tone() {
    let styles = StyleProfileStore::with_built_ins();
    let llm = Llm::ok("mock", "Hey, are you free tomorrow?");
    let r = run(
        messages(),
        &styles,
        PolishProfile::Natural,
        "hey are you free tomorrow",
        Some(&llm),
    );
    assert!(
        llm.prompts().contains("keep the speaker's own tone"),
        "{}",
        llm.prompts()
    );
    // The shipped built-in global style (Concise) no longer leaks in.
    assert!(!llm.prompts().contains("be concise"));
    // Auto changes nothing deterministically.
    assert_eq!(r.final_text, "Hey, are you free tomorrow?");
}

#[test]
fn very_casual_on_a_cleanup_only_model_is_applied_by_the_deterministic_pass() {
    let styles = store_with(StyleCategory::Personal, StyleTone::VeryCasual);
    for model in ["speakoflow-mini", "s1-mini"] {
        let llm = Llm::ok(model, "Hey, are you free tomorrow? Hope can come too.");
        let r = run(
            messages(),
            &styles,
            PolishProfile::Natural,
            "hey are you free tomorrow hope can come too",
            Some(&llm),
        );
        // "Hope" is a dictionary name: never lowercased.
        assert_eq!(
            r.final_text, "hey, are you free tomorrow? Hope can come too",
            "{model}"
        );
    }
}

#[test]
fn every_tone_on_the_deterministic_pass_in_each_category() {
    let cases = [
        (
            messages(),
            StyleCategory::Personal,
            StyleTone::Formal,
            "See you then at the cafe.",
        ),
        (
            messages(),
            StyleCategory::Personal,
            StyleTone::Casual,
            "See you then at the cafe",
        ),
        (
            messages(),
            StyleCategory::Personal,
            StyleTone::VeryCasual,
            "see you then at the cafe",
        ),
        (
            slack(),
            StyleCategory::Work,
            StyleTone::Casual,
            "See you then at the cafe",
        ),
        (
            mail(),
            StyleCategory::Email,
            StyleTone::Casual,
            "See you then at the cafe.",
        ),
        (
            mail(),
            StyleCategory::Email,
            StyleTone::Formal,
            "See you then at the cafe.",
        ),
        (
            mail(),
            StyleCategory::Email,
            StyleTone::Auto,
            "See you then at the cafe.",
        ),
    ];
    for (app, category, tone, expected) in cases {
        let styles = store_with(category, tone);
        let llm = Llm::ok("speakoflow-mini", "See you then at the cafe.");
        let r = run(
            app,
            &styles,
            PolishProfile::Natural,
            "see you then at the cafe",
            Some(&llm),
        );
        assert_eq!(r.final_text, expected, "{category:?} {tone:?}");
    }
}

#[test]
fn standard_sends_the_tone_to_general_and_control_line_models() {
    let styles = store_with(StyleCategory::Work, StyleTone::Formal);
    let general = Llm::ok("mock", "Can we move the meeting to Friday?");
    run(
        slack(),
        &styles,
        PolishProfile::Natural,
        "can we move the meeting to friday",
        Some(&general),
    );
    assert!(
        general
            .prompts()
            .contains("use a formal, professional tone"),
        "{}",
        general.prompts()
    );

    let control = Llm::ok("qwen3.5-2b", "Can we move the meeting to Friday?");
    run(
        slack(),
        &styles,
        PolishProfile::Natural,
        "can we move the meeting to friday",
        Some(&control),
    );
    assert!(
        control.prompts().contains("[Styling: formal]"),
        "{}",
        control.prompts()
    );
}

#[test]
fn light_applies_only_the_deterministic_pass() {
    let styles = store_with(StyleCategory::Work, StyleTone::Formal);
    let general = Llm::ok("mock", "can we move the meeting to Friday");
    let r = run(
        slack(),
        &styles,
        PolishProfile::Clean,
        "can we move the meeting to friday",
        Some(&general),
    );
    assert_eq!(r.polish_profile, PolishProfile::Clean);
    assert!(
        !general
            .prompts()
            .contains("use a formal, professional tone"),
        "Light must not send the tone to the model: {}",
        general.prompts()
    );
    assert_eq!(r.final_text, "Can we move the meeting to Friday.");

    let control = Llm::ok("qwen3.5-2b", "can we move the meeting to Friday");
    run(
        slack(),
        &styles,
        PolishProfile::Clean,
        "can we move the meeting to friday",
        Some(&control),
    );
    assert!(
        !control.prompts().contains("[Styling: formal]"),
        "{}",
        control.prompts()
    );
}

#[test]
fn off_wins_over_every_style_and_applies_none() {
    for (app, category, tone) in [
        (messages(), StyleCategory::Personal, StyleTone::VeryCasual),
        (mail(), StyleCategory::Email, StyleTone::Formal),
        (slack(), StyleCategory::Work, StyleTone::Casual),
    ] {
        let styles = store_with(category, tone);
        let llm = Llm::ok("mock", "SHOULD NOT APPEAR");
        let with_style = run(
            app.clone(),
            &styles,
            PolishProfile::Off,
            "Um see you then.",
            Some(&llm),
        );
        let without = run(
            app,
            &StyleProfileStore::default(),
            PolishProfile::Off,
            "Um see you then.",
            None,
        );
        assert_eq!(llm.calls(), 0, "{tone:?}: Off never calls the model");
        assert_eq!(with_style.final_text, without.final_text, "{tone:?}");
        assert_eq!(with_style.final_text, "Um see you then.", "{tone:?}");
    }
}

#[test]
fn code_editors_terminals_and_turned_off_surfaces_get_no_style() {
    let mut styles = store_with(StyleCategory::Other, StyleTone::Formal);
    styles.apply_in_ai_chat = false;
    let claude = normalize("com.anthropic.claudefordesktop", "Claude");
    let llm = Llm::ok("mock", "explain this error please");
    let r = run(
        claude,
        &styles,
        PolishProfile::Natural,
        "explain this error please",
        Some(&llm),
    );
    assert!(
        !llm.prompts().contains("use a formal, professional tone"),
        "{}",
        llm.prompts()
    );
    assert!(!llm.prompts().contains("keep the speaker's own tone"));
    // The engine's own sentence capitalization still runs; no period is added.
    assert_eq!(r.final_text, "Explain this error please");

    // With the default (on), AI chat follows Everything else.
    styles.apply_in_ai_chat = true;
    let llm = Llm::ok("mock", "explain this error please");
    let r = run(
        normalize("com.anthropic.claudefordesktop", "Claude"),
        &styles,
        PolishProfile::Natural,
        "explain this error please",
        Some(&llm),
    );
    assert!(llm.prompts().contains("use a formal, professional tone"));
    assert_eq!(r.final_text, "Explain this error please.");

    // A code editor resolves to Off and gets nothing.
    let code = normalize("com.microsoft.VSCode", "Code");
    let llm = Llm::ok("mock", "SHOULD NOT APPEAR");
    let r = run(
        code,
        &styles,
        PolishProfile::Natural,
        "let x equal five",
        Some(&llm),
    );
    assert_eq!(llm.calls(), 0);
    assert!(r.final_text.starts_with("let"), "{:?}", r.final_text);
}

#[test]
fn excited_is_downgraded_on_models_that_cannot_honour_it() {
    let styles = store_with(StyleCategory::Email, StyleTone::Excited);
    let card = Llm::ok("qwen3.5-2b", "We won the deal.");
    run(
        mail(),
        &styles,
        PolishProfile::Natural,
        "we won the deal",
        Some(&card),
    );
    assert!(!card.prompts().contains("excited"), "{}", card.prompts());

    let general = Llm::ok("mock", "We won the deal!");
    let r = run(
        mail(),
        &styles,
        PolishProfile::Natural,
        "we won the deal",
        Some(&general),
    );
    assert!(general.prompts().contains("use an upbeat, excited tone"));
    // Excited adds nothing deterministically: the model's text is kept.
    assert_eq!(r.final_text, "We won the deal!");
}

/// The raw-transcript rule: if the model fails, the user's words are still
/// delivered, for every tone, every category and every level.
#[test]
fn raw_transcript_is_delivered_if_the_model_fails() {
    let spoken = "um can you send the report to Hope by friday";
    for category in StyleCategory::ALL {
        for &tone in category.allowed_tones() {
            let styles = store_with(category, tone);
            let app = match category {
                StyleCategory::Personal => messages(),
                StyleCategory::Work => slack(),
                StyleCategory::Email => mail(),
                StyleCategory::Other => normalize("com.notion.id", "Notion"),
            };
            for global in [
                PolishProfile::Off,
                PolishProfile::Clean,
                PolishProfile::Natural,
            ] {
                for model in ["mock", "s1-mini", "speakoflow-mini", "qwen3.5-2b"] {
                    let llm = Llm::failing(model);
                    let r = run(app.clone(), &styles, global, spoken, Some(&llm));
                    let lower = r.final_text.to_lowercase();
                    for word in ["send", "report", "hope", "friday"] {
                        assert!(
                            lower.contains(word),
                            "{category:?}/{tone:?}/{global:?}/{model}: {word} missing from {:?}",
                            r.final_text
                        );
                    }
                    assert!(r.final_text.contains("Hope"), "{:?}", r.final_text);
                }
                let r = run(app.clone(), &styles, global, spoken, None);
                assert!(r.final_text.to_lowercase().contains("report"));
            }
        }
    }
}
