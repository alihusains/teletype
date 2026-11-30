//! The unified pipeline: voice and typed input converge here.
//!
//! ```text
//! UnifiedInput
//!   ↓ ContextProvider        → ApplicationContext
//!   ↓ AutoText protect()     → {{AUTOTEXT_n}} placeholders
//!   ↓ Personalization        → PreferencePacket
//!   ↓ TransformEngine        → prompt → inference → validation
//!   ↓ AutoText restore()     → exact values back
//!   ↓ TextInjector           → clipboard + paste
//! ```
//!
//! Data safety: the raw input is preserved at every stage. If any AI stage
//! fails, the pipeline returns the original input (with AutoText expanded) —
//! never an error that loses the user's words.

use crate::{
    autotext::{self, protect, AutoTextStore},
    context::ApplicationContext,
    dictionary::{self, Dictionary, DictionaryWord, WordChecker},
    emoji, itn,
    llm::{DecisionProvider, InferenceProvider, Intent},
    personalization::{self, UserProfile},
    platform::Platform,
    style::StyleProfileStore,
    transforms::{
        engine::{self, TransformResult},
        prompt::PromptContext,
        TransformDefinition, TransformStore,
    },
};

/// Where the input came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputSource {
    /// From the microphone (transcript).
    #[default]
    Voice,
    /// Typed directly (AutoText expansion only, no AI by default).
    Typed,
}

/// One unit of input entering the pipeline.
#[derive(Debug, Clone)]
pub struct UnifiedInput {
    pub source: InputSource,
    /// Raw text, before any processing.
    pub text: String,
}

/// Which text stage made a change, for the Dictation tab's inline edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditKind {
    /// Filler-word removal.
    Filler,
    /// Dictionary and vocabulary-pack correction.
    Dictionary,
    /// AutoText expansion.
    Autotext,
    /// The polish / transform pass.
    Polish,
    /// Deterministic formatting: ITN, emoji restore, spoken emoji.
    Format,
    /// The on-screen-name snap.
    Correction,
}

/// One stage's own before/after text. Pushed only when the stage changed
/// something, so consecutive entries chain: each `before` is the previous
/// `after`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageText {
    pub kind: EditKind,
    pub before: String,
    pub after: String,
}

/// Records a stage when it changed the text.
fn push_stage(stages: &mut Vec<StageText>, kind: EditKind, before: &str, after: &str) {
    if before != after {
        stages.push(StageText {
            kind,
            before: before.to_owned(),
            after: after.to_owned(),
        });
    }
}

/// The outcome of one pipeline run.
#[derive(Debug, Clone)]
pub struct PipelineResult {
    /// The final text that was (or would be) injected.
    pub final_text: String,
    /// The raw input, preserved for history/debugging.
    pub raw_input: String,
    /// True when an AI transform changed the text.
    pub transformed: bool,
    /// True when AutoText expanded at least one trigger.
    pub autotext_expanded: bool,
    /// The context the pipeline saw.
    pub context: ApplicationContext,
    /// Transform metrics, if a transform ran.
    pub transform: Option<TransformResult>,
    /// The text the polish transform saw and the text it produced, with
    /// AutoText placeholders restored to their configured values. `None`
    /// when no transform ran or it left the text unchanged.
    ///
    /// This is the only honest source for "what the model changed": the
    /// raw-input-to-final-text diff also carries dictionary correction,
    /// filler removal, ITN and AutoText expansion, none of which are model
    /// corrections. The settle sweep records its pairs from this, so a
    /// deterministic pass can never be counted as a learned fix.
    pub polish_change: Option<(String, String)>,
    /// True when a transform was requested but no inference provider was
    /// loaded, so the pipeline fell back to AutoText expansion only. The UI
    /// must surface this; the fallback is never supposed to be silent.
    pub transform_skipped_no_model: bool,
    /// The classified intent of the transcript, when a decision provider
    /// ran. `None` when no decision provider is loaded or the input is
    /// typed (intent routing is voice-only).
    pub intent: Option<Intent>,
    /// The embedding of the transcript, when a decision provider produced
    /// one. Stored for personalization (similar-utterance matching).
    /// `None` when no decision provider is loaded or embedding failed.
    pub embedding: Option<Vec<f32>>,
    /// A structured command extracted by the decision provider when the
    /// intent is `Command`. The desktop app executes this action (open an
    /// app, set brightness, etc.) instead of injecting the raw text.
    /// `None` when no command was extracted or the intent isn't Command.
    pub command: Option<crate::llm::CommandAction>,
    /// T18: how many words the post-polish screen-term snap rewrote to an
    /// on-screen spelling. 0 when the snap ran and changed nothing, or
    /// when there were no screen terms. Count only, never text.
    pub screen_term_snaps: usize,
    /// Each text stage's own before/after pair, in run order, only for the
    /// stages that changed the text. `history_edits::compose` turns these
    /// into the Dictation tab's inline edits off the paste path.
    pub stages: Vec<StageText>,
    /// F-62: the text after the deterministic passes (dictionary
    /// correction, filler removal, ITN) and before the transform. The
    /// empty-text floor ladder falls back to this when the transform
    /// emptied the take.
    pub post_itn: String,
    /// T3a: the profile resolved for this take. Exposed so the pill and
    /// History can show "Structured · Gmail" from one source of truth.
    pub polish_profile: crate::profile::PolishProfile,
    /// T3a: one-line user-visible fallback/advisory reason (empty on a clean
    /// pass). Names the model limitation when Natural/Structured was reduced
    /// to Clean. Surfaced by `get_polish_profile_info` and available to T3b.
    pub polish_profile_reason: String,
}

/// Everything the pipeline needs, assembled by the desktop app.
pub struct Pipeline<'a> {
    pub platform: &'a dyn Platform,
    pub autotext: &'a AutoTextStore,
    pub transforms: &'a TransformStore,
    pub profile: &'a UserProfile,
    /// The inference provider for the selected model, if ready.
    pub inference: Option<&'a dyn InferenceProvider>,
    /// The decision provider (Needle 3) for intent classification and
    /// embedding, if ready. `None` disables intent routing (the pipeline
    /// behaves exactly as before: every voice transcript goes to the gate
    /// and, if the gate passes, to the polish pass).
    pub decision: Option<&'a dyn DecisionProvider>,
    /// P2.2: force the Command intent for an armed command take, bypassing
    /// auto-classification. The arm (hotkey/wake), not the classifier,
    /// decides a command take is a command — otherwise every spoken command
    /// depends on Needle agreeing, which is the old bool bug in a new
    /// shape. Polish is skipped via the normal non-Dictation path.
    pub force_command: bool,
    /// The user dictionary (custom words protected from "corrections").
    pub dictionary: &'a Dictionary,
    /// The word checker that decides whether a listed dictionary word was
    /// actually spoken. Default: [`EditDistanceChecker`] (the historical
    /// edit-distance rule). Swap for a trained model later without touching
    /// the pipeline.
    pub word_checker: &'a dyn WordChecker,
    /// Style profiles, the category to tone table and the per-app overrides
    /// (B2, see `style_category::resolve_take_style`).
    pub styles: &'a StyleProfileStore,
    /// `Settings.active_style_profile`. Only a user-made style here is used,
    /// standing in for "Everything else" while that row is Auto; built-in
    /// ids are ignored so Auto stays the default.
    pub active_style: &'a str,
    /// Explicit style profile id chosen for this dictation ("" = none).
    /// Wins over both per-app overrides and the global active style.
    pub explicit_style: &'a str,
    /// When true, run the auto-apply transform (voice input).
    pub auto_apply: bool,
    /// Restore the user's clipboard after injection.
    pub restore_clipboard: bool,
    /// When true, strip filler words from voice transcripts.
    pub remove_filler_words: bool,
    /// When true, the deterministic backtrack pass resolves spoken
    /// self-corrections ("at five, no wait, six" to "at six") in voice
    /// transcripts. False only at Cleanup level Off, which types what was
    /// said (see `crate::cleanup::backtrack_enabled`).
    pub backtrack_enabled: bool,
    /// The list of filler words to remove (lowercased).
    pub filler_words: Vec<String>,
    /// How aggressively the tiered pass removes fillers (U7c): which tiers
    /// run. Set by the desktop app from the user's `fillerStrength` setting;
    /// the shipped default is `Fillers` (Tier 1 + Tier 2).
    pub filler_strength: crate::fillers::tiers::FillerStrength,
    /// When true, restore curated emoji phrases in voice transcripts after
    /// the transform (P3.2). Skipped for non-Latin-script languages.
    pub restore_emoji: bool,
    /// When true, convert spoken emoji phrases ("thumbs up emoji") to glyphs
    /// in voice transcripts after the transform (BUG-002).
    pub spoken_emoji: bool,
    /// When true, the System AutoText spoken-punctuation entries ("comma" →
    /// "," etc.) run in the pipeline. Off means those phrases stay as words;
    /// custom AutoText is unaffected (BUG-002). The gate is applied to
    /// `system_autotext` by the caller (the desktop app filters the list);
    /// the pipeline only ever sees the entries it should run.
    pub spoken_punctuation: bool,
    /// Built-in System AutoText entries (spoken-phrase → symbol). Custom
    /// entries in `autotext` override these.
    pub system_autotext: &'a [crate::autotext::AutoTextEntry],
    /// Optional sink for streaming transform tokens (T1.1). `None` (the
    /// default in tests) means no live preview; the transform still runs and
    /// returns the full text.
    pub token_sink: Option<&'a mut dyn FnMut(&str)>,
    /// P5.1: when true and a local LLM provider is active, the deterministic
    /// polish gate may skip the transform for short clean utterances.
    /// Default `false` (off until measured).
    pub polish_gate_enabled: bool,
    /// P6.2: the gate may skip the LLM outright when the dictation is already
    /// clean (no self-corrections, no list cues, Latin script, short). Off
    /// means every gated dictation still goes through the model.
    /// `Settings.polish_skip_when_clean`.
    pub polish_skip_when_clean: bool,
    /// P5.1: max word count for the gate's short-clean-skip path. Default 8.
    pub polish_gate_threshold_words: usize,
    /// Vocabulary-pack terms (lowercased, folded) for the lowest-priority
    /// fuzzy correction tier. Precomputed once per dictation via
    /// `crate::vocab::terms_for`.
    pub pack_terms: &'a [crate::vocab::PackTerm],
    /// How lists should be formatted in transformed output (bullets or
    /// numbered). Read from the user's settings; default is bullets.
    pub list_style: crate::transforms::ListStyle,
    /// Ceiling on how much of a polished take the model may replace, as a
    /// percentage of words. 100 disables the ceiling. Read from the user's
    /// settings; other transforms ignore it.
    pub polish_max_change_percent: u8,
    /// Names and terms visible on screen this take (extracted from the
    /// captured screen context), for the polish prompt's on-screen-name
    /// section. Empty when the screen offered nothing; secure fields yield
    /// no terms.
    pub screen_terms: &'a [String],
    /// The user's AutoText date format for `{{date}}`: a named id from
    /// `teletype_core::autotext::placeholders::date_format_template` ("" or
    /// "iso" = `YYYY-MM-DD`) or a raw template for the free-text custom
    /// option. Read from the user's settings by the desktop app.
    pub date_format: &'a str,
    /// The user's AI Polish prompt override (Settings.polishPromptOverride).
    /// Applied only on the generic prompt path and the Qwen3.5-2B Polish
    /// control-line path; the fixed-contract models never see it.
    pub polish_prompt_override: Option<String>,
}

/// Whether the take's style instruction (phrases, S1 Styling) reaches the
/// model. Only when the model may reword: Natural, Structured, or an explicit
/// transform. Clean (Cleanup Light) is a fix-only contract, so its style is
/// the deterministic pass alone; Off runs no model.
pub fn style_reaches_model(profile: crate::profile::PolishProfile, explicit: bool) -> bool {
    use crate::profile::PolishProfile::*;
    explicit || matches!(profile, Natural | Structured | Transform)
}

/// T5 profile-choice hook. The local bandit may only select an adjacent,
/// learnable profile; every other case keeps the recommended default exactly.
/// An explicit instruction-channel profile always wins (the same precedence
/// T3a established), so a learned choice never overrides the user.
pub fn choose_take_profile(
    app_key: &str,
    explicit: Option<crate::profile::PolishProfile>,
    recommended: crate::profile::PolishProfile,
    bandit: &crate::learning::profile_bandit::BanditState,
    now_ms: u64,
) -> crate::profile::PolishProfile {
    explicit.unwrap_or_else(|| bandit.choose(app_key, recommended, now_ms))
}

impl<'a> Pipeline<'a> {
    /// Runs the pipeline and returns the final text. Does NOT inject —
    /// the caller decides (tests assert on the returned text).
    pub fn run(
        &mut self,
        input: UnifiedInput,
        explicit_transform: Option<&TransformDefinition>,
    ) -> PipelineResult {
        let raw_input = input.text.clone();
        let context = self.platform.active_application().unwrap_or_default();
        let is_voice = input.source == InputSource::Voice;

        // T3a: one resolution per take, before any stage can change the text.
        // A caller that encoded a profile in the instruction channel wins;
        // otherwise the per-app category table decides, with Natural as the
        // global fallback. The user's own override is preserved verbatim.
        let (explicit_profile, raw_user_override) =
            crate::profile::decode_instruction(self.polish_prompt_override.as_deref());
        let raw_word_count = input.text.split_whitespace().count();
        let recommended_profile = crate::profile::resolve_profile(
            &context,
            &std::collections::BTreeMap::new(),
            crate::profile::PolishProfile::Natural,
            raw_word_count,
        );
        // T5: the bandit choice is resolved by the desktop layer, which
        // encodes it into the instruction channel before the pipeline runs.
        // The pipeline must not consult an (empty) bandit of its own: an
        // encoded explicit profile wins, otherwise the recommended default
        // per-app category table result runs exactly as-is.
        let resolved_profile = explicit_profile.unwrap_or(recommended_profile);
        let mut profile_reason = String::new();
        // B2: the take's style, resolved once. Pure and total: any store and
        // any app yield a style or "no style".
        let take_style = crate::style_category::resolve_take_style(
            self.styles,
            &context,
            self.explicit_style,
            self.active_style,
            self.inference.map(|p| p.model_id()),
        );

        // 0.0. Scrub control characters before anything else. A NUL or other
        //      C0/C1 control can arrive from a decoder or a paste, and if it
        //      survives to delivery it writes garbage into the user's
        //      document. Newlines and tabs are meaningful layout, so they
        //      stay.
        let input_text = strip_control_characters(&input.text);
        let mut stages: Vec<StageText> = Vec::new();
        // The scrub never changes words in practice, but if it ever does the
        // chain must still start at the raw text.
        push_stage(&mut stages, EditKind::Format, &raw_input, &input_text);

        // 0. For voice input, correct ASR mishearings using the user's
        //    dictionary (and enabled vocabulary packs, as a lower-priority
        //    fuzzy tier). This runs before any transform so the AI sees the
        //    corrected text.
        let input_text =
            if is_voice && (!self.dictionary.words.is_empty() || !self.pack_terms.is_empty()) {
                correct_with_dictionary(
                    &input_text,
                    self.dictionary,
                    self.pack_terms,
                    self.word_checker,
                )
            } else {
                input_text
            };
        let scrubbed = stages
            .last()
            .map_or_else(|| raw_input.clone(), |s| s.after.clone());
        push_stage(&mut stages, EditKind::Dictionary, &scrubbed, &input_text);
        let before_fillers = input_text.clone();

        // 0.5. Remove filler words from the transcript, before the transform
        //      (same pattern as dictionary correction at step 0), so the AI
        //      sees filler-free text and any newlines the model produces
        //      survive untouched (the pass must never run after the LLM).
        //
        // Positional, tiered removal: the user's own list is Tier 1 (they
        // asked for those words), and the built-in discourse markers only go
        // when their context proves they are hesitations, so "I like pizza"
        // keeps "like". Dictionary terms and AutoText triggers are protected.
        let input_text = if is_voice && self.remove_filler_words {
            let dictionary_terms: Vec<String> = self
                .dictionary
                .known_words()
                .into_iter()
                .map(|w| w.to_lowercase())
                .collect();
            let autotext_triggers: Vec<String> = self
                .autotext
                .entries
                .iter()
                .map(|e| e.trigger.to_lowercase())
                .collect();
            crate::fillers::remove_filler_words(
                &input_text,
                &self.filler_words,
                &dictionary_terms,
                &autotext_triggers,
                &self.profile.language,
                self.filler_strength,
            )
        } else {
            input_text
        };
        push_stage(&mut stages, EditKind::Filler, &before_fillers, &input_text);
        let before_itn = input_text.clone();

        // 0.55. Deterministic backtrack / self-correction resolution (T4).
        //       Voice-only, English-gated (the pass's own gate), and runs
        //       after the filler/self-repair pass and before the gate/model
        //       so the model sees a resolved transcript. `raw_input` stays
        //       the raw ASR output; the resolved text becomes the input to
        //       the gate and the transform. Pure and idempotent: no
        //       inference, no I/O. Skipped at Cleanup level Off.
        let input_text = if is_voice && self.backtrack_enabled {
            crate::transforms::backtrack::resolve_backtracks(&input_text, &self.profile.language)
        } else {
            input_text
        };
        push_stage(&mut stages, EditKind::Correction, &before_itn, &input_text);
        let before_itn = input_text.clone();

        // 0.6. Deterministic ITN (numbers, dates, phones, money, units).
        let input_text = if is_voice && itn::should_run(&self.profile.language) {
            itn::normalize(&input_text)
        } else {
            input_text
        };
        push_stage(&mut stages, EditKind::Format, &before_itn, &input_text);

        // F-62: remember the text after the deterministic passes (the
        // floor ladder's first fallback) before the transform runs.
        let post_itn = input_text.clone();

        // 0.7. Intent routing (TinyDecide classify + Needle 3 extract,
        //      voice-only, ~20 ms). Classifies the transcript and embeds
        //      it. Non-dictation intents (command, code, question) skip the
        //      polish pass: a command should be executed, not polished into
        //      a sentence; code should preserve formatting; a question
        //      should be injected as-is, not answered.
        //
        //      When the intent is Command, the decision provider also
        //      extracts a structured tool call (Needle 3's specialty:
        //      86% Mobile Actions accuracy). The desktop app executes the
        //      action instead of injecting the raw text.
        //
        //      When no decision provider is loaded, this is a no-op and the
        //      pipeline behaves exactly as before.
        let (intent, embedding, command) = if is_voice {
            match self.decision {
                Some(dp) => {
                    // P2.2: an armed command take bypasses auto-classification
                    // — the arm decides, not the classifier. Without a
                    // decision provider there is nothing to extract with, so
                    // the take falls through to dictation behavior (P2.7
                    // fallback plugs this hole).
                    let intent = if self.force_command {
                        tracing::info!("intent_routing_forced_command");
                        crate::llm::Intent::Command
                    } else {
                        dp.classify_intent(&input_text)
                    };
                    let embedding = dp.embed_text(&input_text);
                    let command = if intent == crate::llm::Intent::Command {
                        let cmd = dp.extract_command(&input_text);
                        if let Some(ref c) = cmd {
                            // Argument values can carry dictated text (the
                            // body of a message, a search query); log the
                            // shape only.
                            let arg_keys = c
                                .arguments
                                .as_object()
                                .map(|o| o.keys().cloned().collect::<Vec<_>>().join(", "))
                                .unwrap_or_default();
                            tracing::info!(
                                tool = %c.tool,
                                arg_keys = %arg_keys,
                                "intent_routing_command_extracted"
                            );
                        }
                        cmd
                    } else {
                        None
                    };
                    if !intent.needs_polish() {
                        tracing::info!(intent = intent.label(), "intent_routing_skip_polish");
                    }
                    (Some(intent), embedding, command)
                }
                None => (None, None, None),
            }
        } else {
            (None, None, None)
        };

        // 1. Protect AutoText values (typed `/trigger`s) and, for voice,
        //    spoken snippet phrases, so the exact values survive a transform.
        //    The two namespaces are disjoint, so protect each on the original
        //    text and keep the pass that matched anything.
        let protected = if is_voice {
            let typed = protect::protect(&input_text, self.autotext, &context, self.date_format);
            let spoken = protect::protect_snippets_with(
                &input_text,
                self.autotext,
                &context,
                self.system_autotext,
                self.date_format,
            );
            if spoken.has_placeholders() {
                spoken
            } else {
                typed
            }
        } else {
            protect::protect(&input_text, self.autotext, &context, self.date_format)
        };
        let autotext_expanded = protected.has_placeholders();

        // 2. Choose the transform (owned, so the match arms have a uniform type).
        //
        // Intent routing: when the decision provider classified the
        // transcript as a non-dictation intent (command, code, question),
        // skip the auto-apply transform. The user's explicit transform
        // choice (explicit_transform) still wins — intent routing only
        // affects the auto-apply path.
        let transform: Option<TransformDefinition> = match explicit_transform {
            Some(t) => Some(t.clone()),
            None if input.source == InputSource::Voice && self.auto_apply => {
                // Intent routing: non-dictation intents skip the polish.
                if let Some(intent) = intent {
                    if !intent.needs_polish() {
                        None
                    } else {
                        self.transforms.auto_apply().cloned()
                    }
                } else {
                    self.transforms.auto_apply().cloned()
                }
            }
            None => None,
        };

        // 3. Run the transform (if any and if a provider is ready).
        //
        // P5.1: deterministic polish gate. When a local LLM provider is
        // active and the gate is on, short clean utterances skip the
        // 500 ms – 3 s polish pass. AutoText expansion is unaffected (it ran
        // at step 1 and is restored at step 4 regardless).
        let gate_skip = (transform.is_some()
            && self.inference.is_some_and(|p| p.is_local())
            && self.polish_gate_enabled)
            .then(|| {
                // P6.2: the extended gate composes the original rules with
                // self-correction / list-cue / email-context / confidence
                // checks. Word confidences are not plumbed into the speech
                // path yet, so they are `None` (the conf condition does not
                // block a skip).
                crate::transforms::gate::decide(
                    &protected.text,
                    &crate::transforms::gate::GateOpts {
                        language: self.profile.language.clone(),
                        max_short_words: self.polish_gate_threshold_words,
                        skip_when_clean: self.polish_skip_when_clean,
                        app_type: Some(
                            if self.platform.active_application().is_some_and(|a| {
                                a.application_type == crate::context::AppType::Email
                            }) {
                                crate::transforms::gate::AppTypeHint::Email
                            } else {
                                crate::transforms::gate::AppTypeHint::Other
                            },
                        ),
                        word_confidences: None,
                    },
                )
            });
        if let Some(decision) = &gate_skip {
            if !decision.should_polish {
                tracing::info!(reason = decision.reason, "transform_skipped_gate");
            }
        }

        // When the intent classifier skipped the polish (command/code/
        // question), record the skip reason so the UI can surface it. The
        // text passes through AutoText expansion (step 4) but no transform.
        let intent_skip_result =
            intent
                .filter(|i| !i.needs_polish())
                .map(|i| engine::TransformResult {
                    text: protected.text.clone(),
                    transformed: false,
                    metrics: engine::TransformMetrics {
                        latency_ms: 0,
                        fell_back: true,
                        failure: None,
                        skip_reason: Some(engine::SkipReason::IntentSkip {
                            intent: i.label().to_string(),
                        }),
                    },
                    input_text: Some(input_text.clone()),
                });

        let (text_after_transform, transform_result) = if let Some(r) = intent_skip_result {
            (r.text.clone(), Some(r))
        } else {
            match transform.as_ref() {
                Some(t) => match self.inference {
                    Some(provider) => {
                        // T3a: the same pure decision the engine applies to the
                        // prompt/budget also produces the user-visible reason.
                        let decision = crate::profile::decide_profile(
                            resolved_profile,
                            provider.model_id(),
                            self.polish_max_change_percent,
                        );
                        if !decision.reason.is_empty() {
                            profile_reason = decision.reason.clone();
                            tracing::info!(reason = %profile_reason, "polish_profile_fallback");
                        } else if !decision.note.is_empty() {
                            profile_reason = decision.note.clone();
                        }
                        if let Some(decision) = gate_skip.as_ref().filter(|d| !d.should_polish) {
                            // Gate decided to skip: produce the same
                            // TransformResult shape the existing skip paths use
                            // (transformed: false, skip_reason set) so the pill,
                            // tray and toast all surface the reason via the
                            // existing channel.
                            let result = engine::TransformResult {
                                text: protected.text.clone(),
                                transformed: false,
                                input_text: Some(input_text.clone()),
                                metrics: engine::TransformMetrics {
                                    latency_ms: 0,
                                    fell_back: true,
                                    failure: None,
                                    skip_reason: Some(engine::SkipReason::GateSkip {
                                        detail: decision.reason.to_string(),
                                    }),
                                },
                            };
                            (result.text.clone(), Some(result))
                        } else {
                            // T5.9: the master personalization switch. When off, no
                            // preferences of any kind (explicit or learned) reach
                            // the prompt; AutoText, dictionary protection and
                            // deterministic transforms are unaffected.
                            let packet = if self.profile.learn_from_edits {
                                personalization::packet::resolve(self.profile, &context)
                            } else {
                                personalization::packet::disabled()
                            };
                            let mut style = packet.style;
                            // B2: the take's style (explicit pick, per-app
                            // override, then the category table) reaches the
                            // model only when the profile lets it reword.
                            // Clean (Cleanup Light) gets the deterministic pass
                            // alone, after the transform.
                            let mut s1_control = self.profile.s1_control;
                            if style_reaches_model(resolved_profile, explicit_transform.is_some()) {
                                for p in &take_style.phrases {
                                    if !style.contains(p) {
                                        style.push(p.clone());
                                    }
                                }
                                if let Some(styling) = take_style
                                    .tone
                                    .and_then(crate::style_category::StyleTone::s1_styling)
                                {
                                    s1_control.styling = styling;
                                }
                            }
                            // T07: cap the dictionary terms that reach the
                            // prompt at MAX_PROMPT_TERMS, ranked by relevance
                            // to this take (spoken > phonetic > usage).
                            // `input_text` is the corrected transcript the
                            // model will see.
                            let known = select_prompt_terms(self.dictionary, &input_text);
                            let ctx = PromptContext {
                                app: Some(context.clone()),
                                preferences: style,
                                preferred_terms: known,
                                user_instruction: None,
                                language: self.profile.language.clone(),
                                s1_control,
                                list_style: self.list_style,
                                polish_max_change_percent: self.polish_max_change_percent,
                                screen_terms: self.screen_terms.to_vec(),
                                user_override: crate::profile::encode_instruction(
                                    resolved_profile,
                                    raw_user_override,
                                ),
                            };
                            let mut result = engine::run_transform_blocking(
                                provider,
                                t,
                                &protected.text,
                                &ctx,
                                &mut self.token_sink,
                            );
                            if result.input_text.is_none() {
                                result.input_text = Some(input_text.clone());
                            }
                            // P6.3: protected-terms guard. After the model
                            // output has passed the validator, verify that
                            // protected tokens (lexicon terms, numbers, URLs,
                            // emails, code identifiers) survived the
                            // round-trip. Changed tokens are restored in
                            // place; > 3 changes or a hallucinated phrase
                            // rejects the model output entirely.
                            if result.transformed {
                                let protected_spans = crate::transforms::guard::collect_protected(
                                    &protected.text,
                                    &self
                                        .dictionary
                                        .words
                                        .iter()
                                        .map(|w| w.word.clone())
                                        .collect::<Vec<_>>(),
                                    &[],
                                );
                                match crate::transforms::guard::restore_or_reject(
                                    &protected.text,
                                    &result.text,
                                    &protected_spans,
                                ) {
                                    crate::transforms::guard::GuardResult::Accept(guarded) => {
                                        if guarded != result.text {
                                            tracing::info!("guard_restored_protected_tokens");
                                        }
                                        result.text = guarded;
                                    }
                                    crate::transforms::guard::GuardResult::Reject { reason } => {
                                        tracing::info!(reason = %reason, "guard_rejected_polish_output");
                                        // The fallback hands the user the text
                                        // before the transform, so it never sees
                                        // the engine-exit sanitizer. Live shape:
                                        // history row 39c86ce7, the Apple on-device
                                        // engine emitted "I mean Monday.." and a
                                        // guard reject returned it verbatim.
                                        result.text = engine::sanitize_punctuation(&protected.text);
                                        result.transformed = false;
                                        result.metrics.fell_back = true;
                                        result.metrics.skip_reason =
                                            Some(engine::SkipReason::ValidationRejected {
                                                kind: format!("guard: {reason}"),
                                            });
                                    }
                                }
                            }
                            (result.text.clone(), Some(result))
                        }
                    }
                    None => {
                        // No model: expand AutoText (and snippets for voice).
                        let mut expanded = autotext::expand::expand(
                            &input_text,
                            self.autotext,
                            &context,
                            self.date_format,
                        );
                        if is_voice {
                            expanded = autotext::expand::expand_snippets_with(
                                &expanded,
                                self.autotext,
                                &context,
                                self.system_autotext,
                                self.date_format,
                            );
                        }
                        // Same fallback hole as the guard-reject arm: the user
                        // asked for polish, no model answered, and the text
                        // delivered here is the engine's own, so it never
                        // reached the engine-exit sanitizer.
                        let expanded = engine::sanitize_punctuation(&expanded);
                        // P1-16: flag the skip so the UI can tell the user why
                        // nothing was polished.
                        let result = engine::TransformResult {
                            text: expanded.clone(),
                            transformed: false,
                            metrics: engine::TransformMetrics {
                                latency_ms: 0,
                                fell_back: true,
                                failure: None,
                                skip_reason: Some(engine::SkipReason::NoModelLoaded),
                            },
                            input_text: Some(input_text.clone()),
                        };
                        (expanded, Some(result))
                    }
                },
                None => (protected.text.clone(), None),
            }
        };

        // 4. Restore AutoText values, or expand directly when no transform ran.
        let final_text = if autotext_expanded {
            protect::restore(&text_after_transform, &protected)
        } else if transform.is_none() {
            // No transform: expand triggers directly (typed input path), plus
            // spoken snippets for voice.
            let mut expanded =
                autotext::expand::expand(&input_text, self.autotext, &context, self.date_format);
            if is_voice {
                expanded = autotext::expand::expand_snippets_with(
                    &expanded,
                    self.autotext,
                    &context,
                    self.system_autotext,
                    self.date_format,
                );
            }
            expanded
        } else {
            text_after_transform
        };

        // The AutoText and polish stages. When polish changed the text, its
        // own pair (AutoText restored on both sides) is the boundary: the
        // expansion is everything before it. Otherwise any change between
        // the ITN output and here is the expansion.
        let polish_pair = transform_result
            .as_ref()
            .filter(|t| t.transformed)
            .map(|t| {
                (
                    protect::restore(&protected.text, &protected),
                    protect::restore(&t.text, &protected),
                )
            })
            .filter(|(before, after)| before != after);
        match &polish_pair {
            Some((before, after)) => {
                push_stage(&mut stages, EditKind::Autotext, &input_text, before);
                push_stage(&mut stages, EditKind::Polish, before, after);
                push_stage(&mut stages, EditKind::Polish, after, &final_text);
            }
            None => push_stage(&mut stages, EditKind::Autotext, &input_text, &final_text),
        }
        let before_emoji = final_text.clone();

        // 5. Emoji restore (P3.2): spoken emoji phrases survive the LLM
        //    polish as words, so restore them AFTER the transform. Voice-only
        //    (typed text is the user's own), English-gated like ITN, and
        //    behind the `restore_emoji` setting. Idempotent by construction.
        let final_text =
            if is_voice && self.restore_emoji && itn::should_run(&self.profile.language) {
                emoji::restore(&final_text)
            } else {
                final_text
            };

        // 5.5. Spoken-emoji formatting (BUG-002): "thumbs up emoji" → "👍".
        //      Voice-only, after the transform for the same reason as step 5,
        //      and behind the `spoken_emoji` setting. Idempotent.
        let final_text = if is_voice && self.spoken_emoji {
            crate::transforms::spoken_emoji::format_spoken_emoji(&final_text, true)
        } else {
            final_text
        };
        push_stage(&mut stages, EditKind::Format, &before_emoji, &final_text);
        let before_snap = final_text.clone();

        // T18: snap on-screen names to their on-screen spelling, for every
        // model. Model-card cleanup models (SpeakoFlow Mini, S1-mini,
        // Qwen3.5-2B) cannot be told to spell names from the screen, so
        // after polish (or when it was skipped — the pass is cheap and
        // deterministic) any word that phonetically matches a screen term
        // is rewritten to the term's spelling. Runs on the text with
        // placeholders restored: the snap never touches URL, email, code
        // or placeholder words, and it only rewrites a word core, so the
        // P6.3 protected-terms guard cannot fight it (the restored text is
        // the final text, and the polish_change pair below is derived
        // before this step). Voice-only, like the other screen-aware
        // passes; typed text is the user's own.
        let (final_text, snap_count) = if is_voice && !self.screen_terms.is_empty() {
            let (snapped, snaps) =
                crate::rescoring::snap_to_screen_terms(&final_text, self.screen_terms);
            if !snaps.is_empty() {
                // Counts only, never text (privacy rule: raw screen text
                // and transcript text never enter a trace).
                tracing::info!(snap_count = snaps.len(), "screen_term_snaps");
            }
            (snapped, snaps.len())
        } else {
            (final_text, 0)
        };
        push_stage(&mut stages, EditKind::Correction, &before_snap, &final_text);
        let before_style = final_text.clone();

        // B2: deterministic style pass, last, so names the snap just fixed
        // are protected. Runs only on automatic voice polish (never on typed
        // text, an explicit transform, or a take the intent router skipped),
        // never when the profile is Off (Cleanup Off, code, terminals), and
        // only for English. It changes letter case and the final period only,
        // so it cannot lose a word: a failed model still delivers its
        // fallback text, styled the same way.
        let final_text = match take_style.tone {
            Some(tone)
                if is_voice
                    && explicit_transform.is_none()
                    && transform.is_some()
                    && !resolved_profile.is_off()
                    && itn::should_run(&self.profile.language) =>
            {
                let protected: Vec<String> = self
                    .dictionary
                    .words
                    .iter()
                    .map(|w| w.word.clone())
                    .chain(self.screen_terms.iter().cloned())
                    .collect();
                crate::transforms::style_format::apply_style_format(
                    &final_text,
                    tone,
                    take_style.category,
                    &protected,
                )
            }
            _ => final_text,
        };
        push_stage(&mut stages, EditKind::Format, &before_style, &final_text);

        // A transform was selected but no provider was loaded: the pipeline
        // produced AutoText-only output. Flag it so the caller can tell the
        // user why nothing was rewritten.
        //
        // This used to be `transform.is_some() && transform_result.is_none()`,
        // which can never be true here: the no-provider arm returns
        // `Some(TransformResult { .., skip_reason: NoModelLoaded })`, so the
        // flag was false on exactly the path it was written for and the
        // `Warn` log line in `dictation.rs` could never fire. Read the reason
        // the arm recorded instead of inferring it from an Option.
        let transform_skipped_no_model = transform.is_some()
            && transform_result.as_ref().is_some_and(|t| {
                t.metrics.skip_reason.as_ref() == Some(&engine::SkipReason::NoModelLoaded)
            });

        // The pair the polish stage actually saw and produced, with AutoText
        // values restored on both sides so an expansion can never look like a
        // model edit. `protected.text` is the true model input; the engine's
        // `input_text` is chunk-local on split runs.
        //
        // T05a: this pair is the stage boundary the settle producer uses to
        // derive attributed edits. Because it is the polish stage's own
        // input/output (not the raw-ASR-to-final diff), dictionary
        // correction, filler removal, ITN and AutoText expansion are
        // excluded by construction.
        let polish_change = polish_pair;

        PipelineResult {
            final_text,
            raw_input,
            transformed: transform_result.as_ref().is_some_and(|r| r.transformed),
            autotext_expanded,
            context,
            transform: transform_result,
            polish_change,
            transform_skipped_no_model,
            intent,
            embedding,
            command,
            screen_term_snaps: snap_count,
            stages,
            post_itn,
            polish_profile: resolved_profile,
            polish_profile_reason: profile_reason,
        }
    }
}

/// Remove filler words from a transcript. Only removes whole-word, case-
/// insensitive matches that are NOT part of a longer word (e.g. "er" is
/// removed but "error" is not). Cleans up double spaces left behind.
///
/// Line-aware: newlines are preserved (a filler word at a line boundary is
/// dropped along with its surrounding whitespace), so this pass is safe to
/// run on the raw transcript before a transform.
/// Drops control characters that have no place in a document, keeping the
/// tab and newline the transcript may legitimately contain.
fn strip_control_characters(text: &str) -> String {
    let keep = |c: char| !c.is_control() || matches!(c, '\n' | '\t');
    if text.chars().all(keep) {
        return text.to_string();
    }
    text.chars().filter(|c| keep(*c)).collect()
}

/// Levenshtein edit distance between two strings (case-insensitive).
pub(crate) fn edit_distance_public(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let (m, n) = (a.len(), b.len());
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

/// Cap on how many dictionary terms reach the polish prompt per take.
/// The full list is not needed: dictionary terms are already enforced
/// deterministically by `correct_with_dictionary` before the model runs, so
/// the prompt only needs the terms relevant to this take. A bounded,
/// deterministically ordered list keeps prefill fast (and remote cost down)
/// while keeping the dynamic prompt block stable across takes (D006).
const MAX_PROMPT_TERMS: usize = 40;

/// Selects at most [`MAX_PROMPT_TERMS`] dictionary terms for the polish
/// prompt's `preferred_terms`, in priority order:
///
/// 1. terms that appear in the transcript (exact, case-insensitive,
///    punctuation-folded) — never dropped, even past the cap;
/// 2. terms whose phonetic code (Double Metaphone, the rescoring helper) is
///    the same as a transcript token's — the model may still hear them
///    differently, so they are worth naming;
/// 3. remaining terms by usage frequency (desc), then dictionary order.
///
/// The result is the `keep 'x' as written` entries in that order, so the
/// same dictionary + take always yields the same term list (cache-friendly
/// prompts).
fn select_prompt_terms(dictionary: &Dictionary, transcript: &str) -> Vec<String> {
    if dictionary.words.is_empty() {
        return Vec::new();
    }

    // Transcript tokens, punctuation-stripped and lowercased (the same
    // folding the correction pass matches on, minus whitespace so
    // "GPT-4" matches "gpt4").
    let mut transcript_tokens: Vec<String> = transcript
        .split_whitespace()
        .map(|t| {
            t.chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
                .to_lowercase()
        })
        .filter(|t| !t.is_empty())
        .collect();
    transcript_tokens.sort();

    // Phonetic codes of the transcript tokens, for the tier-2 match. Only
    // ASCII tokens have a code (rphonetic is byte-indexed); anything else
    // scores on the exact tier alone.
    let dm = rphonetic::DoubleMetaphone::new(None);
    let transcript_codes: Vec<String> = transcript_tokens
        .iter()
        .filter(|t| t.is_ascii())
        .map(|t| dm.double_metaphone(t).primary().to_string())
        .filter(|c| !c.is_empty())
        .collect();

    let mut in_transcript: Vec<&DictionaryWord> = Vec::new();
    let mut phonetic_match: Vec<&DictionaryWord> = Vec::new();
    let mut rest: Vec<&DictionaryWord> = Vec::new();
    for w in &dictionary.words {
        let folded = fold_lower(&w.word);
        if transcript_tokens.binary_search(&folded).is_ok() {
            in_transcript.push(w);
        } else if w.word.is_ascii()
            && !transcript_codes.is_empty()
            && transcript_codes.contains(&dm.double_metaphone(&folded).primary().to_string())
        {
            phonetic_match.push(w);
        } else {
            rest.push(w);
        }
    }

    // Tier 3: usage frequency desc, then dictionary (stored) order. The
    // dictionary is kept sorted by word, so a stable sort on the negated
    // count preserves that order for equal counts.
    rest.sort_by_key(|w| std::cmp::Reverse(w.usage_count));

    // Tier 1 is never dropped, even past the cap. Tiers 2 + 3 fill the
    // remaining slots in order.
    let mut selected: Vec<&DictionaryWord> = in_transcript;
    let budget = MAX_PROMPT_TERMS.saturating_sub(selected.len());
    let phonetic_take = budget.min(phonetic_match.len());
    selected.extend_from_slice(&phonetic_match[..phonetic_take]);
    let rest_take = (budget - phonetic_take).min(rest.len());
    selected.extend_from_slice(&rest[..rest_take]);

    selected
        .iter()
        .map(|w| format!("keep '{}' as written", w.word))
        .collect()
}

/// Punctuation-folded lowercase form for exact dictionary comparison:
/// keeps letters, digits and spaces, drops everything else, and collapses
/// whitespace runs. "GPT-4" folds to "gpt4", "VS Code" to "vs code", so a
/// dictated token matches the canonical word without the near-miss pass.
fn fold_lower(s: &str) -> String {
    let kept: String = s
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect();
    kept.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Corrects words in a transcript using the user's dictionary.
///
/// Exact matches (punctuation-folded, case-insensitive) always rewrite to the
/// canonical spelling. Words the user taught additionally allow edit-distance
/// <= 2 near-miss correction, fixing ASR mishearings of proper nouns and
/// jargon. Builtin seeds are exact-only: common acronyms sit within distance
/// 2 of ordinary words ("apt" -> "API", "its" -> "iOS"), so they must never
/// take the near-miss path (see `DictionaryWord::fuzzy`).
///
/// Words shorter than 3 characters are skipped (too risky to correct).
///
/// Pack terms (vocabulary packs) run as a final, lowest-priority FUZZY-only
/// tier: they only fire when none of the passes above matched the token, and
/// under a stricter bar than the dictation passes (similarity >= 0.85, alias
/// length >= 7) because pack data is curated, not user-taught.
fn correct_with_dictionary(
    text: &str,
    dictionary: &Dictionary,
    pack_terms: &[crate::vocab::PackTerm],
    checker: &dyn WordChecker,
) -> String {
    // P3.7 (plan §3.7): the fuzzy fixer is now a thin wrapper over
    // `rescoring.rs`. Pass 1 (exact/alias via the shared lookup) runs first
    // and rewrites matched 1–4-word spans to the canonical spelling; the
    // per-token near-miss tiers (edit-distance fuzzy + pack fuzzy) run as
    // before over the spans pass 1 did not claim. Engines without word
    // timings feed confidence 1.0, so the phonetic pass of `rescore` never
    // fires here — the confidence-gated path arrives with P3.7a's
    // `transcribe_detailed` wiring.
    if dictionary.words.is_empty() && pack_terms.is_empty() {
        return text.to_string();
    }

    // Build lookup entries: (lowercased, canonical, word_count).
    struct Entry {
        lower: String,
        canonical: String,
        count: usize,
        /// User words allow distance-2 near-miss correction; builtin seeds
        /// are exact-only (see `DictionaryWord::fuzzy`).
        fuzzy: bool,
    }
    let mut entries: Vec<Entry> = dictionary
        .words
        .iter()
        .map(|w| {
            let lower = w.word.to_lowercase();
            let count = lower.split_whitespace().count();
            Entry {
                lower,
                canonical: w.word.clone(),
                count,
                fuzzy: w.fuzzy,
            }
        })
        .collect();
    // Index single-word aliases as exact-only entries so the per-token tier
    // can correct a possessive/contraction whose core is an alias ("Zoe's"
    // -> "Zowie's"). Pass 1 already rewrites non-possessive aliases; the
    // apostrophe suffix stops that exact match, so the per-token tier fills
    // the gap. Exact-only (fuzzy: false) to avoid new near-miss false
    // positives on the alias surface.
    for w in &dictionary.words {
        if w.word.split_whitespace().count() != 1 {
            continue;
        }
        for alias in &w.aliases {
            if alias.split_whitespace().count() != 1 {
                continue;
            }
            entries.push(Entry {
                lower: alias.to_lowercase(),
                canonical: w.word.clone(),
                count: 1,
                fuzzy: false,
            });
        }
    }

    // Split into tokens, preserving punctuation.
    let tokens: Vec<&str> = text.split_whitespace().collect();

    // Pass 1 (P3.7): exact term/alias replacement through the shared
    // rescoring module. Confidence is 1.0 (no per-word confidences in the
    // text-only path), so only the exact/alias pass can rewrite here; the
    // phonetic pass requires a low-conf word or a weight-2+ term, neither of
    // which exists in this call. Spans it claims are skipped by the
    // per-token tiers below (their canonical spelling is already in place,
    // and the near-miss tiers would only find the canonical word itself,
    // which is a no-op replacement).
    let (_pass1_words, _pass1_reps) = if !tokens.is_empty() {
        let rescore_words: Vec<String> = tokens
            .iter()
            .map(|t| {
                t.chars()
                    .filter(|c| c.is_alphanumeric())
                    .collect::<String>()
                    .to_lowercase()
            })
            .collect();
        let mut rescore_terms: Vec<crate::rescoring::RescoreTerm> = dictionary
            .words
            .iter()
            .map(|w| crate::rescoring::RescoreTerm {
                text: w.word.clone(),
                aliases: w.aliases.clone(),
                // User-taught words are authoritative: the text-only path
                // feeds confidence 1.0, so without the waive weight the
                // exact/alias pass is gated out and aliases never fire.
                weight: crate::rescoring::WEIGHT_WAIVE,
            })
            .collect();
        rescore_terms.extend(pack_terms.iter().map(|pt| crate::rescoring::RescoreTerm {
            text: pt.canonical.clone(),
            aliases: vec![pt.alias.clone()],
            weight: 1.0,
        }));
        if rescore_terms.is_empty() {
            (rescore_words, Vec::new())
        } else {
            crate::rescoring::rescore_words(
                &rescore_words,
                &vec![1.0f32; rescore_words.len()],
                &rescore_terms,
            )
        }
    } else {
        (Vec::new(), Vec::new())
    };
    // Which token positions pass 1 consumed (the canonical spelling now
    // occupies `start`, the rest of the span was dropped). Multi-word
    // claims are re-checked against the original text here: a span that
    // crosses a sentence/clause boundary or swallows a standalone
    // stopword is released back to the per-token tiers (which then fall
    // through to "keep the token as-is"), instead of being spliced in as
    // a joined canonical word. Single-token claims always stand — the
    // single-token path is untouched (plan row 6).
    let mut pass1_consumed = vec![false; tokens.len()];
    // For each token position, the (end, replacement) of the pass-1 span that
    // starts there, if any. The output loop emits each span from its own
    // replacement text and end. It must NOT merge consecutive consumed tokens
    // (that would collapse two adjacent single-token replacements into one
    // word) nor index the filtered `pass1_words` (which misaligns once a
    // multi-word span drops tokens before it).
    let mut pass1_span: Vec<Option<(usize, String)>> = vec![None; tokens.len()];
    for rep in &_pass1_reps {
        let (start, end) = (rep.start, rep.end);
        if end - start >= 2
            && (dictionary::slice_crosses_punctuation(&tokens, start, end, text)
                || dictionary::span_joins_through_stopword(&tokens, start, end, &rep.replacement))
        {
            continue;
        }
        pass1_span[start] = Some((end, rep.replacement.clone()));
        for slot in pass1_consumed.iter_mut().take(rep.end).skip(rep.start) {
            *slot = true;
        }
    }
    // The per-token tiers run over the ORIGINAL tokens (they are
    // position-independent: each tier only looks at the token at hand), so
    // we re-drive them over every unconsumed position; pass-1 spans are
    // emitted as their canonical word (the first consumed token keeps its
    // leading punctuation, the span's last consumed token keeps its trailing
    // punctuation, exactly as the old multi-word exact pass did).
    let mut out: Vec<String> = Vec::with_capacity(tokens.len());
    let mut j = 0;
    while j < tokens.len() {
        if let Some(&Some((end, ref replacement))) = pass1_span.get(j) {
            // This position starts a pass-1 span. Emit its own replacement and
            // jump to the span's end, so adjacent single-token replacements
            // each emit their own word.
            let start = j;
            let last = end - 1;
            let leading: String = tokens[start]
                .chars()
                .take_while(|c| !c.is_alphanumeric())
                .collect();
            let trailing: String = tokens[last]
                .chars()
                .rev()
                .take_while(|c| !c.is_alphanumeric())
                .collect();
            out.push(format!("{leading}{replacement}{trailing}"));
            j = end;
            continue;
        }
        let tok = tokens[j];
        let leading: String = tok.chars().take_while(|c| !c.is_alphanumeric()).collect();
        let trailing: String = tok
            .chars()
            .rev()
            .take_while(|c| !c.is_alphanumeric())
            .collect();
        let bare: String = tok.chars().filter(|c| c.is_alphanumeric()).collect();
        let bare_lower = bare.to_lowercase();

        // Try multi-word matches first (longest first), then single-word.
        let mut matched = false;

        for count in (2..=4).rev() {
            if j + count > tokens.len() {
                continue;
            }
            // A multi-word span overlapping a pass-1 span is not attempted:
            // pass 1 already canonicalized it.
            if (j..j + count).any(|k| pass1_consumed[k]) {
                continue;
            }
            // Build the phrase from `count` consecutive tokens.
            let phrase_parts: Vec<String> = (j..j + count)
                .map(|k| {
                    tokens[k]
                        .chars()
                        .filter(|c| c.is_alphanumeric())
                        .collect::<String>()
                        .to_lowercase()
                })
                .collect();
            let phrase = phrase_parts.join(" ");

            if phrase.len() < 3 {
                continue;
            }

            // Check exact match first (punctuation-folded, so "GPT-4" exactly
            // matches the token "gpt4" without needing the near-miss pass).
            let mut found: Option<&Entry> = None;
            for e in &entries {
                if e.count == count && fold_lower(&e.lower) == phrase {
                    found = Some(e);
                    break;
                }
            }
            if found.is_none() {
                // Near match via the word checker (edit distance by default).
                for e in &entries {
                    if e.count != count || !e.fuzzy {
                        continue;
                    }
                    if checker.probability(&e.lower, &phrase, true) >= checker.cutoff() {
                        found = Some(e);
                        break;
                    }
                }
            }

            if let Some(e) = found {
                // Replace the `count` tokens with the canonical phrase.
                // Preserve leading punctuation of the first token and
                // trailing punctuation of the last token.
                let last_tok = tokens[j + count - 1];
                let last_trailing: String = last_tok
                    .chars()
                    .rev()
                    .take_while(|c| !c.is_alphanumeric())
                    .collect();
                out.push(format!("{leading}{}{last_trailing}", e.canonical));
                j += count;
                matched = true;
                break;
            }
        }

        if matched {
            continue;
        }

        // Single-word match.
        //
        // Possessives and contractions ("Zowie's", "don't") match on the core
        // word before the first apostrophe, and the apostrophe suffix is
        // preserved in the output. Matching the bare "Zowies" would
        // fuzzy-match "Zowie" and silently drop the 's.
        let core_end = tok.len().saturating_sub(trailing.len());
        let core_tok = if leading.len() <= core_end {
            &tok[leading.len()..core_end]
        } else {
            ""
        };
        let apostrophe = core_tok.find('\'');
        let suffix: &str = apostrophe.map(|i| &core_tok[i..]).unwrap_or("");
        let match_lower: String = match apostrophe {
            Some(i) => core_tok[..i]
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
                .to_lowercase(),
            None => bare_lower.clone(),
        };

        if match_lower.len() >= 3 {
            let mut found: Option<&Entry> = None;
            for e in &entries {
                if e.count != 1 {
                    continue;
                }
                if fold_lower(&e.lower) == match_lower {
                    found = Some(e);
                    break;
                }
            }
            if found.is_none() {
                for e in &entries {
                    if e.count != 1 || !e.fuzzy {
                        continue;
                    }
                    if checker.probability(&e.lower, &match_lower, true) >= checker.cutoff() {
                        found = Some(e);
                        break;
                    }
                }
            }
            if let Some(e) = found {
                out.push(format!("{leading}{}{}{trailing}", e.canonical, suffix));
                j += 1;
                continue;
            }

            // Final tier: vocabulary packs. Fuzzy-only, lowest authority —
            // only reached when the dictionary passes found no match for
            // this token. Stricter than the dictation passes:
            // similarity >= 0.85 (0.80 + the reference's 0.05 bump) and
            // alias length >= 7 (short aliases are too risky to rewrite
            // dictated text on).
            if !pack_terms.is_empty() {
                let mut pack_hit = false;
                for pt in pack_terms {
                    let alias = fold_lower(&pt.alias);
                    if alias.len() < 7 {
                        continue;
                    }
                    let len_diff = (alias.len() as i32 - match_lower.len() as i32).unsigned_abs();
                    if len_diff > 2 {
                        continue;
                    }
                    let dist = edit_distance_public(&match_lower, &alias);
                    let max_len = match_lower.len().max(alias.len());
                    if dist <= 2 && (1.0 - dist as f32 / max_len as f32) >= 0.85 {
                        out.push(format!("{leading}{}{}{trailing}", pt.canonical, suffix));
                        j += 1;
                        pack_hit = true;
                        break;
                    }
                }
                if pack_hit {
                    continue;
                }
            }
        }

        // No match: keep the token as-is.
        out.push(tok.to_string());
        j += 1;
    }

    out.join(" ")
}

/// The pre-P3.7 dictionary correction, preserved verbatim under `cfg(test)`
/// for the regression-comparison test required by plan §3.7 ("old behaviour
/// stays under `cfg(test)` for regression comparison"). Do not call from
/// production code.
#[cfg(test)]
#[allow(dead_code)]
fn correct_with_dictionary_old(
    text: &str,
    dictionary: &Dictionary,
    pack_terms: &[crate::vocab::PackTerm],
    checker: &dyn WordChecker,
) -> String {
    if dictionary.words.is_empty() && pack_terms.is_empty() {
        return text.to_string();
    }

    // Build lookup entries: (lowercased, canonical, word_count).
    struct Entry {
        lower: String,
        canonical: String,
        count: usize,
        /// User words allow distance-2 near-miss correction; builtin seeds
        /// are exact-only (see `DictionaryWord::fuzzy`).
        fuzzy: bool,
    }
    let entries: Vec<Entry> = dictionary
        .words
        .iter()
        .map(|w| {
            let lower = w.word.to_lowercase();
            let count = lower.split_whitespace().count();
            Entry {
                lower,
                canonical: w.word.clone(),
                count,
                fuzzy: w.fuzzy,
            }
        })
        .collect();

    // Split into tokens, preserving punctuation.
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut result: Vec<String> = Vec::with_capacity(tokens.len());
    let mut i = 0;

    while i < tokens.len() {
        let tok = tokens[i];
        let leading: String = tok.chars().take_while(|c| !c.is_alphanumeric()).collect();
        let trailing: String = tok
            .chars()
            .rev()
            .take_while(|c| !c.is_alphanumeric())
            .collect();
        let bare: String = tok.chars().filter(|c| c.is_alphanumeric()).collect();
        let bare_lower = bare.to_lowercase();

        // Try multi-word matches first (longest first), then single-word.
        let mut matched = false;

        for count in (2..=4).rev() {
            if i + count > tokens.len() {
                continue;
            }
            // Build the phrase from `count` consecutive tokens.
            let phrase_parts: Vec<String> = (i..i + count)
                .map(|j| {
                    tokens[j]
                        .chars()
                        .filter(|c| c.is_alphanumeric())
                        .collect::<String>()
                        .to_lowercase()
                })
                .collect();
            let phrase = phrase_parts.join(" ");

            if phrase.len() < 3 {
                continue;
            }

            // Check exact match first (punctuation-folded, so "GPT-4" exactly
            // matches the token "gpt4" without needing the near-miss pass).
            let mut found: Option<&Entry> = None;
            for e in &entries {
                if e.count == count && fold_lower(&e.lower) == phrase {
                    found = Some(e);
                    break;
                }
            }
            if found.is_none() {
                // Near match via the word checker (edit distance by default).
                for e in &entries {
                    if e.count != count || !e.fuzzy {
                        continue;
                    }
                    if checker.probability(&e.lower, &phrase, true) >= checker.cutoff() {
                        found = Some(e);
                        break;
                    }
                }
            }

            if let Some(e) = found {
                // Replace the `count` tokens with the canonical phrase.
                // Preserve leading punctuation of the first token and
                // trailing punctuation of the last token.
                let last_tok = tokens[i + count - 1];
                let last_trailing: String = last_tok
                    .chars()
                    .rev()
                    .take_while(|c| !c.is_alphanumeric())
                    .collect();
                result.push(format!("{leading}{}{last_trailing}", e.canonical));
                i += count;
                matched = true;
                break;
            }
        }

        if matched {
            continue;
        }

        // Single-word match.
        if bare_lower.len() >= 3 {
            let mut found: Option<&Entry> = None;
            for e in &entries {
                if e.count != 1 {
                    continue;
                }
                if fold_lower(&e.lower) == bare_lower {
                    found = Some(e);
                    break;
                }
            }
            if found.is_none() {
                for e in &entries {
                    if e.count != 1 || !e.fuzzy {
                        continue;
                    }
                    if checker.probability(&e.lower, &bare_lower, true) >= checker.cutoff() {
                        found = Some(e);
                        break;
                    }
                }
            }
            if let Some(e) = found {
                result.push(format!("{leading}{}{trailing}", e.canonical));
                i += 1;
                continue;
            }

            // Final tier: vocabulary packs. Fuzzy-only, lowest authority —
            // only reached when the dictionary passes found no match for
            // this token. Stricter than the dictation passes:
            // similarity >= 0.85 (0.80 + the reference's 0.05 bump) and
            // alias length >= 7 (short aliases are too risky to rewrite
            // dictated text on).
            if !pack_terms.is_empty() {
                let mut pack_hit = false;
                for pt in pack_terms {
                    let alias = fold_lower(&pt.alias);
                    if alias.len() < 7 {
                        continue;
                    }
                    let len_diff = (alias.len() as i32 - bare_lower.len() as i32).unsigned_abs();
                    if len_diff > 2 {
                        continue;
                    }
                    let dist = edit_distance_public(&bare_lower, &alias);
                    let max_len = bare_lower.len().max(alias.len());
                    if dist <= 2 && (1.0 - dist as f32 / max_len as f32) >= 0.85 {
                        result.push(format!("{leading}{}{trailing}", pt.canonical));
                        i += 1;
                        pack_hit = true;
                        break;
                    }
                }
                if pack_hit {
                    continue;
                }
            }
        }

        // No match: keep the token as-is.
        result.push(tok.to_string());
        i += 1;
    }

    result.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::DictionaryWord;
    use crate::{context::normalize, platform::MockPlatform};

    static DICT: std::sync::LazyLock<crate::dictionary::Dictionary> =
        std::sync::LazyLock::new(crate::dictionary::Dictionary::default);
    static STYLES: std::sync::LazyLock<crate::style::StyleProfileStore> =
        std::sync::LazyLock::new(crate::style::StyleProfileStore::with_built_ins);
    static CHECKER: crate::dictionary::EditDistanceChecker =
        crate::dictionary::EditDistanceChecker::new();

    /// A mock inference provider that returns a fixed string.
    struct MockLlm {
        output: String,
    }
    impl InferenceProvider for MockLlm {
        fn model_id(&self) -> &str {
            "mock"
        }
        fn model_name(&self) -> &str {
            "mock"
        }
        fn is_local(&self) -> bool {
            true
        }
        fn generate(
            &self,
            _prompt: &str,
            _params: crate::llm::GenerationParams,
        ) -> Result<String, String> {
            Ok(self.output.clone())
        }
    }

    /// A mock inference provider that records the prompt it saw and returns
    /// a fixed string.
    struct CaptureLlm {
        output: String,
        captured: std::sync::Mutex<Option<String>>,
    }
    impl InferenceProvider for CaptureLlm {
        fn model_id(&self) -> &str {
            "mock"
        }
        fn model_name(&self) -> &str {
            "mock"
        }
        fn is_local(&self) -> bool {
            true
        }
        fn generate(
            &self,
            prompt: &str,
            _params: crate::llm::GenerationParams,
        ) -> Result<String, String> {
            *self.captured.lock().unwrap() = Some(prompt.to_string());
            Ok(self.output.clone())
        }
    }

    /// Builds a minimal pipeline with a capturing mock LLM and runs one
    /// voiced sentence through the auto-apply transform. Returns the prompt
    /// the model saw, so tests can assert which style phrases were injected.
    fn prompt_seen_for(
        app: ApplicationContext,
        active_style: &str,
        explicit_style: &str,
    ) -> String {
        let platform = MockPlatform::with_app(app);
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = CaptureLlm {
            output: "ok".into(),
            captured: std::sync::Mutex::new(None),
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style,
            explicit_style,
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "hello there friend how are you doing today".into(),
        };
        pipeline.run(input, None);
        let captured = llm
            .captured
            .lock()
            .unwrap()
            .take()
            .expect("prompt captured");
        captured
    }

    #[test]
    fn take_screen_terms_reach_the_prompt_context() {
        // A take whose screen shows a name not in the dictionary must pass
        // that name to the polish prompt, so the model can spell it as it
        // appears on screen.
        let platform = MockPlatform::with_app(normalize("com.google.gmail", "Gmail"));
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = CaptureLlm {
            output: "ok".into(),
            captured: std::sync::Mutex::new(None),
        };
        let screen_terms = vec!["Zephyrine".to_string()];
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "style-concise",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &screen_terms,
            word_checker: &CHECKER,
            date_format: "",
            polish_prompt_override: None,
        };
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "email zephyrine about the rollout today".into(),
        };
        pipeline.run(input, None);
        let prompt = llm.captured.lock().unwrap().take().unwrap();
        assert!(
            prompt.contains("Names and terms visible on screen: Zephyrine"),
            "screen term missing from prompt: {prompt}"
        );
    }

    /// Builds a dictionary with `n` numbered words, plus any extras.
    fn big_dictionary(n: usize, extra: &[&str]) -> Dictionary {
        let mut d = Dictionary::default();
        for w in extra {
            d.insert(DictionaryWord::new(*w, "")).unwrap();
        }
        for i in 1..=n {
            d.insert(DictionaryWord::new(format!("Word{i:04}"), ""))
                .unwrap();
        }
        d
    }

    #[test]
    fn prompt_terms_are_capped_at_max_prompt_terms() {
        // A 500-word dictionary must not reach the prompt in full: the
        // selection caps at MAX_PROMPT_TERMS.
        let d = big_dictionary(500, &[]);
        assert_eq!(d.words.len(), 500);
        let terms = select_prompt_terms(&d, "a take with none of those words");
        assert!(
            terms.len() <= MAX_PROMPT_TERMS,
            "expected <= {MAX_PROMPT_TERMS} terms, got {}",
            terms.len()
        );
        // The prompt entry shape is unchanged.
        assert!(
            terms
                .iter()
                .all(|t| t.starts_with("keep '") && t.ends_with("' as written")),
            "unexpected term shape: {terms:?}"
        );
    }

    #[test]
    fn a_term_spoken_in_the_transcript_is_always_included() {
        // Even when the dictionary is far larger than the cap, a term that
        // appears in the transcript (any casing) is never dropped.
        let d = big_dictionary(500, &["Zephyrine"]);
        let terms = select_prompt_terms(&d, "email ZEPHYRINE about the rollout");
        assert!(
            terms.iter().any(|t| t.to_lowercase().contains("zephyrine")),
            "spoken term dropped: {terms:?}"
        );
    }

    /// Builds a pipeline for the snap tests. The stores are boxed so the
    /// returned `Pipeline<'static>` can borrow them by reference; the
    /// boxes are leaked on purpose (a few KB, once per test process — the
    /// same trade-off the `LazyLock` stores above make).
    fn pipeline_with(
        app: ApplicationContext,
        output: &str,
        decision: Option<&SnapDecision>,
        screen_terms: &[String],
    ) -> Pipeline<'static> {
        let platform: &'static MockPlatform = Box::leak(Box::new(MockPlatform::with_app(app)));
        let autotext: &'static AutoTextStore = Box::leak(Box::new(AutoTextStore::default()));
        let transforms: &'static TransformStore =
            Box::leak(Box::new(TransformStore::with_built_ins()));
        let profile: &'static UserProfile = Box::leak(Box::new(UserProfile::default()));
        // CaptureLlm is local; the tests that need a gate skip or an
        // intent skip don't turn the gate on, so localness is inert here.
        let llm: &'static CaptureLlm = Box::leak(Box::new(CaptureLlm {
            output: output.to_string(),
            captured: std::sync::Mutex::new(None),
        }));
        let screen_terms: &'static [String] = Box::leak(Box::new(screen_terms.to_vec()));
        let decision: Option<&'static dyn DecisionProvider> =
            decision.map(|d| Box::leak(Box::new(d.clone())) as &dyn DecisionProvider);
        Pipeline {
            platform,
            autotext,
            transforms,
            profile,
            inference: Some(llm),
            decision,
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "style-concise",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms,
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        }
    }

    /// A decision provider that classifies every take as a given intent
    /// (the snap tests' skip path). The pre-existing intent-routing tests
    /// use `IntentMockDecision` further down for its embedding/command
    /// surface.
    #[derive(Clone)]
    struct SnapDecision {
        intent: crate::llm::Intent,
    }
    impl DecisionProvider for SnapDecision {
        fn model_id(&self) -> &str {
            "snap-decision"
        }
        fn classify_intent(&self, _text: &str) -> crate::llm::Intent {
            self.intent
        }
        fn embed_text(&self, _text: &str) -> Option<Vec<f32>> {
            None
        }
    }

    #[test]
    fn snap_runs_after_polish_for_every_model() {
        // A model-card cleanup model (the mock stands in for SpeakoFlow
        // Mini / S1-mini / Qwen3.5-2B) cannot be told to spell on-screen
        // names; the deterministic snap after polish must fix the
        // spelling the model got wrong. The mock echoes the input with
        // the misheard name, exactly what a card model would produce.
        let app = normalize("com.google.gmail", "Gmail");
        let screen_terms = vec!["Jake".to_string()];
        let mut pipeline =
            pipeline_with(app, "jakey, the rollout is on track", None, &screen_terms);
        let result = pipeline.run(
            UnifiedInput {
                source: InputSource::Voice,
                text: "jakey the rollout is on track".into(),
            },
            None,
        );
        assert!(
            result.final_text.contains("Jake,"),
            "snap after polish did not fix the name: {}",
            result.final_text
        );
    }

    #[test]
    fn snap_runs_when_polish_was_skipped() {
        // The intent classifier skips polish for non-dictation takes; the
        // snap must still run on the unpolished text (it is cheap).
        let app = normalize("com.google.gmail", "Gmail");
        let screen_terms = vec!["Jake".to_string()];
        let decision = SnapDecision {
            intent: crate::llm::Intent::Command,
        };
        let mut pipeline = pipeline_with(
            app,
            "unused: polish is skipped for this intent",
            Some(&decision),
            &screen_terms,
        );
        let result = pipeline.run(
            UnifiedInput {
                source: InputSource::Voice,
                text: "jakey the rollout is on track".into(),
            },
            None,
        );
        assert!(
            result.final_text.contains("Jake"),
            "snap did not run on a polish-skipped take: {}",
            result.final_text
        );
        assert!(!result.transformed);
    }

    #[test]
    fn snap_runs_on_the_no_model_fallback() {
        // transform: None (auto-apply off) takes the AutoText-only path;
        // the snap must still run there.
        let platform = MockPlatform::with_app(normalize("com.google.gmail", "Gmail"));
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let screen_terms = vec!["Jake".to_string()];
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: None,
            decision: None,
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "style-concise",
            explicit_style: "",
            auto_apply: false,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &screen_terms,
            word_checker: &CHECKER,
            date_format: "",
            polish_prompt_override: None,
        };
        let result = pipeline.run(
            UnifiedInput {
                source: InputSource::Voice,
                text: "jakey the rollout is on track".into(),
            },
            None,
        );
        assert!(
            result.final_text.contains("Jake"),
            "snap did not run on the no-model fallback: {}",
            result.final_text
        );
    }

    #[test]
    fn prompt_term_selection_is_deterministic() {
        // Same dictionary, same take, twice: identical term list (prompt
        // cache-friendliness depends on it).
        let d = big_dictionary(500, &["Zephyrine"]);
        let take = "email zephyrine about the rollout today";
        let first = select_prompt_terms(&d, take);
        let second = select_prompt_terms(&d, take);
        assert_eq!(first, second, "selection must be stable across runs");
    }

    #[test]
    fn static_prefix_is_unchanged_by_the_term_cap() {
        // The cache-stable prefix is built from the static rules only; the
        // per-take term cap must not touch it.
        let before = crate::transforms::prompt::static_prefix();
        let d = big_dictionary(500, &["Zephyrine"]);
        let _ = select_prompt_terms(&d, "email zephyrine");
        assert_eq!(
            before,
            crate::transforms::prompt::static_prefix(),
            "static_prefix() changed"
        );
    }

    #[test]
    fn email_app_gets_auto_by_default_without_override() {
        // B2: Gmail (Email), the shipped built-in global style (concise), no
        // override: the Email category's default, Auto, is injected. Neither
        // the old professional category default nor concise leaks in.
        let prompt = prompt_seen_for(normalize("com.google.gmail", "Gmail"), "style-concise", "");
        assert!(
            prompt.contains("keep the speaker's own tone"),
            "Auto default missing: {prompt}"
        );
        assert!(!prompt.contains("use a professional tone"));
        assert!(!prompt.contains("be concise"));
    }

    #[test]
    fn manual_app_override_beats_category_default() {
        // Gmail (Email, category default = professional) with a manual
        // override to casual: casual wins.
        let mut styles = crate::style::StyleProfileStore::with_built_ins();
        styles
            .set_app_style_override("gmail", "style-casual")
            .unwrap();
        let platform = MockPlatform::with_app(normalize("com.google.gmail", "Gmail"));
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = CaptureLlm {
            output: "ok".into(),
            captured: std::sync::Mutex::new(None),
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            dictionary: &DICT,
            styles: &styles,
            active_style: "style-concise",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "hello there friend how are you doing today".into(),
        };
        pipeline.run(input, None);
        let prompt = llm.captured.lock().unwrap().take().unwrap();
        assert!(
            prompt.contains("keep a relaxed, friendly tone"),
            "override (casual) missing: {prompt}"
        );
        assert!(!prompt.contains("use a professional tone"));
    }

    #[test]
    fn explicit_style_beats_override_and_category_default() {
        // Gmail (Email): explicit per-dictation concise beats both the
        // category default (professional) and the global active style.
        let prompt = prompt_seen_for(
            normalize("com.google.gmail", "Gmail"),
            "style-professional",
            "style-concise",
        );
        assert!(prompt.contains("be concise"), "explicit missing: {prompt}");
        assert!(!prompt.contains("use a professional tone"));
    }

    #[test]
    fn unknown_app_type_gets_the_everything_else_style() {
        // B2: an unclassified app resolves to Everything else (Auto by
        // default). A built-in global style no longer stands in for it.
        let prompt = prompt_seen_for(ApplicationContext::unknown(), "style-concise", "");
        assert!(
            prompt.contains("keep the speaker's own tone"),
            "Everything else style missing: {prompt}"
        );
        assert!(!prompt.contains("be concise"));
    }

    #[test]
    fn personalization_off_keeps_preferences_out_of_the_prompt() {
        // T5.9: with the master switch off, neither explicit nor learned
        // preferences reach the prompt, while the active style still does.
        let mut profile = UserProfile::default();
        profile.add(crate::personalization::Preference::new_explicit(
            "Use 'Hi' in greetings",
            "greet with 'Hi'",
        ));
        profile.set_personalization_enabled(false);

        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let llm = CaptureLlm {
            output: "ok".into(),
            captured: std::sync::Mutex::new(None),
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "style-concise",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "hello there friend how are you doing today".into(),
        };
        pipeline.run(input, None);
        let prompt = llm.captured.lock().unwrap().take().unwrap();
        assert!(
            !prompt.contains("greet with 'Hi'"),
            "preference phrase leaked into the prompt with personalization off: {prompt}"
        );
        // The take's style is not a preference: it must still be present.
        assert!(
            prompt.contains("keep the speaker's own tone"),
            "style dropped while personalization is off: {prompt}"
        );
    }

    #[test]
    fn voice_with_transform_and_autotext() {
        let platform = MockPlatform::with_app(normalize("com.google.gmail", "Gmail"));
        let mut autotext = AutoTextStore::default();
        autotext
            .insert(crate::autotext::AutoTextEntry::new(
                "/email",
                "user@example.com",
            ))
            .unwrap();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = MockLlm {
            output: "Please send the updated proposal to {{AUTOTEXT_0}} and let me know when you receive it.".into(),
        };

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "hey john can you send the updated proposal to /email and let me know when you get a chance".into(),
        };
        let result = pipeline.run(input, None);

        // The email must survive intact.
        assert!(
            result.final_text.contains("user@example.com"),
            "email lost: {}",
            result.final_text
        );
        // The transform ran.
        assert!(result.transformed);
        // Context was detected.
        assert_eq!(
            result.context.application_type,
            crate::context::AppType::Email
        );
    }

    /// `polish_change` is what the settle sweep records as model corrections.
    /// It must contain only the polish stage's edit: filler removal, ITN and
    /// AutoText expansion are deterministic and never learned fixes.
    #[test]
    fn polish_change_excludes_deterministic_passes() {
        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let mut autotext = AutoTextStore::default();
        autotext
            .insert(crate::autotext::AutoTextEntry::new(
                "/email",
                "user@example.com",
            ))
            .unwrap();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = MockLlm {
            output: "I paid $12 and sent it to {{AUTOTEXT_0}} right away.".into(),
        };

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: true,
            backtrack_enabled: true,
            filler_words: vec!["um".into()],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "um i paid twelve dollars and send it to /email okay".into(),
        };
        let result = pipeline.run(input, None);

        let (before, after) = result
            .polish_change
            .expect("polish changed the text, so a pair must exist");
        // Deterministic passes are already reflected on the "before" side.
        assert!(!before.contains("um"), "filler survived: {before}");
        assert!(!before.contains("twelve"), "ITN did not run: {before}");
        assert!(before.contains("$12"), "ITN output missing: {before}");
        // The AutoText value is identical on both sides, so it is not a pair.
        assert!(before.contains("user@example.com"));
        assert!(!before.contains("/email"));
        assert!(after.contains("user@example.com"));
        assert!(
            !teletype_core_edits(&before, &after)
                .iter()
                .any(|e| e.contains("user@example.com")),
            "AutoText expansion leaked into the polish pairs"
        );
    }

    /// T05a: the `polish_change` pair is the polish stage's own
    /// before/after, with AutoText restored on both sides. The settle
    /// producer derives attributed edits from this pair only, so
    /// dictionary, filler, ITN and AutoText changes (which happened
    /// before polish or after it) must not appear in the edits.
    #[test]
    fn polish_change_pair_carries_only_the_polish_stage() {
        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let mut autotext = AutoTextStore::default();
        autotext
            .insert(crate::autotext::AutoTextEntry::new(
                "/email",
                "user@example.com",
            ))
            .unwrap();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = MockLlm {
            output: "I paid $12 and sent it to {{AUTOTEXT_0}} right away.".into(),
        };

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: true,
            backtrack_enabled: true,
            filler_words: vec!["um".into()],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "um i paid twelve dollars and send it to /email okay".into(),
        };
        let result = pipeline.run(input, None);

        // The polish ran and changed the text.
        let (before, after) = result
            .polish_change
            .expect("polish changed the text, so a pair must exist");

        // The before side (what the model saw, restored) must NOT contain
        // the raw filler or the raw number: deterministic passes ran
        // before polish and their output is already in the model input.
        assert!(!before.contains("um"), "filler survived: {before}");
        assert!(
            !before.contains("twelve"),
            "ITN did not run before polish: {before}"
        );
        assert!(before.contains("$12"), "ITN output missing: {before}");

        // The after side must contain the model's fix.
        assert!(after.contains("sent"), "model fix missing: {after}");

        // Both sides have the AutoText value restored, so the expansion
        // is not in the diff.
        assert!(before.contains("user@example.com"));
        assert!(after.contains("user@example.com"));

        // The attributed edits derived from the polish pair must only
        // carry the polish stage's fix, attributed to Polish.
        let edits = crate::learning::settle::edits_from_change(&before, &after);
        for e in &edits {
            assert_eq!(
                e.stage,
                Some(crate::learning::settle::EditStage::Polish),
                "every edit must be attributed to polish"
            );
            let joined = format!("{} {}", e.pattern, e.replacement).to_lowercase();
            assert!(
                !joined.contains("/email"),
                "AutoText trigger leaked: {joined}"
            );
            assert!(!joined.contains("twelve"), "pre-ITN text leaked: {joined}");
        }
    }

    /// T05a: when polish did not run (no model), there is no
    /// `polish_change` and no settle edits are recorded.
    #[test]
    fn no_polish_change_when_polish_not_run() {
        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: None, // no model
            decision: None,
            force_command: false,
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "send it to the team".into(),
        };
        let result = pipeline.run(input, None);

        assert!(result.polish_change.is_none(), "no polish, no pair");
    }

    /// The settle pairs derived from a `polish_change` must never mention the
    /// expanded AutoText value.
    fn teletype_core_edits(before: &str, after: &str) -> Vec<String> {
        crate::learning::settle::edits_from_change(before, after)
            .into_iter()
            .flat_map(|e| [e.pattern, e.replacement])
            .collect()
    }

    #[test]
    fn typed_input_expands_autotext_without_ai() {
        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let mut autotext = AutoTextStore::default();
        autotext
            .insert(crate::autotext::AutoTextEntry::new("/name", "Ali Husain"))
            .unwrap();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: None,
            decision: None,
            force_command: false,
            auto_apply: false,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        let input = UnifiedInput {
            source: InputSource::Typed,
            text: "regards /name".into(),
        };
        let result = pipeline.run(input, None);
        assert_eq!(result.final_text, "regards Ali Husain");
        assert!(!result.transformed);
        assert!(result.autotext_expanded);
    }

    /// G041: a guard-rejected polish falls back to the text *before* the
    /// transform, which never passed the engine-exit sanitizer. Live shape:
    /// history row 39c86ce7 (Apple on-device row), the engine emitted
    /// "I mean Monday.." and the reject returned it verbatim into the user's
    /// document.
    #[test]
    fn guard_rejected_fallback_does_not_paste_doubled_punctuation() {
        let input_text = "please send the summary to Alex, sorry Alice, before the deadline on Friday, I mean Monday.. and copy Bob, cc Carol too, thanks Dana";
        // The model drops only the capitalized tokens, which is under the
        // 40 percent change budget the validator checks, so the validator
        // accepts and the protected-token guard is what rejects.
        let output = "please send the summary, sorry, before the deadline on, I mean Monday.. and copy, cc too, thanks";
        let pipeline = pipeline_with(
            normalize("com.apple.TextEdit", "TextEdit"),
            output,
            None,
            &[],
        );
        let mut pipeline = pipeline;
        let result = pipeline.run(
            UnifiedInput {
                source: InputSource::Voice,
                text: input_text.into(),
            },
            None,
        );
        let skip = format!(
            "{:?}",
            result.transform.as_ref().map(|t| &t.metrics.skip_reason)
        );
        assert!(
            skip.contains("ValidationRejected"),
            "expected a guard rejection in this take, got: {skip}"
        );
        assert!(
            !result.final_text.contains("..") && !result.final_text.contains(",,"),
            "guard-rejected fallback carried doubled punctuation: {}",
            result.final_text
        );
        assert!(
            result.final_text.contains("Monday."),
            "fallback must still carry the sentence: {}",
            result.final_text
        );
    }

    /// The other fallback that hands the user the engine's own text: polish
    /// was asked for and no model answered.
    #[test]
    fn no_model_fallback_does_not_paste_doubled_punctuation() {
        let platform = MockPlatform::with_app(normalize("com.google.gmail", "Gmail"));
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: None,
            decision: None,
            force_command: false,
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let result = pipeline.run(
            UnifiedInput {
                source: InputSource::Voice,
                text: "the build passes now, or does it.. I mean the suite fails".into(),
            },
            None,
        );
        assert!(
            !result.final_text.contains("..") && !result.final_text.contains(",,"),
            "no-model fallback carried doubled punctuation: {}",
            result.final_text
        );
    }

    #[test]
    fn no_model_falls_back_to_expanded_input() {
        let platform = MockPlatform::with_app(normalize("com.google.gmail", "Gmail"));
        let mut autotext = AutoTextStore::default();
        autotext
            .insert(crate::autotext::AutoTextEntry::new(
                "/email",
                "user@example.com",
            ))
            .unwrap();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: None, // no model
            decision: None,
            force_command: false,
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "send to /email".into(),
        };
        let result = pipeline.run(input, None);
        // No model: AutoText still expands, no transform.
        assert_eq!(result.final_text, "send to user@example.com");
        assert!(!result.transformed);
    }

    #[test]
    fn voice_expands_spoken_snippets() {
        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let mut autotext = AutoTextStore::default();
        let mut e = crate::autotext::AutoTextEntry::new("/email", "abcd@gmail.com");
        e.snippet = "my email".into();
        autotext.insert(e).unwrap();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: None,
            decision: None,
            force_command: false,
            auto_apply: false,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        // Voice: the spoken phrase expands even though there's no `/trigger`.
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "my email please".into(),
        };
        let result = pipeline.run(input, None);
        assert_eq!(result.final_text, "abcd@gmail.com please");
        assert!(!result.transformed);

        // Typed input does NOT expand snippets (only spoken).
        let input = UnifiedInput {
            source: InputSource::Typed,
            text: "my email please".into(),
        };
        let result = pipeline.run(input, None);
        assert_eq!(result.final_text, "my email please");
    }

    #[test]
    fn non_ascii_voice_dictation_survives_snippet_paths() {
        // The live stuck pill: a Polish/Cyrillic transcript reached the
        // AutoText protect/expand tiers with a snippet phrase and panicked,
        // because a CHAR index from `match_snippet_at` was used as a BYTE
        // offset into the string. The panic killed the dictation worker
        // before it could ship `PipelineReady`, so the pill never reset.
        // This drives the real pipeline over the same shape of text, then
        // runs the same usage counter the worker runs (dictation.rs).
        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let mut autotext = AutoTextStore::default();
        let mut e = crate::autotext::AutoTextEntry::new("/sig", "Pozdrawiam");
        e.snippet = "my email".into();
        autotext.insert(e).unwrap();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: None,
            decision: None,
            force_command: false,
            auto_apply: false,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        let transcript = "Заборки не оно, my email please, dziękuję";
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: transcript.into(),
        };
        let result = pipeline.run(input, None);
        // The non-ASCII words survive and the spoken snippet still expands.
        assert!(
            result.final_text.contains("Заборки"),
            "{}",
            result.final_text
        );
        assert!(
            result.final_text.contains("Pozdrawiam"),
            "{}",
            result.final_text
        );
        assert!(
            result.final_text.contains("dziękuję"),
            "{}",
            result.final_text
        );

        // The worker's usage counter over the same raw transcript — the exact
        // line that panicked live.
        let counts =
            crate::usage::count_autotext(transcript, &autotext, &ApplicationContext::unknown());
        assert_eq!(counts.get("my email"), Some(&1));
    }

    #[test]
    fn inference_failure_preserves_input() {
        struct FailLlm;
        impl InferenceProvider for FailLlm {
            fn model_id(&self) -> &str {
                "fail"
            }
            fn model_name(&self) -> &str {
                "fail"
            }
            fn generate(&self, _: &str, _: crate::llm::GenerationParams) -> Result<String, String> {
                Err("model crashed".into())
            }
        }
        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = FailLlm;

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "my important words".into(),
        };
        let result = pipeline.run(input, None);
        assert_eq!(result.final_text, "my important words");
        assert!(!result.transformed);
    }

    #[test]
    fn explicit_instruction_overrides_context() {
        // The Rewriter's user_instruction is the explicit instruction.
        // Here we just verify the pipeline passes it through.
        let platform = MockPlatform::with_app(normalize("com.google.gmail", "Gmail"));
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let mut rewriter = transforms.get("builtin-rewriter").unwrap().clone();
        rewriter.auto_apply = false;
        let profile = UserProfile::default();

        let llm = MockLlm {
            output: "Make it super casual, formal text here today bro!".into(),
        };

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            auto_apply: false,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "formal text here today".into(),
        };
        let result = pipeline.run(input, Some(&rewriter));
        assert!(result.transformed);
        assert_eq!(
            result.final_text,
            "Make it super casual, formal text here today bro!"
        );
    }

    // ---- Dictionary correction tests ----

    fn dict_with(words: &[&str]) -> crate::dictionary::Dictionary {
        let mut d = crate::dictionary::Dictionary::default();
        for w in words {
            d.insert(crate::dictionary::DictionaryWord::new(*w, ""))
                .unwrap();
        }
        d
    }

    #[test]
    fn edit_distance_basic() {
        assert_eq!(edit_distance_public("kitten", "sitting"), 3);
        assert_eq!(edit_distance_public("flaw", "lawn"), 2);
        assert_eq!(edit_distance_public("same", "same"), 0);
        assert_eq!(edit_distance_public("", "abc"), 3);
    }

    #[test]
    fn corrects_misheard_proper_noun() {
        let d = dict_with(&["Rida Fatema"]);
        assert_eq!(
            correct_with_dictionary("Rida Fattama is here", &d, &[], &CHECKER),
            "Rida Fatema is here"
        );
    }

    #[test]
    fn corrects_single_char_typo() {
        let d = dict_with(&["Teletype"]);
        assert_eq!(
            correct_with_dictionary("I use Teletype daily", &d, &[], &CHECKER),
            "I use Teletype daily"
        );
    }

    #[test]
    fn corrects_close_mishearing() {
        let d = dict_with(&["IC Markets"]);
        // "IC Margets" is edit distance 2 from "IC Markets"
        assert_eq!(
            correct_with_dictionary("trading on IC Margets", &d, &[], &CHECKER),
            "trading on IC Markets"
        );
    }

    #[test]
    fn zowie_misheard_as_zoe_needs_an_alias() {
        // ASR (Parakeet) hears "Zowie" as "Zoe". The fuzzy path scores
        // "zoe" vs "zowie": edit distance 2, max_len 5, similarity
        // 1 - 2/5 = 0.6 — below even the loosest floor (0.72). So the
        // fuzzy matcher alone must NOT fire; the word stays "Zoe".
        let d = dict_with(&["Zowie"]);
        assert_eq!(
            correct_with_dictionary("I met Zoe today", &d, &[], &CHECKER),
            "I met Zoe today",
            "fuzzy path must not fire: zoe/zowie similarity 0.6 < 0.72 floor"
        );

        // With "Zoe" stored as an alias, pass 1 exact/alias replacement
        // fires deterministically (no similarity threshold) and rewrites
        // every occurrence.
        let mut w = crate::dictionary::DictionaryWord::new("Zowie", "");
        w.aliases = vec!["Zoe".to_string()];
        let mut d2 = crate::dictionary::Dictionary::default();
        d2.insert(w).unwrap();
        assert_eq!(
            correct_with_dictionary("I met Zoe today", &d2, &[], &CHECKER),
            "I met Zowie today",
            "alias pass must rewrite the exact misheard form"
        );
        // The user's exact report: two occurrences in one sentence.
        assert_eq!(
            correct_with_dictionary("Zoe Zoe", &d2, &[], &CHECKER),
            "Zowie Zowie",
            "every alias occurrence must be rewritten"
        );
    }

    #[test]
    fn possessive_keeps_its_apostrophe_s() {
        // "Zowie's" (possessive) must keep the 's. The bare form "Zowies"
        // must not fuzzy-match "Zowie" and drop the possessive.
        let d = dict_with(&["Zowie"]);
        assert_eq!(
            correct_with_dictionary("analyze Zowie's log", &d, &[], &CHECKER),
            "analyze Zowie's log",
            "possessive 's must be preserved"
        );
        // Trailing punctuation after the possessive must survive too.
        assert_eq!(
            correct_with_dictionary("see Zowie's.", &d, &[], &CHECKER),
            "see Zowie's.",
            "trailing punctuation after a possessive must be preserved"
        );
        // A plain (non-possessive) match must still be corrected as before.
        assert_eq!(
            correct_with_dictionary("analyze Zowie log", &d, &[], &CHECKER),
            "analyze Zowie log",
            "non-possessive canonical is unchanged"
        );
        // An alias possessive ("Zoe's", where "Zoe" is an alias of "Zowie")
        // must be corrected to "Zowie's". The ASR hears "Zowie's" as "Zoe's";
        // the apostrophe stops the pass-1 exact match, so the per-token tier
        // (which now indexes single-word aliases) fills the gap and keeps the
        // 's. This is the user's exact report.
        let mut w = crate::dictionary::DictionaryWord::new("Zowie", "");
        w.aliases = vec!["Zoe".to_string()];
        let mut d2 = crate::dictionary::Dictionary::default();
        d2.insert(w).unwrap();
        assert_eq!(
            correct_with_dictionary("Let me analyze Zoe's performance.", &d2, &[], &CHECKER),
            "Let me analyze Zowie's performance.",
            "alias possessive must be corrected and keep the 's"
        );
    }

    #[test]
    fn preserves_punctuation() {
        let d = dict_with(&["Ridha"]);
        // "Ridha" is an exact match for the taught word "Ridha", so it
        // stays as-is. Punctuation is preserved.
        assert_eq!(
            correct_with_dictionary("Hi, Ridha!", &d, &[], &CHECKER),
            "Hi, Ridha!"
        );
    }

    #[test]
    fn does_not_correct_short_words() {
        let d = dict_with(&["ab"]);
        // "ab" is only 2 chars, so it's skipped
        assert_eq!(
            correct_with_dictionary("ab cd ef", &d, &[], &CHECKER),
            "ab cd ef"
        );
    }

    #[test]
    fn does_not_correct_unrelated_words() {
        let d = dict_with(&["Rida"]);
        // "hello" is too far from "Rida"
        assert_eq!(
            correct_with_dictionary("hello world", &d, &[], &CHECKER),
            "hello world"
        );
    }

    #[test]
    fn empty_dictionary_is_noop() {
        let d = crate::dictionary::Dictionary::default();
        assert_eq!(
            correct_with_dictionary("any text here", &d, &[], &CHECKER),
            "any text here"
        );
    }

    // ---- Vocabulary-pack tier tests ----

    /// One pack term: cherrypick <- cherapak (from the tech pack data).
    fn cherrypick_terms() -> Vec<crate::vocab::PackTerm> {
        crate::vocab::terms_for(&["tech".to_string()])
    }

    #[test]
    fn pack_term_corrects_mishearing_when_enabled() {
        let d = crate::dictionary::Dictionary::default();
        let terms = cherrypick_terms();
        assert!(!terms.is_empty(), "tech pack should contribute terms");
        assert_eq!(
            correct_with_dictionary("let us cherapak the fix", &d, &terms, &CHECKER),
            "let us cherrypick the fix",
            "tech pack enabled: cherapak should become cherrypick"
        );
    }

    #[test]
    fn pack_term_not_corrected_when_disabled() {
        let d = crate::dictionary::Dictionary::default();
        // No packs enabled: the mishearing survives.
        assert_eq!(
            correct_with_dictionary("let us cherapak the fix", &d, &[], &CHECKER),
            "let us cherapak the fix",
            "pack disabled: cherapak must not be rewritten"
        );
    }

    #[test]
    fn pack_tier_runs_with_empty_dictionary() {
        // The guard must let pack terms run even when the dictionary is empty.
        let d = crate::dictionary::Dictionary::default();
        assert!(d.words.is_empty());
        let terms = cherrypick_terms();
        assert_eq!(
            correct_with_dictionary("cherapak it", &d, &terms, &CHECKER),
            "cherrypick it"
        );
    }

    #[test]
    fn user_dictionary_beats_pack_term() {
        // The same canonical is taught by the user with different casing;
        // the dictionary pass runs first and must win over the pack tier.
        // "cherrypick" exactly matches the user word "CherryPick"
        // (punctuation-folded, case-insensitive), so the dictionary rewrites
        // it to the user's casing before the pack tier ever sees it.
        let d = dict_with(&["CherryPick"]);
        let terms = cherrypick_terms();
        assert_eq!(
            correct_with_dictionary("let us cherrypick the fix", &d, &terms, &CHECKER),
            "let us CherryPick the fix",
            "user dictionary must win over the pack tier"
        );
        // Without the dictionary the same token still becomes "cherrypick"
        // via the pack tier (lowercase canonical) — proving the pack tier
        // runs when the dictionary finds no match.
        let empty = crate::dictionary::Dictionary::default();
        assert_eq!(
            correct_with_dictionary("let us cherrypick the fix", &empty, &terms, &CHECKER),
            "let us cherrypick the fix"
        );
        // And a true pack mishearing (cherapak -> cherrypick, dist 1, sim
        // 0.91) IS corrected by the pack tier when the dictionary is empty.
        assert_eq!(
            correct_with_dictionary("let us cherapak the fix", &empty, &terms, &CHECKER),
            "let us cherrypick the fix"
        );
    }

    #[test]
    fn pack_fuzzy_rejects_short_or_low_similarity_aliases() {
        let d = crate::dictionary::Dictionary::default();
        let terms = vec![
            // Alias shorter than 7 chars: must never fire.
            crate::vocab::PackTerm {
                canonical: "cherrypick".into(),
                alias: "cherp".into(),
            },
            // Distance 3 (and similarity 0.67 < 0.85): must not fire.
            crate::vocab::PackTerm {
                canonical: "cherrypick".into(),
                alias: "cherpick".into(),
            },
        ];
        // "cherpick" (6 chars) is within len_diff 2 of the token "cherp"
        // (dist 3), but the reference's packFuzzyMinLength = 7 must keep it
        // from firing. With no qualifying alias the token survives.
        assert_eq!(
            correct_with_dictionary("cherp here", &d, &terms, &CHECKER),
            "cherp here",
            "short / low-similarity pack aliases must not rewrite"
        );
        // A 7+ char alias at dist 2 but similarity 0.75 < 0.85: must not
        // fire either (the bump above the dictation floor is the point).
        // "cherrypika" vs "cherrypick": dist 1, sim 0.888 — the real
        // low-similarity case needs dist 2 at length 8: "cherrypik" vs
        // "cherryppik" would be dist 1 too; use "cherrypick" vs "cherrywick"
        // (dist 2, sim 0.75).
        let low_sim = vec![crate::vocab::PackTerm {
            canonical: "cherrypick".into(),
            alias: "cherrywick".into(), // "cherrywick" vs "cherrypick": dist 2, sim 0.75
        }];
        assert_eq!(
            correct_with_dictionary("cherrypick here", &d, &low_sim, &CHECKER),
            "cherrypick here",
            "low-similarity (0.75 < 0.85) alias must not rewrite"
        );
        // But a qualifying alias (dist 1, sim 0.91 >= 0.85, len 7+) fires.
        let good = vec![crate::vocab::PackTerm {
            canonical: "cherrypick".into(),
            alias: "cherrypik".into(),
        }];
        assert_eq!(
            correct_with_dictionary("cherrypik it", &d, &good, &CHECKER),
            "cherrypick it"
        );
    }

    #[test]
    fn pack_tier_preserves_punctuation() {
        let d = crate::dictionary::Dictionary::default();
        let terms = cherrypick_terms();
        // Trailing punctuation is preserved exactly like the existing
        // single-word fuzzy pass (leading punctuation on the first token,
        // trailing on the last).
        assert_eq!(
            correct_with_dictionary("(cherapak)", &d, &terms, &CHECKER),
            "(cherrypick)",
            "leading/trailing punctuation must survive the pack tier"
        );
    }

    #[test]
    fn similarity_floor_rejects_short_word_near_miss() {
        // P0-11: a taught 3-letter word "apt" must not rewrite "app"
        // (dist=1, sim=0.67 < 0.80).
        let d = dict_with(&["apt"]);
        assert_eq!(
            correct_with_dictionary("I use the app daily", &d, &[], &CHECKER),
            "I use the app daily",
            "short word near-miss should not rewrite"
        );
        // But a longer word at dist=2 with sim >= 0.80 should still correct.
        let d2 = dict_with(&["OpenAI"]);
        assert_eq!(
            correct_with_dictionary("I use openai daily", &d2, &[], &CHECKER),
            "I use OpenAI daily",
            "exact match should still work"
        );
    }

    #[test]
    fn similarity_floor_allongs_long_word_near_miss() {
        // P0-11: "Rida Fatema" (11 chars) vs "Rida Fattama" (12 chars):
        // dist=2, sim = 1 - 2/12 = 0.83 >= 0.80. Should correct.
        let d = dict_with(&["Rida Fatema"]);
        assert_eq!(
            correct_with_dictionary("Rida Fattama is here", &d, &[], &CHECKER),
            "Rida Fatema is here",
            "long phrase near-miss should still correct"
        );
    }

    #[test]
    fn seeded_builtins_do_not_falsely_correct_common_words() {
        let mut d = crate::dictionary::Dictionary::default();
        d.seed_builtins();
        // Words a speaker plausibly says that sit within edit distance 2 of a
        // seeded builtin: none of these may be rewritten.
        let untouched = [
            "I am apt to opt in",
            "he ate a pie and a spa day",
            "fix its behavior",
            "clip the club video",
            "his cloud macro egg ego",
            "the clause says so",
            "works with his code",
            "billions of ions",
        ];
        for input in untouched {
            assert_eq!(
                correct_with_dictionary(input, &d, &[], &CHECKER),
                input,
                "builtin falsely corrected: {input}"
            );
        }
        // Exact (case-insensitive) matches must still be corrected.
        assert_eq!(
            correct_with_dictionary("we use github and macos daily", &d, &[], &CHECKER),
            "we use GitHub and macOS daily"
        );
    }

    /// P3.7 regression gate (plan §3.7): the new thin wrapper (rescoring
    /// pass 1 + the preserved per-token near-miss tiers) must produce
    /// byte-identical output to the pre-P3.7 implementation
    /// (`correct_with_dictionary_old`) across a corpus covering every tier:
    /// multi-word exact + near-miss, single-word exact + near-miss,
    /// punctuation, short words, builtin exact-only seeds and their
    /// near-miss hazards, pack exact/alias/fuzzy, and empty inputs.
    #[test]
    fn p3_7_wrapper_is_byte_identical_to_the_old_fixer() {
        let packs = cherrypick_terms();
        let mut d_builtins = crate::dictionary::Dictionary::default();
        d_builtins.seed_builtins();
        let mut d_mixed = dict_with(&["Rida Fatema", "IC Markets", "Teletype", "CherryPick"]);
        d_mixed.seed_builtins();
        // A user word with an alias (alias exact replacement is pass 1's job).
        let mut d_alias = dict_with(&["Siobhan"]);
        if let Some(w) = d_alias.words.iter_mut().find(|w| w.word == "Siobhan") {
            w.aliases.push("shivon".into());
        }

        let d_ridha = dict_with(&["Ridha"]);
        let d_ab = dict_with(&["ab"]);
        let d_rida = dict_with(&["Rida"]);
        let d_empty = crate::dictionary::Dictionary::default();
        let d_apt = dict_with(&["apt"]);
        let d_openai = dict_with(&["OpenAI"]);
        let d_rida_fatema = dict_with(&["Rida Fatema"]);
        let no_terms: &[crate::vocab::PackTerm] = &[];
        let cases: Vec<(
            &str,
            &crate::dictionary::Dictionary,
            &[crate::vocab::PackTerm],
        )> = vec![
            ("Rida Fattama is here", &d_mixed, no_terms),
            ("trading on IC Margets", &d_mixed, no_terms),
            ("I use Teletype daily", &d_mixed, no_terms),
            ("Hi, Ridha!", &d_ridha, no_terms),
            ("ab cd ef", &d_ab, no_terms),
            ("hello world", &d_rida, no_terms),
            ("any text here", &d_empty, no_terms),
            ("let us cherapak the fix", &d_empty, &packs),
            ("cherapak it", &d_empty, &packs),
            ("let us cherrypick the fix", &d_mixed, &packs),
            ("(cherapak)", &d_empty, &packs),
            ("I use the app daily", &d_apt, no_terms),
            ("I use openai daily", &d_openai, no_terms),
            ("Rida Fattama is here", &d_rida_fatema, no_terms),
            ("I am apt to opt in", &d_builtins, no_terms),
            ("he ate a pie and a spa day", &d_builtins, no_terms),
            ("fix its behavior", &d_builtins, no_terms),
            ("clip the club video", &d_builtins, no_terms),
            ("his cloud macro egg ego", &d_builtins, no_terms),
            ("the clause says so", &d_builtins, no_terms),
            ("works with his code", &d_builtins, no_terms),
            ("billions of ions", &d_builtins, no_terms),
            ("we use github and macos daily", &d_builtins, no_terms),
            ("", &d_mixed, &packs),
            ("   ", &d_mixed, &packs),
            ("one", &d_mixed, &packs),
        ];
        for (input, d, terms) in &cases {
            let new_out = correct_with_dictionary(input, d, terms, &CHECKER);
            let old_out = correct_with_dictionary_old(input, d, terms, &CHECKER);
            assert_eq!(new_out, old_out, "diverged on {input:?}");
        }

        // The alias case is intentionally NOT byte-identical to the old
        // fixer. The pre-P3.7 fixer had the same conf/weight gate bug that
        // kept pass 1 from firing on the text-only path, so it never rewrote
        // aliases ("shivon" stayed "shivon"). The new fixer marks user words
        // authoritative (WEIGHT_WAIVE) so the exact/alias pass fires. That
        // divergence is the fix, not a regression.
        let alias_out = correct_with_dictionary(
            "shivon called about the meeting",
            &d_alias,
            no_terms,
            &CHECKER,
        );
        assert_eq!(alias_out, "Siobhan called about the meeting");
    }

    #[test]
    fn pipeline_corrects_voice_with_dictionary() {
        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let dict = dict_with(&["Rida Fatema"]);

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: None,
            decision: None,
            force_command: false,
            auto_apply: false,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &dict,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "Rida Fattama is coming".into(),
        };
        let result = pipeline.run(input, None);
        assert_eq!(result.final_text, "Rida Fatema is coming");
    }

    /// Each text stage records its own before/after pair, in run order, so
    /// the Dictation tab can attribute every change. Fillers are removed
    /// before polish, so the polish pair can never carry one.
    #[test]
    fn stages_are_captured_per_stage() {
        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let mut autotext = AutoTextStore::default();
        autotext
            .insert(crate::autotext::AutoTextEntry::new(
                "/email",
                "user@example.com",
            ))
            .unwrap();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let dict = dict_with(&["Rida Fatema"]);
        let llm = MockLlm {
            output: "Rida Fatema said {{AUTOTEXT_0}} works on thursday".into(),
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: true,
            backtrack_enabled: true,
            filler_words: vec!["um".into()],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &dict,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "um Rida Fattama said /email works on tuesday".into(),
        };
        let result = pipeline.run(input, None);

        let kinds: Vec<EditKind> = result.stages.iter().map(|s| s.kind).collect();
        assert_eq!(
            kinds,
            vec![
                EditKind::Dictionary,
                EditKind::Filler,
                EditKind::Autotext,
                EditKind::Polish
            ],
            "{:#?}",
            result.stages
        );
        let s = &result.stages;
        assert_eq!(s[0].before, "um Rida Fattama said /email works on tuesday");
        assert!(s[0].after.contains("Rida Fatema"));
        assert_eq!(s[1].before, s[0].after);
        assert!(!s[1].after.contains("um "), "{}", s[1].after);
        assert_eq!(s[2].before, s[1].after);
        assert!(s[2].after.contains("user@example.com"));
        assert!(!s[3].before.contains("um"), "a filler reached polish");
        assert_eq!(s[3].before, s[2].after);
        assert_eq!(s[3].after, result.final_text);
        assert!(result.final_text.contains("thursday"));

        // The chain composes into spans that spell the final text.
        let spans =
            crate::history_edits::compose(&result.raw_input, &result.stages, &result.final_text)
                .unwrap();
        assert_eq!(
            crate::history_edits::visible_text(&spans),
            result
                .final_text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        );
        assert!(spans
            .iter()
            .any(|sp| sp.kind == crate::history_edits::SpanKind::Filler
                && sp.from == "um"
                && sp.to.is_empty()));
    }

    #[test]
    fn no_stages_when_nothing_changed() {
        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: None,
            decision: None,
            force_command: false,
            auto_apply: false,
            restore_clipboard: true,
            remove_filler_words: true,
            backtrack_enabled: true,
            filler_words: vec!["um".into()],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "Need option two.".into(),
        };
        let result = pipeline.run(input, None);
        assert_eq!(result.final_text, "Need option two.");
        assert!(result.stages.is_empty(), "{:?}", result.stages);
    }

    /// Runs one voice dictation through the pipeline with auto-apply on and
    /// returns **the prompt the model was given**.
    ///
    /// This used to return `final_text` on the assumption that the echo mock's
    /// output was also the prompt. That stopped being true when
    /// `validator::Failure::OffTopic` (2026-09-28) started rejecting a
    /// response that shares no content with the input, which is the correct
    /// behaviour: the mock interleaved style instructions into the sentence,
    /// so its output was not a rewrite. The four callers want to know which
    /// style phrases reached the prompt, so capture the prompt directly and
    /// keep the mock's output a faithful echo.
    fn run_prompt_for(
        app: ApplicationContext,
        styles: &crate::style::StyleProfileStore,
        active_style: &str,
        explicit_style: &str,
    ) -> String {
        let platform = MockPlatform::with_app(app);
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = PromptCapturingLlm {
            captured: std::sync::Mutex::new(None),
        };
        {
            let mut pipeline = Pipeline {
                platform: &platform,
                autotext: &autotext,
                transforms: &transforms,
                profile: &profile,
                inference: Some(&llm),
                decision: None,
                force_command: false,
                dictionary: &DICT,
                styles,
                active_style,
                explicit_style,
                auto_apply: true,
                restore_clipboard: true,
                remove_filler_words: false,
                backtrack_enabled: true,
                filler_words: vec![],
                filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
                token_sink: None,
                polish_gate_enabled: false,
                polish_skip_when_clean: true,
                polish_gate_threshold_words: 8,
                restore_emoji: false,
                spoken_emoji: false,
                spoken_punctuation: true,
                system_autotext: &[],
                pack_terms: &[],
                list_style: crate::transforms::ListStyle::default(),
                polish_max_change_percent: 40,
                screen_terms: &[],
                date_format: "",
                polish_prompt_override: None,
                word_checker: &CHECKER,
            };
            pipeline.run(
                UnifiedInput {
                    source: InputSource::Voice,
                    text: "hello, good to hear from you after this long time, how is the \
                           family doing, and when are we meeting next week"
                        .into(),
                },
                None,
            );
        }
        // Bind the guard to a local: returning straight off the tail
        // expression keeps the MutexGuard alive past the end of `llm`.
        let captured = llm.captured.lock().unwrap().take();
        captured.expect("the transform must have reached the provider")
    }

    /// Records the prompt and returns the user's own words, so the transform
    /// is accepted and the caller can assert on what the model was asked.
    struct PromptCapturingLlm {
        captured: std::sync::Mutex<Option<String>>,
    }
    impl InferenceProvider for PromptCapturingLlm {
        fn model_id(&self) -> &str {
            "mock"
        }
        fn model_name(&self) -> &str {
            "mock"
        }
        fn is_local(&self) -> bool {
            true
        }
        fn generate(
            &self,
            prompt: &str,
            _params: crate::llm::GenerationParams,
        ) -> Result<String, String> {
            *self.captured.lock().unwrap() = Some(prompt.to_string());
            // A pass-through is a legitimate no-op transform.
            let start = prompt.rfind("<<<\n").map(|i| i + 4);
            let end = prompt.rfind("\n>>>");
            match (start, end) {
                (Some(a), Some(b)) if b > a => Ok(prompt[a..b].to_string()),
                _ => Ok(String::new()),
            }
        }
    }

    #[test]
    fn app_style_override_applies_when_app_is_frontmost() {
        let mut store = crate::style::StyleProfileStore::with_built_ins();
        store
            .set_app_style_override("gmail", "style-professional")
            .unwrap();
        // No global active style; Gmail is frontmost → professional wins.
        let prompt = run_prompt_for(normalize("com.google.gmail", "Gmail"), &store, "", "");
        assert!(
            prompt.contains("use a professional tone"),
            "professional phrases missing: {prompt}"
        );
        assert!(!prompt.contains("contractions are fine"));
    }

    #[test]
    fn explicit_style_beats_app_override_in_pipeline() {
        let mut store = crate::style::StyleProfileStore::with_built_ins();
        store
            .set_app_style_override("gmail", "style-casual")
            .unwrap();
        let prompt = run_prompt_for(
            normalize("com.google.gmail", "Gmail"),
            &store,
            "",
            "style-concise",
        );
        assert!(prompt.contains("be concise"));
        assert!(!prompt.contains("contractions are fine"));
    }

    #[test]
    fn unknown_app_uses_everything_else_not_a_builtin_global_style() {
        let mut store = crate::style::StyleProfileStore::with_built_ins();
        store
            .set_app_style_override("gmail", "style-casual")
            .unwrap();
        let prompt = run_prompt_for(
            // A genuinely unknown app: Terminal now resolves to Off (T3a),
            // which bypasses inference, so it can no longer test style routing.
            normalize("com.example.unknown", "UnknownApp"),
            &store,
            "style-professional",
            "",
        );
        // B2: a built-in global pick is ignored; Everything else is Auto.
        assert!(prompt.contains("keep the speaker's own tone"));
        assert!(!prompt.contains("use a professional tone"));
        assert!(!prompt.contains("contractions are fine"));
    }

    #[test]
    fn pipeline_does_not_correct_typed_input() {
        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let dict = dict_with(&["Rida Fatema"]);

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: None,
            decision: None,
            force_command: false,
            auto_apply: false,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &dict,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        let input = UnifiedInput {
            source: InputSource::Typed,
            text: "Rida Fattama is coming".into(),
        };
        let result = pipeline.run(input, None);
        // Typed input is NOT corrected (only voice).
        assert_eq!(result.final_text, "Rida Fattama is coming");
    }

    #[test]
    fn filler_removal_preserves_newlines() {
        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let dict = crate::dictionary::Dictionary::default();

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: None,
            decision: None,
            force_command: false,
            auto_apply: false,
            restore_clipboard: true,
            remove_filler_words: true,
            backtrack_enabled: true,
            filler_words: vec!["um".into(), "uh".into(), "like".into()],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            dictionary: &dict,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "Greeting line um\nBody line uh\nSign-off line like".into(),
        };
        let result = pipeline.run(input, None);
        // Newlines must survive filler removal (P0-3: filler pass runs before
        // the transform, on the raw input, and is line-aware).
        assert_eq!(
            result.final_text, "Greeting line\nBody line\nSign-off line",
            "newlines flattened: {:?}",
            result.final_text
        );
    }

    /// U7c: the strength the desktop app stores must reach the filler stage.
    /// The same sentence run at each of the three strengths must differ in
    /// the expected direction: Light (Hesitations) keeps the Tier 2 discourse
    /// marker and the Tier 3 softener, Standard (Fillers) drops the
    /// comma-bracketed discourse marker, Strict (Full) also drops the
    /// comma-bracketed softener. The Tier 1 hesitation ("um") sits at the
    /// very start of a single-line text: it is removed (the comma on its
    /// companion token is kept), so all three outputs start at "I". The
    /// user list carries only the built-in
    /// hesitation, so the built-in tier rule is what proves the strength
    /// reached the pass: a user-list entry would be Tier 1 and removed at
    /// every strength, masking the wiring.
    #[test]
    fn filler_strength_setting_reaches_the_pipeline() {
        let text = "um, I, like, pizza and it is, basically, ready";
        for (strength, expected) in [
            (
                crate::fillers::tiers::FillerStrength::Hesitations,
                "I, like, pizza and it is, basically, ready",
            ),
            (
                crate::fillers::tiers::FillerStrength::Fillers,
                "I pizza and it is, basically, ready",
            ),
            (
                crate::fillers::tiers::FillerStrength::Full,
                "I pizza and it is ready",
            ),
        ] {
            let platform = MockPlatform::with_app(ApplicationContext::unknown());
            let autotext = AutoTextStore::default();
            let transforms = TransformStore::with_built_ins();
            let profile = UserProfile::default();
            let dict = crate::dictionary::Dictionary::default();
            let mut pipeline = Pipeline {
                platform: &platform,
                autotext: &autotext,
                transforms: &transforms,
                profile: &profile,
                inference: None,
                decision: None,
                force_command: false,
                auto_apply: false,
                restore_clipboard: true,
                remove_filler_words: true,
                backtrack_enabled: true,
                filler_words: vec!["um".into()],
                filler_strength: strength,
                restore_emoji: false,
                spoken_emoji: true,
                spoken_punctuation: true,
                dictionary: &dict,
                styles: &STYLES,
                active_style: "",
                explicit_style: "",
                system_autotext: &[],
                token_sink: None,
                polish_gate_enabled: false,
                polish_skip_when_clean: true,
                polish_gate_threshold_words: 8,
                pack_terms: &[],
                list_style: crate::transforms::ListStyle::default(),
                polish_max_change_percent: 40,
                screen_terms: &[],
                date_format: "",
                polish_prompt_override: None,
                word_checker: &CHECKER,
            };
            let input = UnifiedInput {
                source: InputSource::Voice,
                text: text.into(),
            };
            let result = pipeline.run(input, None);
            assert_eq!(result.final_text, expected, "strength {strength:?}");
        }
    }

    // ---- P5.1 polish gate pipeline tests ----

    /// Capitalises the text it is given, so the mock behaves like a real
    /// (very timid) polish rather than returning a placeholder string.
    ///
    /// `MockLlm` returned the fixed string "Polished by the model!" for every
    /// input, which shares no content with the utterance.
    /// `validator::Failure::OffTopic` (2026-09-28) correctly rejects that: a
    /// response unrelated to the input is a refusal or a non-sequitur, not a
    /// rewrite. Returning a faithful rewrite keeps these tests testing the
    /// gate, which is what they are for.
    struct GateLlm;
    impl InferenceProvider for GateLlm {
        fn model_id(&self) -> &str {
            "mock"
        }
        fn model_name(&self) -> &str {
            "mock"
        }
        fn is_local(&self) -> bool {
            true
        }
        fn generate(
            &self,
            prompt: &str,
            _params: crate::llm::GenerationParams,
        ) -> Result<String, String> {
            let start = prompt.rfind("<<<\n").map(|i| i + 4).ok_or("no marker")?;
            let end = prompt.rfind("\n>>>").ok_or("no end marker")?;
            let body = prompt[start..end].trim();
            let mut chars = body.chars();
            let first = chars
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_default();
            Ok(format!("{first}{}", chars.collect::<String>()))
        }
    }

    fn run_gate_pipeline(gate_enabled: bool, text: &str) -> PipelineResult {
        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = GateLlm;

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: gate_enabled,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        let input = UnifiedInput {
            source: InputSource::Voice,
            text: text.into(),
        };
        pipeline.run(input, None)
    }

    #[test]
    fn gate_on_skips_clean_short_utterance() {
        let result = run_gate_pipeline(true, "the file is in downloads");
        // Gate skipped the LLM: no transform, input preserved verbatim.
        assert!(!result.transformed);
        assert_eq!(result.final_text, "the file is in downloads");
        match result
            .transform
            .as_ref()
            .and_then(|t| t.metrics.skip_reason.as_ref())
        {
            Some(engine::SkipReason::GateSkip { detail }) => {
                assert_eq!(detail, "short_clean");
            }
            other => panic!("expected GateSkip, got: {other:?}"),
        }
    }

    #[test]
    fn gate_off_always_runs_transform() {
        let result = run_gate_pipeline(false, "the file is in downloads");
        // Gate off: the model output is used even for a clean short input.
        // The mock capitalises, so the capital "The" proves the model ran.
        assert!(result.transformed);
        assert_eq!(result.final_text, "The file is in downloads");
    }

    #[test]
    fn gate_on_still_polishes_filler_utterance() {
        let result = run_gate_pipeline(true, "um so like the thing you know with the client");
        // Filler triggers the gate: the LLM runs. The mock capitalises the
        // first letter, so a capitalised "Um" proves the model produced the
        // text rather than the pipeline passing the input through.
        assert!(result.transformed);
        assert_eq!(
            result.final_text, "Um so like the thing you know with the client",
            "the model's rewrite must be what lands, not the raw input"
        );
    }

    #[test]
    fn gate_on_skips_autotext_still_expands() {
        // AutoText expansion is upstream of the gate and must survive a skip.
        let platform = MockPlatform::with_app(ApplicationContext::unknown());
        let mut autotext = AutoTextStore::default();
        autotext
            .insert(crate::autotext::AutoTextEntry::new(
                "/email",
                "user@example.com",
            ))
            .unwrap();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = GateLlm;

        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: true,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };

        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "send it to /email ok".into(),
        };
        let result = pipeline.run(input, None);
        // The gate skipped the LLM, but the AutoText value was restored.
        assert!(!result.transformed);
        assert_eq!(result.final_text, "send it to user@example.com ok");
        assert!(result.autotext_expanded);
    }

    // ── Intent routing tests ──────────────────────────────────────────────

    /// A mock decision provider that returns a fixed intent and optional
    /// command extraction.
    struct MockDecision {
        intent: Intent,
        embed_dim: usize,
        command: Option<crate::llm::CommandAction>,
    }

    impl DecisionProvider for MockDecision {
        fn model_id(&self) -> &str {
            "mock-decision"
        }
        fn classify_intent(&self, _text: &str) -> Intent {
            self.intent
        }
        fn embed_text(&self, _text: &str) -> Option<Vec<f32>> {
            Some(vec![0.5f32; self.embed_dim])
        }
        fn extract_command(&self, _text: &str) -> Option<crate::llm::CommandAction> {
            self.command.clone()
        }
    }

    #[test]
    fn intent_command_skips_polish() {
        let platform = MockPlatform::default();
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = CaptureLlm {
            output: "polished".into(),
            captured: std::sync::Mutex::new(None),
        };
        let decision = MockDecision {
            intent: Intent::Command,
            embed_dim: 8,
            command: None,
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: Some(&decision),
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: false,
            spoken_punctuation: false,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "open safari and go to github".into(),
        };
        let result = pipeline.run(input, None);
        // Command intent: polish skipped, raw text returned.
        assert!(!result.transformed);
        assert_eq!(result.final_text, "open safari and go to github");
        assert_eq!(result.intent, Some(Intent::Command));
        // The LLM was never called.
        assert!(llm.captured.lock().unwrap().is_none());
        // The skip reason is IntentSkip.
        let skip = result
            .transform
            .as_ref()
            .and_then(|t| t.metrics.skip_reason.as_ref())
            .expect("skip reason set");
        assert!(matches!(
            skip,
            crate::transforms::engine::SkipReason::IntentSkip { .. }
        ));
        // Embedding was produced.
        assert!(result.embedding.is_some());
        assert_eq!(result.embedding.as_ref().unwrap().len(), 8);
        // No command extracted (mock returns None).
        assert!(result.command.is_none());
    }

    #[test]
    fn intent_command_extracts_tool_call() {
        let platform = MockPlatform::default();
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = CaptureLlm {
            output: "polished".into(),
            captured: std::sync::Mutex::new(None),
        };
        let decision = MockDecision {
            intent: Intent::Command,
            embed_dim: 8,
            command: Some(crate::llm::CommandAction {
                tool: "open_app".into(),
                arguments: serde_json::json!({"app": "safari"}),
            }),
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: Some(&decision),
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: false,
            spoken_punctuation: false,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "open safari browser".into(),
        };
        let result = pipeline.run(input, None);
        // Command intent: polish skipped.
        assert!(!result.transformed);
        assert_eq!(result.intent, Some(Intent::Command));
        // The structured command was extracted.
        let cmd = result.command.as_ref().expect("command extracted");
        assert_eq!(cmd.tool, "open_app");
        assert_eq!(cmd.arguments["app"], "safari");
        // The LLM was never called.
        assert!(llm.captured.lock().unwrap().is_none());
    }

    #[test]
    fn forced_command_extracts_even_when_classifier_says_dictation() {
        // P2.2: the arm decides, not the classifier. A decision provider
        // that misclassifies must not turn an armed command take into
        // polished dictation (the old bool bug).
        let platform = MockPlatform::default();
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = CaptureLlm {
            output: "polished".into(),
            captured: std::sync::Mutex::new(None),
        };
        let decision = MockDecision {
            intent: Intent::Dictation,
            embed_dim: 8,
            command: Some(crate::llm::CommandAction {
                tool: "open_app".into(),
                arguments: serde_json::json!({"app": "safari"}),
            }),
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: Some(&decision),
            force_command: true,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: false,
            spoken_punctuation: false,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "open safari browser".into(),
        };
        let result = pipeline.run(input, None);
        // Forced command: extracted despite the Dictation classification,
        // polish skipped, LLM never called.
        assert_eq!(result.intent, Some(Intent::Command));
        let cmd = result.command.as_ref().expect("command extracted");
        assert_eq!(cmd.tool, "open_app");
        assert!(!result.transformed);
        assert!(llm.captured.lock().unwrap().is_none());
    }

    #[test]
    fn forced_command_without_extraction_delivers_the_text() {
        // P2.7: when the extractor has nothing (no Needle 3, no LLM loaded),
        // the take must not break delivery — the transcript is injected as
        // plain text. Plan §0.1 rule 4: delivery never breaks.
        let platform = MockPlatform::default();
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = CaptureLlm {
            output: "should not run".into(),
            captured: std::sync::Mutex::new(None),
        };
        let decision = MockDecision {
            intent: Intent::Dictation,
            embed_dim: 8,
            command: None,
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: Some(&decision),
            force_command: true,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: false,
            spoken_punctuation: false,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "open safari browser".into(),
        };
        let result = pipeline.run(input, None);
        // Command intent, nothing extracted: polish still skips (a command
        // must not be polished), and the raw text is delivered untouched.
        assert_eq!(result.intent, Some(Intent::Command));
        assert!(result.command.is_none());
        assert_eq!(result.final_text, "open safari browser");
        assert!(!result.transformed);
        assert!(llm.captured.lock().unwrap().is_none());
    }

    #[test]
    fn intent_dictation_runs_polish() {
        let platform = MockPlatform::default();
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = CaptureLlm {
            output: "The file is in the downloads folder, and I need you to check it out, please."
                .into(),
            captured: std::sync::Mutex::new(None),
        };
        let decision = MockDecision {
            intent: Intent::Dictation,
            embed_dim: 8,
            command: None,
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: Some(&decision),
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: false,
            spoken_punctuation: false,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "the file is in the downloads folder and i need you to check it out please"
                .into(),
        };
        let result = pipeline.run(input, None);
        // Dictation intent: polish runs.
        assert!(result.transformed);
        assert_eq!(
            result.final_text,
            "The file is in the downloads folder, and I need you to check it out, please."
        );
        assert_eq!(result.intent, Some(Intent::Dictation));
        // The LLM was called.
        assert!(llm.captured.lock().unwrap().is_some());
    }

    #[test]
    fn no_decision_provider_behaves_as_before() {
        let platform = MockPlatform::default();
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = CaptureLlm {
            output: "The file is in the downloads folder, and I need you to check it out, please."
                .into(),
            captured: std::sync::Mutex::new(None),
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: false,
            spoken_punctuation: false,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "the file is in the downloads folder and i need you to check it out please"
                .into(),
        };
        let result = pipeline.run(input, None);
        // No decision provider: intent is None, polish runs as before.
        assert!(result.transformed);
        assert_eq!(result.intent, None);
        assert!(result.embedding.is_none());
    }

    #[test]
    fn intent_routing_is_voice_only() {
        let platform = MockPlatform::default();
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let decision = MockDecision {
            intent: Intent::Command,
            embed_dim: 8,
            command: None,
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: None,
            decision: Some(&decision),
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: false,
            spoken_punctuation: false,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Typed,
            text: "open safari".into(),
        };
        let result = pipeline.run(input, None);
        // Typed input: intent routing is skipped.
        assert_eq!(result.intent, None);
        assert!(result.embedding.is_none());
    }
    #[test]
    fn control_characters_never_reach_the_final_text() {
        assert_eq!(strip_control_characters("hello\u{0}world"), "helloworld");
        assert_eq!(strip_control_characters("bell\u{7}here"), "bellhere");
        // Layout characters the transcript may legitimately carry survive.
        assert_eq!(
            strip_control_characters("line one\nline two\ttabbed"),
            "line one\nline two\ttabbed"
        );
    }

    mod proptest_properties {
        use super::*;
        use crate::dictionary::{DictionaryWord, EditDistanceChecker};
        use proptest::prelude::*;

        static PROTO_CHECKER: EditDistanceChecker = EditDistanceChecker::new();

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(128))]
            #[test]
            fn dictionary_exact_match_rewrites(s in "[a-zA-Z ]{0,40}") {
                let mut d = Dictionary::default();
                d.insert(DictionaryWord::new("Teletype", "")).unwrap();
                let input = format!("hello {} world", "teletype");
                let out = correct_with_dictionary(&input, &d, &[], &PROTO_CHECKER);
                prop_assert!(out.contains("Teletype"), "exact match should rewrite teletype -> Teletype, got {out:?}");
                let _ = s;
            }

            #[test]
            fn dictionary_empty_never_rewrites(s in "[a-zA-Z ]{0,40}") {
                let d = Dictionary::default();
                let out = correct_with_dictionary(&s, &d, &[], &PROTO_CHECKER);
                prop_assert_eq!(out, s);
            }

            #[test]
            fn edit_distance_is_symmetric(a in "[a-z]{0,12}", b in "[a-z]{0,12}") {
                prop_assert_eq!(edit_distance_public(&a, &b), edit_distance_public(&b, &a));
            }
        }
    }

    // ── T4: deterministic backtrack / self-correction resolver ─────────────

    /// Builds a pipeline that captures the prompt the model saw, so a test
    /// can assert the resolved text reached the gate/model input. The mock
    /// LLM returns a fixed string; the test inspects the captured prompt.
    fn pipeline_capturing_prompt(output: &str, text: &str) -> (String, String) {
        let platform = MockPlatform::with_app(normalize("com.google.gmail", "Gmail"));
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = CaptureLlm {
            output: output.to_string(),
            captured: std::sync::Mutex::new(None),
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "style-concise",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: text.to_string(),
        };
        let result = pipeline.run(input, None);
        let prompt = llm.captured.lock().unwrap().take().unwrap_or_default();
        (result.final_text, prompt)
    }

    #[test]
    fn backtrack_resolved_text_reaches_the_model_input() {
        // A voice take with a self-correction must have the retracted span
        // removed before the model sees it: the prompt the model receives
        // carries the resolved text, not the raw transcript.
        let (_final, prompt) = pipeline_capturing_prompt("ok", "let's meet at five, no wait, six");
        assert!(
            prompt.contains("let's meet at six"),
            "resolved text must reach the model input; prompt: {prompt}"
        );
        assert!(
            !prompt.contains("no wait"),
            "retracted cue must not reach the model input; prompt: {prompt}"
        );
    }

    #[test]
    fn backtrack_raw_input_stays_the_asr_output() {
        // `raw_input` in the PipelineResult is the raw ASR output, untouched
        // by the backtrack pass.
        let platform = MockPlatform::with_app(normalize("com.google.gmail", "Gmail"));
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = MockLlm {
            output: "ok".into(),
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "style-concise",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let raw = "let's meet at five, no wait, six";
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: raw.to_string(),
        };
        let result = pipeline.run(input, None);
        assert_eq!(result.raw_input, raw);
    }

    #[test]
    fn backtrack_stage_is_recorded_when_it_changes_text() {
        // When the backtrack pass changes the text, a stage entry is pushed
        // so the Dictation tab's inline edits can attribute the change.
        let platform = MockPlatform::with_app(normalize("com.google.gmail", "Gmail"));
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = MockLlm {
            output: "ok".into(),
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "style-concise",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Voice,
            text: "let's meet at five, no wait, six".to_string(),
        };
        let result = pipeline.run(input, None);
        // The stages vector must contain a Correction stage (the backtrack
        // pass) whose before/after pair shows the retraction.
        assert!(
            result.stages.iter().any(|s| {
                s.kind == EditKind::Correction
                    && s.before.contains("no wait")
                    && !s.after.contains("no wait")
            }),
            "backtrack stage not recorded: {:?}",
            result.stages
        );
    }

    #[test]
    fn backtrack_typed_input_is_not_touched() {
        // Typed input is the user's own; the backtrack pass is voice-only and
        // must not touch typed text.
        let platform = MockPlatform::with_app(normalize("com.google.gmail", "Gmail"));
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = MockLlm {
            output: "ok".into(),
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "style-concise",
            explicit_style: "",
            auto_apply: false,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: true,
            spoken_punctuation: true,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: None,
            word_checker: &CHECKER,
        };
        let input = UnifiedInput {
            source: InputSource::Typed,
            text: "let's meet at five, no wait, six".to_string(),
        };
        let result = pipeline.run(input, None);
        // No Correction stage from the backtrack pass (typed input is
        // voice-only).
        assert!(
            !result
                .stages
                .iter()
                .any(|s| s.kind == EditKind::Correction && s.before.contains("no wait")),
            "backtrack pass must not touch typed input: {:?}",
            result.stages
        );
    }

    #[test]
    fn backtrack_runs_before_the_gate_and_model() {
        // The backtrack pass runs before the gate and the model: the gate
        // sees the resolved text, and the model sees the resolved text. The
        // gate's self-correction marker check still fires on the resolved
        // text (the cue is removed, so the gate does NOT see "no wait"),
        // which means the gate may skip the model if the resolved text is
        // short and clean. The test asserts the model input is resolved.
        let (_final, prompt) =
            pipeline_capturing_prompt("ok", "the release is friday, no wait, thursday");
        assert!(
            prompt.contains("the release is thursday"),
            "resolved text must reach the model input; prompt: {prompt}"
        );
        assert!(
            !prompt.contains("friday"),
            "retracted day must not reach the model input; prompt: {prompt}"
        );
    }

    // ---- T3a: profile contracts through the real pipeline ----

    struct ProfileLlm {
        model_id: &'static str,
        output: String,
        calls: std::sync::atomic::AtomicUsize,
    }
    impl InferenceProvider for ProfileLlm {
        fn model_id(&self) -> &str {
            self.model_id
        }
        fn model_name(&self) -> &str {
            self.model_id
        }
        fn is_local(&self) -> bool {
            true
        }
        fn generate(
            &self,
            _prompt: &str,
            _params: crate::llm::GenerationParams,
        ) -> Result<String, String> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(self.output.clone())
        }
        fn generate_with_system_stream(
            &self,
            _system: &str,
            _user: &str,
            _params: crate::llm::GenerationParams,
            _on_token: &mut dyn FnMut(&str),
        ) -> Result<String, String> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(self.output.clone())
        }
    }

    fn run_with_profile(
        app: ApplicationContext,
        model_id: &'static str,
        output: &str,
        override_text: Option<String>,
        input_text: &str,
    ) -> (PipelineResult, usize) {
        let platform = MockPlatform::with_app(app);
        let autotext = AutoTextStore::default();
        let transforms = TransformStore::with_built_ins();
        let profile = UserProfile::default();
        let llm = ProfileLlm {
            model_id,
            output: output.to_string(),
            calls: std::sync::atomic::AtomicUsize::new(0),
        };
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            inference: Some(&llm),
            decision: None,
            force_command: false,
            dictionary: &DICT,
            styles: &STYLES,
            active_style: "",
            explicit_style: "",
            auto_apply: true,
            restore_clipboard: true,
            remove_filler_words: false,
            backtrack_enabled: true,
            filler_words: vec![],
            filler_strength: crate::fillers::tiers::FillerStrength::Fillers,
            restore_emoji: false,
            spoken_emoji: false,
            spoken_punctuation: true,
            system_autotext: &[],
            token_sink: None,
            polish_gate_enabled: false,
            polish_skip_when_clean: true,
            polish_gate_threshold_words: 8,
            pack_terms: &[],
            list_style: crate::transforms::ListStyle::default(),
            polish_max_change_percent: 40,
            screen_terms: &[],
            date_format: "",
            polish_prompt_override: override_text,
            word_checker: &CHECKER,
        };
        let result = pipeline.run(
            UnifiedInput {
                source: InputSource::Voice,
                text: input_text.to_string(),
            },
            None,
        );
        let calls = llm.calls.load(std::sync::atomic::Ordering::SeqCst);
        (result, calls)
    }

    #[test]
    fn t5_hook_only_uses_adjacent_learned_profiles() {
        use crate::learning::profile_bandit::{BanditState, Outcome};
        use crate::profile::PolishProfile;
        use PolishProfile::*;

        let mut bandit = BanditState::default();
        for _ in 0..12 {
            bandit.record_outcome("gmail", Natural, Some(Outcome::Kept));
        }
        for _ in 0..8 {
            bandit.record_outcome("gmail", Natural, Some(Outcome::Undone));
        }
        for _ in 0..18 {
            bandit.record_outcome("gmail", Structured, Some(Outcome::Kept));
        }
        assert_eq!(
            choose_take_profile("gmail", None, Natural, &bandit, 1_000),
            Structured
        );
        // An explicit instruction-channel profile always wins.
        assert_eq!(
            choose_take_profile("gmail", Some(Clean), Natural, &bandit, 1_000),
            Clean
        );
        // Transform is never a learned choice even with overwhelming evidence.
        let mut transform_bandit = BanditState::default();
        for _ in 0..30 {
            transform_bandit.record_outcome("gmail", Transform, Some(Outcome::Kept));
        }
        assert_eq!(
            choose_take_profile("gmail", None, Natural, &transform_bandit, 1_000),
            Natural
        );
    }

    #[test]
    fn off_profile_bypasses_the_model_and_leaves_text_byte_identical() {
        let input = "hello there this is a long sentence about nothing in particular today";
        let (result, calls) = run_with_profile(
            normalize("com.apple.Terminal", "Terminal"),
            "mock",
            "A completely different sentence that should never be used.",
            None,
            input,
        );
        assert_eq!(calls, 0, "Off must never call inference");
        assert_eq!(
            result.final_text, input,
            "Off must not change a single byte"
        );
        assert_eq!(result.polish_profile, crate::profile::PolishProfile::Off);
    }

    #[test]
    fn cleanup_only_model_fallback_reaches_the_pipeline_result_with_a_reason() {
        use crate::profile::PolishProfile;
        let input = "the meeting is scheduled for tuesday afternoon with the whole team";
        let output = "The meeting is scheduled for Tuesday afternoon with the whole team.";
        let (result, calls) = run_with_profile(
            normalize("com.google.gmail", "Gmail"),
            "s1-mini",
            output,
            None,
            input,
        );
        assert_eq!(calls, 1, "the cleanup model still runs in Clean mode");
        assert_eq!(
            result.polish_profile,
            PolishProfile::Structured,
            "the requested contract stays visible"
        );
        assert!(
            result.polish_profile_reason.contains("s1-mini")
                && result.polish_profile_reason.contains("can only fix errors"),
            "the fallback reason must name the model limitation: {}",
            result.polish_profile_reason
        );
    }

    #[test]
    fn explicit_profile_override_in_instruction_channel_wins_over_category() {
        use crate::profile::PolishProfile;
        let (result, calls) = run_with_profile(
            normalize("com.google.gmail", "Gmail"),
            "mock",
            "The meeting is on Thursday.",
            crate::profile::encode_instruction(PolishProfile::Off, None),
            "the meeting is on thursday with the team this afternoon",
        );
        assert_eq!(calls, 0, "an explicit Off must beat the email default");
        assert_eq!(result.polish_profile, PolishProfile::Off);
    }
}
