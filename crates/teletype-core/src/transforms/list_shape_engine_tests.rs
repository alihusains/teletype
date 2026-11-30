//! End-to-end list shaping through `run_transform_blocking` on the 2B
//! Polish path. The replies below are the shapes the real Qwen3.5-2B GGUF
//! returned in the 2026-11-30 live probe (synthetic inputs of the same
//! length and shape as the owner's takes).

use super::engine::run_transform_blocking;
use super::prompt::{PromptContext, S1Context, S1Control, S1Structure, S1Styling};
use super::{ListStyle, TransformDefinition, TransformStore};

struct Qwen2b(&'static str);

impl crate::llm::InferenceProvider for Qwen2b {
    fn model_id(&self) -> &str {
        "qwen3.5-2b"
    }
    fn model_name(&self) -> &str {
        "Qwen3.5 2B"
    }
    fn generate(&self, _: &str, _: crate::llm::GenerationParams) -> Result<String, String> {
        Err("the 2B Polish path must use the control line".into())
    }
    fn generate_with_system_stream(
        &self,
        _system: &str,
        _user: &str,
        _params: crate::llm::GenerationParams,
        _on_token: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        Ok(self.0.to_string())
    }
}

fn polish() -> TransformDefinition {
    TransformStore::with_built_ins()
        .get("builtin-polish")
        .unwrap()
        .clone()
}

fn lists_ctx(list_style: ListStyle) -> PromptContext {
    PromptContext {
        s1_control: S1Control {
            styling: S1Styling::Formal,
            structure: S1Structure::Lists,
            context: S1Context::Email,
        },
        list_style,
        polish_max_change_percent: 100,
        ..Default::default()
    }
}

fn run(reply: &'static str, input: &str, list_style: ListStyle) -> String {
    let r = run_transform_blocking(
        &Qwen2b(reply),
        &polish(),
        input,
        &lists_ctx(list_style),
        &mut None,
    );
    assert!(r.transformed, "the edit should be accepted: {r:?}");
    r.text
}

/// Live shape: an 18-word request, no enumeration, `[Structure: lists]`.
/// The 2B answered with a leading "- ". A plain sentence never gets one.
#[test]
fn single_request_never_starts_with_a_dash() {
    let out = run(
        "- Sync rejected the server, which returned a stale snapshot. Please check this error and fix it.",
        "Sync rejected the server returned stale snapshot error Can you please check this error and fix this?",
        ListStyle::Numbered,
    );
    assert_eq!(
        out,
        "Sync rejected the server, which returned a stale snapshot. Please check this error and fix it."
    );
}

/// Live shape: a 71-word paragraph with no enumeration came back as four
/// dash bullets. It must come back as prose.
#[test]
fn paragraph_without_enumeration_becomes_prose() {
    let out = run(
        "- The upload page times out when users send large files.\n- We will stream the file in chunks.\n- We will also add a progress bar.",
        "okay so the upload page keeps timing out when people send big files so what I want to do is stream it in chunks instead and also add a progress bar so people can see something is happening",
        ListStyle::Bullets,
    );
    assert!(!out.contains("- "), "no bullets in prose: {out:?}");
    assert!(!out.starts_with('-'), "{out:?}");
    assert!(out.contains("stream the file in chunks"), "{out:?}");
}

/// A spoken enumeration keeps its list, in the marker the user chose.
#[test]
fn enumeration_keeps_a_list_in_the_chosen_style() {
    let out = run(
        "Before we leave:\n- Call the supplier.\n- Restock the shelves.\n- Lock the back door.",
        "before we leave first call the supplier second restock the shelves third lock the back door",
        ListStyle::Numbered,
    );
    assert_eq!(
        out,
        "Before we leave:\n1. Call the supplier.\n2. Restock the shelves.\n3. Lock the back door."
    );
}
