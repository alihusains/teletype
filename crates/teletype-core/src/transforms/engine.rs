//! The transform engine: model-agnostic orchestration of one transform.
//!
//! The engine takes the *protected* input (AutoText already placeholdered) and
//! returns either transformed text (still placeholdered) or a fallback to the
//! input. AutoText restoration happens in the pipeline, not here.

use super::prompt::{
    build_prompt, build_prompt_small_model, build_qwen08_polish_messages, build_s1_messages,
    build_speakoflow_messages, qwen_polish_system_prompt_with_override, s1_too_short,
    PromptContext, S1Structure, QWEN08_POLISH_SYSTEM_PROMPT,
};
use super::validator::{self, Failure, ValidatedOutput};
use super::TransformDefinition;

/// Why a transform was skipped or fell back to the raw input.
///
/// Lean 6-case taxonomy (P1-16): no 17-case telemetry copy. The 7 validator
/// `Failure` cases collapse under [`SkipReason::ValidationRejected`] with the
/// specific kind as detail.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SkipReason {
    /// No inference provider was loaded when the transform ran.
    NoModelLoaded,
    /// The model file was missing or failed to load.
    ModelLoadFailed,
    /// The inference request failed (network, HTTP error, timeout).
    InferenceError { detail: String },
    /// The model output was rejected by the validator. `kind` names the
    /// specific `Failure` variant that triggered the fallback.
    ValidationRejected { kind: String },
    /// The input was too short to polish (1-3 words); the model would treat
    /// it as a prompt to answer, not a transcript to clean.
    TooShort,
    /// The input + output budget exceeds the model's context window.
    ContextOverflow,
    /// P5.1: the deterministic gate decided the utterance is already clean
    /// enough that the polish pass is not worth its latency.
    GateSkip { detail: String },
    /// The intent classifier decided the transcript is not dictation
    /// (command, code, or question) and should skip the polish pass.
    /// `intent` is the classified label ("command", "code", "question").
    IntentSkip { intent: String },
    /// The loaded model is a dictation-cleanup fine-tune (S1-mini,
    /// SpeakoFlow Mini) and the requested preset is not Polish. These models
    /// treat every instruction as transcript text, so running the generic
    /// prompt would spend a generation and return the input unchanged.
    ModelNotCapable { model: String, transform: String },
}

impl std::fmt::Display for SkipReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SkipReason::NoModelLoaded => write!(f, "No model loaded"),
            SkipReason::ModelLoadFailed => write!(f, "Model load failed"),
            SkipReason::InferenceError { detail } => write!(f, "Inference error: {detail}"),
            SkipReason::ValidationRejected { kind } => {
                write!(f, "Polish skipped, your text was kept as dictated: {kind}")
            }
            SkipReason::TooShort => write!(f, "Too short to polish"),
            SkipReason::ContextOverflow => write!(f, "Input too large for model context"),
            SkipReason::GateSkip { detail } => write!(f, "Polish gate: {detail}"),
            SkipReason::IntentSkip { intent } => write!(f, "Intent: {intent} (no polish)"),
            SkipReason::ModelNotCapable { model, transform } => write!(
                f,
                "{model} can only clean transcripts; {transform} needs a general model"
            ),
        }
    }
}

/// What a transform run costs/produced, for observability.
#[derive(Debug, Clone, Default)]
pub struct TransformMetrics {
    pub latency_ms: u128,
    pub fell_back: bool,
    pub failure: Option<Failure>,
    /// Why the transform fell back, when it did. `None` on a clean pass or a
    /// successful transform.
    pub skip_reason: Option<SkipReason>,
}

/// The result of running the pipeline's transform stage.
#[derive(Debug, Clone)]
pub struct TransformResult {
    /// Transformed text with placeholders intact, or the original input.
    pub text: String,
    /// True when the model output was used; false when we fell back.
    pub transformed: bool,
    pub metrics: TransformMetrics,
    /// The raw (protected) input text the transform ran on, preserved so the
    /// UI can send it back for the personalization feedback loop (T2.1).
    pub input_text: Option<String>,
}

/// In prose mode the editor must not return bullets. The prompt says so, but
/// the 2026-10-24 editor matrix still caught 1 of 12 prose cells returning a
/// list, so the toggle is enforced here instead of trusted to the model.
fn prose_from_bullets(text: &str) -> String {
    if !text.lines().any(|line| strip_bullet(line.trim()).is_some()) {
        return text.to_string();
    }
    let mut paragraphs: Vec<String> = Vec::new();
    let mut run = String::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            if !run.is_empty() {
                paragraphs.push(std::mem::take(&mut run));
            }
            continue;
        }
        if let Some(item) = strip_bullet(line) {
            if !run.is_empty() {
                run.push(' ');
            }
            run.push_str(item);
        } else {
            if !run.is_empty() {
                paragraphs.push(std::mem::take(&mut run));
            }
            paragraphs.push(line.to_string());
        }
    }
    if !run.is_empty() {
        paragraphs.push(run);
    }
    paragraphs.join("\n\n")
}

fn strip_bullet(line: &str) -> Option<&str> {
    for marker in ["- ", "* ", "• "] {
        if let Some(rest) = line.strip_prefix(marker) {
            return Some(rest.trim_start());
        }
    }
    let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && digits <= 2 {
        let rest = &line[digits..];
        if let Some(rest) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some(rest.trim_start());
        }
    }
    None
}

/// Capitalizes the first word of the text and of every list line.
///
/// The 2B keeps "hey" lowercase in the casual and semi-casual registers even
/// when the prompt asks for capitalization (Round 5), so this promise is
/// enforced here. A leading URL, path or identifier (a word containing `.`,
/// `/`, `@`, `_` or a digit) is left untouched.
fn capitalize_leads(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (idx, line) in text.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&capitalize_line_lead(line));
    }
    out
}

fn capitalize_line_lead(line: &str) -> String {
    let mut start = line.len() - line.trim_start().len();
    if let Some(item) = strip_bullet(&line[start..]) {
        start = line.len() - item.len();
    }
    let rest = &line[start..];
    let Some(first) = rest.chars().next() else {
        return line.to_string();
    };
    if !first.is_ascii_lowercase() {
        return line.to_string();
    }
    let word_end = rest
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_alphabetic() || *c == '\''))
        .map(|(i, _)| i)
        .unwrap_or(rest.len());
    let next = rest[word_end..].chars().next();
    let allowed = match next {
        None | Some(',') | Some(' ') | Some('\'') | Some('?') | Some('!') | Some(':')
        | Some(';') => true,
        // A period is a sentence end only when nothing follows it on the line.
        Some('.') => matches!(
            rest[word_end + 1..].chars().next(),
            None | Some(' ') | Some('\n')
        ),
        _ => false,
    };
    if word_end == 0 || !allowed {
        return line.to_string();
    }
    let mut out = String::with_capacity(line.len());
    out.push_str(&line[..start]);
    out.push(first.to_ascii_uppercase());
    out.push_str(&rest[first.len_utf8()..]);
    out
}

/// Strips a single spurious bullet marker from the first line when the rest
/// of the text is not a list. The 0.8B slips a leading "- " into prose
/// rewrites (live probe, case E); a real list has more than one bulleted
/// line, so this never touches list output. Reuses [`strip_bullet`] so the
/// marker set stays one definition.
fn strip_single_leading_bullet(text: &str) -> String {
    let (first, rest) = match text.find('\n') {
        Some(idx) => (&text[..idx], &text[idx + 1..]),
        None => (text, ""),
    };
    let trimmed = first.trim_start();
    let Some(item) = strip_bullet(trimmed) else {
        return text.to_string();
    };
    if rest.lines().any(|l| strip_bullet(l.trim_start()).is_some()) {
        return text.to_string();
    }
    let indent = &first[..first.len() - trimmed.len()];
    let mut out = String::with_capacity(text.len());
    out.push_str(indent);
    out.push_str(item);
    if !rest.is_empty() {
        out.push('\n');
        out.push_str(rest);
    }
    out
}

/// True when the user's override text asks for British spelling. The
/// canonical wording is "Always use British spelling." (the live probe
/// case); "British English" and "UK spelling" are the same ask.
fn wants_british_spelling(override_text: Option<&str>) -> bool {
    let Some(t) = override_text.map(str::trim).filter(|t| !t.is_empty()) else {
        return false;
    };
    let lower = t.to_ascii_lowercase();
    lower.contains("british spelling")
        || lower.contains("british english")
        || lower.contains("uk spelling")
}

/// The small word map behind the British-spelling fallback. The 0.8B cannot
/// apply the override on long transcripts in any placement (live probes:
/// system addendum, user tail and explicit mapping all failed; "organize"
/// stayed American), so the decided fallback is deterministic: a bounded map
/// of the -ize/-y/-l words the override realistically targets. `recognition`
/// is already British, so it is not in the map.
const BRITISH_SPELLING_MAP: &[(&str, &str)] = &[
    ("organize", "organise"),
    ("organizing", "organising"),
    ("organized", "organised"),
    ("realization", "realisation"),
    ("utilize", "utilise"),
    ("utilization", "utilisation"),
    ("apologize", "apologise"),
    ("emphasizing", "emphasising"),
    ("emphasized", "emphasised"),
    ("labeling", "labelling"),
    ("modeled", "modelled"),
];

/// Copies the case shape of `src` onto `dst`: all-caps stays all-caps, a
/// leading capital stays a leading capital, otherwise lowercase.
fn match_case(src: &str, dst: &str) -> String {
    if src.chars().all(|c| c.is_ascii_uppercase()) {
        return dst.to_ascii_uppercase();
    }
    let mut chars = dst.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::with_capacity(dst.len());
    if src.starts_with(|c: char| c.is_ascii_uppercase()) {
        out.push(first.to_ascii_uppercase());
    } else {
        out.push(first);
    }
    out.extend(chars);
    out
}

/// Replaces whole-word occurrences of `needle` (case-insensitive) with
/// `replacement`, preserving the match's case shape. A word boundary is a
/// non-alphanumeric edge, so "organization" is never touched by the
/// "organize" entry and "utilized" is never touched by "utilize".
fn replace_whole_word(text: &str, needle: &str, replacement: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < n {
        if word_boundary_match(needle, &chars, i) {
            let window: String = chars[i..i + needle.len()].iter().collect();
            out.push_str(&match_case(&window, replacement));
            i += needle.len();
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// True when `needle` starts at `i` in `chars` as a whole word: non-
/// alphanumeric edges (or string ends) on both sides, and a case-insensitive
/// letter match.
fn word_boundary_match(needle: &str, chars: &[char], i: usize) -> bool {
    if i + needle.len() > chars.len() {
        return false;
    }
    if i > 0 && chars[i - 1].is_ascii_alphanumeric() {
        return false;
    }
    let after = i + needle.len();
    if after < chars.len() && chars[after].is_ascii_alphanumeric() {
        return false;
    }
    chars[i..after]
        .iter()
        .zip(needle.chars())
        .all(|(a, b)| a.eq_ignore_ascii_case(&b))
}

/// Applies the British-spelling fallback to polished output. Pure, idempotent
/// and conservative: whole-word matches only, case-preserving, and it never
/// deletes or reorders anything, so it cannot drop user content.
fn apply_british_spelling(text: &str) -> String {
    let mut out = text.to_string();
    for (am, br) in BRITISH_SPELLING_MAP {
        out = replace_whole_word(&out, am, br);
    }
    out
}

/// F1: the 0.8B can echo the control line verbatim as the first line of
/// its output (live probe, 3/3 runs at temp 0), and the validator does not
/// catch it, so it would reach the user. Strip at most one leading line that
/// is the control line itself or a near-miss echo of it (the model mangles
/// one token sometimes); the rest of the text is never touched.
fn strip_echoed_control_line(text: &str, ctx: &PromptContext) -> String {
    let control = ctx.s1_control.control_line();
    let mut lines = text.splitn(2, '\n');
    let first = lines.next().unwrap_or("").trim();
    let is_echo = first == control
        || (first.starts_with("[Styling:")
            && first.contains("[Structure:")
            && first.contains("[Context:"));
    if is_echo {
        lines.next().unwrap_or("").to_string()
    } else {
        text.to_string()
    }
}

/// The 0.8B Polish-path safety net: the same prose shaping as the 2B
/// (bullets folded, leads capitalized), plus the deterministic repairs the
/// live probes proved the 0.8B needs: an echoed leading control line (F1),
/// a spurious leading bullet in prose mode, and the British-spelling
/// fallback when the override asks for it.
fn qwen08_polish_postprocess(cleaned: &str, ctx: &PromptContext) -> String {
    let deechoed = strip_echoed_control_line(cleaned, ctx);
    let prose = ctx.s1_control.structure == S1Structure::Prose;
    let shaped = if prose {
        strip_single_leading_bullet(&prose_from_bullets(&deechoed))
    } else {
        deechoed
    };
    let capped = capitalize_leads(&shaped);
    if wants_british_spelling(ctx.clean_user_override()) {
        apply_british_spelling(&capped)
    } else {
        capped
    }
}

/// The 0.8B generic-path safety net (live probe, case E): the model slips a
/// spurious leading bullet and a lowercase lead into prose rewrites. Both
/// are repaired deterministically, and the British-spelling fallback applies
/// here too, because the override reaches the generic path as well.
/// Runs on model output only, never on the raw input.
fn qwen08_generic_postprocess(text: &str, ctx: &PromptContext) -> String {
    let capped = capitalize_leads(&strip_single_leading_bullet(text));
    if wants_british_spelling(ctx.clean_user_override()) {
        apply_british_spelling(&capped)
    } else {
        capped
    }
}

/// The closed set of non-lexical sounds that a model may legitimately
/// polish away to nothing (F-71). Deliberately narrower than the filler
/// tiers in `crate::fillers`: discourse markers ("like", "you know", "so")
/// are words the user may have meant, so a take of only those is not
/// filler-only and an empty answer on it is still a failure.
const NON_LEXICAL_SOUNDS: &[&str] = &[
    "um", "uh", "er", "ah", "eh", "umm", "uhh", "err", "ahh", "ehh", "hm", "hmm", "hmmm", "mm",
    "mmm", "mmmh", "urm", "ugh", "ahem", "hrrm", "hrm",
];

/// True when every whitespace-delimited token of `text` is a non-lexical
/// sound (see [`NON_LEXICAL_SOUNDS`]). Empty or punctuation-only input
/// counts as filler-only: there is nothing lexical for an empty answer to
/// have dropped.
fn is_filler_only(text: &str) -> bool {
    text.split_whitespace().all(|tok| {
        NON_LEXICAL_SOUNDS.contains(
            &tok.trim_matches(|c: char| !c.is_alphabetic())
                .to_lowercase()
                .as_str(),
        )
    })
}

/// Shared body for card-faithful cleanup: bypass ultra-short input, then run
/// the fixed system prompt and user message at temperature 0 with a
/// character-count cap that is safe for CJK.
fn run_fixed_messages(
    provider: &dyn crate::llm::InferenceProvider,
    protected_input: &str,
    ctx: &PromptContext,
    on_token: &mut Option<&mut dyn FnMut(&str)>,
    label: &str,
    (system, user): (String, String),
) -> Result<String, String> {
    if s1_too_short(protected_input, &ctx.language) {
        return Err("input too short".to_string());
    }
    let max_tokens = (protected_input.chars().count() as u32).max(256);
    // No `..Default::default()`: `GenerationParams` has three fields and all
    // three are set, so the spread only implied that a fourth one exists.
    let params = crate::llm::GenerationParams {
        max_tokens,
        temperature: 0.0,
        timeout: crate::llm::scaled_timeout(max_tokens),
    };
    let raw = provider.generate_with_system_stream(&system, &user, params, &mut |tok| {
        if let Some(f) = on_token.as_mut() {
            f(tok);
        }
    });
    match raw {
        Ok(raw) => {
            let cleaned = raw.trim().to_string();
            if cleaned.is_empty() {
                // F-71: a filler-only take that polishes to nothing is a
                // valid "nothing to clean" answer, not a crash. Empty on
                // lexical input is still a failure (the model dropped
                // content).
                if is_filler_only(protected_input) {
                    return Ok(String::new());
                }
                return Err(format!("{label} returned empty output"));
            }
            Ok(cleaned)
        }
        Err(e) => Err(e),
    }
}

/// S1-mini (`superwhisper/s1-mini`) was fine-tuned on a fixed system prompt
/// plus a control line as the first user-message line.
fn run_s1(
    provider: &dyn crate::llm::InferenceProvider,
    protected_input: &str,
    ctx: &PromptContext,
    on_token: &mut Option<&mut dyn FnMut(&str)>,
) -> Result<String, String> {
    run_fixed_messages(
        provider,
        protected_input,
        ctx,
        on_token,
        "S1",
        build_s1_messages(protected_input, &ctx.s1_control),
    )
}

/// Qwen3.5-2B takes the same control line for Polish, with its own short
/// rules-first system prompt. It is not a cleanup fine-tune: outside the
/// Polish path it falls through to `build_prompt` and keeps instruction
/// following for transforms and Prompt Engineer.
///
/// The 2B is a general instruction follower, so (unlike S1-mini and
/// SpeakoFlow Mini) it MAY absorb the user's AI Polish prompt override:
/// it is appended to the stock Polish prompt as an addendum, with the
/// stock rules still leading. The S1-mini and SpeakoFlow paths never read
/// `user_override` at all.
fn run_qwen_polish(
    provider: &dyn crate::llm::InferenceProvider,
    protected_input: &str,
    ctx: &PromptContext,
    on_token: &mut Option<&mut dyn FnMut(&str)>,
) -> Result<String, String> {
    let system = qwen_polish_system_prompt_with_override(ctx.clean_user_override());
    let user = format!("{}\n{}", ctx.s1_control.control_line(), protected_input);
    run_fixed_messages(
        provider,
        protected_input,
        ctx,
        on_token,
        "Qwen3.5",
        (system, user),
    )
}

/// Qwen3.5-0.8B takes the same control line for Polish, but with the lean
/// system prompt tuned for its size (see `QWEN08_POLISH_SYSTEM_PROMPT`).
/// It is not a cleanup fine-tune: outside the Polish path it falls through
/// to the slim generic prompt and keeps instruction following for the other
/// presets.
///
/// The user override travels in the system prompt, scoped to wording (see
/// `build_qwen08_polish_messages` for the replay data behind the move). The
/// 0.8B still cannot apply a British-spelling override on long
/// transcripts in any placement (proven model limit), so the deterministic
/// [`apply_british_spelling`] fallback runs on its output in
/// [`qwen08_polish_postprocess`].
fn run_qwen08_polish(
    provider: &dyn crate::llm::InferenceProvider,
    protected_input: &str,
    ctx: &PromptContext,
    on_token: &mut Option<&mut dyn FnMut(&str)>,
) -> Result<String, String> {
    let (system, user) =
        build_qwen08_polish_messages(protected_input, &ctx.s1_control, ctx.clean_user_override());
    run_fixed_messages(
        provider,
        protected_input,
        ctx,
        on_token,
        "Qwen3.5-0.8B",
        (system, user),
    )
}

/// SpeakoFlow Mini (`Speakoflow/speakoflow-mini`) was fine-tuned on a fixed
/// system prompt + a BARE transcript (no control line). Bypass ultra-short
/// input, then run the card-faithful messages with temperature 0. Unlike
/// S1-mini, the card warns against a max_tokens cap (it truncates long
/// inputs when capped), so we use the generic polish ceiling as a safety
/// bound only.
fn run_speakoflow(
    provider: &dyn crate::llm::InferenceProvider,
    protected_input: &str,
    ctx: &PromptContext,
    on_token: &mut Option<&mut dyn FnMut(&str)>,
) -> Result<String, String> {
    if s1_too_short(protected_input, &ctx.language) {
        return Err("input too short".to_string());
    }
    let (system, user) = build_speakoflow_messages(protected_input);
    // No output cap in the card's protocol; use the generic polish ceiling
    // (4096) purely as a worst-case bound so we never truncate realistic
    // dictation.
    let max_tokens = crate::llm::polish_max_tokens(protected_input).max(512);
    let params = crate::llm::GenerationParams {
        max_tokens,
        temperature: 0.0,
        timeout: crate::llm::scaled_timeout(max_tokens),
    };
    let raw = provider.generate_with_system_stream(&system, &user, params, &mut |tok| {
        if let Some(f) = on_token.as_mut() {
            f(tok);
        }
    });
    match raw {
        Ok(raw) => {
            let cleaned = raw.trim().to_string();
            if cleaned.is_empty() {
                // Same F-71 contract as S1-mini: filler-only input may
                // polish to nothing; on lexical input an empty answer is a
                // failure.
                if is_filler_only(protected_input) {
                    return Ok(String::new());
                }
                return Err("SpeakoFlow returned empty output".to_string());
            }
            Ok(cleaned)
        }
        Err(e) => Err(e),
    }
}

/// Runs one transform through a provider. Model-agnostic and synchronous in
/// its contract: the caller decides threading.
///
/// `on_token` is an optional sink for streaming tokens (T1.1): when `Some`,
/// each token the provider emits is forwarded to it. `None` (all existing
/// callers) means no live preview; the transform still runs and returns the
/// full text unchanged.
/// Runs one transform over a possibly long transcript.
///
/// T1.3: very long transcripts are split into sentence-aligned chunks of at
/// most [`super::splitter::MAX_CHUNK_WORDS`] words, each chunk is transformed
/// on its own, and the results are re-joined with a single space. Short input
/// (the common case) returns a single chunk, so behaviour is unchanged. The
/// split happens on the *protected* input, so AutoText placeholders stay
/// atomic and survive the round-trip; the pipeline restores them afterwards.
pub fn run_transform_blocking(
    provider: &dyn crate::llm::InferenceProvider,
    transform: &TransformDefinition,
    protected_input: &str,
    ctx: &PromptContext,
    on_token: &mut Option<&mut dyn FnMut(&str)>,
) -> TransformResult {
    run_transform_guarded(provider, transform, protected_input, ctx, on_token, None)
}

/// A post-model check on one polished piece: `(input, polished)` to
/// `Ok(accepted_text)` (possibly repaired) or `Err(reason)`. The pipeline
/// passes the P6.3 protected-terms guard and fact check here, so a chunked
/// take is guarded chunk by chunk and one rejection costs one chunk.
pub type OutputGuard<'g> = &'g dyn Fn(&str, &str) -> Result<String, String>;

/// Applies `guard` to an accepted model output. A rejection hands back the
/// input (sanitized, as every polish fallback is) with the guard's reason.
pub(super) fn apply_guard(
    mut result: TransformResult,
    input: &str,
    guard: Option<OutputGuard<'_>>,
) -> TransformResult {
    let Some(guard) = guard else {
        return result;
    };
    if !result.transformed {
        return result;
    }
    match guard(input, &result.text) {
        Ok(text) => {
            if text != result.text {
                tracing::info!("guard_restored_protected_tokens");
            }
            result.text = text;
        }
        Err(reason) => {
            tracing::info!(reason = %reason, "guard_rejected_polish_output");
            // The fallback hands the user the text before the transform, so
            // it never sees the engine-exit sanitizer. Live shape: history
            // row 39c86ce7, the Apple on-device engine emitted "I mean
            // Monday.." and a guard reject returned it verbatim.
            result.text = sanitize_punctuation(input);
            result.transformed = false;
            result.metrics.fell_back = true;
            result.metrics.skip_reason = Some(SkipReason::ValidationRejected {
                kind: format!("guard: {reason}"),
            });
        }
    }
    result
}

/// [`run_transform_blocking`] with an output guard. A small local model
/// polishes a long take in sentence chunks (see [`super::chunked`]), each
/// validated and guarded on its own; everything else runs as before, with
/// the guard applied once to the whole output.
pub fn run_transform_guarded(
    provider: &dyn crate::llm::InferenceProvider,
    transform: &TransformDefinition,
    protected_input: &str,
    ctx: &PromptContext,
    on_token: &mut Option<&mut dyn FnMut(&str)>,
    guard: Option<OutputGuard<'_>>,
) -> TransformResult {
    // T3a: resolve the contract once per run. A context with no profile marker
    // (every pre-T3a caller) keeps the legacy path byte-for-byte.
    let decision = ctx.profile().map(|p| {
        crate::profile::decide_profile(p, provider.model_id(), ctx.polish_max_change_percent)
    });
    let effective_ctx;
    let ctx = if let Some(d) = decision.as_ref() {
        if d.effective.is_off() {
            // Off bypasses inference entirely. No skip reason: this is the
            // user's chosen contract, not a failure the pill must explain.
            // The resolved profile and any fallback reason travel on
            // `PipelineResult` / `PolishProfileInfo` instead.
            tracing::info!(profile = d.requested.key(), "polish_profile_off_bypass");
            return TransformResult {
                text: protected_input.to_string(),
                transformed: false,
                metrics: TransformMetrics {
                    latency_ms: 0,
                    fell_back: true,
                    failure: None,
                    skip_reason: None,
                },
                input_text: Some(protected_input.to_string()),
            };
        }
        effective_ctx = PromptContext {
            polish_max_change_percent: d.budget_percent,
            ..ctx.clone()
        };
        &effective_ctx
    } else {
        ctx
    };

    let is_polish = transform.id == "builtin-polish" || transform.auto_apply;
    let list_intent = super::list_shape::has_list_intent(protected_input);
    let chunks = super::chunked::plan(protected_input, is_polish && provider.is_local());
    let result = if chunks.len() <= 1 {
        polish_piece(
            provider,
            transform,
            protected_input,
            ctx,
            on_token,
            list_intent,
            guard,
        )
    } else if is_polish && provider.is_local() {
        super::chunked::run_chunks(
            provider,
            transform,
            &chunks,
            ctx,
            on_token,
            list_intent,
            guard,
        )
    } else {
        let r = run_legacy_split(provider, transform, &chunks, ctx, on_token, list_intent);
        apply_guard(r, protected_input, guard)
    };
    if let Some(d) = decision.as_ref() {
        if d.fell_back() {
            tracing::info!(
                requested = d.requested.key(),
                effective = d.effective.key(),
                "polish_profile_model_fallback"
            );
        }
    }
    result
}

/// The 2B's output shape. A list comes from the speaker, not from the
/// setting: `[Structure: lists]` only permits one. The live 2B bulleted every
/// multi-sentence take and put a leading "- " on single requests
/// (2026-11-30), so the shape is enforced here instead of trusted to the
/// model.
fn shape_qwen2b_output(cleaned: &str, ctx: &PromptContext, list_intent: bool) -> String {
    let lists_wanted = ctx.s1_control.structure == S1Structure::Lists && list_intent;
    let shaped = if lists_wanted {
        super::list_shape::apply_list_style(cleaned, ctx.list_style)
    } else {
        super::list_shape::strip_stray_dash_markers(&prose_from_bullets(cleaned))
    };
    capitalize_leads(&shaped)
}

/// True when a rejected piece is worth one conservative retry: the model
/// answered but the answer failed validation or the guard, or generation ran
/// past its cap. A skip by design (too short, Off, context, capability) is
/// not retried.
fn is_retryable(result: &TransformResult) -> bool {
    !result.transformed
        && matches!(
            result.metrics.skip_reason,
            Some(SkipReason::ValidationRejected { .. }) | Some(SkipReason::InferenceError { .. })
        )
}

/// The conservative second attempt for the small Qwen models (Qwen3.5 2B
/// and 0.8B, Qwen3 0.6B): the fix-only
/// prompt ([`super::prompt::QWEN_FIX_SYSTEM_PROMPT`]) on the bare piece, at
/// temperature 0, through the same shaping and validator. `None` for any
/// other model or transform (their contract is unchanged).
fn run_fix_retry(
    provider: &dyn crate::llm::InferenceProvider,
    transform: &TransformDefinition,
    input: &str,
    ctx: &PromptContext,
    list_intent: bool,
) -> Option<TransformResult> {
    let is_polish = transform.id == "builtin-polish" || transform.auto_apply;
    let model = provider.model_id();
    if !is_polish || !matches!(model, "qwen3.5-2b" | "qwen3.5-0.8b" | "qwen3-0.6b") {
        return None;
    }
    let started = std::time::Instant::now();
    let system = super::prompt::QWEN_FIX_SYSTEM_PROMPT.to_string();
    let raw = run_fixed_messages(
        provider,
        input,
        ctx,
        &mut None,
        "Qwen fix",
        (system.clone(), input.to_string()),
    );
    let outcome = match raw {
        Ok(cleaned) => {
            let cleaned = match model {
                "qwen3.5-2b" => shape_qwen2b_output(&cleaned, ctx, list_intent),
                "qwen3.5-0.8b" => qwen08_polish_postprocess(&cleaned, ctx),
                _ => capitalize_leads(&strip_single_leading_bullet(&cleaned)),
            };
            let prompt = format!("{system}\n{input}");
            match validator::validate_editor_polish(
                &cleaned,
                input,
                transform,
                &prompt,
                ctx.polish_max_change_percent,
            ) {
                ValidatedOutput::Transformed(text) => TransformResult {
                    text,
                    transformed: true,
                    metrics: TransformMetrics {
                        latency_ms: started.elapsed().as_millis(),
                        ..Default::default()
                    },
                    input_text: Some(input.to_string()),
                },
                ValidatedOutput::Fallback(orig, failure) => TransformResult {
                    text: orig,
                    transformed: false,
                    metrics: TransformMetrics {
                        latency_ms: started.elapsed().as_millis(),
                        fell_back: true,
                        failure,
                        skip_reason: failure.map(|f| SkipReason::ValidationRejected {
                            kind: f.to_string(),
                        }),
                    },
                    input_text: Some(input.to_string()),
                },
            }
        }
        Err(detail) => TransformResult {
            text: input.to_string(),
            transformed: false,
            metrics: TransformMetrics {
                latency_ms: started.elapsed().as_millis(),
                fell_back: true,
                failure: None,
                skip_reason: Some(SkipReason::InferenceError {
                    detail: format!("cleanup generation failed: {detail}"),
                }),
            },
            input_text: Some(input.to_string()),
        },
    };
    Some(finish_polish_text(outcome, transform, ctx, list_intent))
}

/// Polishes one piece (a whole short take or one chunk of a long one): the
/// normal pass, then the guard; when that is rejected on a small Qwen model,
/// one fix-only retry, guarded the same way. The first rejection's reason is
/// kept when the retry fails too, so the user sees what went wrong first.
pub(super) fn polish_piece(
    provider: &dyn crate::llm::InferenceProvider,
    transform: &TransformDefinition,
    input: &str,
    ctx: &PromptContext,
    on_token: &mut Option<&mut dyn FnMut(&str)>,
    list_intent: bool,
    guard: Option<OutputGuard<'_>>,
) -> TransformResult {
    let first = apply_guard(
        run_single_chunk(provider, transform, input, ctx, on_token, list_intent),
        input,
        guard,
    );
    if !is_retryable(&first) {
        return first;
    }
    let Some(retry) = run_fix_retry(provider, transform, input, ctx, list_intent) else {
        return first;
    };
    let mut retry = apply_guard(retry, input, guard);
    tracing::info!(accepted = retry.transformed, "polish_fix_retry");
    if retry.transformed {
        retry.metrics.latency_ms += first.metrics.latency_ms;
        retry
    } else {
        let mut first = first;
        first.metrics.latency_ms += retry.metrics.latency_ms;
        first
    }
}

/// The original >500-word split for providers that are not small local
/// models: chunks are transformed and re-joined, and the whole output is
/// guarded once afterwards.
fn run_legacy_split(
    provider: &dyn crate::llm::InferenceProvider,
    transform: &TransformDefinition,
    chunks: &[super::chunked::Chunk],
    ctx: &PromptContext,
    on_token: &mut Option<&mut dyn FnMut(&str)>,
    list_intent: bool,
) -> TransformResult {
    let mut full = String::new();
    let mut any_transformed = false;
    let mut total_latency = 0u128;
    for chunk in chunks.iter().map(|c| c.text.as_str()) {
        let r = run_single_chunk(provider, transform, chunk, ctx, on_token, list_intent);
        if !full.is_empty() {
            full.push(' ');
        }
        // Partial-echo guard (BUG-005): the validator treats a model that
        // returns the chunk plus extra text (it re-states the chunk, then adds a
        // polished version) as a valid transform, because the output covers
        // >=90% of the input. Re-joining such an output duplicates the
        // re-stated section. When the output is notably longer than the chunk
        // AND mostly overlaps it, the model re-stated the chunk: use the input.
        let overlap = validator::longest_common_substring(chunk, &r.text);
        if r.text.len() > chunk.len() / 10 && overlap.len() > chunk.len() * 7 / 10 {
            tracing::warn!(
                chunk_len = chunk.len(),
                out_len = r.text.len(),
                "partial echo detected in split chunk; using input for this chunk"
            );
            full.push_str(chunk);
        } else {
            full.push_str(&r.text);
        }
        any_transformed |= r.transformed;
        total_latency += r.metrics.latency_ms;
    }
    TransformResult {
        text: full,
        transformed: any_transformed,
        metrics: TransformMetrics {
            latency_ms: total_latency,
            fell_back: !any_transformed,
            failure: None,
            skip_reason: None,
        },
        input_text: None,
    }
}

/// Transforms a single (already <= [`super::splitter::MAX_CHUNK_WORDS`] word)
/// chunk. This is the original single-pass body. `list_intent` is decided on
/// the whole take, so a chunk of a spoken list keeps its list shape.
pub(super) fn run_single_chunk(
    provider: &dyn crate::llm::InferenceProvider,
    transform: &TransformDefinition,
    protected_input: &str,
    ctx: &PromptContext,
    on_token: &mut Option<&mut dyn FnMut(&str)>,
    list_intent: bool,
) -> TransformResult {
    let started = std::time::Instant::now();
    // S1-mini is fine-tuned for *transcript polish*; its behavior lives in the
    // weights, not in a prompt. So we only use that fine-tuned path for the
    // Polish preset (auto-apply, or the builtin-polish id). Any other
    // transform — Professional, Rewriter, Prompt Engineer, a custom preset —
    // must send its own instruction to the model, otherwise every preset
    // behaves like Polish (the model ignores the transform's prompt).
    let is_polish = transform.id == "builtin-polish" || transform.auto_apply;
    // Which model takes which style protocol lives in `crate::style`, so the
    // Style screen and this engine cannot disagree about what a model honours.
    let style = crate::style::model_style(provider.model_id());
    let is_s1 = provider.model_id() == "s1-mini" && is_polish;
    let is_qwen2b_polish = provider.model_id() == "qwen3.5-2b" && is_polish;
    let is_qwen08_polish = provider.model_id() == "qwen3.5-0.8b" && is_polish;
    let is_qwen_polish = is_qwen2b_polish || is_qwen08_polish;
    let is_qwen08 = provider.model_id() == "qwen3.5-0.8b";
    // S1-mini and SpeakoFlow Mini are card-faithful cleanup models, and both
    // Qwen sizes take their control line for Polish only, each with its own
    // system prompt (the 2B the editor prompt, the 0.8B the lean one).
    // Every other transform on either Qwen keeps the generic instruction
    // path (slim rules for the 0.8B).
    let is_card_cleanup = style.polishes_from_card && is_polish;

    // A cleanup-only fine-tune cannot follow another preset's instruction:
    // its training treats every instruction as transcript text, so the
    // generic prompt returns the input unchanged (sometimes with the <<<
    // >>> wrapper echoed back). That costs a generation and presents as a
    // successful transform. Stop here and name the mismatch instead.
    if style.cleanup_only && !is_polish {
        return TransformResult {
            text: protected_input.to_string(),
            transformed: false,
            metrics: TransformMetrics {
                latency_ms: started.elapsed().as_millis(),
                fell_back: true,
                failure: None,
                skip_reason: Some(SkipReason::ModelNotCapable {
                    model: provider.model_name().to_string(),
                    transform: transform.name.clone(),
                }),
            },
            input_text: Some(protected_input.to_string()),
        };
    }

    // Context preflight: refuse to send a request that cannot fit (prompt +
    // output cap + margin) in the model's window. Sending one anyway just
    // truncates and the fallback pastes raw text, which is the same outcome
    // with a wasted 20-60s of generation. Prompt tokens are estimated at
    // ~4 chars/token, the same shape the reference app uses.
    let prompt_chars = protected_input.chars().count() + 400; // system prompt + wrapper overhead
    if let Some(window) = provider.context_tokens() {
        let output_cap: u32 = if is_card_cleanup {
            (protected_input.chars().count() as u32).max(256)
        } else {
            crate::llm::polish_max_tokens(protected_input)
        };
        let est_prompt_tokens = (prompt_chars as u32) / 4;
        if est_prompt_tokens + output_cap + 256 > window {
            tracing::info!(
                window,
                est_prompt_tokens,
                output_cap,
                "polish input too large for model context; passing through"
            );
            return TransformResult {
                text: protected_input.to_string(),
                transformed: false,
                metrics: TransformMetrics {
                    latency_ms: started.elapsed().as_millis(),
                    fell_back: true,
                    failure: None,
                    skip_reason: Some(SkipReason::ContextOverflow),
                },
                input_text: Some(protected_input.to_string()),
            };
        }
    }

    // F-72: the too-short bypass runs on every polish path, including the
    // generic one, before any request. A 1 to 3 word take sent to a general
    // model can be treated as a prompt to answer, not a transcript to clean.
    // Silent per F-13 (skip_message returns None for TooShort).
    if s1_too_short(protected_input, &ctx.language) {
        return TransformResult {
            text: protected_input.to_string(),
            transformed: false,
            metrics: TransformMetrics {
                latency_ms: started.elapsed().as_millis(),
                fell_back: true,
                failure: None,
                skip_reason: Some(SkipReason::TooShort),
            },
            input_text: Some(protected_input.to_string()),
        };
    }
    let outcome = if is_card_cleanup {
        // Card-faithful cleanup: S1-mini (control-line protocol) and
        // SpeakoFlow Mini (fixed-prompt protocol) both land on the same
        // validator; only the messages + system prompt differ.
        let (run_result, system_prompt) = if is_s1 {
            (
                run_s1(provider, protected_input, ctx, on_token),
                super::prompt::S1_SYSTEM_PROMPT.to_string(),
            )
        } else if is_qwen2b_polish {
            (
                run_qwen_polish(provider, protected_input, ctx, on_token),
                super::prompt::qwen_polish_system_prompt_with_override(ctx.clean_user_override()),
            )
        } else if is_qwen08_polish {
            (
                run_qwen08_polish(provider, protected_input, ctx, on_token),
                QWEN08_POLISH_SYSTEM_PROMPT.to_string(),
            )
        } else {
            (
                run_speakoflow(provider, protected_input, ctx, on_token),
                super::prompt::SPEAKO_SYSTEM_PROMPT.to_string(),
            )
        };
        match run_result {
            Ok(cleaned) => {
                let cleaned = if is_qwen2b_polish {
                    shape_qwen2b_output(&cleaned, ctx, list_intent)
                } else if is_qwen08_polish {
                    qwen08_polish_postprocess(&cleaned, ctx)
                } else {
                    cleaned
                };
                let prompt = format!("{}\n{}", system_prompt, protected_input);
                // The 2B editor is told to make the text more concise, so its
                // output can legitimately share fewer words with the input
                // than a cleanup pass. Refusals still fail the editor floor.
                // The user's change ceiling applies to both: it is the one
                // dial that says how far Polish may stray from their words.
                let validated = if is_qwen_polish {
                    validator::validate_editor_polish(
                        &cleaned,
                        protected_input,
                        transform,
                        &prompt,
                        ctx.polish_max_change_percent,
                    )
                } else {
                    validator::validate_polish(
                        &cleaned,
                        protected_input,
                        transform,
                        &prompt,
                        ctx.polish_max_change_percent,
                    )
                };
                match validated {
                    ValidatedOutput::Transformed(text) => TransformResult {
                        text,
                        transformed: true,
                        metrics: TransformMetrics {
                            latency_ms: started.elapsed().as_millis(),
                            ..Default::default()
                        },
                        input_text: Some(protected_input.to_string()),
                    },
                    // F-71: the validator reports a valid empty answer the
                    // same way as any other rejection. Filler-only input has
                    // nothing to keep, so an empty answer polishes the take
                    // to empty without any failure.
                    ValidatedOutput::Fallback(_, failure)
                        if is_polish
                            && failure == Some(validator::Failure::Empty)
                            && is_filler_only(protected_input) =>
                    {
                        tracing::info!("polish: filler-only input polished to empty; no failure");
                        TransformResult {
                            text: String::new(),
                            transformed: true,
                            metrics: TransformMetrics {
                                latency_ms: started.elapsed().as_millis(),
                                ..Default::default()
                            },
                            input_text: Some(protected_input.to_string()),
                        }
                    }
                    ValidatedOutput::Fallback(orig, failure) => TransformResult {
                        text: orig,
                        transformed: false,
                        metrics: TransformMetrics {
                            latency_ms: started.elapsed().as_millis(),
                            fell_back: true,
                            failure,
                            skip_reason: failure.map(|f| SkipReason::ValidationRejected {
                                kind: f.to_string(),
                            }),
                        },
                        input_text: Some(protected_input.to_string()),
                    },
                }
            }
            Err(detail) => {
                let reason = if s1_too_short(protected_input, &ctx.language) {
                    Some(SkipReason::TooShort)
                } else {
                    Some(SkipReason::InferenceError {
                        detail: format!("cleanup generation failed: {detail}"),
                    })
                };
                TransformResult {
                    text: protected_input.to_string(),
                    transformed: false,
                    metrics: TransformMetrics {
                        latency_ms: started.elapsed().as_millis(),
                        fell_back: true,
                        failure: None,
                        skip_reason: reason,
                    },
                    input_text: Some(protected_input.to_string()),
                }
            }
        }
    } else {
        // The 0.8B leaks the banned filler the full rule wall tells it to
        // avoid, so outside Polish it takes the slim rule set; every other
        // model (including the 2B) keeps the full `build_prompt` byte-for-byte.
        let prompt = if is_qwen08 {
            build_prompt_small_model(transform, protected_input, ctx)
        } else {
            build_prompt(transform, protected_input, ctx)
        };
        // P6.5: the max_tokens budget scales with the input (ceil(1.4×
        // input_tokens) + 24, floor 128, ceiling 4096). The old
        // `chars/3 + 100` clamp of 256..2048 could silently truncate long
        // outputs (G007); the new floor protects short inputs like
        // greetings.
        let max_tokens = crate::llm::polish_max_tokens(protected_input);
        let params = crate::llm::GenerationParams {
            max_tokens,
            timeout: crate::llm::scaled_timeout(max_tokens),
            ..Default::default()
        };

        let raw = provider.generate_stream(&prompt, params, &mut |tok| {
            if let Some(f) = on_token.as_mut() {
                f(tok);
            }
        });
        match raw {
            Ok(raw) => {
                // Polish is the one path where the user sets a ceiling on
                // how much of their wording the model may replace. Every
                // other preset (Rewriter, Professional, custom) keeps its
                // full rewriting freedom.
                let validated = if is_polish {
                    validator::validate_polish(
                        &raw,
                        protected_input,
                        transform,
                        &prompt,
                        ctx.polish_max_change_percent,
                    )
                } else {
                    validator::validate(&raw, protected_input, transform, &prompt)
                };
                match validated {
                    ValidatedOutput::Transformed(text) => {
                        // The 0.8B generic-path safety net (case E): repair
                        // the spurious leading bullet and lowercase lead the
                        // model slips into prose rewrites, and apply the
                        // British-spelling fallback when the override asks
                        // for it. Runs on model output only.
                        let text = if is_qwen08 {
                            qwen08_generic_postprocess(&text, ctx)
                        } else {
                            text
                        };
                        TransformResult {
                            text,
                            transformed: true,
                            metrics: TransformMetrics {
                                latency_ms: started.elapsed().as_millis(),
                                ..Default::default()
                            },
                            input_text: Some(protected_input.to_string()),
                        }
                    }
                    // F-71: filler-only input polished to empty is a
                    // success, not a rejection (see the card-cleanup arm).
                    ValidatedOutput::Fallback(_, failure)
                        if is_polish
                            && failure == Some(validator::Failure::Empty)
                            && is_filler_only(protected_input) =>
                    {
                        tracing::info!("polish: filler-only input polished to empty; no failure");
                        TransformResult {
                            text: String::new(),
                            transformed: true,
                            metrics: TransformMetrics {
                                latency_ms: started.elapsed().as_millis(),
                                ..Default::default()
                            },
                            input_text: Some(protected_input.to_string()),
                        }
                    }
                    ValidatedOutput::Fallback(orig, failure) => TransformResult {
                        text: orig,
                        transformed: false,
                        metrics: TransformMetrics {
                            latency_ms: started.elapsed().as_millis(),
                            fell_back: true,
                            failure,
                            skip_reason: failure.map(|f| SkipReason::ValidationRejected {
                                kind: f.to_string(),
                            }),
                        },
                        input_text: Some(protected_input.to_string()),
                    },
                }
            }
            Err(e) => {
                tracing::warn!(error = %e, "transform inference failed; falling back to input");
                TransformResult {
                    text: protected_input.to_string(),
                    transformed: false,
                    metrics: TransformMetrics {
                        latency_ms: started.elapsed().as_millis(),
                        fell_back: true,
                        failure: None,
                        skip_reason: Some(SkipReason::InferenceError { detail: e }),
                    },
                    input_text: Some(protected_input.to_string()),
                }
            }
        }
    };
    finish_polish_text(outcome, transform, ctx, list_intent)
}

/// The deterministic formatting every Polish result gets, model output or
/// fallback alike: spoken lists, the user's list marker, punctuation
/// sanitation, and (on accepted output) agreement and sentence casing.
fn finish_polish_text(
    mut outcome: TransformResult,
    transform: &TransformDefinition,
    ctx: &PromptContext,
    list_intent: bool,
) -> TransformResult {
    // Deterministic spoken-list formatting for the polish transforms: a
    // spoken enumeration must render as points whether or not the model
    // cooperates (a fixed training template cannot carry a list rule, and the
    // weights only bullet enumerations that have a lead-in). Runs on whatever
    // text survives this stage: model output, or the input on fallback /
    // too-short bypass.
    if matches!(
        transform.id.as_str(),
        "builtin-polish" | "builtin-professional"
    ) {
        outcome.text = format_spoken_lists(&outcome.text);
        // A stray leading "- " (or one glued after a sentence end) on a
        // take the speaker never enumerated is a model slip, not a list.
        if outcome.transformed && !list_intent {
            outcome.text = super::list_shape::strip_stray_markers_outside_lists(&outcome.text);
        }
        // Lists render in the marker the user chose. The spoken-list pass
        // and the editor prompts both emit "- ", so numbered is applied here.
        if ctx.list_style == super::ListStyle::Numbered {
            outcome.text = super::list_shape::apply_list_style(&outcome.text, ctx.list_style);
        }
    }
    // Every polish output passes through this one deterministic sanitation
    // step, so no seam in the chain can hand the user doubled punctuation
    // (live shape: history row 62790e30-d904-430e-8ac7-b90be1377b02, the
    // model-output seam carried "Friday,, because" through to the user).
    // The guard seam is proven innocent of composing the pair (LCS restore
    // matches "Friday," to an identical token); the splitter seam is inert
    // for the live take (20 words, under the 500-word chunk cap). Both
    // proofs live in tests/polish_punctuation.rs.
    if transform.id == "builtin-polish" {
        outcome.text = sanitize_punctuation(&outcome.text);
        // Wispr Flow keeps formatting as its own deterministic layer: the
        // model edits words, while casing and the small set of unambiguous
        // agreement errors are fixed in code. Card-locked cleanup models
        // cannot be reprompted, and small instruct models ignore generic
        // "fix capitalization" rules (L059). A rejected model output is still
        // returned byte-for-byte as the fallback contract requires; every
        // accepted Polish result gets the formatting guarantee.
        if outcome.transformed {
            outcome.text = super::agreement::fix_common_agreement(&outcome.text);
            // Sentence casing is an English formatting rule (Wispr Flow
            // ships it in English first). Other languages keep their exact
            // bytes, including lowercase Latin scripts such as German.
            let lang = ctx.language.to_ascii_lowercase();
            if lang.is_empty() || lang.starts_with("en") {
                outcome.text = super::capitalization::capitalize_sentences(&outcome.text);
            }
        }
    }
    outcome
}

/// The punctuation marks that may legally form a doubled run in polished
/// output. Exclamation and question marks may double legally ("wow!!");
/// the comma, period and semicolon may not.
const SANITIZE_PUNCT: &[char] = &[',', '.', ';'];

/// Collapses doubled punctuation in polished output. No stage in the chain
/// sanitizes adjacent punctuation: the model may emit a pair, and the
/// guard's in-place protected-token restore re-inserts the original token
/// (with its trailing comma) next to a comma the model output already had.
/// Live shape that motivated this step: "Friday,, because", history row
/// 62790e30-d904-430e-8ac7-b90be1377b02.
///
/// Idempotent, and a no-op on legal text: it only rewrites a run of two or
/// more identical marks from the set [`,`, `.`, `;`], or a comma/period
/// pair in either order (the period wins). Single commas, sentence ends and
/// the comma insertion the polish pass is supposed to keep working are all
/// preserved, and a three-dot ellipsis is left alone so that this step and
/// `scripts/eval/polish_behavior_gate.py` hold one punctuation contract.
pub fn sanitize_punctuation(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if SANITIZE_PUNCT.contains(&c) {
            // Count the run of identical marks starting at c.
            let mut run = 1usize;
            while matches!(chars.peek(), Some(&n) if n == c) {
                chars.next();
                run += 1;
            }
            if run >= 2 {
                // A run of exactly three dots is an ellipsis, and the product
                // does emit it: `scripts/eval/polish_behavior_gate.py` treats
                // `...` as legal, and `teletype.db` history rows contain
                // ASCII `...`. Collapsing it would rewrite intended text and
                // put this step out of agreement with the shipped gate.
                if c == '.' && run == 3 {
                    out.push_str("...");
                    continue;
                }
                out.push(c);
                continue;
            }
            out.push(c);
            // A comma followed by a period, or a period followed by a comma
            // (whitespace between them is legal and kept): keep the period
            // only.
            if (c == ',' || c == '.') && matches!(chars.peek(), Some(n) if *n == '.' || *n == ',') {
                chars.next();
                let len = out.len();
                out.truncate(len - 1);
                out.push('.');
                continue;
            }
            continue;
        }
        out.push(c);
    }
    out
}

// ---------------------------------------------------------------------------
// Deterministic spoken-list formatting
//
// Formatting is application behavior, not model behavior: whether a spoken
// enumeration renders as points must not depend on prompt rules or model
// compliance. Two conservative, idempotent patterns are recognized:
//
// 1. Ordinal narration: >= 3 markers ("first", "second", ... plus "then" /
//    "finally") where the first marker is "first" becomes a bulleted list
//    with the markers dropped. This is the reference engine's "Spoken lists"
//    promise: its cloud/Apple prompts carry the rule, local fine-tunes do
//    not.
// 2. Announced lists: a list-opener phrase before a colon ("bring the
//    following ...: apple, grapes, banana and onion") becomes one item per
//    line.
//
// Prose that merely mentions "first"/"then", sentence groups after a colon,
// and anything already bulleted is left untouched.
// ---------------------------------------------------------------------------

/// Longest ordinal segment we are willing to bullet (prose safety valve).
const MAX_SEGMENT_WORDS: usize = 20;
/// Longest item in an announced list ("the following: ...").
const MAX_ANNOUNCED_ITEM_WORDS: usize = 6;
/// Announced-list openers: the lead-in must contain one of these before the
/// colon, so an arbitrary colon ("Meeting notes: John will lead") never
/// fires.
const LIST_OPENERS: &[&str] = &[
    "the following",
    "as follows",
    "the items are",
    "the list is",
    "what i need",
    "things i need",
    "three things",
    "the steps are",
    "here's what",
    "here is what",
];
/// Function words that mark a punctuated-less tail as prose rather than bare
/// items: the word-splitting path runs only when every word is content
/// ("apple grapes banana onion"), never through these.
const LIST_STOPWORDS: &[&str] = &[
    "the", "a", "an", "of", "to", "in", "on", "at", "for", "with", "from", "by", "and", "or",
    "but", "is", "are", "was", "were", "be", "been", "am", "it", "this", "that", "these", "those",
    "my", "your", "our", "their", "we", "i", "you", "he", "she", "they", "do", "did", "does",
    "will", "would", "can", "could", "have", "has", "had", "not", "no", "so", "as", "if", "then",
];
const ORDINAL_MARKERS: &[&str] = &[
    "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth",
];
const CHAIN_MARKERS: &[&str] = &["then", "finally"];

/// Word-boundary marker positions over an already-lowercased text.
fn find_marker_hits(lower: &str, needle: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(rel) = lower[from..].find(needle) {
        let abs = from + rel;
        let before_ok = lower[..abs]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let after = abs + needle.len();
        let after_ok = lower[after..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric());
        if before_ok && after_ok {
            out.push(abs);
        }
        from = abs + needle.len();
    }
    out
}

/// Trims a segment sitting between two ordinal markers: surrounding
/// whitespace/punctuation, the "First of all" idiom's "of all", and dangling
/// conjunctions the marker split left behind ("... review and", "and then
/// ..."), since clauses joined by "and"/"but"/"so" are not list material
/// (the reference engine's local-prompt restraint).
fn clean_list_segment(raw: &str) -> String {
    let mut s: &str = raw.trim();
    loop {
        let before = s.len();
        s = s.trim_start_matches(|c: char| {
            c.is_whitespace() || matches!(c, ',' | '.' | ';' | ':' | '-')
        });
        if let Some(prefix) = s.get(..6) {
            if prefix.eq_ignore_ascii_case("of all") {
                s = &s[6..];
                continue;
            }
        }
        if s.len() == before {
            break;
        }
    }
    let s = s.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ',' | ';' | ':'));

    const JOINERS: &[&str] = &["and", "or", "but", "so", "then"];
    let mut words: Vec<&str> = s.split_whitespace().collect();
    while words
        .first()
        .is_some_and(|w| JOINERS.contains(&w.to_ascii_lowercase().as_str()))
    {
        words.remove(0);
    }
    while words
        .last()
        .is_some_and(|w| JOINERS.contains(&w.to_ascii_lowercase().as_str()))
    {
        words.pop();
    }
    words.join(" ")
}

/// Uppercases the first letter, leaving camelCase brand starts ("iPhone")
/// alone.
fn capitalize_first(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut done = false;
    for (i, c) in s.char_indices() {
        if !done && c.is_alphabetic() {
            let second = s[i + c.len_utf8()..].chars().next();
            if i == 0 && matches!(second, Some(n) if n.is_uppercase()) {
                out.push(c);
            } else {
                out.extend(c.to_uppercase());
            }
            done = true;
        } else {
            out.push(c);
        }
    }
    out
}

/// Splits a chunk on the conjunctions " and "/" or " (case-insensitive).
fn split_on_and(chunk: &str) -> Vec<&str> {
    let lower = chunk.to_ascii_lowercase();
    let mut parts = Vec::new();
    let mut start = 0;
    loop {
        let mut next: Option<(usize, usize)> = None;
        for needle in [" and ", " or "] {
            if let Some(p) = lower[start..].find(needle) {
                let abs = start + p;
                if next.is_none_or(|(np, _)| abs < np) {
                    next = Some((abs, needle.len()));
                }
            }
        }
        match next {
            Some((pos, nlen)) => {
                parts.push(&chunk[start..pos]);
                start = pos + nlen;
            }
            None => {
                parts.push(&chunk[start..]);
                break;
            }
        }
    }
    parts
}

/// Cleans one announced-list item: leading/trailing punctuation and a
/// conjunction that opened the chunk ("and onion" -> "onion").
fn clean_announced_item(raw: &str) -> String {
    let mut s: &str = raw.trim();
    loop {
        let before = s.len();
        s = s.trim_start_matches(|c: char| {
            c.is_whitespace() || matches!(c, ',' | '.' | ';' | ':' | '-')
        });
        if let Some(p) = s.get(..4) {
            if p.eq_ignore_ascii_case("and ") {
                s = &s[4..];
                continue;
            }
        }
        if let Some(p) = s.get(..3) {
            if p.eq_ignore_ascii_case("or ") {
                s = &s[3..];
                continue;
            }
        }
        if s.len() == before {
            break;
        }
    }
    s.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ',' | ';' | ':'))
        .to_string()
}

/// True when every word is content (no function words): safe to split a
/// punctuation-less tail into one item per word.
fn is_bare_content_words(words: &[&str]) -> bool {
    (3..=8).contains(&words.len())
        && words.iter().all(|w| {
            let key = w
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_ascii_lowercase();
            !key.is_empty() && !LIST_STOPWORDS.contains(&key.as_str())
        })
}

/// Splits announced-list text (after the colon) into items. Returns None
/// when the shape is prose rather than a list.
fn split_announced_items(rest: &str) -> Option<Vec<String>> {
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }

    // Marker-shaped output: the model already wrote "- " markers but crammed
    // them onto one line, the exact failure the reference engine's judge scores as
    // major_fail "wrong_format" ("merges several items onto one line"). A tail
    // that opens with a marker is that shape, so split on the markers instead
    // of commas, conjunctions, or words. Hyphen runs that do not open the tail
    // ("bring - laptop - charger") stay prose.
    let opened_with_marker = rest.starts_with("- ") || rest.starts_with("\u{2022} ");
    let rest = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("\u{2022} "))
        .unwrap_or(rest);

    let raw_chunks: Vec<&str> = if opened_with_marker && rest.contains("- ") {
        rest.split("- ").collect()
    } else if rest.contains(',') {
        rest.split(',').collect()
    } else {
        let lower = rest.to_ascii_lowercase();
        if lower.contains(" and ") || lower.contains(" or ") {
            split_on_and(rest)
        } else {
            // No punctuation at all: split on words only when every word is
            // content.
            let words: Vec<&str> = rest.split_whitespace().collect();
            if !is_bare_content_words(&words) {
                return None;
            }
            return Some(words.into_iter().map(clean_announced_item).collect());
        }
    };

    // Split chunks further on conjunctions, clean, drop empties.
    let mut items: Vec<String> = Vec::new();
    for chunk in raw_chunks {
        for part in split_on_and(chunk) {
            let item = clean_announced_item(part);
            if !item.is_empty() {
                items.push(item);
            }
        }
    }

    // Fewer than three items: promote multi-word content items to their own
    // words before giving up ("apple grapes banana and onion" conjunct-splits
    // into two chunks; only the word split reaches three).
    if items.len() < 3 {
        let mut expanded: Vec<String> = Vec::new();
        let mut grew = false;
        for item in &items {
            let words: Vec<&str> = item.split_whitespace().collect();
            if is_bare_content_words(&words) {
                for w in words {
                    expanded.push(clean_announced_item(w));
                }
                grew = true;
            } else {
                expanded.push(item.clone());
            }
        }
        if grew {
            items = expanded;
        }
    }

    if items.len() < 3 {
        return None;
    }
    if items
        .iter()
        .any(|i| i.split_whitespace().count() > MAX_ANNOUNCED_ITEM_WORDS)
    {
        return None;
    }
    Some(items)
}

/// Pattern 1: ordinal narration ("first X, then Y, finally Z") -> bullets.
fn format_ordinal_list(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    // (start, len, is_ordinal, is_first)
    let mut hits: Vec<(usize, usize, bool, bool)> = Vec::new();
    for m in ORDINAL_MARKERS {
        for p in find_marker_hits(&lower, m) {
            hits.push((p, m.len(), true, *m == "first"));
        }
    }
    for m in CHAIN_MARKERS {
        for p in find_marker_hits(&lower, m) {
            hits.push((p, m.len(), false, false));
        }
    }
    hits.sort_by_key(|h| h.0);
    if hits.len() < 3 || !hits[0].3 {
        return None;
    }

    let lead = text[..hits[0].0].trim();
    let mut segments = Vec::with_capacity(hits.len());
    for (i, &(start, len, _, _)) in hits.iter().enumerate() {
        let seg_end = hits.get(i + 1).map(|h| h.0).unwrap_or(text.len());
        segments.push(clean_list_segment(&text[start + len..seg_end]));
    }

    if segments.iter().all(|s| s.is_empty()) {
        // Bare "first, second, third": the markers are the content. Only
        // when there is no lead-in and every marker is an ordinal, so prose
        // like "I came first then second then third in line" (which has a
        // lead-in) never turns into bullets.
        if !lead.is_empty() || !hits.iter().all(|h| h.2) {
            return None;
        }
        let items: Vec<String> = hits
            .iter()
            .map(|&(start, len, _, _)| {
                format!("- {}.", capitalize_first(&text[start..start + len]))
            })
            .collect();
        return Some(items.join("\n"));
    }
    if segments.iter().any(|s| s.is_empty()) {
        return None;
    }
    for s in &segments {
        if s.split_whitespace().count() > MAX_SEGMENT_WORDS {
            return None;
        }
        if s.starts_with("- ") || s.starts_with("\u{2022} ") {
            return None;
        }
    }

    let mut out = String::new();
    if !lead.is_empty() {
        // The lead-in is the speaker's words, kept verbatim (the reference engine's
        // rule: "The lead-in is their words and is never dropped"), only
        // capitalized like the sentence it is.
        let lead = capitalize_first(lead.trim_end());
        out.push_str(&lead);
        if !matches!(
            lead.chars().last(),
            Some(':') | Some('.') | Some('?') | Some('!')
        ) {
            out.push(':');
        }
        out.push('\n');
    }
    let lines: Vec<String> = segments
        .iter()
        .map(|s| {
            let mut item = capitalize_first(s);
            if !matches!(item.chars().last(), Some('.' | '!' | '?' | ':' | ';')) {
                item.push('.');
            }
            format!("- {item}")
        })
        .collect();
    out.push_str(&lines.join("\n"));
    Some(out)
}

/// Pattern 2: announced lists ("bring the following ...: apple, grapes") ->
/// one item per line.
fn format_announced_list(text: &str) -> Option<String> {
    let trigger = text.char_indices().find_map(|(i, c)| {
        if c != ':' {
            return None;
        }
        // Skip time-like colons ("10:30"): digit on both sides.
        let prev = text[..i].chars().next_back();
        let next = text[i + 1..].chars().next();
        if matches!(prev, Some(d) if d.is_ascii_digit())
            && matches!(next, Some(d) if d.is_ascii_digit())
        {
            return None;
        }
        let lead = text[..i].to_ascii_lowercase();
        LIST_OPENERS.iter().any(|o| lead.contains(o)).then_some(i)
    })?;
    let lead = text[..trigger].trim();
    let items = split_announced_items(&text[trigger + 1..])?;

    let mut out = String::with_capacity(text.len());
    out.push_str(&capitalize_first(lead));
    out.push_str(":\n");
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str("- ");
        // Every reference-engine worked example ends each item with a period
        // ("- Call the supplier."); their judge treats punctuation as an
        // allowed variant, so only add it when the item lacks terminal marks.
        let mut line = capitalize_first(item);
        if !matches!(line.chars().last(), Some('.' | '!' | '?' | ':' | ';')) {
            line.push('.');
        }
        out.push_str(&line);
    }
    Some(out)
}

/// Pattern 3: model output that committed to a list but left every "- "
/// marker on one line ("... three tasks that you need to do. - get the
/// groceries - call the doctor - fill the petrol"). The reference engine's judge
/// scores that shape as major_fail ("merges several items onto one line");
/// their fix is prompt-side (their L1 wants the lead-in "ending with a
/// colon"), ours is repair: keep the lead-in, normalize a terminal period to
/// a colon, one item per line. Gated on a punctuation-terminated lead-in plus
/// at least three markers with short items, so prose hyphen runs ("stunned -
/// truly - speechless") never fire.
fn format_inline_marker_run(text: &str) -> Option<String> {
    if text.contains('\n') {
        return None;
    }
    let bytes = text.as_bytes();
    let mut markers: Vec<usize> = Vec::new();
    for (i, &b) in bytes.iter().enumerate() {
        if b != b'-'
            || bytes.get(i + 1) != Some(&b' ')
            || !(i == 0 || bytes[i - 1].is_ascii_whitespace())
        {
            continue;
        }
        markers.push(i);
    }
    if markers.len() < 3 {
        return None;
    }
    let lead = text[..markers[0]].trim_end();
    if lead.is_empty() || !matches!(lead.chars().last(), Some('.' | ':' | '?' | '!' | ';')) {
        return None;
    }
    let mut items: Vec<String> = Vec::with_capacity(markers.len());
    for (k, &m) in markers.iter().enumerate() {
        let start = m + 2; // skip the "- " marker itself
        let end = markers.get(k + 1).copied().unwrap_or(text.len());
        let item = clean_announced_item(&text[start..end]);
        if item.is_empty() || item.split_whitespace().count() > MAX_ANNOUNCED_ITEM_WORDS {
            return None;
        }
        items.push(item);
    }

    let mut lead = capitalize_first(lead);
    if lead.ends_with('.') {
        // The reference engine's local prompt: the lead-in sits on its own line
        // "ending with a colon"; the model wrote a period instead.
        lead.pop();
        lead.push(':');
    }
    let mut out = String::with_capacity(text.len());
    out.push_str(&lead);
    out.push('\n');
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let mut line = capitalize_first(item);
        if !matches!(line.chars().last(), Some('.' | '!' | '?' | ':' | ';')) {
            line.push('.');
        }
        out.push_str("- ");
        out.push_str(&line);
    }
    Some(out)
}

/// Deterministic spoken-list formatting (see module comment above). Applied
/// to the polish transforms only; rewriter/prompt-engineer output is left
/// to its own instruction.
fn format_spoken_lists(text: &str) -> String {
    // Already a list: leave it (also makes this pass idempotent).
    if text.lines().any(|l| {
        let t = l.trim_start();
        t.starts_with("- ") || t.starts_with("\u{2022} ")
    }) {
        return text.to_string();
    }
    format_ordinal_list(text)
        .or_else(|| format_announced_list(text))
        .or_else(|| format_inline_marker_run(text))
        .unwrap_or_else(|| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transforms::{TransformDefinition, TransformStore};

    fn polish() -> TransformDefinition {
        TransformStore::with_built_ins()
            .get("builtin-polish")
            .unwrap()
            .clone()
    }

    struct Scripted(Option<String>);
    impl crate::llm::InferenceProvider for Scripted {
        fn model_id(&self) -> &str {
            "mock"
        }
        fn model_name(&self) -> &str {
            "mock"
        }
        fn generate(
            &self,
            _prompt: &str,
            _params: crate::llm::GenerationParams,
        ) -> Result<String, String> {
            match &self.0 {
                Some(out) => Ok(out.clone()),
                None => Err("model crashed".into()),
            }
        }
        fn generate_stream(
            &self,
            _prompt: &str,
            _params: crate::llm::GenerationParams,
            _on_token: &mut dyn FnMut(&str),
        ) -> Result<String, String> {
            match &self.0 {
                Some(out) => Ok(out.clone()),
                None => Err("model crashed".into()),
            }
        }
    }

    fn scripted(out: Option<&str>) -> Scripted {
        Scripted(out.map(str::to_string))
    }

    /// A provider that reports itself as the S1-mini fine-tuned model but
    /// records the exact prompt it is given. Used to prove that a non-Polish
    /// transform is NOT routed through S1-mini's fine-tuned polish messages.
    struct S1Recorder(std::sync::Mutex<Option<String>>);
    impl crate::llm::InferenceProvider for S1Recorder {
        fn model_id(&self) -> &str {
            "s1-mini"
        }
        fn model_name(&self) -> &str {
            "S1-mini"
        }
        fn generate(
            &self,
            prompt: &str,
            _params: crate::llm::GenerationParams,
        ) -> Result<String, String> {
            *self.0.lock().unwrap() = Some(prompt.to_string());
            // A rewrite that re-uses the input's content words so the validator
            // accepts it as a plausible transform (not off-topic / truncated).
            Ok("A clear structured prompt that summarizes meeting notes into action items".into())
        }
    }

    /// A cleanup-only fine-tune cannot follow another preset's instruction.
    /// With S1-mini loaded, Prompt Engineer must skip the call and report the
    /// mismatch instead of spending a generation that returns the input.
    #[test]
    fn non_polish_with_s1_is_skipped_as_incapable() {
        let pe = TransformStore::with_built_ins()
            .get("builtin-prompt-engineer")
            .unwrap()
            .clone();
        assert_eq!(pe.id, "builtin-prompt-engineer");

        let rec = S1Recorder(std::sync::Mutex::new(None));
        let input = "make a prompt that summarizes my meeting notes into action items";
        let result = run_transform_blocking(&rec, &pe, input, &PromptContext::default(), &mut None);

        assert!(
            rec.0.lock().unwrap().is_none(),
            "the cleanup model must not be called for a non-Polish preset"
        );
        assert!(!result.transformed);
        assert_eq!(result.text, input);
        assert!(matches!(
            result.metrics.skip_reason,
            Some(SkipReason::ModelNotCapable { .. })
        ));
    }

    /// A provider that reports itself as SpeakoFlow Mini and records the
    /// system prompt + user message it is given via
    /// `generate_with_system_stream`. Proves the Polish transform routes
    /// through the SpeakoFlow card-faithful path (fixed system prompt + bare
    /// transcript), not the generic `build_prompt` path.
    struct SpeakoRecorder(std::sync::Mutex<(Option<String>, Option<String>)>);
    impl crate::llm::InferenceProvider for SpeakoRecorder {
        fn model_id(&self) -> &str {
            "speakoflow-mini"
        }
        fn model_name(&self) -> &str {
            "SpeakoFlow Mini"
        }
        fn generate(
            &self,
            _prompt: &str,
            _params: crate::llm::GenerationParams,
        ) -> Result<String, String> {
            // The SpeakoFlow path must use generate_with_system_stream, not
            // generate; reaching here means the dispatch regressed to the
            // generic path.
            Err("SpeakoFlow Mini must not use the generic generate() path".into())
        }
        fn generate_with_system_stream(
            &self,
            system: &str,
            user: &str,
            _params: crate::llm::GenerationParams,
            _on_token: &mut dyn FnMut(&str),
        ) -> Result<String, String> {
            let mut g = self.0.lock().unwrap();
            g.0 = Some(system.to_string());
            g.1 = Some(user.to_string());
            // A plausible cleanup of the input so the validator accepts it.
            Ok("they were ready to go so i told them to start the meeting now".into())
        }
    }

    /// With SpeakoFlow Mini loaded, the Polish transform must route through
    /// the card-faithful path (fixed SPEAKO system prompt + BARE transcript as
    /// the user message), not the generic build_prompt path. This is the
    /// dispatch added when SpeakoFlow became a first-class cleanup model.
    #[test]
    fn polish_with_speakoflow_uses_card_faithful_path() {
        let rec = SpeakoRecorder(std::sync::Mutex::new((None, None)));
        let input = "they was ready to go so i told them to start the meeting now";
        let result =
            run_transform_blocking(&rec, &polish(), input, &PromptContext::default(), &mut None);

        let (system, user) = rec.0.lock().unwrap().clone();
        let system = system.expect("generate_with_system_stream must be called");
        let user = user.expect("user message must be captured");
        assert_eq!(system, super::super::prompt::SPEAKO_SYSTEM_PROMPT);
        // The user message is the BARE transcript: no control line, no wrapper.
        assert_eq!(user, input);
        assert!(result.transformed, "the cleanup should be accepted");
    }

    /// Non-Polish transforms with SpeakoFlow Mini must NOT take the card-
    /// faithful path (same invariant as S1-mini): they send their own
    /// instruction via the generic path.
    struct PeMock(std::sync::Mutex<Option<String>>);
    impl crate::llm::InferenceProvider for PeMock {
        fn model_id(&self) -> &str {
            "speakoflow-mini"
        }
        fn model_name(&self) -> &str {
            "SpeakoFlow Mini"
        }
        fn generate(
            &self,
            prompt: &str,
            _params: crate::llm::GenerationParams,
        ) -> Result<String, String> {
            *self.0.lock().unwrap() = Some(prompt.to_string());
            Ok("A clear structured prompt that summarizes meeting notes into action items".into())
        }
    }

    #[test]
    fn non_polish_with_speakoflow_is_skipped_as_incapable() {
        let pe = TransformStore::with_built_ins()
            .get("builtin-prompt-engineer")
            .unwrap()
            .clone();
        let mock = PeMock(std::sync::Mutex::new(None));
        let input = "make a prompt that summarizes my meeting notes into action items";
        let result =
            run_transform_blocking(&mock, &pe, input, &PromptContext::default(), &mut None);

        assert!(
            mock.0.lock().unwrap().is_none(),
            "the cleanup model must not be called for a non-Polish preset"
        );
        assert!(!result.transformed);
        assert_eq!(result.text, input);
        assert!(matches!(
            result.metrics.skip_reason,
            Some(SkipReason::ModelNotCapable { .. })
        ));
    }

    /// Records both dispatch arms, so one test can prove which path ran.
    #[derive(Default)]
    struct QwenRecorder {
        stream: std::sync::Mutex<(Option<String>, Option<String>)>,
        plain: std::sync::Mutex<Option<String>>,
        reply: Option<&'static str>,
    }
    impl crate::llm::InferenceProvider for QwenRecorder {
        fn model_id(&self) -> &str {
            "qwen3.5-2b"
        }
        fn model_name(&self) -> &str {
            "Qwen3.5 2B"
        }
        fn generate(
            &self,
            prompt: &str,
            _params: crate::llm::GenerationParams,
        ) -> Result<String, String> {
            *self.plain.lock().unwrap() = Some(prompt.to_string());
            Ok("A clear structured prompt that summarizes meeting notes into action items".into())
        }
        fn generate_with_system_stream(
            &self,
            system: &str,
            user: &str,
            _params: crate::llm::GenerationParams,
            _on_token: &mut dyn FnMut(&str),
        ) -> Result<String, String> {
            let mut g = self.stream.lock().unwrap();
            g.0 = Some(system.to_string());
            g.1 = Some(user.to_string());
            Ok(self
                .reply
                .unwrap_or("they were ready to go so i told them to start the meeting now")
                .to_string())
        }
    }

    /// The 2B is not a cleanup fine-tune, but on the Polish path it takes the
    /// same control line as S1-mini with its own short prompt. The user
    /// message is the control line and the bare transcript, nothing else.
    #[test]
    fn polish_with_qwen_uses_the_control_line() {
        use crate::transforms::prompt::{S1Context, S1Control, S1Structure, S1Styling};

        let rec = QwenRecorder::default();
        let input = "they was ready to go so i told them to start the meeting now";
        let ctx = PromptContext {
            s1_control: S1Control {
                styling: S1Styling::Casual,
                structure: S1Structure::Prose,
                context: S1Context::Email,
            },
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);

        let (system, user) = rec.stream.lock().unwrap().clone();
        assert_eq!(
            system.expect("the control-line path must call generate_with_system_stream"),
            super::super::prompt::QWEN_POLISH_SYSTEM_PROMPT
        );
        assert_eq!(
            user.expect("user message must be captured"),
            format!("[Styling: casual] [Structure: prose] [Context: email]\n{input}")
        );
        assert!(
            rec.plain.lock().unwrap().is_none(),
            "Polish must not fall through to the generic prompt"
        );
        assert!(result.transformed, "the cleanup should be accepted");
    }

    /// The 2B is a general instruction follower, so its Polish path is the
    /// one card-adjacent path allowed to absorb the user's prompt override:
    /// the stock prompt stays the byte-prefix and the override is appended
    /// as an addendum. S1-mini and SpeakoFlow Mini must never see it.
    #[test]
    fn qwen_polish_applies_the_user_override_as_an_addendum() {
        use crate::transforms::prompt::{S1Context, S1Control, S1Structure, S1Styling};

        let rec = QwenRecorder::default();
        let input = "they was ready to go so i told them to start the meeting now";
        let ctx = PromptContext {
            s1_control: S1Control {
                styling: S1Styling::Casual,
                structure: S1Structure::Prose,
                context: S1Context::Email,
            },
            user_override: Some("Always use British spelling.".into()),
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);

        let (system, user) = rec.stream.lock().unwrap().clone();
        let system = system.expect("the control-line path must call generate_with_system_stream");
        assert!(
            system.starts_with(super::super::prompt::QWEN_POLISH_SYSTEM_PROMPT),
            "the stock prompt must stay the prefix"
        );
        assert!(system.contains("USER POLISH PROMPT"));
        assert!(system.contains("Always use British spelling."));
        assert!(system.contains("the rules above always win"));
        assert_eq!(
            user.as_deref(),
            Some(
                format!("[Styling: casual] [Structure: prose] [Context: email]\n{input}").as_str()
            )
        );
        assert!(result.transformed);
    }

    /// S1-mini's system prompt is a fixed contract with its card: the
    /// override must NOT reach the wire, whatever the profile holds.
    #[test]
    fn s1_never_sees_the_user_override() {
        let rec = S1Recorder(std::sync::Mutex::new(None));
        let input = "the invoice is ready please review it today";
        let ctx = PromptContext {
            user_override: Some("Always use British spelling.".into()),
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);
        // The S1 path is card-faithful: the model gets the transcript back
        // (plus a period from the recorder), so the validator rejects it as
        // untransformed and the engine falls back to the input. The
        // assertion that matters is on the wire, not on the outcome.
        assert_eq!(result.text, input);
        let prompt = rec.0.lock().unwrap().clone().expect("S1 must be called");
        // The S1 path uses generate_with_system_stream, which S1Recorder
        // records as an empty system + the user message; assert the override
        // is absent from everything the provider saw.
        assert!(
            !prompt.contains("Always use British spelling"),
            "the override must not reach S1-mini: {prompt}"
        );
        assert!(!prompt.contains("USER POLISH PROMPT"));
    }

    /// SpeakoFlow Mini is the same story: its card prompt is fixed, and the
    /// override must not leak into the system prompt or the user message.
    #[test]
    fn speakoflow_never_sees_the_user_override() {
        let rec = SpeakoRecorder(std::sync::Mutex::new((None, None)));
        let input = "they was ready to go so i told them to start the meeting now";
        let ctx = PromptContext {
            user_override: Some("Always use British spelling.".into()),
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);
        let (system, user) = rec.0.lock().unwrap().clone();
        assert!(result.transformed);
        assert_eq!(
            system.as_deref(),
            Some(super::super::prompt::SPEAKO_SYSTEM_PROMPT),
            "SpeakoFlow's system prompt must be the card prompt, unchanged"
        );
        assert_eq!(user.as_deref(), Some(input));
        assert!(!system.unwrap().contains("Always use British spelling"));
        assert!(!user.unwrap().contains("Always use British spelling"));
    }

    /// A non-Polish transform on a generic model carries the override
    /// through the generic build_prompt path (marked as user data).
    #[test]
    fn generic_path_applies_the_user_override() {
        let pe = TransformStore::with_built_ins()
            .get("builtin-prompt-engineer")
            .unwrap()
            .clone();
        let rec = QwenRecorder::default();
        let input = "make a prompt that summarizes my meeting notes into action items";
        let ctx = PromptContext {
            user_override: Some("Keep it under three sentences.".into()),
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &pe, input, &ctx, &mut None);
        assert!(result.transformed);
        let prompt = rec
            .plain
            .lock()
            .unwrap()
            .clone()
            .expect("the generic path must call generate");
        assert!(prompt.contains("USER POLISH PROMPT"));
        assert!(prompt.contains("Keep it under three sentences."));
        assert!(prompt.contains("the rules above always win"));
    }

    /// An empty override changes nothing on any path: the 2B Polish prompt
    /// comes back byte-identical to the stock one.
    #[test]
    fn empty_override_changes_nothing_on_the_qwen_path() {
        let rec = QwenRecorder::default();
        let input = "they was ready to go so i told them to start the meeting now";
        let ctx = PromptContext {
            user_override: Some("   \n ".into()),
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);
        let (system, _) = rec.stream.lock().unwrap().clone();
        assert_eq!(
            system.as_deref(),
            Some(super::super::prompt::QWEN_POLISH_SYSTEM_PROMPT),
            "a whitespace-only override must be the stock prompt"
        );
        assert!(result.transformed);
    }

    /// A provider that reports itself as Qwen3.5-0.8B and records both
    /// dispatch arms, mirroring [`QwenRecorder`] for the 2B.
    #[derive(Default)]
    struct Qwen08Recorder {
        stream: std::sync::Mutex<(Option<String>, Option<String>)>,
        plain: std::sync::Mutex<Option<String>>,
        reply: Option<&'static str>,
    }
    impl crate::llm::InferenceProvider for Qwen08Recorder {
        fn model_id(&self) -> &str {
            "qwen3.5-0.8b"
        }
        fn model_name(&self) -> &str {
            "Qwen3.5 0.8B"
        }
        fn generate(
            &self,
            prompt: &str,
            _params: crate::llm::GenerationParams,
        ) -> Result<String, String> {
            *self.plain.lock().unwrap() = Some(prompt.to_string());
            Ok(self
                .reply
                .unwrap_or(
                    "A clear structured prompt that summarizes meeting notes into action items",
                )
                .to_string())
        }
        fn generate_with_system_stream(
            &self,
            system: &str,
            user: &str,
            _params: crate::llm::GenerationParams,
            _on_token: &mut dyn FnMut(&str),
        ) -> Result<String, String> {
            let mut g = self.stream.lock().unwrap();
            g.0 = Some(system.to_string());
            g.1 = Some(user.to_string());
            Ok(self
                .reply
                .unwrap_or("they were ready to go so i told them to start the meeting now")
                .to_string())
        }
    }

    /// The 0.8B Polish path takes the lean V1 system prompt, not the 2B
    /// editor prompt: the control line leads the user message, the bare
    /// transcript follows, and nothing else reaches the wire.
    #[test]
    fn qwen08_polish_uses_the_lean_prompt() {
        use crate::transforms::prompt::{S1Context, S1Control, S1Structure, S1Styling};

        let rec = Qwen08Recorder::default();
        let input = "they was ready to go so i told them to start the meeting now";
        let ctx = PromptContext {
            s1_control: S1Control {
                styling: S1Styling::Casual,
                structure: S1Structure::Prose,
                context: S1Context::Email,
            },
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);

        let (system, user) = rec.stream.lock().unwrap().clone();
        assert_eq!(
            system.as_deref(),
            Some(super::super::prompt::QWEN08_POLISH_SYSTEM_PROMPT),
            "the 0.8B must get the lean prompt, not the 2B editor prompt"
        );
        assert!(!system.unwrap().contains("USER POLISH PROMPT"));
        assert_eq!(
            user.as_deref(),
            Some(
                format!("[Styling: casual] [Structure: prose] [Context: email]\n{input}").as_str()
            )
        );
        assert!(
            rec.plain.lock().unwrap().is_none(),
            "Polish must not fall through to the generic prompt"
        );
        assert!(result.transformed);
    }

    /// The 0.8B override travels in the system prompt, scoped to wording by
    /// [`super::super::prompt::OVERRIDE_FIDELITY`]. The owner replay
    /// (2026-11-30) proved the old user-tail placement made the 0.8B write the
    /// instruction into its output on 56 of 59 long takes; the transcript
    /// message now carries only the control line and the transcript. The
    /// British-spelling override still applies through the deterministic
    /// fallback.
    #[test]
    fn qwen08_override_goes_to_the_system_prompt_not_the_transcript() {
        let rec = Qwen08Recorder::default();
        let input = "they was ready to go so i told them to start the meeting now";
        let ctx = PromptContext {
            user_override: Some("Always use British spelling.".into()),
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);

        let (system, user) = rec.stream.lock().unwrap().clone();
        let system = system.expect("system prompt must be captured");
        assert!(system.starts_with(super::super::prompt::QWEN08_POLISH_SYSTEM_PROMPT));
        assert!(system.contains("Always use British spelling."));
        assert!(system.contains(super::super::prompt::OVERRIDE_FIDELITY));
        let user = user.expect("user message must be captured");
        assert!(user.starts_with("[Styling: semi-formal]"));
        assert!(
            !user.contains("British"),
            "the override must not sit in the transcript message: {user}"
        );
        assert!(user.ends_with(input));
        assert!(result.transformed);
    }

    /// A whitespace-only override changes nothing on the 0.8B path either.
    #[test]
    fn qwen08_empty_override_changes_nothing() {
        let rec = Qwen08Recorder::default();
        let input = "they was ready to go so i told them to start the meeting now";
        let ctx = PromptContext {
            user_override: Some("   \n ".into()),
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);
        let (_, user) = rec.stream.lock().unwrap().clone();
        assert_eq!(
            user.as_deref(),
            Some(
                format!("[Styling: semi-formal] [Structure: lists] [Context: general]\n{input}")
                    .as_str()
            ),
            "a whitespace-only override must be the stock user message"
        );
        assert!(result.transformed);
    }

    /// The 0.8B cannot apply a British-spelling override on long transcripts
    /// (proven model limit), so the deterministic fallback runs on its
    /// output when the override asks for it: the word map applies, the rest
    /// of the polish is untouched.
    #[test]
    fn qwen08_polish_british_fallback_applies_to_output() {
        let rec = Qwen08Recorder {
            reply: Some("We need to organize the report before the meeting on Tuesday."),
            ..Default::default()
        };
        let input = "we need to organize the report before the meeting on tuesday";
        let ctx = PromptContext {
            user_override: Some("Always use British spelling.".into()),
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);

        assert!(result.transformed, "the output must be accepted");
        assert!(
            result.text.contains("organise"),
            "the fallback must apply the word map: {}",
            result.text
        );
        assert!(!result.text.contains("organize"), "{}", result.text);
        // The rest of the polish is untouched.
        assert!(result
            .text
            .contains("the report before the meeting on Tuesday"));
    }

    /// Without a British-spelling override the fallback stays off: the 0.8B
    /// output is not rewritten.
    #[test]
    fn qwen08_polish_british_fallback_inactive_without_override() {
        let rec = Qwen08Recorder {
            reply: Some("We need to organize the report before the meeting on Tuesday."),
            ..Default::default()
        };
        let input = "we need to organize the report before the meeting on tuesday";
        let result =
            run_transform_blocking(&rec, &polish(), input, &PromptContext::default(), &mut None);

        assert!(result.transformed);
        assert!(
            result.text.contains("organize"),
            "no override, no fallback: {}",
            result.text
        );
    }

    /// Prose mode: the 0.8B slips a spurious leading bullet into prose
    /// (live probe, case E shape). The deterministic pass strips the single
    /// marker and capitalizes the lead.
    #[test]
    fn qwen08_polish_prose_strips_a_spurious_leading_bullet() {
        use crate::transforms::prompt::{S1Context, S1Control, S1Structure, S1Styling};

        let rec = Qwen08Recorder {
            reply: Some("- Let's move the meeting to Friday at 2 PM, so everyone can join then."),
            ..Default::default()
        };
        let input = "um so basically move the meeting to friday at 2 pm so everyone can join";
        let ctx = PromptContext {
            s1_control: S1Control {
                styling: S1Styling::SemiFormal,
                structure: S1Structure::Prose,
                context: S1Context::General,
            },
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);

        assert!(result.transformed, "the repaired output must be accepted");
        assert!(
            !result.text.contains("- "),
            "prose must not contain bullet markers: {}",
            result.text
        );
        assert!(
            result.text.starts_with("Let's move the meeting"),
            "the lead must be capitalized and bullet-free: {}",
            result.text
        );
    }

    /// Lists structure: a real bulleted list is left alone (only a single
    /// spurious marker may be stripped, and only in prose mode).
    #[test]
    fn qwen08_polish_lists_keeps_real_bullets() {
        use crate::transforms::prompt::{S1Context, S1Control, S1Structure, S1Styling};

        let rec = Qwen08Recorder {
            reply: Some("- First, update the changelog.\n- Second, email the beta users.\n- Third, check the status page."),
            ..Default::default()
        };
        let input = "three things before the launch first update the changelog second email the beta users third check the status page";
        let ctx = PromptContext {
            s1_control: S1Control {
                styling: S1Styling::SemiFormal,
                structure: S1Structure::Lists,
                context: S1Context::General,
            },
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);

        assert!(result.transformed);
        let lines: Vec<&str> = result.text.lines().collect();
        assert_eq!(
            lines.len(),
            3,
            "the list must keep three lines: {}",
            result.text
        );
        assert!(lines.iter().all(|l| l.starts_with("- ")), "{}", result.text);
    }

    /// The 0.8B outside Polish takes the slim rule set: the short rule list
    /// reaches the wire, and the banned-filler wall it leaks is gone.
    #[test]
    fn qwen08_generic_path_uses_the_slim_rules() {
        let rewriter = TransformStore::with_built_ins()
            .get("builtin-rewriter")
            .unwrap()
            .clone();
        let rec = Qwen08Recorder {
            reply: Some("Let's push the meeting to Thursday, the design review isnt done."),
            ..Default::default()
        };
        let input = "so i was thinking we should maybe push the meeting to thursday because the design review isnt done";
        let ctx = PromptContext {
            user_instruction: Some("make it shorter and friendlier".into()),
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &rewriter, input, &ctx, &mut None);

        let prompt = rec
            .plain
            .lock()
            .unwrap()
            .clone()
            .expect("the generic path must call generate");
        assert!(
            prompt.contains("Make the change the task asks for"),
            "the slim rules must reach the wire"
        );
        assert!(
            !prompt.contains("Never use these words: leverage"),
            "the banned-filler wall the 0.8B leaks must be gone"
        );
        assert!(
            prompt.contains("make it shorter and friendlier"),
            "the user instruction must still reach the model"
        );
        assert!(result.transformed);
    }

    /// The 2B outside Polish keeps the full rule wall byte-for-byte: the
    /// slim set must not leak across model sizes.
    #[test]
    fn qwen2b_generic_path_keeps_the_full_rules() {
        let rewriter = TransformStore::with_built_ins()
            .get("builtin-rewriter")
            .unwrap()
            .clone();
        let rec = QwenRecorder::default();
        let input = "so i was thinking we should maybe push the meeting to thursday because the design review isnt done";
        let ctx = PromptContext {
            user_instruction: Some("make it shorter and friendlier".into()),
            ..Default::default()
        };
        let _ = run_transform_blocking(&rec, &rewriter, input, &ctx, &mut None);

        let prompt = rec
            .plain
            .lock()
            .unwrap()
            .clone()
            .expect("the generic path must call generate");
        assert!(
            prompt.contains(crate::transforms::ANTI_SLOP_RULES.trim()),
            "the 2B must keep the full rule wall"
        );
        assert!(
            !prompt.contains("Make the change the task asks for"),
            "the slim rules must not reach the 2B"
        );
    }

    /// Case E end to end: the 0.8B slips a spurious leading bullet and a
    /// lowercase lead into a prose rewrite on the generic path; both are
    /// repaired deterministically on the model output.
    #[test]
    fn qwen08_generic_path_repairs_bullet_and_lead() {
        let rewriter = TransformStore::with_built_ins()
            .get("builtin-rewriter")
            .unwrap()
            .clone();
        let rec = Qwen08Recorder {
            reply: Some("- let's push the meeting to thursday, the design review isnt done and the team needs more time to look at the mockups"),
            ..Default::default()
        };
        let input = "so i was thinking we should maybe push the meeting to thursday because the design review isnt done and honestly the team needs more time to look at the mockups";
        let ctx = PromptContext {
            user_instruction: Some("make it shorter and friendlier".into()),
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &rewriter, input, &ctx, &mut None);

        assert!(result.transformed, "the repaired output must be accepted");
        assert!(
            !result.text.contains("- "),
            "the spurious bullet must be stripped: {}",
            result.text
        );
        assert!(
            result.text.starts_with("Let's push the meeting"),
            "the lead must be capitalized: {}",
            result.text
        );
    }

    /// F1: the 0.8B can echo the control line verbatim as the first line of
    /// its output (live probe, 3/3 runs at temp 0), and the validator does
    /// not catch it, so it would reach the user. The deterministic pass
    /// strips exactly that line; the body survives untouched.
    #[test]
    fn qwen08_polish_strips_echoed_control_line() {
        use crate::transforms::prompt::{S1Context, S1Control, S1Structure, S1Styling};

        let rec = Qwen08Recorder {
            reply: Some(
                "[Styling: casual] [Structure: lists] [Context: general]\nFor the party, I need to buy milk, eggs, bread, and cheese.",
            ),
            ..Default::default()
        };
        let input = "for the party i need to buy milk, buy eggs, buy bread, and buy cheese";
        let ctx = PromptContext {
            s1_control: S1Control {
                styling: S1Styling::Casual,
                structure: S1Structure::Lists,
                context: S1Context::General,
            },
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);

        assert!(result.transformed, "the stripped output must be accepted");
        assert!(
            !result.text.starts_with('['),
            "the echoed control line must be gone: {}",
            result.text
        );
        assert!(
            !result.text.contains("[Styling:"),
            "no control line may reach the user: {}",
            result.text
        );
        assert!(
            result.text.starts_with("For the party"),
            "the body must survive the strip: {}",
            result.text
        );
    }

    /// F1 near-miss: the model mangles one token of the echoed control line
    /// (a capital C in "Casual"). The strip removes the whole first line on
    /// the bracket shape, not on an exact match.
    #[test]
    fn qwen08_polish_strips_mangled_control_line_echo() {
        use crate::transforms::prompt::{S1Context, S1Control, S1Structure, S1Styling};

        let rec = Qwen08Recorder {
            reply: Some(
                "[Styling: Casual] [Structure: lists] [Context: general]\nFor the party, I need to buy milk, eggs, bread, and cheese.",
            ),
            ..Default::default()
        };
        let input = "for the party i need to buy milk, buy eggs, buy bread, and buy cheese";
        let ctx = PromptContext {
            s1_control: S1Control {
                styling: S1Styling::Casual,
                structure: S1Structure::Lists,
                context: S1Context::General,
            },
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);

        assert!(result.transformed, "the stripped output must be accepted");
        assert!(
            !result.text.starts_with('['),
            "the mangled echo must be gone: {}",
            result.text
        );
        assert!(
            !result.text.contains("[Styling:"),
            "no control line may reach the user: {}",
            result.text
        );
        assert!(
            result.text.starts_with("For the party"),
            "the body must survive the strip: {}",
            result.text
        );
    }

    // --- 0.8B deterministic safety net: pure helper tests ----------------

    #[test]
    fn qwen08_british_map_is_whole_word_and_case_preserving() {
        assert_eq!(
            apply_british_spelling("we need to organize the event"),
            "we need to organise the event"
        );
        // Leading capital is preserved.
        assert_eq!(
            apply_british_spelling("Organize the event before Friday."),
            "Organise the event before Friday."
        );
        // All-caps stays all-caps.
        assert_eq!(
            apply_british_spelling("ORGANIZE THE EVENT"),
            "ORGANISE THE EVENT"
        );
        // Every mapped form, once.
        assert_eq!(
            apply_british_spelling(
                "organizing organized realization utilize utilization apologize emphasizing emphasized labeling modeled"
            ),
            "organising organised realisation utilise utilisation apologise emphasising emphasised labelling modelled"
        );
    }

    #[test]
    fn qwen08_british_map_never_touches_partial_words() {
        // "organization" contains no whole-word "organize"; "utilized" and
        // "realizes" are not in the map. None of them may change.
        for input in [
            "the organization of the event",
            "we utilized the plan",
            "she realizes the value",
            "preorganized",
        ] {
            assert_eq!(apply_british_spelling(input), input, "{input}");
        }
    }

    #[test]
    fn qwen08_british_map_is_idempotent() {
        let once = apply_british_spelling("we need to organize the event");
        assert_eq!(apply_british_spelling(&once), once);
    }

    #[test]
    fn qwen08_wants_british_spelling_detects_the_wording() {
        assert!(wants_british_spelling(Some("Always use British spelling.")));
        assert!(wants_british_spelling(Some("use british english please")));
        assert!(wants_british_spelling(Some("UK spelling only")));
        assert!(!wants_british_spelling(Some(
            "Always use American spelling."
        )));
        assert!(!wants_british_spelling(Some("make it shorter")));
        assert!(!wants_british_spelling(Some("   ")));
        assert!(!wants_british_spelling(None));
    }

    #[test]
    fn qwen08_strip_single_leading_bullet_removes_the_spurious_marker() {
        assert_eq!(
            strip_single_leading_bullet("- let's push the meeting to thursday"),
            "let's push the meeting to thursday"
        );
        assert_eq!(
            strip_single_leading_bullet("- First part.\nSecond part follows."),
            "First part.\nSecond part follows."
        );
        // No bullet: untouched.
        assert_eq!(
            strip_single_leading_bullet("Already clean."),
            "Already clean."
        );
        // Empty: untouched.
        assert_eq!(strip_single_leading_bullet(""), "");
    }

    #[test]
    fn qwen08_strip_single_leading_bullet_leaves_real_lists_alone() {
        let list = "- Update the changelog.\n- Email the beta users.\n- Check the status page.";
        assert_eq!(strip_single_leading_bullet(list), list);
        // Idempotent.
        assert_eq!(
            strip_single_leading_bullet(list),
            strip_single_leading_bullet(list)
        );
    }

    /// The prompt asks for prose, but a small model still returns bullets
    /// sometimes. The Structure toggle is a product promise, so prose mode
    /// folds any bullet list into a paragraph instead of showing dashes.
    #[test]
    fn prose_mode_folds_returned_bullets_into_a_paragraph() {
        use crate::transforms::prompt::{S1Context, S1Control, S1Structure, S1Styling};

        let rec = QwenRecorder {
            reply: Some("- Move the meeting to Friday at 2 PM.\n- Everyone can join then."),
            ..Default::default()
        };
        let input = "um so basically move the meeting to friday at 2 pm so everyone can join";
        let ctx = PromptContext {
            s1_control: S1Control {
                styling: S1Styling::SemiFormal,
                structure: S1Structure::Prose,
                context: S1Context::General,
            },
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);

        assert!(result.transformed, "the folded output must be accepted");
        assert!(
            !result.text.contains("- "),
            "prose must not contain bullet markers: {}",
            result.text
        );
        assert!(result.text.contains("Move the meeting"));
        assert!(result.text.contains("Everyone can join"));
    }

    #[test]
    fn capitalize_leads_touches_words_but_not_urls_or_identifiers() {
        assert_eq!(
            capitalize_leads("hey, could you take a look?"),
            "Hey, could you take a look?"
        );
        assert_eq!(
            capitalize_leads("- first item\n- second item"),
            "- First item\n- Second item"
        );
        assert_eq!(capitalize_leads("i think so."), "I think so.");
        assert_eq!(
            capitalize_leads("example.com is the site."),
            "example.com is the site."
        );
        assert_eq!(capitalize_leads("q3 is ready."), "q3 is ready.");
    }

    /// The 2B keeps a lowercase greeting in casual and semi-casual even when
    /// the prompt asks for capitalization, so the Polish path enforces it.
    #[test]
    fn qwen_polish_capitalizes_a_lowercase_greeting() {
        use crate::transforms::prompt::{S1Context, S1Control, S1Structure, S1Styling};

        let rec = QwenRecorder {
            reply: Some("hey, could you take a look at the draft?"),
            ..Default::default()
        };
        let input = "hey so can you take a look at the draft";
        let ctx = PromptContext {
            s1_control: S1Control {
                styling: S1Styling::Casual,
                structure: S1Structure::Prose,
                context: S1Context::General,
            },
            ..Default::default()
        };
        let result = run_transform_blocking(&rec, &polish(), input, &ctx, &mut None);

        assert!(result.transformed);
        assert!(
            result.text.starts_with("Hey,"),
            "the greeting must be capitalized: {}",
            result.text
        );
    }

    /// The same model keeps instruction following outside Polish: Prompt
    /// Engineer must reach the generic prompt with its own instruction, not be
    /// treated as a cleanup-only model.
    #[test]
    fn non_polish_with_qwen_uses_its_own_instruction() {
        let pe = TransformStore::with_built_ins()
            .get("builtin-prompt-engineer")
            .unwrap()
            .clone();
        let rec = QwenRecorder::default();
        let input = "make a prompt that summarizes my meeting notes into action items";
        let result = run_transform_blocking(&rec, &pe, input, &PromptContext::default(), &mut None);

        let prompt = rec
            .plain
            .lock()
            .unwrap()
            .clone()
            .expect("the generic path must call generate");
        assert!(
            rec.stream.lock().unwrap().0.is_none(),
            "a non-Polish preset must not use the control-line path"
        );
        assert!(
            prompt.contains("summarizes my meeting notes"),
            "the preset's own instruction has to reach the model"
        );
        assert!(
            !matches!(
                result.metrics.skip_reason,
                Some(SkipReason::ModelNotCapable { .. })
            ),
            "the 2B can follow instructions; only the cleanup cards cannot"
        );
    }

    /// A plausible rewrite of the input in `streaming_tokens_…`, streamed one
    /// word at a time so the ordering assertion still means something.
    const STREAMED: &[&str] = &["Hey", "John", "could", "you", "send", "the", "proposal"];

    struct StreamingMock;
    impl crate::llm::InferenceProvider for StreamingMock {
        fn model_id(&self) -> &str {
            "mock"
        }
        fn model_name(&self) -> &str {
            "mock"
        }
        fn generate(
            &self,
            _prompt: &str,
            _params: crate::llm::GenerationParams,
        ) -> Result<String, String> {
            Ok("Hello".into())
        }
        fn generate_stream(
            &self,
            _prompt: &str,
            _params: crate::llm::GenerationParams,
            on_token: &mut dyn FnMut(&str),
        ) -> Result<String, String> {
            // A plausible rewrite of the input, streamed one word per token.
            //
            // This used to emit a bare "Hello" for any prompt. The validator's
            // `OffTopic` check (2026-09-28) correctly rejects an output sharing
            // no content word with a 7-word input, so the test started failing.
            // The test was what was wrong: it asserted the validator must
            // *accept* unrelated text, which made a nonsense mock the
            // specification. A mock has to be a plausible transform, or it
            // tests nothing but the mock.
            for (i, piece) in STREAMED.iter().enumerate() {
                if i > 0 {
                    on_token(" ");
                }
                on_token(piece);
            }
            Ok(STREAMED.join(" "))
        }
    }

    #[test]
    fn streaming_tokens_are_forwarded_in_order() {
        let input = "hey john can you send the proposal";
        let mut seen: Vec<String> = Vec::new();
        let mut push_token = |tok: &str| seen.push(tok.to_string());
        let mut sink: Option<&mut dyn FnMut(&str)> = Some(&mut push_token);
        let result = run_transform_blocking(
            &StreamingMock,
            &polish(),
            input,
            &PromptContext::default(),
            &mut sink,
        );
        // One word per token, with a space before every word but the first, so
        // the sink sees them interleaved and the concatenation reads as a
        // sentence. A two-token mock cannot show ordering is preserved.
        assert_eq!(
            seen.iter().filter(|t| *t == " ").count(),
            STREAMED.len() - 1,
            "one space before every word but the first: {seen:?}"
        );
        assert_eq!(
            seen.iter().position(|t| t == " "),
            Some(1),
            "the space must arrive right after the first word: {seen:?}"
        );
        assert!(
            result.transformed,
            "validator must accept a genuine streamed rewrite, got {:?} ({:?})",
            result.text, result.metrics.skip_reason
        );
        assert_eq!(
            result.text,
            STREAMED.join(" "),
            "full text must be the concatenated stream"
        );
    }

    #[test]
    fn long_input_is_split_and_rejoined() {
        // A transcript far over MAX_CHUNK_WORDS must be split into multiple
        // chunks and re-joined without losing or reordering content. The mock
        // returns "Hello" for every chunk, which the validator rejects against
        // a 500-word input (it is not a valid transform of it), so each chunk
        // falls back to its own raw text. The split/rejoin must therefore
        // reassemble the original words exactly.
        let words: Vec<String> = (0..1200).map(|i| format!("w{i}")).collect();
        let input = words.join(" ");
        let result = run_transform_blocking(
            &StreamingMock,
            &polish(),
            &input,
            &PromptContext::default(),
            &mut None,
        );
        // 1200 words at 500/chunk => 3 chunks.
        let chunks = super::super::splitter::split_for_polish(&input);
        assert_eq!(chunks.len(), 3, "1200 words must split into 3 chunks");
        // Every word survives, in order (chunks re-joined by single spaces).
        let out_words: Vec<&str> = result.text.split_whitespace().collect();
        assert_eq!(out_words.len(), 1200, "no word may be lost");
        assert_eq!(out_words.first().copied(), Some("w0"));
        assert_eq!(out_words.last().copied(), Some("w1199"));
        for (i, w) in out_words.iter().enumerate() {
            assert_eq!(*w, words[i].as_str(), "word at {i} reordered/lost");
        }
    }

    /// A mock that re-states each chunk verbatim and then appends a short
    /// "polished" tail — the partial-echo shape that used to be concatenated on
    /// the re-join and duplicated the section (BUG-005).
    struct PartialEchoMock;
    impl crate::llm::InferenceProvider for PartialEchoMock {
        fn model_id(&self) -> &str {
            "mock"
        }
        fn model_name(&self) -> &str {
            "mock"
        }
        fn generate(
            &self,
            _prompt: &str,
            _params: crate::llm::GenerationParams,
        ) -> Result<String, String> {
            unimplemented!("PartialEchoMock streams only")
        }
        fn generate_stream(
            &self,
            prompt: &str,
            _params: crate::llm::GenerationParams,
            on_token: &mut dyn FnMut(&str),
        ) -> Result<String, String> {
            // The prompt embeds the chunk between <<< and >>> markers.
            let chunk = prompt
                .split("<<<")
                .nth(1)
                .unwrap_or("")
                .split(">>>")
                .next()
                .unwrap_or("")
                .to_string();
            let out = format!("{chunk} and a little extra polish");
            on_token(&out);
            Ok(out)
        }
    }

    #[test]
    fn partial_echo_chunk_is_not_rejoined_as_duplicate() {
        // >500 words forces the split path: 600 distinct words => 2 chunks.
        let words: Vec<String> = (0..600).map(|i| format!("w{i}")).collect();
        let input = words.join(" ");
        let result = run_transform_blocking(
            &PartialEchoMock,
            &polish(),
            &input,
            &PromptContext::default(),
            &mut None,
        );
        // The guard must discard the echoed "cleaned" tail of every chunk and
        // re-join the raw chunks, so the output is the input verbatim.
        assert_eq!(
            result.text, input,
            "partial echo must fall back to input, not concatenate"
        );
        let out_words: Vec<&str> = result.text.split_whitespace().collect();
        assert_eq!(out_words.len(), 600, "no word may be duplicated or lost");
        for (i, w) in out_words.iter().enumerate() {
            assert_eq!(*w, words[i].as_str(), "word at {i} duplicated/reordered");
        }
    }

    #[test]
    fn partial_echo_guard_does_not_fire_on_clean_transform() {
        // Same input, but the model returns a real rewrite (shorter than the
        // input, no overlap): the guard must not kick in and the transform
        // must be used.
        let words: Vec<String> = (0..600).map(|i| format!("w{i}")).collect();
        let input = words.join(" ");
        let result = run_transform_blocking(
            &StreamingMock,
            &polish(),
            &input,
            &PromptContext::default(),
            &mut None,
        );
        // StreamingMock returns a short rewrite every chunk; the validator
        // rejects it against a 500-word chunk (OffTopic/Truncated), so each
        // chunk falls back to its own raw text and the re-join is exact.
        let out_words: Vec<&str> = result.text.split_whitespace().collect();
        assert_eq!(out_words.len(), 600);
        assert_eq!(out_words.first().copied(), Some("w0"));
        assert_eq!(out_words.last().copied(), Some("w599"));
    }

    #[test]
    fn clean_output_is_used() {
        let input = "hey john can you send the proposal";
        let result = run_transform_blocking(
            &scripted(Some("Hi John, can you send the proposal?")),
            &polish(),
            input,
            &PromptContext::default(),
            &mut None,
        );
        assert!(result.transformed);
        assert_eq!(result.text, "Hi John, can you send the proposal?");
    }

    #[test]
    fn inference_error_falls_back_to_input() {
        let input = "my text here today";
        let result = run_transform_blocking(
            &scripted(None),
            &polish(),
            input,
            &PromptContext::default(),
            &mut None,
        );
        assert!(!result.transformed);
        assert_eq!(result.text, input);
        assert!(result.metrics.fell_back);
    }

    #[test]
    fn rejected_output_falls_back_to_input() {
        let input = "send the report to finance";
        let result = run_transform_blocking(
            &scripted(Some(
                "Here is the polished version: Send the report to finance.",
            )),
            &polish(),
            input,
            &PromptContext::default(),
            &mut None,
        );
        assert!(!result.transformed);
        assert_eq!(result.text, input);
    }

    #[test]
    fn inference_error_sets_skip_reason() {
        let input = "my text here today";
        let result = run_transform_blocking(
            &scripted(None),
            &polish(),
            input,
            &PromptContext::default(),
            &mut None,
        );
        assert!(!result.transformed);
        assert!(result.metrics.fell_back);
        match &result.metrics.skip_reason {
            Some(SkipReason::InferenceError { detail }) => {
                assert!(detail.contains("model crashed"), "got: {detail}");
            }
            other => panic!("expected InferenceError, got: {other:?}"),
        }
    }

    #[test]
    fn validation_rejected_sets_skip_reason() {
        let input = "send the report to finance";
        let result = run_transform_blocking(
            &scripted(Some(
                "Here is the polished version: Send the report to finance.",
            )),
            &polish(),
            input,
            &PromptContext::default(),
            &mut None,
        );
        assert!(!result.transformed);
        match &result.metrics.skip_reason {
            Some(SkipReason::ValidationRejected { kind }) => {
                assert!(kind.contains("preamble"), "got: {kind}");
            }
            other => panic!("expected ValidationRejected, got: {other:?}"),
        }
    }

    /// A provider that records every generation call, so tests can prove a
    /// bypass happened *before any request* (F-72).
    struct CallCounting(std::sync::atomic::AtomicUsize, std::sync::Mutex<String>);
    impl crate::llm::InferenceProvider for CallCounting {
        fn model_id(&self) -> &str {
            "mock"
        }
        fn model_name(&self) -> &str {
            "mock"
        }
        fn generate(
            &self,
            prompt: &str,
            _params: crate::llm::GenerationParams,
        ) -> Result<String, String> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            *self.1.lock().unwrap() = prompt.to_string();
            Ok(prompt
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" "))
        }
    }

    /// F-72: a 1 to 3 word take on the generic path bypasses the model
    /// before any request, and the bypass is silent (F-13).
    #[test]
    fn too_short_generic_path_makes_no_model_request() {
        for input in ["hello", "turn on the", "send it now"] {
            let rec = CallCounting(
                std::sync::atomic::AtomicUsize::new(0),
                std::sync::Mutex::new(String::new()),
            );
            let result = run_transform_blocking(
                &rec,
                &polish(),
                input,
                &PromptContext::default(),
                &mut None,
            );
            assert_eq!(
                rec.0.load(std::sync::atomic::Ordering::SeqCst),
                0,
                "a 1 to 3 word take must not reach the model: {input}"
            );
            assert!(!result.transformed);
            assert_eq!(result.text, input);
            assert!(matches!(
                result.metrics.skip_reason,
                Some(SkipReason::TooShort)
            ));
        }
    }

    /// F-71: an empty answer is a valid "nothing to clean" when every token
    /// of the input is a non-lexical filler: the take polishes to empty
    /// without any failure.
    #[test]
    fn filler_only_input_with_empty_answer_is_a_success() {
        let result = run_transform_blocking(
            &scripted(Some("")),
            &polish(),
            "um um um um",
            &PromptContext::default(),
            &mut None,
        );
        assert!(result.transformed, "a valid empty answer is a success");
        assert!(result.text.is_empty(), "the take polishes to empty");
        assert!(!result.metrics.fell_back);
        assert!(result.metrics.failure.is_none());
    }

    /// F-71: the same empty answer is still a failure when the input carries
    /// real words.
    #[test]
    fn lexical_input_with_empty_answer_is_a_failure() {
        let result = run_transform_blocking(
            &scripted(Some("")),
            &polish(),
            "hello there friend now",
            &PromptContext::default(),
            &mut None,
        );
        assert!(!result.transformed);
        assert!(result.metrics.fell_back);
        assert!(!result.text.is_empty());
        assert!(matches!(
            result.metrics.skip_reason,
            Some(SkipReason::ValidationRejected { .. })
        ));
    }

    #[test]
    fn clean_output_has_no_skip_reason() {
        let input = "hey john can you send the proposal";
        let result = run_transform_blocking(
            &scripted(Some("Hi John, can you send the proposal?")),
            &polish(),
            input,
            &PromptContext::default(),
            &mut None,
        );
        assert!(result.transformed);
        assert!(result.metrics.skip_reason.is_none());
    }

    #[test]
    fn placeholder_survival_is_enforced() {
        let input = "send to {{AUTOTEXT_0}} ok";
        let result = run_transform_blocking(
            &scripted(Some("Send it to the address ok")),
            &polish(),
            input,
            &PromptContext::default(),
            &mut None,
        );
        assert!(!result.transformed, "dropped placeholder must fall back");
        assert_eq!(result.text, input);
    }

    // --- deterministic spoken-list formatting ---------------------------

    #[test]
    fn ordinal_enumeration_becomes_bullets() {
        assert_eq!(
            format_spoken_lists("first buy the tickets second book the hotel third pack the bags"),
            "- Buy the tickets.\n- Book the hotel.\n- Pack the bags."
        );
    }

    #[test]
    fn ordinal_enumeration_keeps_lead_in() {
        assert_eq!(
            format_spoken_lists(
                "there are three jobs before we leave first call the supplier second restock the shelves third lock the back door"
            ),
            "There are three jobs before we leave:\n- Call the supplier.\n- Restock the shelves.\n- Lock the back door."
        );
    }

    #[test]
    fn website_spoken_list_example_formats() {
        assert_eq!(
            format_spoken_lists("first the installer, then the migration, finally the docs"),
            "- The installer.\n- The migration.\n- The docs."
        );
    }

    #[test]
    fn bare_ordinals_become_bullets() {
        assert_eq!(
            format_spoken_lists("first second third"),
            "- First.\n- Second.\n- Third."
        );
        assert_eq!(
            format_spoken_lists("First, second, third."),
            "- First.\n- Second.\n- Third."
        );
    }

    #[test]
    fn model_ordinal_prose_converted() {
        assert_eq!(
            format_spoken_lists(
                "First, buy the tickets. Second, book the hotel. Third, pack the bags."
            ),
            "- Buy the tickets.\n- Book the hotel.\n- Pack the bags."
        );
    }

    #[test]
    fn first_of_all_idiom_handled() {
        assert_eq!(
            format_spoken_lists("first of all buy milk second call mom third walk the dog"),
            "- Buy milk.\n- Call mom.\n- Walk the dog."
        );
    }

    #[test]
    fn ordinal_prose_untouched() {
        for input in [
            "I will review the PR first then merge it",
            "I came first then second then third in line",
            "First National Bank opened a branch downtown",
            "we should first discuss the budget carefully before committing",
            "bring milk eggs bread and butter for the party tonight",
            "first buy milk second call mom",
        ] {
            assert_eq!(format_spoken_lists(input), input, "{input}");
        }
    }

    #[test]
    fn ew_style_announced_openers_format() {
        assert_eq!(
            format_spoken_lists("The steps are: warm up, stretch, cool down"),
            "The steps are:\n- Warm up.\n- Stretch.\n- Cool down."
        );
    }

    #[test]
    fn dangling_conjunctions_stripped_from_segments() {
        assert_eq!(
            format_spoken_lists("first review the pr and then merge it and then deploy everything"),
            "- Review the pr.\n- Merge it.\n- Deploy everything."
        );
    }

    #[test]
    fn announced_grocery_list_with_commas_formats() {
        assert_eq!(
            format_spoken_lists(
                "Bring the following from the grocery market: apple, grapes, banana and onion"
            ),
            "Bring the following from the grocery market:\n- Apple.\n- Grapes.\n- Banana.\n- Onion."
        );
    }

    #[test]
    fn announced_grocery_list_without_commas_formats() {
        assert_eq!(
            format_spoken_lists(
                "Bring the following from the grocery market: apple grapes banana onion"
            ),
            "Bring the following from the grocery market:\n- Apple.\n- Grapes.\n- Banana.\n- Onion."
        );
    }

    #[test]
    fn model_inline_hyphen_run_explodes_to_lines() {
        // The exact shape a live local fine-tune produced for a dictation
        // (dictation.json 2026-09-23 12:45): spoken ordinals consumed, "- "
        // markers crammed onto one line. the reference engine's judge scores this
        // major_fail ("merges several items onto one line") but their model
        // route has no deterministic repair; ours does.
        assert_eq!(
            format_spoken_lists(
                "Write an email to George asking for three things: - the report - what happened to the test - any updates on the expo"
            ),
            "Write an email to George asking for three things:\n\
             - The report.\n\
             - What happened to the test.\n\
             - Any updates on the expo."
        );
    }

    #[test]
    fn announced_lead_in_with_spoken_ordinals_formats() {
        // Same dictation with the ordinals still present (raw/fallback
        // path): the lead-in keeps its colon, ordinals become one item per
        // line, matching the reference engine's rule 11 worked example.
        assert_eq!(
            format_spoken_lists(
                "Write an email to George asking for three things: first the report second what happened to the test third any updates on the expo"
            ),
            "Write an email to George asking for three things:\n\
             - The report.\n\
             - What happened to the test.\n\
             - Any updates on the expo."
        );
    }

    #[test]
    fn hyphen_run_not_opening_the_tail_stays_prose() {
        let input = "The steps are: warm up - then stretch - then cool down";
        assert_eq!(format_spoken_lists(input), input);
    }

    #[test]
    fn model_marker_run_after_period_lead_in_repairs() {
        // Live dictation (2026-09-23): the polish model ended the lead-in
        // with a period instead of a colon and left every marker on one line.
        // The lead-in's period is normalized to a colon per the reference
        // engine's L1 rule.
        assert_eq!(
            format_spoken_lists(
                "Hello, there are three tasks that you need to do. - get the groceries - call the doctor - fill the petrol"
            ),
            "Hello, there are three tasks that you need to do:\n\
             - Get the groceries.\n\
             - Call the doctor.\n\
             - Fill the petrol."
        );
    }

    #[test]
    fn marker_run_without_lead_in_terminal_punctuation_stays_prose() {
        let input = "It was a - quick fix - or so - we thought in the end";
        assert_eq!(format_spoken_lists(input), input);
    }

    #[test]
    fn two_marker_run_stays_untouched() {
        let input = "Tasks for today: - get the groceries - call the doctor";
        assert_eq!(format_spoken_lists(input), input);
    }

    #[test]
    fn announced_list_with_sentences_untouched() {
        let input = "As follows: John will lead the meeting, Sarah will write minutes and Bob will book the big room today";
        assert_eq!(format_spoken_lists(input), input);
    }

    #[test]
    fn colon_without_opener_untouched() {
        let input =
            "Meeting notes: John will lead, Sarah will write the minutes, Bob will take attendance";
        assert_eq!(format_spoken_lists(input), input);
    }

    #[test]
    fn announced_two_items_untouched() {
        let input = "As follows: milk and eggs";
        assert_eq!(format_spoken_lists(input), input);
    }

    #[test]
    fn already_bulleted_text_is_idempotent() {
        let list = "- Buy the tickets.\n- Book the hotel.\n- Pack the bags.";
        assert_eq!(format_spoken_lists(list), list);
        let announced = "Bring the following:\n- Apple\n- Grapes\n- Banana";
        assert_eq!(format_spoken_lists(announced), announced);
    }

    #[test]
    fn placeholders_survive_list_formatting() {
        let input = "first reply to {{AUTOTEXT_0}} second close the ticket third update the doc";
        let out = format_spoken_lists(input);
        assert!(out.contains("{{AUTOTEXT_0}}"), "placeholder lost: {out}");
        assert!(out.starts_with("- Reply to {{AUTOTEXT_0}}."));
    }

    #[test]
    fn george_groceries_spoken_list_formats() {
        assert_eq!(
            format_spoken_lists(
                "Hey George, bring the groceries. In this, you need to bring three items: first, carrot; second, apple; third, mangoes."
            ),
            "Hey George, bring the groceries. In this, you need to bring three items:\n- Carrot.\n- Apple.\n- Mangoes."
        );
    }

    #[test]
    fn george_groceries_model_prose_is_repaired() {
        assert_eq!(
            format_spoken_lists(
                "Hey George, bring the groceries. You need to bring three items: first carrot, second apple and third mangoes."
            ),
            "Hey George, bring the groceries. You need to bring three items:\n- Carrot.\n- Apple.\n- Mangoes."
        );
    }

    #[test]
    fn polish_output_gets_spoken_list_formatting() {
        let result = run_transform_blocking(
            &scripted(Some(
                "First, buy the tickets. Second, book the hotel. Third, pack the bags.",
            )),
            &polish(),
            "first buy the tickets second book the hotel third pack the bags",
            &PromptContext::default(),
            &mut None,
        );
        assert!(result.transformed);
        assert_eq!(
            result.text,
            "- Buy the tickets.\n- Book the hotel.\n- Pack the bags."
        );
    }

    #[test]
    fn fallback_still_gets_list_formatting() {
        // Deterministic stage, not a model transform: `transformed` stays
        // false while the text still renders as points.
        let input = "first buy the tickets second book the hotel third pack the bags";
        let result = run_transform_blocking(
            &scripted(None),
            &polish(),
            input,
            &PromptContext::default(),
            &mut None,
        );
        assert!(!result.transformed);
        assert_eq!(
            result.text,
            "- Buy the tickets.\n- Book the hotel.\n- Pack the bags."
        );
    }

    #[test]
    fn rewriter_output_not_list_reformatted() {
        let rewriter = TransformStore::with_built_ins()
            .get("builtin-rewriter")
            .unwrap()
            .clone();
        let out = "First, buy the tickets. Second, book the hotel. Third, pack the bags.";
        let result = run_transform_blocking(
            &scripted(Some(out)),
            &rewriter,
            "first buy the tickets second book the hotel third pack the bags",
            &PromptContext::default(),
            &mut None,
        );
        assert_eq!(
            result.text, out,
            "only polish transforms get list formatting"
        );
    }

    /// The output the real polish model produced for the reported sentence,
    /// captured from a live `llama-server` on 2026-09-28.
    ///
    /// Pinned verbatim, lower-case bullets and all, because that is what the
    /// model really returns. The structure is what the report was about.
    const MODEL_OUTPUT: &str = "Hi George, I want you to bring three things from the market.\n\
                              - apple\n- jala\n- mango";

    /// The exact sentences a user reported not becoming a list, and not being
    /// polished at all.
    ///
    /// Acceptance tests for "even after selecting the polish model it is
    /// still not detecting value and it is not polishing". The polish gate
    /// decides `needs_cleanup` for both, measured here rather than assumed, so
    /// the dictation *reaches* the transform stage. What the transform does
    /// with the text there is what these pin.
    mod reported {
        use super::*;

        /// Always errors, standing in for a model that is not loaded.
        struct Dead;

        impl crate::llm::InferenceProvider for Dead {
            fn model_id(&self) -> &str {
                "dead"
            }
            fn model_name(&self) -> &str {
                "Dead"
            }
            fn is_local(&self) -> bool {
                true
            }
            fn generate(
                &self,
                _prompt: &str,
                _params: crate::llm::GenerationParams,
            ) -> Result<String, String> {
                Err("no model".into())
            }
        }

        /// As transcribed, with the punctuation ASR produced.
        ///
        /// The lead-in keeps its full stop, not a colon: the speaker said a
        /// sentence and then a list. A colon is only right when the speaker
        /// announced the list as a list. Measured, not assumed.
        #[test]
        fn the_reported_sentence_becomes_a_list() {
            let input = "Hi George, I want you to bring three things from the market. \
                        First apple. Second jala. Third mango.";
            assert_eq!(
                format_spoken_lists(input),
                "Hi George, I want you to bring three things from the market.\n\
                 - Apple.\n- Jala.\n- Mango."
            );
        }

        /// The same sentence as ASR often hands it over: no punctuation.
        ///
        /// Here the lead-in gets a colon, because with no sentence-final
        /// punctuation there is no way to know the speaker stopped there, and a
        /// list under a colon is the readable choice. The same decision the
        /// existing `...: first x, second y` tests already encode.
        #[test]
        fn the_reported_sentence_without_punctuation_becomes_a_list() {
            let input = "hi george i want you to bring three things from the market \
                        first apple second jala third mango";
            assert_eq!(
                format_spoken_lists(input),
                "Hi george i want you to bring three things from the market:\n\
                 - Apple.\n- Jala.\n- Mango."
            );
        }

        /// The live model output, through the deterministic pass.
        ///
        /// This is the end-to-end answer to the report, and it is pinned
        /// **verbatim including the parts that are not ideal**: the bullets
        /// come out lower-case and unpunctuated. `format_spoken_lists` only
        /// rewrites *spoken* markers ("first x, second y"), so text the model
        /// already formatted as a list is left exactly as it is. That is
        /// deliberate, not an oversight: the deterministic pass is not in the
        /// business of rewriting a model's punctuation, and inventing a rule
        /// here would be a style decision nobody asked for.
        ///
        /// The structure is right, which is what the user asked for. Whether
        /// Teletype should also capitalise and punctuate a model's bullets is
        /// an open question worth raising with the user rather than deciding
        /// here.
        #[test]
        fn the_reported_sentence_end_to_end_through_the_real_model_output() {
            assert_eq!(
                format_spoken_lists(MODEL_OUTPUT),
                MODEL_OUTPUT,
                "an already-bulleted model output is passed through unchanged"
            );
            // The part that matters for the report: it is a list.
            assert_eq!(
                MODEL_OUTPUT.lines().filter(|l| l.starts_with("- ")).count(),
                3
            );
            assert!(MODEL_OUTPUT
                .lines()
                .next()
                .unwrap()
                .starts_with("Hi George"));
        }

        /// Through the whole transform path, with a model that cannot run, so
        /// the deterministic stage has to carry it on its own.
        #[test]
        fn the_list_survives_a_dead_model() {
            let input = "Hi George, I want you to bring three things from the market. \
                        First apple. Second jala. Third mango.";
            let result = run_transform_blocking(
                &Dead,
                &polish(),
                input,
                &PromptContext::default(),
                &mut None,
            );
            assert!(
                result.text.contains("- Apple."),
                "no bullet in {:?}",
                result.text
            );
            assert!(
                !result.transformed,
                "a dead model must not claim it transformed"
            );
        }

        /// The gate has to let these through, or the transform never runs and
        /// the user is told the text was "already clean".
        #[test]
        fn the_gate_does_not_call_the_reported_sentence_clean() {
            for input in [
                "Hi George, I want you to bring three things from the market. \
                 First apple. Second jala. Third mango.",
                "hi george i want you to bring three things from the market \
                 first apple second jala third mango",
            ] {
                let d = crate::transforms::gate::should_polish(input, "en", 8);
                assert!(
                    d.should_polish,
                    "gate skipped the reported sentence ({}) for {:?}",
                    d.reason, input
                );
            }
        }

        // ---- T3a: profile contract on the model path ----

        struct CountingProvider {
            calls: std::sync::atomic::AtomicUsize,
        }
        impl crate::llm::InferenceProvider for CountingProvider {
            fn model_id(&self) -> &str {
                "mock"
            }
            fn model_name(&self) -> &str {
                "mock"
            }
            fn generate(
                &self,
                _prompt: &str,
                _params: crate::llm::GenerationParams,
            ) -> Result<String, String> {
                self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok("The meeting is at three in the afternoon.".into())
            }
        }

        #[test]
        fn off_profile_bypasses_inference_and_leaves_text_byte_identical() {
            use crate::profile::PolishProfile;
            let provider = CountingProvider {
                calls: std::sync::atomic::AtomicUsize::new(0),
            };
            let ctx = PromptContext {
                user_override: crate::profile::encode_instruction(PolishProfile::Off, None),
                ..Default::default()
            };
            let input = "the meeting is at three in the afternoon";
            let result = run_transform_blocking(&provider, &polish(), input, &ctx, &mut None);
            assert_eq!(provider.calls.load(std::sync::atomic::Ordering::SeqCst), 0);
            assert_eq!(result.text, input, "Off must not change a single byte");
            assert!(!result.transformed);
        }

        struct PromptRecorder(std::sync::Mutex<Option<String>>);
        impl crate::llm::InferenceProvider for PromptRecorder {
            fn model_id(&self) -> &str {
                "mock"
            }
            fn model_name(&self) -> &str {
                "mock"
            }
            fn generate(
                &self,
                prompt: &str,
                _params: crate::llm::GenerationParams,
            ) -> Result<String, String> {
                *self.0.lock().unwrap() = Some(prompt.to_string());
                Ok("The meeting is at three in the afternoon.".into())
            }
        }

        #[test]
        fn profile_line_reaches_an_instruction_capable_model_only() {
            use crate::profile::PolishProfile;
            let recorder = PromptRecorder(std::sync::Mutex::new(None));
            let ctx = PromptContext {
                user_override: crate::profile::encode_instruction(PolishProfile::Structured, None),
                language: "en".into(),
                ..Default::default()
            };
            let input = "the meeting is at three in the afternoon and we should prepare";
            let _ = run_transform_blocking(&recorder, &polish(), input, &ctx, &mut None);
            let prompt = recorder.0.lock().unwrap().clone().unwrap_or_default();
            assert!(
                prompt.contains(PolishProfile::Structured.instruction_line().unwrap()),
                "the structured profile line must reach the generic prompt"
            );
            assert!(
                !prompt.contains("[polish-profile:"),
                "the marker must be stripped"
            );

            // The same profile on a cleanup-only card model never sees the
            // line: its fixed prompt is a contract with the model card.
            let speako = SpeakoRecorder(std::sync::Mutex::new((None, None)));
            let _ = run_transform_blocking(&speako, &polish(), input, &ctx, &mut None);
            let (_, user) = speako.0.lock().unwrap().clone();
            let user = user.unwrap_or_default();
            assert!(!user.contains("[Profile:"), "card model got a profile line");
            assert!(
                !user.contains("[polish-profile:"),
                "card model got the marker"
            );
        }

        #[test]
        fn cleanup_only_fallback_reason_names_the_model_limitation() {
            use crate::profile::{decide_profile, PolishProfile};
            let decision = decide_profile(PolishProfile::Structured, "s1-mini", 40);
            assert_eq!(decision.effective, PolishProfile::Clean);
            assert!(decision.reason.contains("s1-mini"));
            assert!(decision.reason.contains("can only fix errors"));
            assert_eq!(decision.budget_percent, 15);
        }
    }
}
