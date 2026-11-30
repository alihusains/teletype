//! Deterministic list shaping for Polish output.
//!
//! Live bug (2026-11-30, Qwen3.5-2B, `[Structure: lists]`): an 18-word
//! request came back as `- Polished rejected the model ... - Please check
//! ...`, and every multi-sentence take came back as dash bullets. The 2B
//! prompt told it "lists = \"- \" bullets", which a 2B model reads as "always
//! bullet". A list must come from the speaker, not from the setting: the
//! setting only permits one. This module holds the rules the model cannot be
//! trusted with:
//!
//! - [`has_list_intent`]: did the speaker actually enumerate?
//! - [`strip_stray_dash_markers`]: no leading `-` and no `- ` after a sentence
//!   end when there is no list.
//! - [`apply_list_style`]: a real list uses the marker the user chose.

use super::ListStyle;

/// Phrases that announce a list. Whole-word matches over the lowercased
/// input; "first" alone is not here because it is ordinary prose ("the
/// first time").
const LIST_PHRASES: &[&str] = &[
    "a list of",
    "list of",
    "bullet point",
    "bullet points",
    "bulleted",
    "numbered list",
    "the following",
    "as follows",
    "next item",
    "new bullet",
];

const ORDINALS: &[&str] = &[
    "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth",
    "firstly", "secondly", "thirdly",
];
/// Chain words that close an ordinal narration. "next" is not here: "next
/// Wednesday" is a date, not a list step.
const CHAIN: &[&str] = &["then", "finally", "lastly"];
const COUNT_OFF: [&str; 3] = ["one", "two", "three"];

/// True when the speaker explicitly enumerated: two different ordinals
/// ("first ... second"), "first" followed by two different chain words
/// ("first ... then ... finally"), a spoken count-off ("one ... two ... three" in that
/// order), "number one ... number two", an announcing phrase ("a list of",
/// "the following"), or text that already carries list lines.
pub fn has_list_intent(input: &str) -> bool {
    if input.lines().any(|l| list_item(l.trim_start()).is_some()) {
        return true;
    }
    let words: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let joined = format!(" {} ", words.join(" "));
    if LIST_PHRASES
        .iter()
        .any(|p| joined.contains(&format!(" {p} ")))
    {
        return true;
    }
    let mut ordinals: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .filter(|w| ORDINALS.contains(w))
        .collect();
    ordinals.sort_unstable();
    ordinals.dedup();
    if ordinals.len() >= 2 {
        return true;
    }
    if let Some(first) = words.iter().position(|w| w == "first" || w == "firstly") {
        let mut chained: Vec<&str> = words[first + 1..]
            .iter()
            .map(String::as_str)
            .filter(|w| CHAIN.contains(w))
            .collect();
        chained.sort_unstable();
        chained.dedup();
        if chained.len() >= 2 {
            return true;
        }
    }
    if joined.matches(" number ").count() >= 2
        && (joined.contains(" number one ") || joined.contains(" number 1 "))
    {
        return true;
    }
    counts_off(&words)
}

/// "one ... two ... three" as standalone words, in that order.
fn counts_off(words: &[String]) -> bool {
    let mut next = 0;
    for w in words {
        if next < COUNT_OFF.len() && w == COUNT_OFF[next] {
            next += 1;
        }
    }
    next == COUNT_OFF.len()
}

/// The text of a list line without its marker (`- `, `* `, `• `, `1. `,
/// `1) `), or `None` when the line is not a list item.
fn list_item(line: &str) -> Option<&str> {
    for marker in ["- ", "* ", "\u{2022} "] {
        if let Some(rest) = line.strip_prefix(marker) {
            return Some(rest.trim_start());
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if (1..=2).contains(&digits) {
        let rest = &line[digits..];
        if let Some(rest) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some(rest.trim_start());
        }
    }
    None
}

/// Removes dash markers that are not part of a list: a leading `-` on the
/// text or on any line, and a `- ` right after a sentence end inside a line
/// ("fragment. - Please check" -> "fragment. Please check"). A hyphen inside
/// a word ("follow-up"), a negative number and a spaced dash mid-sentence
/// are left alone.
pub fn strip_stray_dash_markers(text: &str) -> String {
    text.split('\n')
        .map(strip_line_dashes)
        .collect::<Vec<_>>()
        .join("\n")
}

/// [`strip_stray_dash_markers`] unless the text is a real list (two or more
/// list lines), which a non-editor model may legitimately produce from a cue
/// this detector does not know.
pub fn strip_stray_markers_outside_lists(text: &str) -> String {
    let list_lines = text
        .lines()
        .filter(|l| list_item(l.trim_start()).is_some())
        .count();
    if list_lines >= 2 {
        text.to_string()
    } else {
        strip_stray_dash_markers(text)
    }
}

fn strip_line_dashes(line: &str) -> String {
    let indent_len = line.len() - line.trim_start().len();
    let (indent, body) = line.split_at(indent_len);
    let body = strip_leading_dash(body);
    let mut out = String::with_capacity(line.len());
    out.push_str(indent);
    let mut rest = body;
    // "<sentence end> - <Word>" -> "<sentence end> <Word>"
    while let Some(pos) = find_boundary_dash(rest) {
        out.push_str(&rest[..pos]);
        out.push(' ');
        rest = rest[pos + " - ".len()..].trim_start();
    }
    out.push_str(rest);
    out
}

/// A leading `-` that is a marker: followed by a space, or glued to a
/// letter (`-Please`). A leading `-5` is a number and stays.
fn strip_leading_dash(body: &str) -> &str {
    let Some(rest) = body.strip_prefix('-') else {
        return body;
    };
    match rest.chars().next() {
        Some(c) if c == ' ' || c.is_alphabetic() => rest.trim_start(),
        _ => body,
    }
}

/// Byte offset of a ` - ` that directly follows sentence-ending punctuation.
fn find_boundary_dash(s: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(rel) = s[from..].find(" - ") {
        let pos = from + rel;
        if matches!(
            s[..pos].chars().next_back(),
            Some('.' | '!' | '?' | ':' | ';')
        ) {
            return Some(pos);
        }
        from = pos + 1;
    }
    None
}

/// Rewrites every list line to the user's marker: `- item` for bullets,
/// `1. item`, `2. item` (numbered per run of list lines) for numbered.
pub fn apply_list_style(text: &str, style: ListStyle) -> String {
    let mut n = 0usize;
    text.split('\n')
        .map(|line| {
            let indent_len = line.len() - line.trim_start().len();
            let Some(item) = list_item(&line[indent_len..]) else {
                n = 0;
                return line.to_string();
            };
            n += 1;
            let indent = &line[..indent_len];
            match style {
                ListStyle::Bullets => format!("{indent}- {item}"),
                ListStyle::Numbered => format!("{indent}{n}. {item}"),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_requests_have_no_list_intent() {
        for input in [
            "Sync rejected the server returned stale snapshot error Can you please check this error and fix this?",
            "so I think we should move the design review to Thursday afternoon because the mockups are not ready yet",
            "this is the first time the upload page timed out and I want to stream it in chunks then add a progress bar",
            "I have one dog and two cats",
            "we write a job that fixes the dates first and then we can run it again next Wednesday",
        ] {
            assert!(!has_list_intent(input), "{input:?}");
        }
    }

    #[test]
    fn explicit_enumerations_have_list_intent() {
        for input in [
            "first buy the tickets second book the hotel",
            "first call the supplier then restock the shelves and finally lock the door",
            "one milk two eggs three bread",
            "number one the logs number two the config",
            "give me a list of the open bugs",
            "bring the following apples pears and plums",
            "- milk\n- eggs",
        ] {
            assert!(has_list_intent(input), "{input:?}");
        }
    }

    #[test]
    fn strips_leading_and_sentence_boundary_dashes() {
        assert_eq!(
            strip_stray_dash_markers(
                "- Sync rejected the server, which returned a stale snapshot. - Please check this error and fix it."
            ),
            "Sync rejected the server, which returned a stale snapshot. Please check this error and fix it."
        );
        assert_eq!(
            strip_stray_dash_markers("-Sync failed.\n-Please retry."),
            "Sync failed.\nPlease retry."
        );
    }

    #[test]
    fn outside_lists_strip_spares_a_real_list() {
        let list = "- Milk.\n- Eggs.";
        assert_eq!(strip_stray_markers_outside_lists(list), list);
        assert_eq!(
            strip_stray_markers_outside_lists("- Please retry the sync."),
            "Please retry the sync."
        );
    }

    #[test]
    fn keeps_hyphens_that_are_not_markers() {
        for text in [
            "Send the follow-up to the on-call team.",
            "The value went to -5 overnight.",
            "We waited - patiently - for the build.",
        ] {
            assert_eq!(strip_stray_dash_markers(text), text);
        }
    }

    #[test]
    fn numbered_style_renumbers_bullets_per_run() {
        assert_eq!(
            apply_list_style(
                "Before we leave:\n- Call the supplier.\n- Lock the door.\nThen:\n- Go home.",
                ListStyle::Numbered
            ),
            "Before we leave:\n1. Call the supplier.\n2. Lock the door.\nThen:\n1. Go home."
        );
    }

    #[test]
    fn bullet_style_turns_numbers_into_dashes() {
        assert_eq!(
            apply_list_style("1. Milk.\n2) Eggs.\n* Bread.", ListStyle::Bullets),
            "- Milk.\n- Eggs.\n- Bread."
        );
    }

    #[test]
    fn list_style_leaves_prose_alone() {
        let prose = "The build is green. We ship on Friday.";
        assert_eq!(apply_list_style(prose, ListStyle::Numbered), prose);
        assert_eq!(apply_list_style(prose, ListStyle::Bullets), prose);
    }
}
