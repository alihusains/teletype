//! Chunked polish: splitting, re-joining, and per-chunk validation with the
//! real guard. Every input here is synthetic, shaped like a long dictation
//! (45 to 170 words, sentence-cased ASR output).

use super::*;
use crate::llm::{GenerationParams, InferenceProvider};
use crate::transforms::guard::{collect_protected, restore_or_reject, GuardResult};
use crate::transforms::prompt::PromptContext;
use crate::transforms::TransformDefinition;

const SENTENCES: &[&str] = &[
    "So I looked at the deploy logs this morning and the build passed.",
    "The staging server is still slow when we load the dashboard page.",
    "I think the cache is not warming up after the restart finishes.",
    "Can you check with Priya whether the new config went out on Tuesday.",
    "We need the fix before the 3 pm review with the platform team.",
    "Also the error rate went up to 12 percent after the last release.",
    "I do not want to roll back unless the numbers get worse tonight.",
    "Let me know what you find and I will update the ticket after lunch.",
    "The mobile app looks fine so this seems to be only the web client.",
    "Please keep Marcus in the loop because he owns the load balancer.",
    "If the cache theory is wrong we should profile the database calls next.",
    "I will be in meetings until 2 so message me rather than calling.",
    "The release notes also need a line about the new export button.",
    "Nobody has reported problems with login so I would leave that alone.",
    "Thanks for picking this up so quickly, it really helps the team today.",
];

/// A synthetic take of `n` sentences from [`SENTENCES`], cycling.
fn take(n: usize) -> String {
    (0..n)
        .map(|i| SENTENCES[i % SENTENCES.len()])
        .collect::<Vec<_>>()
        .join(" ")
}

fn words(s: &str) -> Vec<&str> {
    s.split_whitespace().collect()
}

// ── splitting ───────────────────────────────────────────────────────────

#[test]
fn short_take_is_one_chunk_on_every_path() {
    let t = take(4);
    assert!(t.split_whitespace().count() <= CHUNK_TRIGGER_WORDS);
    assert_eq!(plan(&t, true).len(), 1);
    assert_eq!(plan(&t, false).len(), 1);
    assert_eq!(plan(&t, true)[0].text, t);
}

#[test]
fn long_take_splits_only_for_small_local_polish() {
    let t = take(12);
    assert!(plan(&t, true).len() > 1);
    assert_eq!(
        plan(&t, false).len(),
        1,
        "cloud and other paths keep one pass"
    );
}

#[test]
fn chunks_respect_the_ceiling_end_on_sentences_and_lose_nothing() {
    for n in [6, 9, 12, 15, 25] {
        let t = take(n);
        let chunks = split_sentence_chunks(&t, CHUNK_MAX_WORDS);
        for c in &chunks {
            let w = c.text.split_whitespace().count();
            assert!(
                w <= CHUNK_MAX_WORDS + CHUNK_MIN_WORDS / 2,
                "{n}: chunk of {w}"
            );
            assert!(
                ends_sentence(words(&c.text).last().unwrap()),
                "{n}: mid-sentence cut"
            );
        }
        let rejoined: Vec<&str> = chunks.iter().flat_map(|c| words(&c.text)).collect();
        assert_eq!(rejoined, words(&t), "{n}: words lost or reordered");
    }
}

#[test]
fn chunks_are_balanced_not_a_full_chunk_and_a_stub() {
    // 13 words per sentence, 7 sentences: 91 words -> two chunks of about 45.
    let t = take(7);
    let sizes: Vec<usize> = split_sentence_chunks(&t, CHUNK_MAX_WORDS)
        .iter()
        .map(|c| c.text.split_whitespace().count())
        .collect();
    assert_eq!(sizes.len(), 2, "{sizes:?}");
    assert!(sizes.iter().all(|&s| s >= CHUNK_MIN_WORDS), "{sizes:?}");
}

#[test]
fn run_on_speech_splits_at_a_clause_then_at_the_ceiling() {
    // 130 words, no terminal punctuation, a comma every 10 words.
    let t: String = (0..130)
        .map(|i| {
            if i % 10 == 9 {
                format!("w{i},")
            } else {
                format!("w{i}")
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let chunks = split_sentence_chunks(&t, CHUNK_MAX_WORDS);
    assert!(chunks.len() >= 3);
    for c in &chunks[..chunks.len() - 1] {
        assert!(c.text.split_whitespace().count() <= CHUNK_MAX_WORDS);
        assert!(c.text.ends_with(','), "should cut after a clause");
    }
    let rejoined: Vec<&str> = chunks.iter().flat_map(|c| words(&c.text)).collect();
    assert_eq!(rejoined, words(&t));
}

#[test]
fn placeholder_stays_whole() {
    let t = format!("{} {{{{AUTOTEXT_0}}}} {}", take(5), take(5));
    let chunks = split_sentence_chunks(&t, CHUNK_MAX_WORDS);
    let with: Vec<&Chunk> = chunks
        .iter()
        .filter(|c| c.text.contains("{{AUTOTEXT_0}}"))
        .collect();
    assert_eq!(with.len(), 1);
}

#[test]
fn a_line_break_in_the_speech_survives_the_round_trip() {
    let t = format!("{}\n\n{}", take(5), take(5));
    let chunks = split_sentence_chunks(&t, CHUNK_MAX_WORDS);
    let parts: Vec<(String, Sep)> = chunks
        .iter()
        .map(|c| (c.text.clone(), c.sep_after))
        .collect();
    assert_eq!(join(&parts), t);
}

#[test]
fn join_uses_a_space_inside_prose() {
    let parts = vec![
        ("First part.".to_string(), Sep::Space),
        ("Second part.".to_string(), Sep::Space),
    ];
    assert_eq!(join(&parts), "First part. Second part.");
}

#[test]
fn join_keeps_a_list_that_straddles_a_chunk_boundary() {
    let parts = vec![
        (
            "Here is the plan:\n- Buy the tickets.".to_string(),
            Sep::Space,
        ),
        ("- Book the hotel.".to_string(), Sep::Space),
    ];
    assert_eq!(
        join(&parts),
        "Here is the plan:\n- Buy the tickets.\n- Book the hotel."
    );
}

// ── per-chunk validation with the real guard ────────────────────────────

/// A local 2B stand-in: reads the transcript out of the user message and
/// answers with `edit(transcript)`.
struct Local2b<F: Fn(&str) -> String + Send + Sync> {
    edit: F,
    calls: std::sync::Mutex<usize>,
}

impl<F: Fn(&str) -> String + Send + Sync> InferenceProvider for Local2b<F> {
    fn model_id(&self) -> &str {
        "qwen3.5-2b"
    }
    fn model_name(&self) -> &str {
        "Qwen3.5 2B (test)"
    }
    fn is_local(&self) -> bool {
        true
    }
    fn generate(&self, _prompt: &str, _params: GenerationParams) -> Result<String, String> {
        Err("system-prompt path only".into())
    }
    fn generate_with_system_stream(
        &self,
        _system: &str,
        user: &str,
        _params: GenerationParams,
        on_token: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        *self.calls.lock().unwrap() += 1;
        let transcript = user.split_once('\n').map_or(user, |(_, t)| t);
        let out = (self.edit)(transcript);
        on_token(&out);
        Ok(out)
    }
}

fn polish() -> TransformDefinition {
    crate::transforms::TransformStore::with_built_ins()
        .get("builtin-polish")
        .cloned()
        .expect("built-in polish")
}

fn pipeline_guard(input: &str, polished: &str) -> Result<String, String> {
    let spans = collect_protected(input, &[], &[]);
    match restore_or_reject(input, polished, &spans) {
        GuardResult::Accept(t) => Ok(t),
        GuardResult::Reject { reason } => Err(reason),
    }
}

fn run(
    provider: &dyn InferenceProvider,
    input: &str,
) -> crate::transforms::engine::TransformResult {
    crate::transforms::engine::run_transform_guarded(
        provider,
        &polish(),
        input,
        &PromptContext::default(),
        &mut None,
        Some(&pipeline_guard),
    )
}

/// A faithful light edit: "So " and "Also " openers dropped.
fn light_edit(t: &str) -> String {
    t.replace("So I looked", "I looked")
        .replace("Also the error", "The error")
}

#[test]
fn every_chunk_is_polished_on_a_clean_long_take() {
    let input = take(12);
    let model = Local2b {
        edit: light_edit,
        calls: Default::default(),
    };
    let r = run(&model, &input);
    assert!(r.transformed);
    assert!(
        *model.calls.lock().unwrap() >= 2,
        "a long take must be chunked"
    );
    assert!(!r.text.contains("So I looked"));
    assert!(!r.text.contains("Also the error"));
    assert_eq!(r.metrics.skip_reason, None);
}

/// Shared body of the negative set: the model corrupts exactly one sentence
/// with `corrupt`; that chunk must fall back to its own input (so the
/// original fact survives verbatim), and every other chunk stays polished.
fn one_bad_chunk_keeps_its_input(original: &str, corrupt: impl Fn(&str) -> String + Send + Sync) {
    let input = take(15);
    assert!(input.contains(original));
    let model = Local2b {
        edit: move |t: &str| {
            if t.contains(original) {
                corrupt(t)
            } else {
                light_edit(t)
            }
        },
        calls: Default::default(),
    };
    let r = run(&model, &input);
    assert!(
        r.text.contains(original),
        "the corrupted fact reached the user: {original}"
    );
    assert!(r.transformed, "the other chunks must still be polished");
    // The two light edits sit in different chunks, so at least one of them
    // is in a chunk the corruption did not touch, and must be applied.
    assert!(
        !(r.text.contains("So I looked") && r.text.contains("Also the error")),
        "the good chunks lost their polish"
    );
}

#[test]
fn changed_number_in_one_chunk_is_never_accepted() {
    one_bad_chunk_keeps_its_input("12 percent", |t| t.replace("12 percent", "21 percent"));
}

#[test]
fn invented_number_in_one_chunk_is_never_accepted() {
    one_bad_chunk_keeps_its_input("the 3 pm review", |t| {
        t.replace("the 3 pm review", "the 3 pm review and the 4 pm sync")
    });
}

#[test]
fn changed_name_in_one_chunk_is_never_accepted() {
    one_bad_chunk_keeps_its_input("with Priya whether", |t| {
        t.replace("with Priya whether", "with Rebecca whether")
    });
}

#[test]
fn dropped_name_in_one_chunk_is_never_accepted() {
    one_bad_chunk_keeps_its_input("Please keep Marcus in the loop", |t| {
        t.replace(
            "Please keep Marcus in the loop",
            "Please keep everyone in the loop",
        )
    });
}

#[test]
fn dropped_negation_in_one_chunk_is_never_accepted() {
    one_bad_chunk_keeps_its_input("I do not want to roll back", |t| {
        t.replace("I do not want to roll back", "I want to roll back")
    });
}

#[test]
fn invented_sentence_in_one_chunk_is_never_accepted() {
    one_bad_chunk_keeps_its_input("export button.", |t| {
        t.replace(
            "export button.",
            "export button. Finance approved an extra budget for marketing campaigns.",
        )
    });
}

#[test]
fn when_every_chunk_is_rejected_the_reason_is_a_real_rejection() {
    let input = take(12);
    let model = Local2b {
        edit: |t: &str| format!("{t} Finance approved an extra budget for marketing campaigns."),
        calls: Default::default(),
    };
    let r = run(&model, &input);
    assert!(!r.transformed);
    let words_out: Vec<&str> = words(&r.text);
    assert_eq!(words_out, words(&input), "a full fallback is the input");
    let reason = r.metrics.skip_reason.expect("a reason").to_string();
    assert!(reason.contains("guard:"), "{reason}");
}

#[test]
fn a_cloud_provider_still_polishes_a_long_take_in_one_pass() {
    struct Cloud(std::sync::Mutex<usize>);
    impl InferenceProvider for Cloud {
        fn model_id(&self) -> &str {
            "cloud"
        }
        fn model_name(&self) -> &str {
            "cloud"
        }
        fn generate(&self, prompt: &str, _p: GenerationParams) -> Result<String, String> {
            *self.0.lock().unwrap() += 1;
            let body = prompt
                .rsplit_once("<<<\n")
                .and_then(|(_, b)| b.rsplit_once("\n>>>"))
                .map_or("", |(b, _)| b);
            Ok(body.to_string())
        }
    }
    let cloud = Cloud(Default::default());
    let _ = run(&cloud, &take(12));
    assert_eq!(*cloud.0.lock().unwrap(), 1);
}

// ── the fix-only retry ──────────────────────────────────────────────────

/// A local small model that answers the editor prompt with `edit` and the
/// fix-only retry prompt with `fix`, counting each.
struct TwoPrompt<E, X> {
    id: &'static str,
    edit: E,
    fix: X,
    edits: std::sync::Mutex<usize>,
    fixes: std::sync::Mutex<usize>,
}

impl<E, X> TwoPrompt<E, X>
where
    E: Fn(&str) -> String + Send + Sync,
    X: Fn(&str) -> String + Send + Sync,
{
    fn new(id: &'static str, edit: E, fix: X) -> Self {
        Self {
            id,
            edit,
            fix,
            edits: Default::default(),
            fixes: Default::default(),
        }
    }
    fn counts(&self) -> (usize, usize) {
        (*self.edits.lock().unwrap(), *self.fixes.lock().unwrap())
    }
}

impl<E, X> InferenceProvider for TwoPrompt<E, X>
where
    E: Fn(&str) -> String + Send + Sync,
    X: Fn(&str) -> String + Send + Sync,
{
    fn model_id(&self) -> &str {
        self.id
    }
    fn model_name(&self) -> &str {
        self.id
    }
    fn is_local(&self) -> bool {
        true
    }
    /// The generic prompt path (models without a control-line contract):
    /// the transcript sits between `<<<` and `>>>`.
    fn generate(&self, prompt: &str, _params: GenerationParams) -> Result<String, String> {
        *self.edits.lock().unwrap() += 1;
        let body = prompt
            .rsplit_once("<<<\n")
            .and_then(|(_, b)| b.rsplit_once("\n>>>"))
            .map_or(prompt, |(b, _)| b);
        Ok((self.edit)(body))
    }
    fn generate_with_system_stream(
        &self,
        system: &str,
        user: &str,
        _params: GenerationParams,
        on_token: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        let out = if system == crate::transforms::prompt::QWEN_FIX_SYSTEM_PROMPT {
            *self.fixes.lock().unwrap() += 1;
            (self.fix)(user)
        } else {
            *self.edits.lock().unwrap() += 1;
            let transcript = user.split_once('\n').map_or(user, |(_, t)| t);
            (self.edit)(transcript)
        };
        on_token(&out);
        Ok(out)
    }
}

const INVENTED: &str = " Finance approved an extra budget for marketing campaigns.";

#[test]
fn a_rejected_short_take_is_retried_fix_only_and_accepted() {
    for id in ["qwen3.5-2b", "qwen3.5-0.8b", "qwen3-0.6b"] {
        let input = take(3);
        let model = TwoPrompt::new(id, |t: &str| format!("{t}{INVENTED}"), light_edit);
        let r = run(&model, &input);
        assert_eq!(model.counts(), (1, 1), "{id}");
        assert!(r.transformed, "{id}: the fix-only retry must be used");
        assert!(!r.text.contains("Finance"), "{id}: {}", r.text);
        assert!(!r.text.contains("So I looked"), "{id}: {}", r.text);
        assert_eq!(r.metrics.skip_reason, None);
    }
}

#[test]
fn only_the_rejected_chunk_is_retried() {
    let input = take(12);
    let chunks = plan(&input, true).len();
    assert!(chunks >= 2);
    let model = TwoPrompt::new(
        "qwen3.5-2b",
        |t: &str| {
            if t.contains("12 percent") {
                format!("{t}{INVENTED}")
            } else {
                light_edit(t)
            }
        },
        light_edit,
    );
    let r = run(&model, &input);
    assert_eq!(model.counts(), (chunks, 1));
    assert!(r.transformed);
    assert!(!r.text.contains("Finance"));
}

#[test]
fn a_retry_that_changes_a_name_never_delivers_the_changed_name() {
    let input = format!("{} {}", take(2), SENTENCES[3]);
    let model = TwoPrompt::new(
        "qwen3.5-2b",
        |t: &str| format!("{t}{INVENTED}"),
        |t: &str| t.replace("on Tuesday", "on Friday"),
    );
    let r = run(&model, &input);
    // The guard restores the protected day in place (or rejects): either
    // way the user never sees the changed fact.
    assert!(r.text.contains("on Tuesday"), "{}", r.text);
    assert!(!r.text.contains("Friday"), "{}", r.text);
}

#[test]
fn when_the_retry_fails_too_the_first_reason_stays() {
    let input = take(3);
    let model = TwoPrompt::new(
        "qwen3.5-2b",
        |t: &str| format!("{t}{INVENTED}"),
        |t: &str| format!("{t} The vendor will refund 40 dollars."),
    );
    let r = run(&model, &input);
    assert_eq!(model.counts(), (1, 1));
    assert!(!r.transformed);
    assert!(!r.text.contains("40"), "{}", r.text);
    let reason = r.metrics.skip_reason.expect("reason").to_string();
    // The editor pass invented a sentence; the retry invented a number.
    // The user is told about the first.
    assert!(
        reason.contains("hallucination") && !reason.contains("number"),
        "the first rejection is the one reported: {reason}"
    );
}

#[test]
fn a_retry_that_drops_a_negation_is_rejected() {
    let input = take(7);
    assert!(input.contains("I do not want"));
    let model = TwoPrompt::new(
        "qwen3.5-2b",
        |t: &str| format!("{t}{INVENTED}"),
        |t: &str| t.replace("I do not want", "I want"),
    );
    let r = run(&model, &input);
    assert!(r.text.contains("I do not want"), "{}", r.text);
}

#[test]
fn other_models_are_never_retried() {
    let input = take(3);
    let model = TwoPrompt::new("s1-mini", |t: &str| format!("{t}{INVENTED}"), light_edit);
    let r = run(&model, &input);
    assert_eq!(model.counts().1, 0);
    assert!(!r.transformed);
}
