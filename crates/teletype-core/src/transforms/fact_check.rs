//! Fact check for the polish guard.
//!
//! Replaces the old whole-phrase hallucination check (any 7-word polished
//! window with no input word in it), which rejected ordinary Standard-polish
//! rewording of long takes: contractions expanded ("it's gonna" to "it
//! will"), verb tense fixed ("go" to "went"), clauses reordered. Those
//! windows share meaning with the input but not surface words.
//!
//! The check now compares what carries facts, after normalising contractions
//! and inflection:
//! - numbers: a digit group in the output must appear in the input, unless
//!   the input spells numbers out (the model may write "three" as "3");
//! - names: a capitalised mid-sentence output word must be supported by the
//!   input (any case), so an invented name is rejected;
//! - negation: the output must keep every negation the input has
//!   (stutters such as "do not i do not" count once);
//! - invented clauses: six consecutive unsupported content words, or an
//!   output sentence with three or more content words none of which the
//!   input supports, is an invented fact.

use std::collections::HashSet;

use super::guard::{is_list_marker, is_sentence_initial};

/// Consecutive unsupported content words that count as an invented phrase.
const MAX_UNSUPPORTED_RUN: usize = 6;
/// Content words a fully unsupported output sentence needs to count as an
/// invented fact sentence.
const MIN_INVENTED_SENTENCE_WORDS: usize = 3;
/// Shared prefix length that counts as the same word family
/// ("finalise"/"finalize", "strong"/"strength").
const FAMILY_PREFIX: usize = 5;
/// Negations closer than this many words apart are one stuttered negation.
const NEGATION_STUTTER_WINDOW: usize = 4;

const STOPWORDS: &[&str] = &[
    "a",
    "about",
    "above",
    "actually",
    "after",
    "again",
    "all",
    "also",
    "am",
    "an",
    "and",
    "any",
    "anyway",
    "are",
    "as",
    "at",
    "basically",
    "be",
    "because",
    "been",
    "before",
    "being",
    "both",
    "but",
    "by",
    "can",
    "could",
    "did",
    "do",
    "does",
    "doing",
    "done",
    "each",
    "else",
    "even",
    "ever",
    "every",
    "for",
    "from",
    "get",
    "go",
    "going",
    "got",
    "had",
    "has",
    "have",
    "having",
    "he",
    "hello",
    "her",
    "here",
    "hers",
    "hey",
    "hi",
    "him",
    "his",
    "honestly",
    "how",
    "i",
    "if",
    "in",
    "into",
    "is",
    "it",
    "its",
    "just",
    "kind",
    "know",
    "let",
    "like",
    "literally",
    "make",
    "may",
    "maybe",
    "me",
    "might",
    "mine",
    "more",
    "most",
    "much",
    "must",
    "my",
    "need",
    "now",
    "of",
    "off",
    "oh",
    "okay",
    "on",
    "once",
    "one",
    "only",
    "or",
    "other",
    "our",
    "ours",
    "out",
    "over",
    "please",
    "pretty",
    "probably",
    "quite",
    "rather",
    "really",
    "right",
    "say",
    "shall",
    "she",
    "should",
    "so",
    "some",
    "sort",
    "still",
    "such",
    "sure",
    "than",
    "thank",
    "thanks",
    "that",
    "the",
    "their",
    "theirs",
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
    "to",
    "too",
    "uh",
    "um",
    "up",
    "us",
    "very",
    "want",
    "was",
    "way",
    "we",
    "well",
    "were",
    "what",
    "when",
    "where",
    "whether",
    "which",
    "while",
    "who",
    "whom",
    "why",
    "will",
    "with",
    "would",
    "yeah",
    "yes",
    "yet",
    "you",
    "your",
    "yours",
];

const NUMBER_WORDS: &[&str] = &[
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
    "thirty",
    "forty",
    "fifty",
    "sixty",
    "seventy",
    "eighty",
    "ninety",
    "hundred",
    "thousand",
    "million",
    "billion",
    "first",
    "second",
    "third",
    "fourth",
    "fifth",
    "sixth",
    "seventh",
    "eighth",
    "ninth",
    "tenth",
    "twelfth",
    "twentieth",
    "half",
    "dozen",
    "quarter",
    "double",
    "twice",
];

const NEGATIONS: &[&str] = &[
    "not", "never", "nothing", "nobody", "none", "neither", "nor", "nowhere", "without",
];

const IRREGULAR: &[(&str, &str)] = &[
    ("went", "go"),
    ("gone", "go"),
    ("was", "be"),
    ("were", "be"),
    ("been", "be"),
    ("is", "be"),
    ("are", "be"),
    ("am", "be"),
    ("had", "have"),
    ("has", "have"),
    ("did", "do"),
    ("does", "do"),
    ("done", "do"),
    ("said", "say"),
    ("says", "say"),
    ("made", "make"),
    ("took", "take"),
    ("taken", "take"),
    ("got", "get"),
    ("gotten", "get"),
    ("came", "come"),
    ("saw", "see"),
    ("seen", "see"),
    ("told", "tell"),
    ("thought", "think"),
    ("bought", "buy"),
    ("brought", "bring"),
    ("sent", "send"),
    ("spent", "spend"),
    ("left", "leave"),
    ("felt", "feel"),
    ("kept", "keep"),
    ("met", "meet"),
    ("ran", "run"),
    ("wrote", "write"),
    ("written", "write"),
    ("gave", "give"),
    ("given", "give"),
    ("knew", "know"),
    ("known", "know"),
    ("found", "find"),
    ("began", "begin"),
    ("begun", "begin"),
    ("broke", "break"),
    ("broken", "break"),
    ("chose", "choose"),
    ("chosen", "choose"),
    ("ate", "eat"),
    ("eaten", "eat"),
    ("fell", "fall"),
    ("fallen", "fall"),
    ("forgot", "forget"),
    ("forgotten", "forget"),
    ("built", "build"),
    ("paid", "pay"),
    ("sold", "sell"),
    ("held", "hold"),
    ("stood", "stand"),
    ("understood", "understand"),
    ("lost", "lose"),
    ("meant", "mean"),
    ("heard", "hear"),
    ("taught", "teach"),
    ("caught", "catch"),
    ("sat", "sit"),
    ("won", "win"),
    ("drove", "drive"),
    ("driven", "drive"),
    ("spoke", "speak"),
    ("spoken", "speak"),
    ("woke", "wake"),
    ("became", "become"),
    ("led", "lead"),
    ("read", "read"),
    ("put", "put"),
    ("set", "set"),
    ("cut", "cut"),
    ("hit", "hit"),
    ("let", "let"),
    ("children", "child"),
    ("people", "person"),
    ("men", "man"),
    ("women", "woman"),
];

/// Lowercases a word, unifies apostrophes, strips surrounding punctuation and
/// expands contractions and spoken reductions into their parts.
fn normalise(word: &str) -> Vec<String> {
    let lower = word.replace(['\u{2019}', '\u{2018}'], "'").to_lowercase();
    let bare = lower.trim_matches(|c: char| !c.is_alphanumeric());
    if bare.is_empty() {
        return Vec::new();
    }
    let mut parts = Vec::new();
    for piece in bare.split(['-', '/']).filter(|p| !p.is_empty()) {
        parts.extend(expand(piece));
    }
    parts
}

fn expand(w: &str) -> Vec<String> {
    let fixed: Option<&[&str]> = match w {
        "won't" => Some(&["will", "not"]),
        "can't" | "cannot" => Some(&["can", "not"]),
        "shan't" => Some(&["shall", "not"]),
        "ain't" => Some(&["is", "not"]),
        "gonna" => Some(&["going", "to"]),
        "wanna" => Some(&["want", "to"]),
        "gotta" => Some(&["got", "to"]),
        "kinda" => Some(&["kind", "of"]),
        "sorta" => Some(&["sort", "of"]),
        "lemme" => Some(&["let", "me"]),
        "gimme" => Some(&["give", "me"]),
        "dunno" => Some(&["do", "not", "know"]),
        "cause" | "cuz" | "coz" => Some(&["because"]),
        "ok" => Some(&["okay"]),
        "mr" => Some(&["mister"]),
        "mrs" => Some(&["missus"]),
        "dr" => Some(&["doctor"]),
        _ => None,
    };
    if let Some(parts) = fixed {
        return parts.iter().map(|p| p.to_string()).collect();
    }
    const SUFFIXES: &[(&str, &str)] = &[
        ("n't", "not"),
        ("'re", "are"),
        ("'ve", "have"),
        ("'ll", "will"),
        ("'d", "would"),
        ("'m", "am"),
        ("'s", "is"),
    ];
    for (suffix, full) in SUFFIXES {
        if let Some(base) = w.strip_suffix(suffix) {
            if !base.is_empty() {
                return vec![base.trim_end_matches('\'').to_string(), full.to_string()];
            }
        }
    }
    vec![w.trim_matches('\'').to_string()]
}

/// A crude inflection stem: irregular forms map to their base; regular
/// suffixes (-s, -es, -ed, -ing, -ly) are stripped; a doubled final
/// consonant and a final "e" are dropped so "move"/"moved" and
/// "run"/"running" share a stem.
fn stem(w: &str) -> String {
    if let Some((_, base)) = IRREGULAR.iter().find(|(form, _)| *form == w) {
        return (*base).to_string();
    }
    let n = w.len();
    let mut s = if n > 4 && (w.ends_with("ies") || w.ends_with("ied")) {
        format!("{}y", &w[..n - 3])
    } else if n > 5 && w.ends_with("ing") {
        w[..n - 3].to_string()
    } else if ["ed", "ches", "shes", "sses", "xes"]
        .iter()
        .any(|e| n > 4 && w.ends_with(e))
        || (n > 5 && w.ends_with("ly"))
    {
        // Two-byte ASCII suffix: "-ed", the "-es" of a sibilant plural, "-ly".
        w[..n - 2].to_string()
    } else if n > 3 && w.ends_with('s') && !["ss", "us", "is"].iter().any(|e| w.ends_with(e)) {
        w[..n - 1].to_string()
    } else {
        w.to_string()
    };
    let bytes = s.as_bytes();
    if s.len() > 3 {
        let (a, b) = (bytes[s.len() - 2], bytes[s.len() - 1]);
        if a == b && !matches!(b, b'l' | b's' | b'e' | b'o') && b.is_ascii_alphabetic() {
            s.pop();
        }
    }
    if s.len() > 3 && s.ends_with('e') {
        s.pop();
    }
    s
}

fn is_stopword(w: &str) -> bool {
    STOPWORDS.contains(&w) || NEGATIONS.contains(&w)
}

fn is_number_word(w: &str) -> bool {
    NUMBER_WORDS.contains(&w)
}

/// Digit groups in a token, with thousands separators removed:
/// "$450,000" gives ["450000"], "9:15" gives ["9", "15"].
fn digit_groups(token: &str) -> Vec<String> {
    let chars: Vec<char> = token.chars().collect();
    let mut cleaned = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let between_digits = i > 0
            && i + 1 < chars.len()
            && chars[i - 1].is_ascii_digit()
            && chars[i + 1].is_ascii_digit();
        if c == ',' && between_digits {
            continue;
        }
        cleaned.push(c);
    }
    cleaned
        .split(|c: char| !c.is_ascii_digit())
        .filter(|g| !g.is_empty())
        .map(|g| g.trim_start_matches('0').to_string())
        .map(|g| if g.is_empty() { "0".to_string() } else { g })
        .collect()
}

/// What the input supports: word stems, squashed forms and initials.
struct Support {
    stems: HashSet<String>,
    long_prefixes: HashSet<String>,
    squashed: HashSet<String>,
    initials: String,
    digits: HashSet<String>,
    spells_numbers: bool,
    negations: usize,
}

impl Support {
    fn from_input(input: &str) -> Self {
        let words: Vec<&str> = input.split_whitespace().collect();
        let mut parts: Vec<String> = Vec::new();
        let mut squashed = HashSet::new();
        let mut digits = HashSet::new();
        for w in &words {
            let s: String = w.chars().filter(|c| c.is_alphanumeric()).collect();
            squashed.insert(s.to_lowercase());
            digits.extend(digit_groups(w));
            parts.extend(normalise(w));
        }
        let stems: HashSet<String> = parts.iter().map(|p| stem(p)).collect();
        let long_prefixes = stems
            .iter()
            .filter(|s| s.chars().count() >= FAMILY_PREFIX)
            .map(|s| s.chars().take(FAMILY_PREFIX).collect())
            .collect();
        let initials = parts.iter().filter_map(|p| p.chars().next()).collect();
        Support {
            stems,
            long_prefixes,
            squashed,
            initials,
            digits,
            spells_numbers: parts.iter().any(|p| is_number_word(p)),
            negations: count_negations(&parts),
        }
    }

    fn supports_part(&self, part: &str) -> bool {
        let s = stem(part);
        if self.stems.contains(&s) || self.stems.contains(part) {
            return true;
        }
        s.chars().count() >= FAMILY_PREFIX
            && self
                .long_prefixes
                .contains(&s.chars().take(FAMILY_PREFIX).collect::<String>())
    }

    /// A capitalised output word is supported when the input has the same
    /// word in any case, spelling ("wifi" for "Wi-Fi"), or as initials
    /// ("PR" for "pull request").
    fn supports_name(&self, word: &str) -> bool {
        let squashed: String = word
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase();
        if squashed.is_empty() || self.squashed.contains(&squashed) {
            return true;
        }
        let parts = normalise(word);
        if !parts.is_empty() && parts.iter().all(|p| self.supports_part(p)) {
            return true;
        }
        let is_acronym = word
            .trim_matches(|c: char| !c.is_alphanumeric())
            .chars()
            .all(|c| c.is_ascii_uppercase());
        is_acronym && squashed.len() >= 2 && self.initials.contains(&squashed)
    }
}

fn count_negations(parts: &[String]) -> usize {
    let mut count = 0;
    let mut last: Option<usize> = None;
    for (i, p) in parts.iter().enumerate() {
        if NEGATIONS.contains(&p.as_str()) {
            if last.is_none_or(|l| i - l > NEGATION_STUTTER_WINDOW) {
                count += 1;
            }
            last = Some(i);
        }
    }
    count
}

/// Returns a rejection reason when `polished` states a fact the input does
/// not support, or drops a negation; `None` when it is a faithful rewording.
pub(crate) fn unsupported_fact(input: &str, polished: &str) -> Option<String> {
    let support = Support::from_input(input);
    let mut all_parts: Vec<String> = Vec::new();
    let mut run = 0usize;
    let mut sentence_content = 0usize;
    let mut sentence_supported = false;

    for line in polished.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        for (i, w) in words.iter().enumerate() {
            let list_marker = i == 0 && is_list_marker(w);
            if !list_marker {
                for g in digit_groups(w) {
                    if !support.digits.contains(&g) && !support.spells_numbers {
                        return Some(format!("hallucination: number absent from input: {w}"));
                    }
                }
            }
            let parts = normalise(w);
            let capitalised = w
                .trim_start_matches(|c: char| !c.is_alphanumeric())
                .chars()
                .next()
                .is_some_and(|c| c.is_uppercase());
            if capitalised
                && !is_sentence_initial(&words, i)
                && parts.first().is_some_and(|p| p != "i")
                && !support.supports_name(w)
            {
                return Some(format!("hallucination: name absent from input: {w}"));
            }
            for p in &parts {
                if is_stopword(p) || is_number_word(p) || p.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                sentence_content += 1;
                if support.supports_part(p) {
                    run = 0;
                    sentence_supported = true;
                } else {
                    run += 1;
                    if run >= MAX_UNSUPPORTED_RUN {
                        return Some("hallucination: phrase absent from input".into());
                    }
                }
            }
            all_parts.extend(parts);
            let ends_sentence = w
                .trim_end_matches(['"', '\u{201D}', '\'', '\u{2019}', ')'])
                .ends_with(['.', '!', '?']);
            if ends_sentence {
                if invented_sentence(sentence_content, sentence_supported) {
                    return Some("hallucination: sentence absent from input".into());
                }
                sentence_content = 0;
                sentence_supported = false;
            }
        }
    }
    if invented_sentence(sentence_content, sentence_supported) {
        return Some("hallucination: sentence absent from input".into());
    }
    if count_negations(&all_parts) < support.negations {
        return Some("negation dropped from input".into());
    }
    None
}

fn invented_sentence(content: usize, supported: bool) -> bool {
    content >= MIN_INVENTED_SENTENCE_WORDS && !supported
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stems_unify_inflections() {
        assert_eq!(stem("moved"), stem("move"));
        assert_eq!(stem("running"), stem("run"));
        assert_eq!(stem("finished"), stem("finish"));
        assert_eq!(stem("went"), stem("go"));
        assert_eq!(stem("batches"), stem("batch"));
        assert_eq!(stem("updated"), stem("update"));
    }

    #[test]
    fn contractions_expand() {
        assert_eq!(normalise("We're"), vec!["we", "are"]);
        assert_eq!(normalise("won't,"), vec!["will", "not"]);
        assert_eq!(normalise("shouldn\u{2019}t"), vec!["should", "not"]);
        assert_eq!(normalise("gonna"), vec!["going", "to"]);
    }

    #[test]
    fn digit_groups_drop_separators() {
        assert_eq!(digit_groups("$450,000."), vec!["450000"]);
        assert_eq!(digit_groups("9:15"), vec!["9", "15"]);
    }

    #[test]
    fn spelled_numbers_support_digits() {
        assert_eq!(
            unsupported_fact(
                "the meeting is at three today",
                "The meeting is at 3 today."
            ),
            None
        );
    }

    #[test]
    fn numbered_list_markers_are_not_invented_numbers() {
        assert_eq!(
            unsupported_fact(
                "buy eggs milk and bread",
                "Buy:\n1. Eggs\n2. Milk\n3. Bread"
            ),
            None
        );
    }

    #[test]
    fn spoken_title_abbreviation_is_supported() {
        assert_eq!(
            unsupported_fact("ask mister smith about it", "Ask Mr. Smith about it."),
            None
        );
    }

    #[test]
    fn acronym_from_initials_is_supported() {
        assert_eq!(
            unsupported_fact("please review the pull request", "Please review the PR."),
            None
        );
    }
}
