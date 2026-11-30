//! Deterministic style formatting pass (spec C3 item 4).
//!
//! Style phrases never reach a fixed-behaviour or cleanup-only model, so a
//! style picked on those models would be an inert control. This pass is what
//! makes Formal, Casual and Very casual visible on every model and measurable
//! in the G2 to G4 evals. It touches only:
//!
//! - the case of the first letter of a sentence;
//! - the standalone pronoun "i" (Formal capitalizes it);
//! - the final period of the text.
//!
//! It never adds, removes or reorders a word. Very casual never lowercases a
//! name, an acronym or the pronoun I: a sentence-start word is lowercased only
//! when it is a common English word in title case and is not a protected term
//! (dictionary words, on-screen names). Auto and Excited are left alone:
//! Auto keeps the speaker's tone and Excited has no safe deterministic rule.
//!
//! English only; the pipeline gates the call on the take's language.

use super::capitalization::{ends_sentence, is_opening, ABBREVIATIONS};
use crate::style_category::{StyleCategory, StyleTone};

/// Common English words that may open a sentence and are never names. Very
/// casual lowercases only these. Words that double as first names (Will,
/// May, Mark, Bill, Grace, Frank) are deliberately absent.
const COMMON_STARTERS: &[&str] = &[
    "a",
    "about",
    "actually",
    "after",
    "again",
    "all",
    "also",
    "already",
    "always",
    "an",
    "and",
    "any",
    "anyway",
    "are",
    "as",
    "at",
    "back",
    "be",
    "because",
    "before",
    "but",
    "by",
    "call",
    "can",
    "can't",
    "check",
    "come",
    "cool",
    "could",
    "did",
    "didn't",
    "do",
    "does",
    "doesn't",
    "don't",
    "even",
    "every",
    "everything",
    "feel",
    "first",
    "for",
    "from",
    "get",
    "give",
    "go",
    "going",
    "gonna",
    "good",
    "got",
    "great",
    "had",
    "haha",
    "has",
    "have",
    "he",
    "he's",
    "hello",
    "her",
    "here",
    "here's",
    "hey",
    "hi",
    "his",
    "honestly",
    "hope",
    "how",
    "i'm",
    "if",
    "in",
    "is",
    "isn't",
    "it",
    "it's",
    "its",
    "just",
    "let",
    "let's",
    "like",
    "lol",
    "looks",
    "love",
    "make",
    "maybe",
    "my",
    "need",
    "never",
    "next",
    "nice",
    "no",
    "nope",
    "not",
    "nothing",
    "now",
    "of",
    "oh",
    "ok",
    "okay",
    "on",
    "one",
    "or",
    "our",
    "out",
    "please",
    "quick",
    "really",
    "remember",
    "see",
    "send",
    "she",
    "she's",
    "should",
    "since",
    "so",
    "some",
    "something",
    "sorry",
    "sounds",
    "still",
    "sure",
    "take",
    "tell",
    "thank",
    "thanks",
    "that",
    "that's",
    "the",
    "their",
    "then",
    "there",
    "there's",
    "these",
    "they",
    "they're",
    "think",
    "this",
    "those",
    "to",
    "today",
    "tomorrow",
    "tonight",
    "totally",
    "two",
    "up",
    "very",
    "want",
    "was",
    "wasn't",
    "we",
    "we'll",
    "we're",
    "we've",
    "well",
    "were",
    "what",
    "what's",
    "when",
    "where",
    "which",
    "who",
    "why",
    "with",
    "would",
    "yeah",
    "yep",
    "yes",
    "yesterday",
    "you",
    "you'll",
    "you're",
    "your",
];

/// Applies `tone` to `text`. `category` decides whether Casual drops the
/// final period (only in messaging categories). `protected` holds names and
/// terms whose case must never change. Total and idempotent.
pub fn apply_style_format(
    text: &str,
    tone: StyleTone,
    category: Option<StyleCategory>,
    protected: &[String],
) -> String {
    match tone {
        StyleTone::Auto | StyleTone::Excited => text.to_string(),
        StyleTone::Formal => ensure_final_period(&capitalize_pronoun_i(&map_sentence_starts(
            text,
            capitalize_word,
        ))),
        StyleTone::Casual => {
            if category.is_some_and(StyleCategory::is_messaging) {
                drop_final_period(text)
            } else {
                text.to_string()
            }
        }
        StyleTone::VeryCasual => {
            drop_final_period(&map_sentence_starts(text, |w| lowercase_word(w, protected)))
        }
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphabetic() || c == '\'' || c == '’'
}

fn is_bullet(chars: &[char], i: usize) -> bool {
    matches!(chars[i], '-' | '*' | '•') && chars.get(i + 1).is_some_and(|c| c.is_whitespace())
}

/// Walks the text and hands the first word of every sentence, line and bullet
/// to `f`, which returns the word to write. Every other character is copied
/// unchanged. A title's period ("Dr.") does not open a sentence here: the
/// next word is a name.
fn map_sentence_starts(text: &str, f: impl Fn(&str) -> String) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at_start = true;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            out.push(c);
            if c == '\n' {
                at_start = true;
            }
            i += 1;
            continue;
        }
        if at_start && (is_opening(c) || is_bullet(&chars, i)) {
            out.push(c);
            i += 1;
            continue;
        }
        if at_start && c.is_alphabetic() {
            let end = (i..chars.len())
                .find(|&j| !is_word_char(chars[j]))
                .unwrap_or(chars.len());
            let word: String = chars[i..end].iter().collect();
            out.push_str(&f(&word));
            at_start = false;
            i = end;
            continue;
        }
        out.push(c);
        at_start = ends_sentence(&chars, i);
        i += 1;
    }
    out
}

/// Formal: uppercase a lowercase lead, unless the word has an inner capital
/// (iPhone, eBay), which is a brand spelling and stays as written.
fn capitalize_word(word: &str) -> String {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let rest: String = chars.collect();
    if first.is_ascii_lowercase() && !rest.chars().any(char::is_uppercase) {
        format!("{}{rest}", first.to_ascii_uppercase())
    } else {
        word.to_string()
    }
}

fn is_pronoun_i(word: &str) -> bool {
    let w = word.replace('’', "'");
    w == "I" || w.starts_with("I'")
}

/// Very casual: lowercase a title-case common word. Never a name, an acronym,
/// a protected term or the pronoun I.
fn lowercase_word(word: &str, protected: &[String]) -> String {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let rest: String = chars.collect();
    let title_case = first.is_ascii_uppercase() && !rest.chars().any(char::is_uppercase);
    if !title_case || is_pronoun_i(word) {
        return word.to_string();
    }
    if protected
        .iter()
        .any(|p| p.trim().eq_ignore_ascii_case(word) || p.trim() == word)
    {
        return word.to_string();
    }
    let lower = word.to_ascii_lowercase().replace('’', "'");
    if COMMON_STARTERS.contains(&lower.as_str()) {
        format!("{}{rest}", first.to_ascii_lowercase())
    } else {
        word.to_string()
    }
}

/// Capitalizes the standalone pronoun "i" and its contractions (i'm, i'll,
/// i've, i'd) anywhere in the text.
fn capitalize_pronoun_i(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (idx, &c) in chars.iter().enumerate() {
        let prev_ok = idx == 0 || !chars[idx - 1].is_alphanumeric();
        let next = chars.get(idx + 1).copied();
        let next_ok = match next {
            None => true,
            Some('\'' | '’') => chars.get(idx + 2).is_some_and(|c| c.is_alphabetic()),
            Some(n) => !n.is_alphanumeric(),
        };
        if c == 'i' && prev_ok && next_ok {
            out.push('I');
        } else {
            out.push(c);
        }
    }
    out
}

/// The text with trailing whitespace split off, so edits keep it.
fn split_tail(text: &str) -> (&str, &str) {
    let body_len = text.trim_end().len();
    text.split_at(body_len)
}

fn last_word(body: &str) -> &str {
    body.rsplit(char::is_whitespace).next().unwrap_or("")
}

/// A token that must not gain or lose a period: a URL, an email, a path or a
/// dotted name (example.com, U.S.).
fn is_dotted_token(word: &str) -> bool {
    word.contains(['/', '@', '.', ':'])
}

/// Drops one final period after a word. Keeps an ellipsis, an abbreviation's
/// period (etc., Dr.), and the period of a dotted token (U.S., example.com).
fn drop_final_period(text: &str) -> String {
    let (body, tail) = split_tail(text);
    let Some(before) = body.strip_suffix('.') else {
        return text.to_string();
    };
    if before.ends_with('.') || before.ends_with('…') {
        return text.to_string();
    }
    if !before.chars().last().is_some_and(char::is_alphanumeric) {
        return text.to_string();
    }
    let word = last_word(before);
    let lower = word.to_ascii_lowercase();
    if is_dotted_token(word) || ABBREVIATIONS.contains(&lower.as_str()) {
        return text.to_string();
    }
    format!("{before}{tail}")
}

/// Adds a final period when the text ends on a plain word or number. Leaves
/// text that already ends in punctuation, a closing bracket or quote, or a
/// dotted token (URL, email, file name) alone.
fn ensure_final_period(text: &str) -> String {
    let (body, tail) = split_tail(text);
    if !body.chars().last().is_some_and(char::is_alphanumeric) {
        return text.to_string();
    }
    if is_dotted_token(last_word(body)) {
        return text.to_string();
    }
    format!("{body}.{tail}")
}

#[cfg(test)]
#[path = "style_format_tests.rs"]
mod tests;
