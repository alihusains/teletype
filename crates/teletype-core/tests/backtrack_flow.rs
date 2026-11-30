//! Flow-style Backtrack corpus (spec G10 / G11) and totality properties for
//! `transforms::backtrack::resolve_backtracks`.
//!
//! The corpus lives in `tests/fixtures/backtrack_flow_cases.jsonl`. Each line
//! is `{id, kind, category, input, expected}`; `kind` is `positive` (a
//! correction that must resolve exactly) or `negative` (text that must come
//! back byte-identical). Thresholds follow docs/polish-settings-spec.md G10
//! (at least 90% positive) and G11 (100% negative).

use std::collections::HashMap;

use proptest::prelude::*;
use teletype_core::transforms::backtrack::resolve_backtracks;

const CORPUS: &str = include_str!("fixtures/backtrack_flow_cases.jsonl");

struct Case {
    id: String,
    kind: String,
    input: String,
    expected: String,
}

fn load_cases() -> Vec<Case> {
    CORPUS
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let v: serde_json::Value = serde_json::from_str(line).expect("valid JSONL line");
            let field = |k: &str| {
                v[k].as_str()
                    .unwrap_or_else(|| panic!("missing `{k}` in {line}"))
                    .to_string()
            };
            Case {
                id: field("id"),
                kind: field("kind"),
                input: field("input"),
                expected: field("expected"),
            }
        })
        .collect()
}

/// Runs every case of one kind and returns (passed, total, failure lines).
fn score(kind: &str) -> (usize, usize, Vec<String>) {
    let cases: Vec<Case> = load_cases()
        .into_iter()
        .filter(|c| c.kind == kind)
        .collect();
    let mut failures = Vec::new();
    for c in &cases {
        let got = resolve_backtracks(&c.input, "en");
        if got != c.expected {
            failures.push(format!(
                "{}: input {:?}\n    expected {:?}\n    got      {:?}",
                c.id, c.input, c.expected, got
            ));
        }
    }
    (cases.len() - failures.len(), cases.len(), failures)
}

#[test]
fn corpus_is_well_formed() {
    let cases = load_cases();
    let mut seen = HashMap::new();
    for c in &cases {
        assert!(
            c.kind == "positive" || c.kind == "negative",
            "bad kind in {}",
            c.id
        );
        assert!(
            seen.insert(c.id.clone(), ()).is_none(),
            "duplicate id {}",
            c.id
        );
        assert!(!c.input.contains('\u{2014}') && !c.expected.contains('\u{2014}'));
        if c.kind == "negative" {
            assert_eq!(
                c.input, c.expected,
                "negative case must expect no change: {}",
                c.id
            );
        }
    }
    let pos = cases.iter().filter(|c| c.kind == "positive").count();
    let neg = cases.iter().filter(|c| c.kind == "negative").count();
    assert!(
        pos >= 40,
        "G10 needs at least 40 positive cases, have {pos}"
    );
    assert!(
        neg >= 20,
        "G11 needs at least 20 negative cases, have {neg}"
    );
}

#[test]
fn g10_positive_corrections_resolve() {
    let (passed, total, failures) = score("positive");
    eprintln!("G10 positive: {passed}/{total}");
    for f in &failures {
        eprintln!("  FAIL {f}");
    }
    // G10 threshold is 90%; integer form avoids float rounding.
    assert!(
        passed * 10 >= total * 9,
        "G10 below 90%: {passed}/{total}\n{}",
        failures.join("\n")
    );
}

#[test]
fn g11_negative_cases_are_untouched() {
    let (passed, total, failures) = score("negative");
    eprintln!("G11 negative: {passed}/{total}");
    assert!(
        failures.is_empty(),
        "G11 must be 100%: {passed}/{total}\n{}",
        failures.join("\n")
    );
}

#[test]
fn corpus_outputs_are_idempotent() {
    for c in load_cases() {
        let once = resolve_backtracks(&c.input, "en");
        assert_eq!(
            resolve_backtracks(&once, "en"),
            once,
            "not idempotent: {}",
            c.id
        );
    }
}

// ── Totality and "never invent words" ───────────────────────────────────────

/// Lowercase alphanumeric words with their counts.
fn word_bag(text: &str) -> HashMap<String, usize> {
    let mut bag = HashMap::new();
    for w in text.split_whitespace() {
        let bare: String = w
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase();
        if !bare.is_empty() {
            *bag.entry(bare).or_insert(0) += 1;
        }
    }
    bag
}

/// Every word in `output` must come from `input` (no invented words) and no
/// word may appear more often than it did in the input.
fn assert_no_invented_words(input: &str, output: &str) {
    let inb = word_bag(input);
    for (w, n) in word_bag(output) {
        let have = inb.get(&w).copied().unwrap_or(0);
        assert!(
            n <= have,
            "invented or duplicated word {w:?}\n in  {input:?}\n out {output:?}"
        );
    }
}

#[test]
fn odd_inputs_are_total() {
    let long = "meet at five, no wait, six. Scratch that. ".repeat(2_000);
    let inputs = [
        "",
        " ",
        "\n\n",
        "scratch that",
        "Scratch that.",
        "never mind never mind never mind",
        "actually actually actually",
        "no wait no wait",
        "i mean",
        ", , .",
        ". Scratch that.",
        "\"",
        "\"scratch that",
        "Café at 2 actually 3, naïve résumé, scratch that.",
        "会议在两点 actually 三点",
        "emoji 🙂 at 2, no wait, 3 🙂",
        "a\u{00a0}b, scratch that, c",
        "tab\tseparated, never mind.\r\nnext line",
        long.as_str(),
    ];
    for input in inputs {
        let out = resolve_backtracks(input, "en");
        assert_no_invented_words(input, &out);
        // Non-English is always a no-op.
        assert_eq!(resolve_backtracks(input, "fr"), input);
    }
}

fn cue_soup() -> impl Strategy<Value = String> {
    let words = prop::sample::select(vec![
        "scratch",
        "that",
        "never",
        "mind",
        "actually",
        "no",
        "wait",
        "i",
        "mean",
        "sorry",
        "rather",
        "correction",
        "forget",
        "cancel",
        "strike",
        "let",
        "me",
        "start",
        "over",
        "meet",
        "at",
        "five",
        "six",
        "2",
        "3",
        "Friday",
        "Sarah",
        "the",
        "room",
        "and",
        "oh",
        "\"",
        ",",
        ".",
        "?",
        "\n",
        "Scratch",
        "Never",
        "Actually",
        "Wait,",
        "that.",
        "mind.",
        "that,",
        "five,",
        "Sarah,",
        "é",
        "🙂",
        "",
    ]);
    prop::collection::vec(words, 0..40).prop_map(|ws| ws.join(" "))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn random_cue_soup_never_panics_or_invents(input in cue_soup()) {
        let out = resolve_backtracks(&input, "en");
        assert_no_invented_words(&input, &out);
    }

    #[test]
    fn arbitrary_unicode_never_panics(input in "\\PC{0,200}") {
        let out = resolve_backtracks(&input, "en");
        assert_no_invented_words(&input, &out);
    }
}
