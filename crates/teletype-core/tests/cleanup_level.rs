//! B1: the Cleanup level through the real pipeline.
//!
//! Each test builds the `Pipeline` the way the desktop call sites do: the
//! level writes the three settings fields, the take profile is resolved with
//! `resolve_take_profile` (category table, learned choice, then the level's
//! ceiling), and backtrack follows `cleanup::backtrack_enabled`.
//!
//! The app is Apple Mail on purpose: the email category row asks for
//! Structured, which is exactly the case where a global Off used to keep
//! polishing (finding F1).
//!
//! ```text
//! cargo test -p teletype-core --test cleanup_level
//! ```

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use teletype_core::autotext::AutoTextStore;
use teletype_core::cleanup::{backtrack_enabled, CleanupFields, CleanupLevel};
use teletype_core::context::{AppType, ApplicationContext};
use teletype_core::dictionary::{Dictionary, DictionaryWord, EditDistanceChecker};
use teletype_core::fillers::tiers::FillerStrength;
use teletype_core::llm::{GenerationParams, InferenceProvider};
use teletype_core::personalization::UserProfile;
use teletype_core::pipeline::{InputSource, Pipeline, PipelineResult, UnifiedInput};
use teletype_core::platform::MockPlatform;
use teletype_core::profile::{encode_instruction, resolve_take_profile, PolishProfile};
use teletype_core::style::StyleProfileStore;
use teletype_core::transforms::TransformStore;

const LEVELS: [CleanupLevel; 3] = [
    CleanupLevel::Off,
    CleanupLevel::Light,
    CleanupLevel::Standard,
];

/// Spoken input with a filler, a dictionary mishearing and a retraction.
const SPOKEN: &str = "um i traded on ic margets at five, no wait, six";

/// The shipped settings defaults the level is applied over.
fn defaults() -> CleanupFields {
    CleanupFields {
        remove_filler_words: true,
        filler_strength: FillerStrength::Fillers,
        polish_profile: PolishProfile::Natural,
    }
}

fn mail() -> ApplicationContext {
    ApplicationContext {
        application_id: "com.apple.mail".into(),
        application_name: "Mail".into(),
        application_type: AppType::Email,
        ..Default::default()
    }
}

/// A model that always fails, as a crashed or timed-out server would.
struct FailLlm {
    model_id: &'static str,
    calls: AtomicUsize,
}

impl InferenceProvider for FailLlm {
    fn model_id(&self) -> &str {
        self.model_id
    }
    fn model_name(&self) -> &str {
        self.model_id
    }
    fn generate(&self, _: &str, _: GenerationParams) -> Result<String, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Err("model crashed".into())
    }
    fn generate_with_system_stream(
        &self,
        _system: &str,
        _user: &str,
        _params: GenerationParams,
        _on_token: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Err("model crashed".into())
    }
}

fn dictionary() -> Dictionary {
    let mut d = Dictionary::default();
    d.insert(DictionaryWord::new("IC Markets", ""))
        .expect("insert");
    d
}

/// Runs `text` at `fields`, the way `dictation_stages::stage_transform` does.
fn run(fields: CleanupFields, text: &str, llm: Option<&dyn InferenceProvider>) -> PipelineResult {
    let app = mail();
    let platform = MockPlatform::with_app(app.clone());
    let autotext = AutoTextStore::default();
    let transforms = TransformStore::with_built_ins();
    let profile = UserProfile::default();
    let dict = dictionary();
    let styles = StyleProfileStore::default();
    let checker = EditDistanceChecker;
    let take_profile = resolve_take_profile(
        &app,
        &BTreeMap::new(),
        fields.polish_profile,
        text.split_whitespace().count(),
        false,
        // A learned profile that would raise polish: the ceiling must win.
        |_| PolishProfile::Structured,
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
        styles: &styles,
        active_style: "",
        explicit_style: "",
        auto_apply: true,
        restore_clipboard: true,
        remove_filler_words: fields.remove_filler_words,
        backtrack_enabled: backtrack_enabled(fields),
        filler_words: vec!["um".into(), "uh".into()],
        filler_strength: fields.filler_strength,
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
fn every_level_delivers_text_when_the_model_fails() {
    for level in LEVELS {
        for model in ["mock", "s1-mini", "qwen3.5-2b"] {
            let llm = FailLlm {
                model_id: model,
                calls: AtomicUsize::new(0),
            };
            let r = run(level.apply(defaults()), SPOKEN, Some(&llm));
            assert!(
                !r.final_text.trim().is_empty(),
                "{level:?}/{model}: a failing model must never lose the words"
            );
            for word in ["traded", "IC Markets", "six"] {
                assert!(
                    r.final_text.contains(word),
                    "{level:?}/{model}: {word:?} missing from {:?}",
                    r.final_text
                );
            }
        }
    }
}

#[test]
fn every_level_delivers_text_with_no_model_loaded() {
    for level in LEVELS {
        let r = run(level.apply(defaults()), SPOKEN, None);
        assert!(
            r.final_text.contains("IC Markets"),
            "{level:?}: {:?}",
            r.final_text
        );
    }
}

#[test]
fn off_never_calls_the_model_and_keeps_fillers_and_retractions() {
    let llm = FailLlm {
        model_id: "mock",
        calls: AtomicUsize::new(0),
    };
    let fields = CleanupLevel::Off.apply(defaults());
    let r = run(fields, SPOKEN, Some(&llm));
    assert_eq!(
        llm.calls.load(Ordering::SeqCst),
        0,
        "Off must never call inference"
    );
    assert_eq!(
        r.polish_profile,
        PolishProfile::Off,
        "the email row must not beat Off"
    );
    let lower = r.final_text.to_lowercase();
    assert!(
        lower.contains("um"),
        "Off keeps fillers: {:?}",
        r.final_text
    );
    assert!(
        lower.contains("no wait"),
        "Off keeps retractions: {:?}",
        r.final_text
    );
    assert!(
        lower.contains("five"),
        "Off keeps the retracted words: {:?}",
        r.final_text
    );
    // Owner decision Q1: the dictionary still runs at Off.
    assert!(r.final_text.contains("IC Markets"), "{:?}", r.final_text);
}

#[test]
fn off_output_equals_the_deterministic_transcript_without_any_model() {
    // G7: with a model loaded, Off delivers exactly what the deterministic
    // passes (dictionary, ITN, spoken punctuation) produce with no model.
    let llm = FailLlm {
        model_id: "qwen3.5-2b",
        calls: AtomicUsize::new(0),
    };
    let fields = CleanupLevel::Off.apply(defaults());
    let with_model = run(fields, SPOKEN, Some(&llm));
    let without_model = run(fields, SPOKEN, None);
    assert_eq!(with_model.final_text, without_model.final_text);
}

#[test]
fn light_and_standard_remove_fillers_and_resolve_backtracks() {
    for level in [CleanupLevel::Light, CleanupLevel::Standard] {
        let r = run(level.apply(defaults()), SPOKEN, None);
        let lower = r.final_text.to_lowercase();
        assert!(!lower.starts_with("um"), "{level:?}: {:?}", r.final_text);
        assert!(!lower.contains("no wait"), "{level:?}: {:?}", r.final_text);
        assert!(
            r.final_text.contains("IC Markets"),
            "{level:?}: {:?}",
            r.final_text
        );
    }
}

#[test]
fn the_level_caps_the_take_profile_for_email() {
    let cases = [
        (CleanupLevel::Off, PolishProfile::Off),
        (CleanupLevel::Light, PolishProfile::Clean),
        (CleanupLevel::Standard, PolishProfile::Structured),
    ];
    for (level, expected) in cases {
        let llm = FailLlm {
            model_id: "mock",
            calls: AtomicUsize::new(0),
        };
        let r = run(level.apply(defaults()), SPOKEN, Some(&llm));
        assert_eq!(r.polish_profile, expected, "{level:?}");
    }
}
