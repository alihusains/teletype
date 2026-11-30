//! Terminal delivery: a take into a terminal is flattened to one line and
//! delivered, never refused and dropped. The window-switch refusal stays.
//! Also pins that a streaming (segment-committed) take keeps every word.

use super::*;
use teletype_core::context::AppType;
use teletype_core::delivery::terminal_safe_text;
use teletype_core::platform::MockPlatform;

const LINE_BREAKS: [char; 7] = [
    '\n', '\r', '\u{2028}', '\u{2029}', '\u{000B}', '\u{000C}', '\u{0085}',
];

fn terax() -> teletype_core::context::ApplicationContext {
    teletype_core::context::normalize("app.crynta.terax", "Terax")
}

#[test]
fn multiline_text_into_a_terminal_is_not_refused() {
    let platform = MockPlatform::with_app(terax());
    let refusal = delivery_refusal(&None, &platform);
    assert_eq!(refusal, None);
}

#[test]
fn window_switch_still_refuses() {
    let recorded = RecordTarget {
        bundle_id: "app.crynta.terax".into(),
        app_name: "Terax".into(),
        pid: None,
        frame: None,
    };
    let platform = MockPlatform::with_app(teletype_core::context::normalize(
        "com.tinyspeck.slackmacgap",
        "Slack",
    ));
    let refusal = delivery_refusal(&Some(recorded), &platform).expect("switch refuses");
    assert!(refusal.contains("Terax is no longer in front"), "{refusal}");
    assert!(!refusal.contains("newline"), "{refusal}");
}

/// The owner's take, verbatim from History: Standard polish turned one
/// spoken sentence into a bullet list, and the old guard refused it.
#[test]
fn the_owners_bulleted_take_is_delivered_as_one_line() {
    let final_text = "- The model is now functioning correctly after two attempts.\n\
                      - We need to investigate why this is occurring.\n\
                      - The system should begin functioning immediately upon model loading.\n\
                      - Please verify the initial successful response.";
    let ctx = terax();
    assert_eq!(ctx.application_type, AppType::Terminal);
    let delivered = terminal_safe_text(ctx.application_type, final_text);
    assert!(!delivered.contains(LINE_BREAKS), "{delivered}");
    assert_eq!(
        delivered.split_whitespace().collect::<Vec<_>>(),
        final_text.split_whitespace().collect::<Vec<_>>()
    );
    assert!(delivered.starts_with("- The model is now"));
    assert!(delivered.ends_with("initial successful response."));
}

/// A streaming take into a terminal: segments are committed while the user
/// speaks (decoded by an engine without word timings), the tail decodes on
/// release, and the final polished text carries a paragraph break and a
/// list. Every word of the final text must be delivered exactly once, in
/// order, on one line; and the fold that feeds the final text must keep
/// every committed segment.
#[test]
fn streaming_terminal_take_delivers_every_word_once_in_order_on_one_line() {
    let committer = crate::committer::Committer::new(Box::new(PhraseMock::default()));
    committer.submit_segment(vec![0.1; 1600], "en".into(), 0);
    committer.submit_segment(vec![0.1; 3200], "en".into(), 1000);
    let result = committer
        .finish(vec![0.1; 800], "en".into(), 3000)
        .expect("finish");
    assert_eq!(result.transcripts.len(), 3, "two segments plus the tail");
    let folded = crate::committer::fold_transcripts(result.transcripts).expect("fold");
    assert_eq!(
        folded.text.split_whitespace().collect::<Vec<_>>(),
        "so now the polish is working but it starts after two attempts \
         can we check why this is happening"
            .split_whitespace()
            .collect::<Vec<_>>(),
        "the fold must keep every committed segment, in order"
    );

    // What the whole-text polish made of it: structure the user never
    // dictated, including a trailing newline.
    let final_text = "So now the polish is working, but it starts after two attempts.\n\n\
                      Can we check:\n- why this is happening\n";
    let delivered = terminal_safe_text(AppType::Terminal, final_text);
    assert!(!delivered.contains(LINE_BREAKS), "{delivered:?}");
    assert_eq!(
        delivered,
        "So now the polish is working, but it starts after two attempts. \
         Can we check: - why this is happening"
    );
    let want: Vec<&str> = final_text.split_whitespace().collect();
    let got: Vec<&str> = delivered.split_whitespace().collect();
    assert_eq!(got, want, "every word exactly once, in order");
}

/// Text that is only line breaks flattens to blank, exactly like a take with
/// blank text: nothing to type, nothing refused.
#[test]
fn newline_only_text_flattens_to_blank_for_a_terminal() {
    assert_eq!(terminal_safe_text(AppType::Terminal, "\n\r\n\u{2029}"), "");
    assert_eq!(
        delivery_refusal(&None, &MockPlatform::with_app(terax())),
        None
    );
}

// -- polish card reason ------------------------------------------------------

#[test]
fn card_reason_names_a_local_model_that_could_not_start() {
    let reason = polish_card_reason(
        "",
        Some("no LLM model loaded"),
        Some(
            "llama-server binary not found. Set TELETYPE_LLAMA_SERVER or run \
             scripts/build-llama-server.sh",
        ),
    );
    assert_eq!(
        reason.as_deref(),
        Some("Polish model could not start: llama-server was not found. Open Models.")
    );
}

#[test]
fn card_reason_names_any_other_start_failure() {
    let reason = polish_card_reason(
        "",
        Some("No model loaded"),
        Some("server exited early: code 1"),
    );
    assert_eq!(
        reason.as_deref(),
        Some("Polish model could not start: server exited early: code 1. Open Models.")
    );
}

#[test]
fn card_reason_says_no_model_is_loaded_when_nothing_failed() {
    assert_eq!(
        polish_card_reason("", Some("no LLM model loaded"), None).as_deref(),
        Some("No polish model is loaded.")
    );
}

#[test]
fn card_reason_passes_other_skip_reasons_through() {
    assert_eq!(
        polish_card_reason("", Some("Too short to polish"), None).as_deref(),
        Some("Too short to polish")
    );
}

#[test]
fn card_reason_prefers_the_profile_reason() {
    assert_eq!(
        polish_card_reason("Off for terminal", Some("no LLM model loaded"), None).as_deref(),
        Some("Off for terminal")
    );
    assert_eq!(polish_card_reason("", None, None), None);
}

/// Returns a different phrase per call and no word timings, like the
/// Whisper, Parakeet and parakeet.cpp providers the streaming path uses.
#[derive(Default)]
struct PhraseMock {
    calls: usize,
}

impl teletype_speech::SpeechProvider for PhraseMock {
    fn load(&mut self, _path: &std::path::Path) -> Result<(), teletype_speech::SpeechError> {
        Ok(())
    }
    fn unload(&mut self) {}
    fn is_loaded(&self) -> bool {
        true
    }
    fn transcribe(
        &mut self,
        samples: &[f32],
        _language: &str,
    ) -> Result<String, teletype_speech::SpeechError> {
        self.calls += 1;
        // Identify the piece by its length, not the call order: the tail
        // jumps the worker queue.
        Ok(match samples.len() {
            1600 => "so now the polish is working",
            3200 => "but it starts after two attempts",
            _ => "can we check why this is happening",
        }
        .to_string())
    }
}
