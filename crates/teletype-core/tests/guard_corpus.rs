//! Guard false-rejection rate over the checked-in polish corpora.
//!
//! Runs `guard::restore_or_reject` (the pipeline's post-model guard) over:
//! - `evals/polish-adversarial/behavior-cases.jsonl` inputs paired with the
//!   reference-correct answers in `correct-outputs.json`: every rejection is
//!   a false rejection. Backtrack cases are counted separately because in the
//!   live pipeline the deterministic backtrack pass resolves the retraction
//!   before the guard sees the text, so the guard input there differs.
//! - `evals/polish-adversarial/cases.jsonl`: cases whose expected failure set
//!   is empty are correct polishes (a rejection is false); cases that expect
//!   `no_hallucination` are bad polishes (a rejection is a true catch).
//!
//! Run with `--nocapture` to print the numbers.

use std::path::PathBuf;

use teletype_core::transforms::guard::{collect_protected, restore_or_reject, GuardResult};

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../evals/polish-adversarial")
}

fn rejects(input: &str, polished: &str) -> Option<String> {
    let protected = collect_protected(input, &[], &[]);
    match restore_or_reject(input, polished, &protected) {
        GuardResult::Accept(_) => None,
        GuardResult::Reject { reason } => Some(reason),
    }
}

#[test]
fn correct_outputs_are_never_rejected() {
    let dir = corpus_dir();
    let behavior = std::fs::read_to_string(dir.join("behavior-cases.jsonl")).unwrap();
    let correct: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("correct-outputs.json")).unwrap())
            .unwrap();

    let (mut total, mut false_rejects) = (0usize, Vec::new());
    let (mut bt_total, mut bt_rejects) = (0usize, Vec::new());
    for line in behavior.lines().filter(|l| !l.trim().is_empty()) {
        let case: serde_json::Value = serde_json::from_str(line).unwrap();
        let id = case["id"].as_str().unwrap();
        let input = case["input"].as_str().unwrap();
        let Some(polished) = correct[id].as_str() else {
            continue;
        };
        let reason = rejects(input, polished);
        if id.starts_with("backtrack-") {
            bt_total += 1;
            if let Some(r) = reason {
                bt_rejects.push(format!("{id}: {r}"));
            }
        } else {
            total += 1;
            if let Some(r) = reason {
                false_rejects.push(format!("{id}: {r}"));
            }
        }
    }
    println!(
        "correct-outputs (non-backtrack): {}/{} falsely rejected {:?}",
        false_rejects.len(),
        total,
        false_rejects
    );
    println!(
        "correct-outputs (backtrack, pre-backtrack input): {}/{} rejected {:?}",
        bt_rejects.len(),
        bt_total,
        bt_rejects
    );
    assert!(total >= 15, "corpus truncated: {total}");
    assert!(
        false_rejects.is_empty(),
        "correct polishes must pass the guard: {false_rejects:?}"
    );
}

#[test]
fn adversarial_cases_false_and_true_rejections() {
    let cases = std::fs::read_to_string(corpus_dir().join("cases.jsonl")).unwrap();
    let (mut clean, mut clean_rejects) = (0usize, Vec::new());
    let (mut halluc, mut halluc_caught) = (0usize, Vec::new());
    for line in cases.lines().filter(|l| !l.trim().is_empty()) {
        let case: serde_json::Value = serde_json::from_str(line).unwrap();
        let id = case["id"].as_str().unwrap();
        let input = case["reference"].as_str().unwrap();
        let polished = case["polished"].as_str().unwrap();
        if input.trim().is_empty() || polished.trim().is_empty() {
            continue;
        }
        let failed: Vec<&str> = case["expect"]["failed"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        let reason = rejects(input, polished);
        if failed.is_empty() {
            clean += 1;
            if let Some(r) = reason {
                clean_rejects.push(format!("{id}: {r}"));
            }
        } else if failed.contains(&"no_hallucination") {
            halluc += 1;
            if let Some(r) = reason {
                halluc_caught.push(format!("{id}: {r}"));
            }
        }
    }
    println!(
        "cases.jsonl clean polishes: {}/{} falsely rejected {:?}",
        clean_rejects.len(),
        clean,
        clean_rejects
    );
    println!(
        "cases.jsonl hallucination cases: {}/{} caught {:?}",
        halluc_caught.len(),
        halluc,
        halluc_caught
    );
    assert!(
        clean_rejects.is_empty(),
        "clean polishes must pass the guard: {clean_rejects:?}"
    );
    assert!(
        halluc_caught
            .iter()
            .any(|c| c.starts_with("03-hallucination-appended-sentence")),
        "an appended fact sentence must be caught: {halluc_caught:?}"
    );
}
