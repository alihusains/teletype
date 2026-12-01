//! Chunked polish for small local models.
//!
//! Replay of the owner's long takes (2026-11-30, Qwen3.5-2B and 0.8B, real
//! pipeline, real settings) showed whole-text polish of a 45 to 170 word take
//! fails in ways a short take does not: the 2B summarised a 62-word take to
//! 11 words and dropped a name, echoed its own instructions on a 155-word
//! take, and one invented sentence anywhere in a long take discarded the
//! whole polish. Short takes (under about 30 words) polished fine.
//!
//! So a long take is split at sentence boundaries into chunks of roughly
//! [`CHUNK_MIN_WORDS`] to [`CHUNK_MAX_WORDS`] words, each chunk is polished,
//! validated and guarded on its own with the same prompt, and a rejected
//! chunk keeps its own cleaned input. One bad chunk never discards the take.
//! The chunks are re-joined with the separator the speech had: a space inside
//! a paragraph, a line break only where the input had one or a list line
//! needs one.

use super::engine::{self, OutputGuard, SkipReason, TransformMetrics, TransformResult};
use super::prompt::PromptContext;
use super::TransformDefinition;

/// A take longer than this many words is chunked on a small local model.
pub const CHUNK_TRIGGER_WORDS: usize = 60;
/// Chunks aim for at least this many words (a sentence-sized chunk gives
/// the model too little context to fix grammar across a boundary).
pub const CHUNK_MIN_WORDS: usize = 30;
/// Hard ceiling on a chunk's length in words.
pub const CHUNK_MAX_WORDS: usize = 60;

/// What separated a chunk from the next one in the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sep {
    Space,
    Newline,
    Paragraph,
}

impl Sep {
    fn as_str(self) -> &'static str {
        match self {
            Sep::Space => " ",
            Sep::Newline => "\n",
            Sep::Paragraph => "\n\n",
        }
    }
}

/// One chunk of a take and the separator that followed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    pub text: String,
    pub sep_after: Sep,
}

/// One sentence (or a run-on piece of one) and the separator after it.
struct Unit<'a> {
    words: Vec<&'a str>,
    sep_after: Sep,
}

/// True when a token ends a sentence: terminal punctuation, optionally
/// followed by a closing quote or parenthesis.
fn ends_sentence(token: &str) -> bool {
    token
        .trim_end_matches(['"', '\'', ')', '\u{201D}', '\u{2019}'])
        .ends_with(['.', '!', '?', '\u{2026}'])
}

/// Splits `text` into sentence units, keeping the line structure.
fn sentence_units(text: &str) -> Vec<Unit<'_>> {
    let mut units: Vec<Unit<'_>> = Vec::new();
    let lines: Vec<&str> = text.split('\n').collect();
    for (li, line) in lines.iter().enumerate() {
        let mut current: Vec<&str> = Vec::new();
        for token in line.split_whitespace() {
            current.push(token);
            if ends_sentence(token) {
                units.push(Unit {
                    words: std::mem::take(&mut current),
                    sep_after: Sep::Space,
                });
            }
        }
        if !current.is_empty() {
            units.push(Unit {
                words: current,
                sep_after: Sep::Space,
            });
        }
        if li + 1 < lines.len() {
            let blank_follows = lines.get(li + 1).is_some_and(|l| l.trim().is_empty());
            if let Some(last) = units.last_mut() {
                if last.sep_after == Sep::Space {
                    last.sep_after = if blank_follows {
                        Sep::Paragraph
                    } else {
                        Sep::Newline
                    };
                }
            }
        }
    }
    units
}

/// Breaks a unit longer than `max` words into pieces of at most `max`,
/// preferring a break after a comma, semicolon or colon in the second half
/// of the window so a run-on sentence splits at a clause.
fn split_long(unit: Unit<'_>, max: usize) -> Vec<Unit<'_>> {
    if unit.words.len() <= max {
        return vec![unit];
    }
    let mut out = Vec::new();
    let mut rest: &[&str] = &unit.words;
    while rest.len() > max {
        let window = &rest[..max];
        let cut = (max / 2..max)
            .rev()
            .find(|&i| window[i - 1].ends_with([',', ';', ':']))
            .unwrap_or(max);
        out.push(Unit {
            words: rest[..cut].to_vec(),
            sep_after: Sep::Space,
        });
        rest = &rest[cut..];
    }
    out.push(Unit {
        words: rest.to_vec(),
        sep_after: unit.sep_after,
    });
    out
}

fn render(units: &[Unit<'_>]) -> String {
    let mut s = String::new();
    for (i, u) in units.iter().enumerate() {
        s.push_str(&u.words.join(" "));
        if i + 1 < units.len() {
            s.push_str(u.sep_after.as_str());
        }
    }
    s
}

/// Splits `text` into sentence-aligned chunks of at most `max` words, sized
/// evenly so the last chunk is not a stub. A sentence longer than `max` is
/// broken at a clause (or, failing that, at `max` words). No word is lost,
/// reordered or split, so an AutoText placeholder stays whole.
pub fn split_sentence_chunks(text: &str, max: usize) -> Vec<Chunk> {
    let units: Vec<Unit<'_>> = sentence_units(text)
        .into_iter()
        .flat_map(|u| split_long(u, max))
        .collect();
    let total: usize = units.iter().map(|u| u.words.len()).sum();
    if total == 0 {
        return Vec::new();
    }
    let count = total.div_ceil(max);
    let target = total.div_ceil(count);
    let mut chunks: Vec<Chunk> = Vec::new();
    let mut current: Vec<Unit<'_>> = Vec::new();
    let mut size = 0usize;
    for unit in units {
        let n = unit.words.len();
        if !current.is_empty() && (size + n > max || size >= target) {
            let sep_after = current.last().map_or(Sep::Space, |u| u.sep_after);
            chunks.push(Chunk {
                text: render(&current),
                sep_after,
            });
            current.clear();
            size = 0;
        }
        size += n;
        current.push(unit);
    }
    if !current.is_empty() {
        let tail_words = size;
        let tail = render(&current);
        // A stub tail rides on the previous chunk when that still fits.
        match chunks.last_mut() {
            Some(prev)
                if tail_words < CHUNK_MIN_WORDS / 2
                    && prev.text.split_whitespace().count() + tail_words
                        <= max + CHUNK_MIN_WORDS / 2 =>
            {
                prev.text.push_str(prev.sep_after.as_str());
                prev.text.push_str(&tail);
                prev.sep_after = Sep::Space;
            }
            _ => chunks.push(Chunk {
                text: tail,
                sep_after: Sep::Space,
            }),
        }
    }
    chunks
}

/// The chunk plan for one take. A small local model polishes a long take in
/// sentence chunks; every other case keeps the original contract (one pass,
/// or 500-word pieces for a very long text).
pub fn plan(text: &str, small_local_polish: bool) -> Vec<Chunk> {
    let words = text.split_whitespace().count();
    if small_local_polish && words > CHUNK_TRIGGER_WORDS {
        return split_sentence_chunks(text, CHUNK_MAX_WORDS);
    }
    super::splitter::split_for_polish(text)
        .into_iter()
        .map(|text| Chunk {
            text,
            sep_after: Sep::Space,
        })
        .collect()
}

fn is_list_line(line: &str) -> bool {
    let t = line.trim_start();
    if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("\u{2022} ") {
        return true;
    }
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    (1..=2).contains(&digits) && (t[digits..].starts_with(". ") || t[digits..].starts_with(") "))
}

/// Re-joins polished chunks with the separator the input had. A list line
/// on either side of a space boundary gets a line break instead, so a list
/// that straddles two chunks stays a list.
pub fn join(parts: &[(String, Sep)]) -> String {
    let mut out = String::new();
    let mut prev_sep = Sep::Space;
    for (text, sep) in parts {
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        if !out.is_empty() {
            let prev_list = out.lines().last().is_some_and(is_list_line);
            let next_list = text.lines().next().is_some_and(is_list_line);
            let boundary = if prev_sep == Sep::Space && (prev_list || next_list) {
                Sep::Newline
            } else {
                prev_sep
            };
            out.push_str(boundary.as_str());
        }
        out.push_str(text);
        prev_sep = *sep;
    }
    out
}

/// Polishes a chunked take: each chunk runs through the single-chunk engine
/// (prompt, generation, validator, post-processing) and then the guard; a
/// rejected chunk keeps its own input. The take counts as transformed when
/// any chunk was accepted. When none was, the first chunk's rejection is the
/// reason the user sees, so the message names a real failure.
pub(crate) fn run_chunks(
    provider: &dyn crate::llm::InferenceProvider,
    transform: &TransformDefinition,
    chunks: &[Chunk],
    ctx: &PromptContext,
    on_token: &mut Option<&mut dyn FnMut(&str)>,
    list_intent: bool,
    guard: Option<OutputGuard<'_>>,
) -> TransformResult {
    let mut parts: Vec<(String, Sep)> = Vec::with_capacity(chunks.len());
    let mut accepted = 0usize;
    let mut latency = 0u128;
    let mut first_failure: Option<(Option<super::validator::Failure>, Option<SkipReason>)> = None;
    for (i, chunk) in chunks.iter().enumerate() {
        if i > 0 {
            if let Some(f) = on_token.as_mut() {
                f(chunk_sep_token(chunks[i - 1].sep_after));
            }
        }
        let r = engine::polish_piece(
            provider,
            transform,
            &chunk.text,
            ctx,
            on_token,
            list_intent,
            guard,
        );
        latency += r.metrics.latency_ms;
        if r.transformed {
            accepted += 1;
        } else if first_failure.is_none() {
            first_failure = Some((r.metrics.failure, r.metrics.skip_reason.clone()));
        }
        parts.push((r.text, chunk.sep_after));
    }
    tracing::info!(chunks = chunks.len(), accepted, "chunked_polish");
    let mut text = join(&parts);
    if transform.id == "builtin-polish" {
        text = engine::sanitize_punctuation(&text);
    }
    if matches!(
        transform.id.as_str(),
        "builtin-polish" | "builtin-professional"
    ) && ctx.list_style == super::ListStyle::Numbered
    {
        text = super::list_shape::apply_list_style(&text, ctx.list_style);
    }
    let (failure, skip_reason) = if accepted > 0 {
        (None, None)
    } else {
        first_failure.unwrap_or((None, None))
    };
    TransformResult {
        text,
        transformed: accepted > 0,
        metrics: TransformMetrics {
            latency_ms: latency,
            fell_back: accepted == 0,
            failure,
            skip_reason,
        },
        input_text: None,
    }
}

/// The streamed separator between two chunks, so the live preview does not
/// glue the last word of one chunk to the first of the next.
fn chunk_sep_token(sep: Sep) -> &'static str {
    sep.as_str()
}

#[cfg(test)]
#[path = "chunked_tests.rs"]
mod tests;
