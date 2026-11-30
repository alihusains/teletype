use super::*;
use StyleCategory::*;
use StyleTone::*;

fn fmt(text: &str, tone: StyleTone, category: Option<StyleCategory>) -> String {
    apply_style_format(text, tone, category, &[])
}

/// The words of a text, case-folded and stripped of edge punctuation. The
/// style pass must never change this.
fn word_bag(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

const CORPUS: &[&str] = &[
    "Hey, are you free tomorrow at 3pm?",
    "Thanks so much. I'll send it over tonight.",
    "The meeting moved to Tuesday.",
    "Sarah said the API is down. NASA called too.",
    "I think we should ship it.",
    "- Buy milk.\n- Call Mark.",
    "Dr. Smith will see you at 4.",
    "Check example.com.",
    "Ok see you soon...",
    "Is it done? Yes it is.",
    "We met in the U.S.",
    "",
    "   ",
    "123.",
    "iPhone sales are up.",
    "Will is coming. May is too.",
];

#[test]
fn auto_and_excited_never_change_text() {
    for text in CORPUS {
        for cat in [None, Some(Personal), Some(Work), Some(Email), Some(Other)] {
            assert_eq!(fmt(text, Auto, cat), *text);
            assert_eq!(fmt(text, Excited, cat), *text);
        }
    }
}

#[test]
fn formal_capitalizes_sentence_starts_and_adds_a_final_period() {
    assert_eq!(
        fmt("hey are you free. see you then", Formal, Some(Email)),
        "Hey are you free. See you then."
    );
    assert_eq!(
        fmt("i think i'm late", Formal, Some(Other)),
        "I think I'm late."
    );
    assert_eq!(fmt("Done!", Formal, Some(Work)), "Done!");
    assert_eq!(fmt("Is it done?", Formal, Some(Work)), "Is it done?");
    assert_eq!(fmt("All good.\n", Formal, None), "All good.\n");
}

#[test]
fn formal_leaves_dotted_tokens_brands_and_brackets_alone() {
    assert_eq!(fmt("go to example.com", Formal, None), "Go to example.com");
    assert_eq!(fmt("mail me at a@b.co", Formal, None), "Mail me at a@b.co");
    assert_eq!(
        fmt("iPhone sales are up", Formal, None),
        "iPhone sales are up."
    );
    assert_eq!(fmt("see (the doc)", Formal, None), "See (the doc)");
    // "i" inside a word is not the pronoun.
    assert_eq!(fmt("it is mine", Formal, None), "It is mine.");
}

#[test]
fn casual_drops_the_final_period_only_in_messaging_categories() {
    assert_eq!(
        fmt("Sounds good. See you soon.", Casual, Some(Personal)),
        "Sounds good. See you soon"
    );
    assert_eq!(fmt("On my way.", Casual, Some(Work)), "On my way");
    assert_eq!(fmt("On my way.", Casual, Some(Email)), "On my way.");
    assert_eq!(fmt("On my way.", Casual, Some(Other)), "On my way.");
    assert_eq!(fmt("On my way.", Casual, None), "On my way.");
    // Capitals are kept.
    assert_eq!(fmt("Hi Sarah.", Casual, Some(Personal)), "Hi Sarah");
    // Question and exclamation marks are not periods.
    assert_eq!(fmt("Free now?", Casual, Some(Personal)), "Free now?");
}

#[test]
fn casual_keeps_ellipses_abbreviations_and_dotted_tokens() {
    for text in [
        "Wait...",
        "Bring snacks, drinks etc.",
        "We met in the U.S.",
        "Check example.com.",
    ] {
        assert_eq!(fmt(text, Casual, Some(Personal)), text);
    }
}

#[test]
fn very_casual_lowercases_common_sentence_starts_and_drops_the_period() {
    assert_eq!(
        fmt(
            "Hey are you free? Let's grab lunch.",
            VeryCasual,
            Some(Personal)
        ),
        "hey are you free? let's grab lunch"
    );
    assert_eq!(
        fmt("Thanks!\nSee you tomorrow.", VeryCasual, Some(Personal)),
        "thanks!\nsee you tomorrow"
    );
    assert_eq!(
        fmt("- Get milk.\n- Call the vet.", VeryCasual, Some(Personal)),
        "- get milk.\n- call the vet"
    );
}

#[test]
fn very_casual_never_lowercases_names_acronyms_or_i() {
    assert_eq!(
        fmt("Sarah said hi. NASA called.", VeryCasual, Some(Personal)),
        "Sarah said hi. NASA called"
    );
    assert_eq!(
        fmt("I think so. I'm in. I'll come.", VeryCasual, Some(Personal)),
        "I think so. I'm in. I'll come"
    );
    // Words that double as first names stay capitalized.
    assert_eq!(
        fmt(
            "Will is coming. May is too. Mark called.",
            VeryCasual,
            Some(Personal)
        ),
        "Will is coming. May is too. Mark called"
    );
    // Days, months, brands and inner capitals are not common starters.
    assert_eq!(
        fmt(
            "Monday works. iPhone died. McDonald's later.",
            VeryCasual,
            Some(Personal)
        ),
        "Monday works. iPhone died. McDonald's later"
    );
    // A name after a title is never touched.
    assert_eq!(
        fmt("Dr. Hope is here.", VeryCasual, Some(Personal)),
        "Dr. Hope is here"
    );
}

#[test]
fn very_casual_respects_protected_terms() {
    // "Hope" is a common starter, but the user's dictionary says it is a name.
    let protected = vec!["Hope".to_string()];
    assert_eq!(
        apply_style_format("Hope is late.", VeryCasual, Some(Personal), &protected),
        "Hope is late"
    );
    assert_eq!(
        apply_style_format("Hope you are well.", VeryCasual, Some(Personal), &[]),
        "hope you are well"
    );
}

/// Spec G6: a style never changes content. Every tone on every corpus line
/// keeps the same words in the same order.
#[test]
fn no_tone_changes_any_word() {
    for text in CORPUS {
        for tone in StyleTone::ALL {
            for cat in [None, Some(Personal), Some(Work), Some(Email), Some(Other)] {
                let out = fmt(text, tone, cat);
                assert_eq!(
                    word_bag(&out),
                    word_bag(text),
                    "{tone:?} {cat:?} on {text:?}"
                );
            }
        }
    }
}

#[test]
fn every_tone_is_idempotent() {
    for text in CORPUS {
        for tone in StyleTone::ALL {
            for cat in [None, Some(Personal), Some(Email)] {
                let once = fmt(text, tone, cat);
                assert_eq!(fmt(&once, tone, cat), once, "{tone:?} {cat:?} on {text:?}");
            }
        }
    }
}

#[test]
fn non_latin_and_symbol_text_is_safe() {
    for text in ["こんにちは。", "Привет.", "👍", "...", "'", "-", "- "] {
        for tone in StyleTone::ALL {
            let out = fmt(text, tone, Some(Personal));
            assert_eq!(word_bag(&out), word_bag(text), "{tone:?} on {text:?}");
        }
    }
}

#[test]
fn trailing_whitespace_is_kept() {
    assert_eq!(fmt("On my way.  \n", Casual, Some(Work)), "On my way  \n");
    assert_eq!(fmt("on my way \n", Formal, None), "On my way. \n");
}
