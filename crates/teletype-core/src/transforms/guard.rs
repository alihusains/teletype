//! P6.3: protected-terms guard.
//!
//! Belt-and-braces protection for the LLM polish path. After the model
//! produces a rewrite, the guard verifies that protected tokens (lexicon
//! terms, boost terms, numbers, URLs, emails, code identifiers) survived
//! the round-trip. Changed protected tokens are restored in place; a removed
//! protected token rejects the entire model output and the rules-only input is
//! returned. Reinsertion was tried and removed: an unmatched polished word
//! near the gap is indistinguishable from a genuine substitution, so
//! reinserting either duplicated it or stole an inserted word. If more than
//! three were changed, the entire model output is rejected as before.
//!
//! The word-level diff is a hand-rolled O(n·m) LCS over word vectors,
//! comparing words case-insensitively (punctuation-stripped) so that a
//! capitalization-only change is never treated as a substitution. No new
//! dependency.
//!
//! A hallucination guard rejects output that is substantially longer than
//! the input, and a fact check (`fact_check.rs`) rejects output that invents
//! a number, a name or a clause, or drops a negation. The fact check compares
//! content words after normalising contractions and inflection, so ordinary
//! rewording (tense fixes, reordered clauses) is not a hallucination.
//!
//! Plain capitalised words are protected as names only mid-sentence (or when
//! the same word is also capitalised mid-sentence elsewhere): ASR sentence
//! case ("Just", "Also") is not a name, and the model may drop it.

// ── Protected span collection ────────────────────────────────────────────────

/// A protected word span: `(start_word_index, end_word_index_exclusive,
/// original_word)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtectedSpan {
    pub start: usize,
    pub end: usize,
    pub word: String,
}

/// Collects protected word-index spans from the input.
///
/// Protected tokens are:
/// - lexicon terms present in `terms` (whole-word, case-insensitive match)
/// - boost-term text (whole-word, case-insensitive match)
/// - numbers (integer or decimal)
/// - URLs (`http://`, `https://`, `www.`)
/// - email addresses
/// - code identifiers: `snake_case` (≥ 2 words joined by `_`), `CamelCase`
///   (≥ 2 humps), `ALL_CAPS` (≥ 2 chars), or containing `.rs` / `.cpp` / `::`
///
/// Spans are returned in input order, non-overlapping.
pub fn collect_protected(
    input: &str,
    terms: &[String],
    boost_terms: &[&str],
) -> Vec<ProtectedSpan> {
    let words: Vec<&str> = input.split_whitespace().collect();
    let mut spans: Vec<ProtectedSpan> = Vec::new();

    // Build a set of protected lexicon/boost terms (lowercased).
    let mut lexicon: std::collections::HashSet<String> = std::collections::HashSet::new();
    for t in terms {
        lexicon.insert(t.to_lowercase());
    }
    for t in boost_terms {
        lexicon.insert(t.to_lowercase());
    }

    // Words written capitalised somewhere mid-sentence are names. A
    // sentence-initial capitalised word is only a name when the same word is
    // also capitalised mid-sentence; otherwise it is ordinary sentence case
    // ("Just", "Also", "Maybe") and the model may drop or reword it.
    let mid_sentence_caps: std::collections::HashSet<String> = words
        .iter()
        .enumerate()
        .filter(|&(i, w)| !is_sentence_initial(&words, i) && is_capitalised_word(w))
        .map(|(_, w)| bare_lower(w))
        .collect();

    for (i, w) in words.iter().enumerate() {
        // Keep URL/email/code characters inside the token; strip everything
        // else (quotes, parentheses, terminal punctuation).
        let bare = w.trim_matches(|c: char| {
            !c.is_alphanumeric() && !matches!(c, '.' | ':' | '/' | '@' | '-')
        });
        if bare.is_empty() {
            continue;
        }
        let lower = bare.to_lowercase();

        let is_name = is_capitalised_word(bare)
            && !is_common_word(&bare_lower(w))
            && (!is_sentence_initial(&words, i) || mid_sentence_caps.contains(&bare_lower(w)));

        let is_protected = lexicon.contains(&lower)
            || is_number(bare)
            || is_url(bare)
            || is_email(bare)
            || is_code_identifier(bare)
            || is_name;

        if is_protected {
            spans.push(ProtectedSpan {
                start: i,
                end: i + 1,
                word: w.to_string(),
            });
        }
    }

    spans
}

/// Ordinary words that ASR capitalises mid-sentence after a comma or a
/// pause ("okay, What do we do", "and This is fine"). Replay of the owner's
/// long takes (2026-11-30) rejected whole polishes over a removed "This",
/// "What" and "Something". None of these is a name, so the model may drop
/// or reword them like any other word. "May" and "Will" stay protected:
/// they are also names.
const COMMON_WORDS: &[&str] = &[
    "about",
    "after",
    "again",
    "also",
    "anyone",
    "anything",
    "anyway",
    "because",
    "been",
    "before",
    "both",
    "could",
    "does",
    "done",
    "each",
    "else",
    "even",
    "ever",
    "every",
    "everyone",
    "everything",
    "from",
    "going",
    "have",
    "having",
    "here",
    "into",
    "just",
    "kind",
    "know",
    "like",
    "maybe",
    "more",
    "most",
    "much",
    "must",
    "need",
    "okay",
    "once",
    "only",
    "other",
    "over",
    "please",
    "pretty",
    "probably",
    "really",
    "right",
    "should",
    "some",
    "someone",
    "something",
    "sometimes",
    "still",
    "such",
    "sure",
    "than",
    "thank",
    "thanks",
    "that",
    "their",
    "them",
    "then",
    "there",
    "these",
    "they",
    "thing",
    "things",
    "think",
    "this",
    "those",
    "though",
    "through",
    "very",
    "want",
    "well",
    "were",
    "what",
    "when",
    "where",
    "whether",
    "which",
    "while",
    "with",
    "would",
    "yeah",
    "your",
];

fn is_common_word(lower: &str) -> bool {
    COMMON_WORDS.contains(&lower)
}

/// True when the token is a number (integer or decimal, optional minus).
fn is_number(w: &str) -> bool {
    let s = w.trim_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != '-');
    if s.is_empty() {
        return false;
    }
    let mut seen_dot = false;
    let mut seen_digit = false;
    for c in s.chars() {
        if c.is_ascii_digit() {
            seen_digit = true;
        } else if c == '.' {
            if seen_dot {
                return false;
            }
            seen_dot = true;
        } else if c == '-' {
            // Only valid at the start.
            if s.len() > 1 && !s.starts_with('-') {
                return false;
            }
        } else {
            return false;
        }
    }
    seen_digit
}

/// True when the token looks like a URL.
fn is_url(w: &str) -> bool {
    let lower = w.to_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("www.")
}

/// True when the token looks like an email address.
fn is_email(w: &str) -> bool {
    let at_count = w.matches('@').count();
    if at_count != 1 {
        return false;
    }
    let Some((local, domain)) = w.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() {
        return false;
    }
    domain.contains('.')
}

/// True when word `i` starts a sentence: the first word, or the word after
/// one ending in terminal punctuation or a colon, or a word opening a quote.
pub(crate) fn is_sentence_initial(words: &[&str], i: usize) -> bool {
    if i == 0 || words[i].starts_with(['"', '\u{201C}', '\'', '\u{2018}', '(']) {
        return true;
    }
    let prev = words[i - 1].trim_end_matches(['"', '\u{201D}', '\'', '\u{2019}', ')']);
    prev.ends_with(['.', '!', '?', ':', '\u{2026}']) || is_list_marker(words[i - 1])
}

/// True for a list marker token such as `-`, `•`, `1.` or `2)`.
pub(crate) fn is_list_marker(w: &str) -> bool {
    if matches!(w, "-" | "*" | "\u{2022}") {
        return true;
    }
    let digits = w.trim_end_matches(['.', ')']);
    digits.len() < w.len()
        && (1..=2).contains(&digits.len())
        && digits.chars().all(|c| c.is_ascii_digit())
}

/// A capitalised word of length >= 4 (first letter uppercase): covers
/// single-hump names ("Siobhan"), product names ("Kubernetes") and
/// capitalised day names. Length >= 4 avoids flagging short words like "Ok".
fn is_capitalised_word(w: &str) -> bool {
    let bare = w.trim_matches(|c: char| !c.is_alphanumeric());
    bare.len() >= 4 && bare.chars().next().is_some_and(|c| c.is_uppercase())
}

/// True when the token looks like a code identifier:
/// - `snake_case` (≥ 2 segments joined by `_`)
/// - `CamelCase` (≥ 2 humps)
/// - `ALL_CAPS` (≥ 2 chars, all alphabetic)
/// - contains `.rs`, `.cpp`, or `::`
fn is_code_identifier(w: &str) -> bool {
    if w.contains("::") || w.contains(".rs") || w.contains(".cpp") {
        return true;
    }
    // snake_case: at least one underscore, ≥ 2 alpha segments.
    if w.contains('_') {
        let segments: Vec<&str> = w.split('_').filter(|s| !s.is_empty()).collect();
        if segments.len() >= 2
            && segments
                .iter()
                .all(|s| s.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
        {
            return true;
        }
    }
    // CamelCase: an uppercase letter after the first character with a
    // lowercase letter before it ("CherryPick", "iPhone"). Plain capitalised
    // words are names, handled by `is_capitalised_word` with the
    // sentence-initial rule in `collect_protected`.
    let chars: Vec<char> = w.chars().collect();
    if chars
        .windows(2)
        .any(|p| p[0].is_lowercase() && p[1].is_uppercase())
    {
        return true;
    }
    // ALL_CAPS: ≥ 2 chars, all alphabetic uppercase.
    // Trailing sentence punctuation ("GPU.") does not hide an acronym.
    let caps = w.trim_matches(|c: char| !c.is_alphanumeric());
    if caps.len() >= 2 && caps.chars().all(|c| c.is_ascii_uppercase()) {
        return true;
    }
    false
}

// ── LCS diff ─────────────────────────────────────────────────────────────────

/// Normalise a word for diff/alignment: strip surrounding punctuation and
/// lowercase. A capitalization-only change is not a protected change.
fn bare_lower(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

/// Hand-rolled O(n·m) LCS over word vectors, comparing words by their
/// [`bare_lower`] form so that case-only differences do not create spurious
/// substitutions. Returns the LCS length and the mapping of polished-word
/// indices to input-word indices for matched words.
///
/// `matched_polished[i]` is `Some(input_idx)` when polished word `i` matches
/// an input word; `None` when it is an insertion.
fn lcs_word_diff(input: &[&str], polished: &[&str]) -> (usize, Vec<Option<usize>>) {
    let n = input.len();
    let m = polished.len();
    if n == 0 || m == 0 {
        return (0, vec![None; m]);
    }

    // Pre-compute bare forms for both vectors.
    let input_bare: Vec<String> = input.iter().map(|w| bare_lower(w)).collect();
    let polished_bare: Vec<String> = polished.iter().map(|w| bare_lower(w)).collect();

    // dp[i][j] = LCS length of input[i..] and polished[j..].
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            if input_bare[i] == polished_bare[j] {
                dp[i][j] = dp[i + 1][j + 1] + 1;
            } else {
                dp[i][j] = dp[i + 1][j].max(dp[i][j + 1]);
            }
        }
    }

    // Backtrack to build the mapping.
    let mut matched: Vec<Option<usize>> = vec![None; m];
    let mut i = 0;
    let mut j = 0;
    while i < n && j < m {
        if input_bare[i] == polished_bare[j] {
            matched[j] = Some(i);
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }

    (dp[0][0], matched)
}

// ── Guard result ─────────────────────────────────────────────────────────────

/// The outcome of the guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardResult {
    /// The polished text is safe to use (possibly with protected tokens
    /// restored in place).
    Accept(String),
    /// The polished text was rejected; use the rules-only input.
    Reject { reason: String },
}

/// The maximum number of protected tokens that may be changed/removed before
/// the entire model output is rejected.
const MAX_PROTECTED_CHANGES: usize = 3;

/// Hallucination threshold: polished word count > 1.3 × input word count + 5.
fn is_too_long(input_words: usize, polished_words: usize) -> bool {
    polished_words > (input_words as f32 * 1.3 + 5.0) as usize
}

/// Restores protected tokens in the polished text, or rejects the output.
///
/// `input` is the original (rules-only) text. `polished` is the model output.
/// `protected` is the list of protected spans in `input` (from
/// [`collect_protected`]).
pub fn restore_or_reject(input: &str, polished: &str, protected: &[ProtectedSpan]) -> GuardResult {
    let input_words: Vec<&str> = input.split_whitespace().collect();
    let polished_words: Vec<&str> = polished.split_whitespace().collect();

    // Hallucination guard: too long.
    if is_too_long(input_words.len(), polished_words.len()) {
        return GuardResult::Reject {
            reason: format!(
                "hallucination: {} polished words > 1.3×{} + 5",
                polished_words.len(),
                input_words.len()
            ),
        };
    }

    let restored = if protected.is_empty() {
        polished.to_string()
    } else {
        match restore_protected(&input_words, &polished_words, protected) {
            Ok(words) => rebuild_with_layout(polished, &words),
            Err(reason) => return GuardResult::Reject { reason },
        }
    };

    // Fact check on the restored text: invented numbers, names, clauses or
    // a dropped negation reject; ordinary rewording passes.
    if let Some(reason) = super::fact_check::unsupported_fact(input, &restored) {
        return GuardResult::Reject { reason };
    }
    GuardResult::Accept(restored)
}

/// True when the polished output still carries `word` (any case, anywhere)
/// at least as often as the input's protected spans need it. A protected
/// token that was only re-cased or moved by a clause reorder is present,
/// not removed.
fn present_elsewhere(word: &str, polished: &[&str], protected: &[ProtectedSpan]) -> bool {
    let key = bare_lower(word);
    let needed = protected
        .iter()
        .filter(|s| bare_lower(&s.word) == key)
        .count();
    let have = polished.iter().filter(|w| bare_lower(w) == key).count();
    have >= needed.max(1)
}

/// Restores changed protected tokens in place and returns the polished
/// tokens; `Err` when one was removed or too many were changed.
fn restore_protected(
    input_words: &[&str],
    polished_words: &[&str],
    protected: &[ProtectedSpan],
) -> Result<Vec<String>, String> {
    // LCS diff: map polished tokens back to input indices.
    let (_lcs_len, matched) = lcs_word_diff(input_words, polished_words);

    // For each protected span, find the polished token that maps to it.
    // A protected token is "changed" when an unmatched polished token sits
    // exactly at the span's input position (a substitution). It is "removed"
    // when no polished token maps to it at all. Changed tokens are restored in
    // place; a removed token rejects the whole output, because the model had
    // no word at that position to restore and reinsertion would either
    // duplicate a word or steal an adjacent insertion.
    let mut changes = 0usize;
    let mut restored: Vec<String> = polished_words.iter().map(|w| w.to_string()).collect();

    for span in protected {
        let mut found = None;
        for (pj, &mapped_i) in matched.iter().enumerate() {
            if mapped_i == Some(span.start) {
                found = Some(pj);
                break;
            }
        }
        match found {
            Some(pj) => {
                let polished_token = polished_words[pj];
                let original = span.word.as_str();
                if !bare_lower(polished_token).eq(&bare_lower(original)) {
                    let leading_punct: String = polished_token
                        .chars()
                        .take_while(|c| !c.is_alphanumeric())
                        .collect();
                    let trailing_punct: String = polished_token
                        .chars()
                        .rev()
                        .take_while(|c| !c.is_alphanumeric())
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    restored[pj] = format!("{leading_punct}{original}{trailing_punct}");
                    changes += 1;
                }
            }
            None => {
                // The LCS didn't match this input token. Check if there's an
                // unmatched polished token near the span's position — that's
                // a substitution (the model changed the token). Otherwise it
                // was removed.
                let mut substituted = false;
                for (pj, &mapped_i) in matched.iter().enumerate() {
                    if mapped_i.is_none() {
                        // This polished token is an insertion/substitution.
                        // It is a substitution only when it sits exactly at
                        // the protected span's input position. A word one
                        // position early is an insertion before the span
                        // ("Please definitely ask ..."), not a replacement
                        // for the missing token; treating it as one steals
                        // the inserted word and loses it.
                        let matched_before: usize =
                            matched[..pj].iter().filter(|m| m.is_some()).count();
                        if matched_before == span.start {
                            let polished_token = polished_words[pj];
                            let original = span.word.as_str();
                            if !bare_lower(polished_token).eq(&bare_lower(original)) {
                                let leading_punct: String = polished_token
                                    .chars()
                                    .take_while(|c| !c.is_alphanumeric())
                                    .collect();
                                let trailing_punct: String = polished_token
                                    .chars()
                                    .rev()
                                    .take_while(|c| !c.is_alphanumeric())
                                    .collect::<Vec<_>>()
                                    .into_iter()
                                    .rev()
                                    .collect();
                                restored[pj] = format!("{leading_punct}{original}{trailing_punct}");
                                changes += 1;
                                substituted = true;
                            }
                            break;
                        }
                    }
                }
                if !substituted && !present_elsewhere(&span.word, polished_words, protected) {
                    // Removed: reject. The polished output has no word at
                    // this position, so there is nothing safe to restore
                    // into; reinserting was tried and could duplicate the
                    // word or steal an adjacent insertion. Rejecting returns
                    // the rules-only input, which still contains the
                    // protected token exactly.
                    return Err(format!("protected token removed: {}", span.word));
                }
            }
        }
    }

    if changes > MAX_PROTECTED_CHANGES {
        return Err(format!(
            "protected: {changes} tokens changed > {MAX_PROTECTED_CHANGES}"
        ));
    }

    if changes > 0 {
        tracing::info!(
            changes,
            "guard: restored protected tokens in polished output"
        );
    }
    Ok(restored)
}

/// Puts `words` (the polished tokens, some restored) back into the polished
/// text's own whitespace, so a restore never flattens the line breaks of a
/// list or paragraphs.
fn rebuild_with_layout(polished: &str, words: &[String]) -> String {
    let mut out = String::with_capacity(polished.len() + 16);
    let mut rest = polished;
    for word in words {
        let start = rest
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(rest.len());
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        out.push_str(word);
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_protected_finds_numbers_urls_emails_code() {
        let input = "call 42 at https://example.com or dev@example.com or use parse_file or Kubernetes or API or main.rs";
        let spans = collect_protected(input, &[], &[]);
        let words: Vec<&str> = spans.iter().map(|s| s.word.as_str()).collect();
        assert!(words.contains(&"42"), "number: {words:?}");
        assert!(words.contains(&"https://example.com"), "url: {words:?}");
        assert!(words.contains(&"dev@example.com"), "email: {words:?}");
        assert!(words.contains(&"parse_file"), "snake_case: {words:?}");
        assert!(words.contains(&"Kubernetes"), "CamelCase: {words:?}");
        assert!(words.contains(&"API"), "ALL_CAPS: {words:?}");
        assert!(words.contains(&"main.rs"), "file ext: {words:?}");
    }

    #[test]
    fn collect_protected_finds_lexicon_terms() {
        let terms = vec!["Siobhan".to_string(), "Teletype".to_string()];
        let input = "Siobhan is using Teletype daily";
        let spans = collect_protected(input, &terms, &[]);
        let words: Vec<&str> = spans.iter().map(|s| s.word.as_str()).collect();
        assert!(words.contains(&"Siobhan"), "{words:?}");
        assert!(words.contains(&"Teletype"), "{words:?}");
    }

    #[test]
    fn collect_protected_finds_boost_terms() {
        let input = "the CherryPick feature is ready";
        let spans = collect_protected(input, &[], &["CherryPick"]);
        let words: Vec<&str> = spans.iter().map(|s| s.word.as_str()).collect();
        assert!(words.contains(&"CherryPick"), "{words:?}");
    }

    #[test]
    fn collect_protected_ignores_plain_words() {
        let input = "the quick brown fox";
        let spans = collect_protected(input, &[], &[]);
        assert!(spans.is_empty(), "{spans:?}");
    }

    #[test]
    fn name_not_fixable() {
        // "Siobhan" is protected; the model changes it to "Siobhan" (same) → no change.
        let terms = vec!["Siobhan".to_string()];
        let input = "Siobhan is here";
        let polished = "Siobhan is here";
        let protected = collect_protected(input, &terms, &[]);
        let result = restore_or_reject(input, polished, &protected);
        assert!(matches!(result, GuardResult::Accept(_)), "{result:?}");
    }

    #[test]
    fn name_restored_when_changed() {
        let terms = vec!["Siobhan".to_string()];
        let input = "Siobhan is here";
        // The model "corrects" the name.
        let polished = "Shivon is here";
        let protected = collect_protected(input, &terms, &[]);
        let result = restore_or_reject(input, polished, &protected);
        match result {
            GuardResult::Accept(text) => {
                assert!(text.contains("Siobhan"), "name must be restored: {text}");
                assert!(
                    !text.contains("Shivon"),
                    "misheard name must not survive: {text}"
                );
            }
            other => panic!("expected Accept with restore, got {other:?}"),
        }
    }

    #[test]
    fn number_restored_when_changed() {
        let input = "call 42 now";
        let polished = "call 43 now";
        let protected = collect_protected(input, &[], &[]);
        let result = restore_or_reject(input, polished, &protected);
        match result {
            GuardResult::Accept(text) => {
                assert!(text.contains("42"), "number must be restored: {text}");
                assert!(
                    !text.contains("43"),
                    "changed number must not survive: {text}"
                );
            }
            other => panic!("expected Accept with restore, got {other:?}"),
        }
    }

    #[test]
    fn url_restored_when_changed() {
        let input = "visit https://example.com today";
        let polished = "visit https://example.org today";
        let protected = collect_protected(input, &[], &[]);
        let result = restore_or_reject(input, polished, &protected);
        match result {
            GuardResult::Accept(text) => {
                assert!(
                    text.contains("https://example.com"),
                    "URL must be restored: {text}"
                );
            }
            other => panic!("expected Accept with restore, got {other:?}"),
        }
    }

    #[test]
    fn email_restored_when_changed() {
        let input = "email dev@example.com";
        let polished = "email dev@example.org";
        let protected = collect_protected(input, &[], &[]);
        let result = restore_or_reject(input, polished, &protected);
        match result {
            GuardResult::Accept(text) => {
                assert!(
                    text.contains("dev@example.com"),
                    "email must be restored: {text}"
                );
            }
            other => panic!("expected Accept with restore, got {other:?}"),
        }
    }

    #[test]
    fn code_identifier_restored_when_changed() {
        let input = "use parse_file in main.rs";
        let polished = "use parsefile in main.rs";
        let protected = collect_protected(input, &[], &[]);
        let result = restore_or_reject(input, polished, &protected);
        match result {
            GuardResult::Accept(text) => {
                assert!(
                    text.contains("parse_file"),
                    "snake_case must be restored: {text}"
                );
            }
            other => panic!("expected Accept with restore, got {other:?}"),
        }
    }

    #[test]
    fn more_than_three_protected_changes_rejects() {
        let terms = vec![
            "Siobhan".to_string(),
            "Teletype".to_string(),
            "CherryPick".to_string(),
            "Kubernetes".to_string(),
        ];
        let input = "Siobhan Teletype CherryPick Kubernetes";
        // The model changes all four to genuinely different words (not
        // case-only variants).
        let polished = "Shivon Telltype CherryPicked Kuber";
        let protected = collect_protected(input, &terms, &[]);
        let result = restore_or_reject(input, polished, &protected);
        assert!(
            matches!(result, GuardResult::Reject { .. }),
            "4 protected changes must reject: {result:?}"
        );
    }

    #[test]
    fn hallucinated_seven_word_phrase_rejects() {
        let input = "the file is in downloads";
        // A 7-word phrase entirely absent from the input.
        let polished =
            "the file is in downloads and the quarterly earnings report shows strong growth";
        let protected = collect_protected(input, &[], &[]);
        let result = restore_or_reject(input, polished, &protected);
        assert!(
            matches!(result, GuardResult::Reject { .. }),
            "7-word hallucinated phrase must reject: {result:?}"
        );
    }

    #[test]
    fn too_long_output_rejects() {
        let input = "hi";
        // 1.3 × 1 + 5 = 6.3 → 6. So > 6 words rejects.
        let polished = "one two three four five six seven";
        let protected = collect_protected(input, &[], &[]);
        let result = restore_or_reject(input, polished, &protected);
        assert!(
            matches!(result, GuardResult::Reject { .. }),
            "7 words from 1-word input must reject: {result:?}"
        );
    }

    #[test]
    fn benign_paraphrase_passes() {
        let input = "hello john can you send the proposal";
        let polished = "Hi John, could you send the proposal?";
        let protected = collect_protected(input, &[], &[]);
        let result = restore_or_reject(input, polished, &protected);
        assert!(
            matches!(result, GuardResult::Accept(_)),
            "benign paraphrase must pass: {result:?}"
        );
    }

    /// 50 benign paraphrase sentences must all pass the guard.
    #[test]
    fn benign_paraphrases_pass_50_sentences() {
        let cases: &[(&str, &str)] = &[
            ("the file is in downloads", "The file is in Downloads."),
            ("sounds good", "Sounds good."),
            ("on my way", "On my way."),
            ("yes let us do that", "Yes, let's do that."),
            (
                "the meeting is at three today",
                "The meeting is at 3 today.",
            ),
            ("i will call you later", "I will call you later."),
            ("thanks for the update", "Thanks for the update."),
            ("the report is ready", "The report is ready."),
            ("see you tomorrow", "See you tomorrow."),
            ("that works for me", "That works for me."),
            ("the deployment is complete", "The deployment is complete."),
            ("we should ship on friday", "We should ship on Friday."),
            ("the client wants a demo", "The client wants a demo."),
            (
                "i need the invoice by monday",
                "I need the invoice by Monday.",
            ),
            ("the server is down again", "The server is down again."),
            (
                "please review the pull request",
                "Please review the pull request.",
            ),
            ("the build failed on ci", "The build failed on CI."),
            (
                "can you pick up the dry cleaning",
                "Can you pick up the dry cleaning?",
            ),
            ("the presentation is at two", "The presentation is at 2."),
            ("i forgot the charger", "I forgot the charger."),
            ("the road is closed today", "The road is closed today."),
            ("we need more coffee", "We need more coffee."),
            ("the wifi is not working", "The Wi-Fi is not working."),
            ("please send the agenda", "Please send the agenda."),
            ("the train leaves at nine", "The train leaves at 9."),
            ("i am running late", "I am running late."),
            ("the package was delivered", "The package was delivered."),
            (
                "we should reschedule the call",
                "We should reschedule the call.",
            ),
            ("the airport is very busy", "The airport is very busy."),
            (
                "i will email you the details",
                "I will email you the details.",
            ),
            ("the store closes at ten", "The store closes at 10."),
            ("can you water the plants", "Can you water the plants?"),
            ("the concert starts at eight", "The concert starts at 8."),
            ("i need to buy some bread", "I need to buy some bread."),
            ("the meeting was cancelled", "The meeting was cancelled."),
            (
                "please confirm the reservation",
                "Please confirm the reservation.",
            ),
            ("the library opens at nine", "The library opens at 9."),
            ("i left my keys in the car", "I left my keys in the car."),
            (
                "the restaurant is fully booked",
                "The restaurant is fully booked.",
            ),
            (
                "we should leave before noon",
                "We should leave before noon.",
            ),
            ("the flight lands at six", "The flight lands at 6."),
            ("i will pick up the kids", "I will pick up the kids."),
            ("the gym is open until ten", "The gym is open until 10."),
            ("please forward the email", "Please forward the email."),
            ("the show starts at seven", "The show starts at 7."),
            (
                "i need to renew my passport",
                "I need to renew my passport.",
            ),
            (
                "the pharmacy is closed on sundays",
                "The pharmacy is closed on Sundays.",
            ),
            ("we can meet at the cafe", "We can meet at the cafe."),
            (
                "the train is delayed by an hour",
                "The train is delayed by an hour.",
            ),
        ];
        for (input, polished) in cases {
            let protected = collect_protected(input, &[], &[]);
            let result = restore_or_reject(input, polished, &protected);
            assert!(
                matches!(result, GuardResult::Accept(_)),
                "benign paraphrase must pass: input={input:?} polished={polished:?} got {result:?}"
            );
        }
    }

    #[test]
    fn case_only_change_is_not_a_protected_change() {
        // Sentence-initial lowercase word + a protected name. The polished
        // version capitalises the first word and keeps the name. The
        // capitalisation-only change must not be counted as a protected
        // change, and both words must be present in the output.
        let terms = vec!["Siobhan".to_string()];
        let input = "ask Siobhan to review the plan";
        let polished = "Ask Siobhan to review the plan.";
        let protected = collect_protected(input, &terms, &[]);
        let result = restore_or_reject(input, polished, &protected);
        match result {
            GuardResult::Accept(text) => {
                assert!(text.contains("Siobhan"), "name must be present: {text}");
                assert!(
                    text.to_lowercase().contains("ask"),
                    "verb must be present: {text}"
                );
            }
            other => panic!("case-only change must be accepted, got {other:?}"),
        }
    }

    #[test]
    fn removed_name_rejects() {
        // Stable lowercase prefix, name deleted.
        let terms = vec!["Siobhan".to_string()];
        let input = "please ask Siobhan to review the plan";
        let polished = "Please ask to review the plan.";
        let protected = collect_protected(input, &terms, &[]);
        let result = restore_or_reject(input, polished, &protected);
        assert!(
            matches!(result, GuardResult::Reject { .. }),
            "a removed protected name must reject, got {result:?}"
        );
    }

    #[test]
    fn removed_number_rejects() {
        // Stable prefix, number deleted.
        let input = "call 42 now";
        let polished = "Call now.";
        let protected = collect_protected(input, &[], &[]);
        let result = restore_or_reject(input, polished, &protected);
        assert!(
            matches!(result, GuardResult::Reject { .. }),
            "a removed protected number must reject, got {result:?}"
        );
    }

    #[test]
    fn sentence_initial_case_plus_removed_name_does_not_displace() {
        // The exact G9 case: input `ask Siobhan to review the plan` →
        // `Ask to review the plan.`. The result must NOT be
        // `Siobhan to review the plan.` (which drops the verb). A removed
        // token has no safe output position, so reject.
        let terms = vec!["Siobhan".to_string()];
        let input = "ask Siobhan to review the plan";
        let polished = "Ask to review the plan.";
        let protected = collect_protected(input, &terms, &[]);
        let result = restore_or_reject(input, polished, &protected);
        assert!(
            matches!(result, GuardResult::Reject { .. }),
            "removed name after case-only change must reject, got {result:?}"
        );
    }

    #[test]
    fn removed_name_after_insertion_rejects_instead_of_stealing_it() {
        // The model inserts "definitely" before the verb and drops the name.
        // "definitely" must not be treated as a substitution for "Siobhan":
        // doing that loses the inserted word and corrupts the sentence.
        let terms = vec!["Siobhan".to_string()];
        let input = "please ask Siobhan to review the plan";
        let polished = "Please definitely ask to review the plan.";
        let protected = collect_protected(input, &terms, &[]);
        let result = restore_or_reject(input, polished, &protected);
        assert!(
            matches!(result, GuardResult::Reject { .. }),
            "removed name after an insertion must reject, got {result:?}"
        );
    }

    #[test]
    fn lcs_word_diff_basic() {
        let input = vec!["a", "b", "c"];
        let polished = vec!["a", "x", "c", "d"];
        let (lcs, matched) = lcs_word_diff(&input, &polished);
        assert_eq!(lcs, 2, "LCS of [a,b,c] and [a,x,c,d] is 2");
        assert_eq!(matched, vec![Some(0), None, Some(2), None]);
    }

    #[test]
    fn lcs_word_diff_empty() {
        let (lcs, matched) = lcs_word_diff(&[], &["a", "b"]);
        assert_eq!(lcs, 0);
        assert_eq!(matched, vec![None, None]);
    }

    // ── False-rejection regressions (synthetic, live shape) ─────────────────
    //
    // Live traces: 22 to 36 s dictations (about 60 words) fell back to raw
    // text with `guard: protected token removed: Just` and
    // `guard: hallucination: phrase absent from input`. The texts below are
    // synthetic equivalents of the same shape, not the owner's words.

    fn guard(input: &str, polished: &str) -> GuardResult {
        let protected = collect_protected(input, &[], &[]);
        restore_or_reject(input, polished, &protected)
    }

    fn assert_accepts(input: &str, polished: &str) -> String {
        match guard(input, polished) {
            GuardResult::Accept(text) => text,
            other => panic!("legitimate rewording must be accepted, got {other:?}"),
        }
    }

    fn assert_rejects(input: &str, polished: &str) -> String {
        match guard(input, polished) {
            GuardResult::Reject { reason } => reason,
            GuardResult::Accept(text) => panic!("must reject, got accepted output: {text:?}"),
        }
    }

    /// 60-word spoken paragraph, ASR-capitalised, two sentences start with
    /// "Just" and others with "So" / "Also". The model drops the fillers.
    const LONG_JUST_INPUT: &str = "Just wanted to give you a quick update on the \
        migration. So um we finished the first batch yesterday and the second batch \
        is going to run tonight. Also I think we should probably move the review to \
        Thursday because the lead is out on Wednesday. Just let me know if that works \
        for you and I will update the calendar invite.";
    const LONG_JUST_POLISHED: &str = "I wanted to give you a quick update on the \
        migration. We finished the first batch yesterday, and the second batch will \
        run tonight. I think we should move the review to Thursday because the lead is \
        out on Wednesday. Let me know if that works for you, and I will update the \
        calendar invite.";

    #[test]
    fn sentence_initial_capitalised_filler_is_not_protected() {
        let spans = collect_protected(LONG_JUST_INPUT, &[], &[]);
        let words: Vec<&str> = spans.iter().map(|s| s.word.as_str()).collect();
        for filler in ["Just", "So", "Also"] {
            assert!(
                !words.contains(&filler),
                "sentence-initial {filler:?} must not be protected: {words:?}"
            );
        }
        // Mid-sentence capitalised words keep their protection.
        assert!(words.contains(&"Thursday"), "{words:?}");
        assert!(words.contains(&"Wednesday."), "{words:?}");
    }

    #[test]
    fn long_dictation_dropping_sentence_initial_just_is_accepted() {
        let text = assert_accepts(LONG_JUST_INPUT, LONG_JUST_POLISHED);
        assert!(
            text.contains("Thursday") && text.contains("Wednesday"),
            "{text}"
        );
    }

    #[test]
    fn sentence_initial_word_that_is_also_a_mid_sentence_name_stays_protected() {
        // "Will" is capitalised mid-sentence, so it is a name: the
        // sentence-initial occurrence keeps its protection too.
        let input = "So I asked Will about the budget. Will said the numbers look fine.";
        let spans = collect_protected(input, &[], &[]);
        let count = spans
            .iter()
            .filter(|s| bare_lower(&s.word) == "will")
            .count();
        assert_eq!(count, 2, "{spans:?}");
        let reason = assert_rejects(input, "I asked about the budget. They said it looks fine.");
        assert!(reason.contains("Will"), "{reason}");
    }

    /// Replay shape (2026-11-30): ASR capitalised an ordinary word after a
    /// comma ("okay, What we need"), the model dropped it, and the whole
    /// polish was rejected as a removed name.
    #[test]
    fn mid_sentence_capitalised_common_word_is_not_a_name() {
        let input = "okay so the build is green, What we need now is a review from \
            the platform team, and This should be quick because the change is small.";
        let spans = collect_protected(input, &[], &[]);
        assert!(
            spans
                .iter()
                .all(|s| !matches!(bare_lower(&s.word).as_str(), "what" | "this")),
            "{spans:?}"
        );
        assert_accepts(
            input,
            "The build is green. We now need a review from the platform team, which \
             should be quick because the change is small.",
        );
    }

    #[test]
    fn names_that_are_also_common_words_stay_protected() {
        let input = "please send the slides to Will before the call tomorrow";
        let spans = collect_protected(input, &[], &[]);
        let words: Vec<String> = spans.iter().map(|s| bare_lower(&s.word)).collect();
        assert!(words.contains(&"will".to_string()), "{words:?}");
        assert_rejects(input, "Please send the slides before the call tomorrow.");
    }

    #[test]
    fn restoring_a_name_keeps_the_list_layout() {
        let input = "ask Priya for the logs and then restart the worker";
        let polished = "- Ask Pria for the logs.\n- Restart the worker.";
        let text = assert_accepts(input, polished);
        assert_eq!(text, "- Ask Priya for the logs.\n- Restart the worker.");
    }

    #[test]
    fn re_cased_and_reordered_protected_name_is_not_removed() {
        // The name moves to the front of the sentence (clause reorder). It is
        // still present, so it was not removed.
        let input = "we moved the cache to Postgres last week because it kept timing out";
        let polished = "Because it kept timing out, we moved the cache to postgres last week.";
        assert_accepts(input, polished);
        let input2 = "the deploy finished fine but Priya still has to sign off on it";
        let polished2 = "Priya still has to sign off, but the deploy finished fine.";
        assert_accepts(input2, polished2);
    }

    /// Contractions, tense fix and a reworded quantity ("another few days" to
    /// "several more days") give a 7-word polished window with no input word
    /// in it, which the old whole-phrase check rejected.
    #[test]
    fn long_rewording_with_contractions_and_tense_is_not_a_hallucination() {
        let input = "ok so quick update on the launch um we're kinda behind cause the \
            vendor's shipment got stuck at customs and honestly it's gonna take another \
            few days so let's push the announcement to next week and i'll ping marketing \
            today so they've got time to redo the banners and stuff before then";
        let polished = "Quick update on the launch: we are slightly behind because the \
            vendor's shipment got stuck at customs. Honestly, I expect it will need \
            several more days, so let's push the announcement to next week. I will ping \
            marketing today so they have time to redo the banners before then.";
        assert_accepts(input, polished);
    }

    #[test]
    fn tense_fix_and_clause_reorder_is_accepted() {
        let input = "so um yesterday we finish the first batch and the team is happy with \
            it but the second batch is gonna run tonight because the servers are busy \
            during the day and i think we should tell the client that the report comes \
            on friday not thursday";
        let polished = "We finished the first batch yesterday, and the team was happy with \
            it. Because the servers are busy during the day, the second batch will run \
            tonight. I think we should tell the client that the report will come on \
            Friday, not Thursday.";
        assert_accepts(input, polished);
    }

    // ── Negative tests: the guard must still protect facts ──────────────────

    #[test]
    fn changed_number_in_long_paragraph_never_survives() {
        let input = "so the invoice from the vendor came in at 450 dollars and i think we \
            should pay it this week because they gave us a discount last time";
        let polished = "The invoice from the vendor came in at 540 dollars. I think we \
            should pay it this week because they gave us a discount last time.";
        match guard(input, polished) {
            GuardResult::Accept(text) => {
                assert!(text.contains("450") && !text.contains("540"), "{text}")
            }
            GuardResult::Reject { .. } => {}
        }
    }

    #[test]
    fn invented_number_rejects() {
        let input = "we have a few servers in the east region and they are all healthy";
        let reason = assert_rejects(
            input,
            "We have 3 servers in the east region, and they are all healthy.",
        );
        assert!(reason.contains("number"), "{reason}");
    }

    #[test]
    fn invented_name_rejects() {
        let input = "can you send the deck to the client before the meeting tomorrow";
        let reason = assert_rejects(
            input,
            "Can you send the deck to Marcus before the meeting tomorrow?",
        );
        assert!(reason.contains("Marcus"), "{reason}");
    }

    #[test]
    fn dropped_negation_rejects() {
        let input = "we should not deploy on friday because half the team is away";
        let reason = assert_rejects(
            input,
            "We should deploy on Friday because half the team is away.",
        );
        assert!(reason.contains("negation"), "{reason}");
        // A contraction keeps the negation and is fine.
        assert_accepts(
            input,
            "We shouldn't deploy on Friday because half the team is away.",
        );
    }

    #[test]
    fn stuttered_negation_collapsed_once_is_accepted() {
        let input = "i do not i do not want to move the meeting";
        assert_accepts(input, "I do not want to move the meeting.");
    }

    #[test]
    fn added_fact_sentence_rejects() {
        let input = "we shipped the release this morning";
        let reason = assert_rejects(
            input,
            "We shipped the release this morning. All customers have confirmed the upgrade.",
        );
        assert!(reason.contains("hallucination"), "{reason}");
    }

    #[test]
    fn no_protected_tokens_accepts_polished() {
        let input = "the quick brown fox";
        let polished = "The quick brown fox.";
        let protected = collect_protected(input, &[], &[]);
        assert!(protected.is_empty());
        let result = restore_or_reject(input, polished, &protected);
        assert!(matches!(result, GuardResult::Accept(_)), "{result:?}");
    }
}
