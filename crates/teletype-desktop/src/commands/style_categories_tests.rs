use super::*;
use teletype_core::context::normalize;

fn store() -> StyleProfileStore {
    StyleProfileStore::with_built_ins()
}

#[test]
fn view_has_four_rows_with_auto_defaults_and_both_flags_on() {
    let v = view_for(&store(), "gpt-4o-mini");
    let keys: Vec<&str> = v.categories.iter().map(|r| r.category.key()).collect();
    assert_eq!(keys, ["personal", "work", "email", "other"]);
    for row in &v.categories {
        assert_eq!(row.tone, StyleTone::Auto);
        assert_eq!(row.effective_tone, StyleTone::Auto);
        assert_eq!(row.options.len(), 4);
        assert!(row.options.iter().all(|o| o.available));
    }
    assert!(v.apply_in_browsers && v.apply_in_ai_chat);
    assert!(!v.no_style_note.contains('\u{2014}'), "no em dash");
}

#[test]
fn excited_is_unavailable_on_models_that_cannot_honour_it() {
    let s = with_category_style(&store(), "email", "excited").unwrap();
    let v = view_for(&s, "speakoflow-mini");
    let email = &v.categories[2];
    assert_eq!(email.tone, StyleTone::Excited);
    assert_eq!(email.effective_tone, StyleTone::Auto);
    let excited = email
        .options
        .iter()
        .find(|o| o.tone == StyleTone::Excited)
        .unwrap();
    assert!(!excited.available);
    // Personal never offers Excited at all.
    assert!(v.categories[0]
        .options
        .iter()
        .all(|o| o.tone != StyleTone::Excited));
}

#[test]
fn view_serialises_to_the_camel_case_shape_the_ui_reads() {
    let s = with_category_style(&store(), "personal", "veryCasual").unwrap();
    let json = serde_json::to_value(view_for(&s, "s1-mini")).unwrap();
    assert_eq!(json["categories"][0]["category"], "personal");
    assert_eq!(json["categories"][0]["tone"], "veryCasual");
    assert_eq!(json["categories"][0]["effectiveTone"], "veryCasual");
    assert_eq!(json["categories"][0]["label"], "Personal messages");
    assert_eq!(json["categories"][3]["label"], "Everything else");
    assert!(json["categories"][1]["options"][3]["available"].is_boolean());
    assert_eq!(json["applyInBrowsers"], true);
    assert_eq!(json["applyInAiChat"], true);
    assert_eq!(json["modelId"], "s1-mini");
}

#[test]
fn set_category_style_validates_category_and_tone() {
    let s = store();
    assert!(with_category_style(&s, "nope", "formal").is_err());
    assert!(with_category_style(&s, "work", "loud").is_err());
    assert!(with_category_style(&s, "personal", "excited").is_err());
    assert!(with_category_style(&s, "work", "veryCasual").is_err());
    let next = with_category_style(&s, "Work", "formal").unwrap();
    assert_eq!(
        next.category_styles.get(StyleCategory::Work),
        StyleTone::Formal
    );
    // The input store is not mutated.
    assert_eq!(s.category_styles.get(StyleCategory::Work), StyleTone::Auto);
}

#[test]
fn set_category_flag_accepts_both_flags_and_rejects_others() {
    let s = store();
    let next = with_category_flag(&s, "applyInBrowsers", false).unwrap();
    assert!(!next.apply_in_browsers);
    assert!(next.apply_in_ai_chat);
    let next = with_category_flag(&next, "applyInAiChat", false).unwrap();
    assert!(!next.apply_in_ai_chat);
    assert!(with_category_flag(&s, "applyInTerminals", true).is_err());
}

#[test]
fn app_overrides_accept_tone_keys_and_profile_ids_and_reject_category_keys() {
    let s = store();
    let s = with_app_style(&s, "com.tinyspeck.slackmacgap", "formal").unwrap();
    let s = with_app_style(&s, "Notion", "style-concise").unwrap();
    let list = overrides_for(&s);
    assert_eq!(list.len(), 2);
    let slack = list
        .iter()
        .find(|o| o.app_key == "com.tinyspeck.slackmacgap")
        .unwrap();
    assert_eq!(slack.style_id, "style-formal");
    assert_eq!(slack.tone, Some(StyleTone::Formal));
    let notion = list.iter().find(|o| o.app_key == "notion").unwrap();
    assert_eq!(notion.tone, None);
    assert_eq!(notion.style_name, "Concise");

    for key in ["personal", "Work", "email", "OTHER"] {
        assert!(with_app_style(&s, key, "formal").is_err(), "{key}");
    }
    assert!(with_app_style(&s, "slack", "no-such-style").is_err());

    let s = with_app_style(&s, "notion", "").unwrap();
    assert_eq!(overrides_for(&s).len(), 1);

    let json = serde_json::to_value(&overrides_for(&s)[0]).unwrap();
    assert_eq!(json["appKey"], "com.tinyspeck.slackmacgap");
    assert_eq!(json["styleId"], "style-formal");
    assert_eq!(json["tone"], "formal");
    assert_eq!(json["styleName"], "Formal");
}

#[test]
fn resolution_matches_the_pipeline_resolver() {
    let s = with_category_style(&store(), "work", "casual").unwrap();
    let r = resolution_for(
        &s,
        &normalize("com.tinyspeck.slackmacgap", "Slack"),
        "",
        "gpt-4o-mini",
    );
    assert_eq!(r.category, Some(StyleCategory::Work));
    assert_eq!(r.tone, Some(StyleTone::Casual));
    assert_eq!(r.source, StyleSource::Category);

    let r = resolution_for(&s, &normalize("com.microsoft.VSCode", "Code"), "", "");
    assert_eq!(r.surface, AppSurface::CodeEditor);
    assert_eq!(r.category, None);
    let json = serde_json::to_value(&r).unwrap();
    assert_eq!(json["surface"], "codeEditor");
    assert_eq!(json["source"], "noStyle");
    assert!(json["category"].is_null());
}

/// Counts `settings-changed` notifications instead of emitting them.
#[derive(Default)]
struct CountingSink(std::cell::Cell<usize>);

impl crate::commands::settings::SettingsChangedSink for CountingSink {
    fn settings_changed(&self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn every_style_write_notifies_settings_changed_once() {
    let state = AppState::for_tests();
    let sink = CountingSink::default();
    set_category_style_in(&state, &sink, "work", "formal").unwrap();
    assert_eq!(sink.0.get(), 1, "set_category_style");
    set_category_flag_in(&state, &sink, "applyInBrowsers", false).unwrap();
    assert_eq!(sink.0.get(), 2, "set_category_flag");
    set_app_style_in(&state, &sink, "notion", "formal").unwrap();
    assert_eq!(sink.0.get(), 3, "set_app_style");
    remove_app_style_override_in(&state, &sink, "notion").unwrap();
    assert_eq!(sink.0.get(), 4, "remove_app_style_override");
    crate::commands::personalization::set_app_style_override_in(
        &state,
        &sink,
        "slack",
        "style-casual",
    )
    .unwrap();
    assert_eq!(sink.0.get(), 5, "legacy set_app_style_override");
    assert_eq!(
        state
            .styles
            .get()
            .app_style_overrides
            .get("slack")
            .map(String::as_str),
        Some("style-casual")
    );
}

#[test]
fn a_rejected_style_write_does_not_notify() {
    let state = AppState::for_tests();
    let sink = CountingSink::default();
    assert!(set_category_style_in(&state, &sink, "nope", "formal").is_err());
    assert!(set_category_flag_in(&state, &sink, "applyInTerminals", true).is_err());
    assert!(set_app_style_in(&state, &sink, "slack", "").is_err());
    assert!(set_app_style_in(&state, &sink, "work", "formal").is_err());
    assert_eq!(sink.0.get(), 0);
}
