use super::*;
use crate::context::normalize;

fn store() -> StyleProfileStore {
    StyleProfileStore::with_built_ins()
}

fn cat(id: &str, name: &str) -> Option<StyleCategory> {
    category_for_app(&normalize(id, name), true, true)
}

#[test]
fn every_category_defaults_to_auto() {
    let s = store();
    for c in StyleCategory::ALL {
        assert_eq!(s.category_styles.get(c), StyleTone::Auto, "{c:?}");
    }
    assert!(s.apply_in_browsers);
    assert!(s.apply_in_ai_chat);
}

#[test]
fn resolver_maps_apps_to_the_four_categories() {
    use StyleCategory::*;
    assert_eq!(cat("com.apple.MobileSMS", "Messages"), Some(Personal));
    assert_eq!(cat("net.whatsapp.WhatsApp", "WhatsApp"), Some(Personal));
    assert_eq!(cat("ru.keepcoder.Telegram", "Telegram"), Some(Personal));
    assert_eq!(cat("com.hnc.Discord", "Discord"), Some(Personal));
    assert_eq!(cat("", "X"), Some(Personal));
    assert_eq!(cat("com.tinyspeck.slackmacgap", "Slack"), Some(Work));
    assert_eq!(cat("com.microsoft.teams2", "Microsoft Teams"), Some(Work));
    assert_eq!(cat("com.linkedin.LinkedIn", "LinkedIn"), Some(Work));
    assert_eq!(cat("com.apple.mail", "Mail"), Some(Email));
    assert_eq!(
        cat("com.microsoft.Outlook", "Microsoft Outlook"),
        Some(Email)
    );
    assert_eq!(cat("com.notion.id", "Notion"), Some(Other));
    assert_eq!(cat("com.apple.TextEdit", "TextEdit"), Some(Other));
}

/// Spec G1: every unknown app resolves to Everything else.
#[test]
fn unknown_apps_resolve_to_everything_else() {
    for (id, name) in [
        ("com.example.foo", "Foo"),
        ("", "Some App"),
        ("random.exe", ""),
        ("", ""),
        ("com.figma.Desktop", "Figma"),
        ("com.spotify.client", "Spotify"),
        ("com.apple.finder", "Finder"),
        ("com.raycast.macos", "Raycast"),
        ("org.libreoffice.script", "LibreOffice"),
        ("com.culturedcode.ThingsMac", "Things"),
    ] {
        assert_eq!(cat(id, name), Some(StyleCategory::Other), "{id} {name}");
    }
}

#[test]
fn code_editors_and_terminals_never_get_a_style() {
    for (id, name) in [
        ("com.microsoft.VSCode", "Code"),
        ("dev.zed.Zed", "Zed"),
        ("com.apple.dt.Xcode", "Xcode"),
        ("com.apple.Terminal", "Terminal"),
        ("com.googlecode.iterm2", "iTerm2"),
        ("dev.warp.Warp-Stable", "Warp"),
        ("com.mitchellh.ghostty", "Ghostty"),
        // F11: Cursor and Copilot-in-editor are code editors, not AI chat.
        ("com.todesktop.230313mzl4w4u92", "Cursor"),
        ("", "Cursor"),
        ("github.copilot", ""),
    ] {
        assert_eq!(
            app_surface(&normalize(id, name)),
            if name == "Terminal" || name == "iTerm2" || name == "Warp" || name == "Ghostty" {
                AppSurface::Terminal
            } else {
                AppSurface::CodeEditor
            },
            "{id} {name}"
        );
        for flags in [(true, true), (false, false), (true, false), (false, true)] {
            assert_eq!(
                category_for_app(&normalize(id, name), flags.0, flags.1),
                None,
                "{id} {flags:?}"
            );
        }
    }
}

#[test]
fn browsers_follow_everything_else_unless_turned_off() {
    for (id, name) in [
        ("com.google.Chrome", "Google Chrome"),
        ("com.apple.Safari", "Safari"),
        ("com.brave.Browser", "Brave Browser"),
        ("company.thebrowser.Browser", "Arc"),
    ] {
        let app = normalize(id, name);
        assert_eq!(app_surface(&app), AppSurface::Browser, "{id}");
        assert_eq!(
            category_for_app(&app, true, true),
            Some(StyleCategory::Other)
        );
        assert_eq!(category_for_app(&app, false, true), None, "{id}");
    }
}

#[test]
fn ai_chat_gets_a_style_by_default_and_the_user_can_turn_it_off() {
    for (id, name) in [
        ("com.openai.chat", "ChatGPT"),
        ("com.anthropic.claudefordesktop", "Claude"),
        ("ai.perplexity.mac", "Perplexity"),
    ] {
        let app = normalize(id, name);
        assert_eq!(app_surface(&app), AppSurface::AiChat, "{id} {name}");
        assert_eq!(
            category_for_app(&app, true, true),
            Some(StyleCategory::Other)
        );
        assert_eq!(category_for_app(&app, true, false), None);
    }
}

#[test]
fn tones_offered_per_category_follow_the_owner_decision() {
    use StyleTone::*;
    assert_eq!(
        StyleCategory::Personal.allowed_tones(),
        &[Auto, Formal, Casual, VeryCasual]
    );
    for c in [
        StyleCategory::Work,
        StyleCategory::Email,
        StyleCategory::Other,
    ] {
        assert_eq!(c.allowed_tones(), &[Auto, Formal, Casual, Excited]);
    }
    let table = CategoryStyles::default();
    assert!(table.with(StyleCategory::Personal, Excited).is_err());
    assert!(table.with(StyleCategory::Work, VeryCasual).is_err());
    let next = table.with(StyleCategory::Personal, VeryCasual).unwrap();
    assert_eq!(next.get(StyleCategory::Personal), VeryCasual);
    // `with` returns a copy; the original is untouched.
    assert_eq!(table.get(StyleCategory::Personal), Auto);
}

#[test]
fn a_hand_edited_disallowed_tone_reads_as_auto() {
    let table: CategoryStyles =
        serde_json::from_value(serde_json::json!({"personal": "excited", "work": "veryCasual"}))
            .unwrap();
    assert_eq!(table.get(StyleCategory::Personal), StyleTone::Auto);
    assert_eq!(table.get(StyleCategory::Work), StyleTone::Auto);
}

#[test]
fn keys_parse_and_reserved_keys_are_rejected_as_app_keys() {
    for c in StyleCategory::ALL {
        assert_eq!(StyleCategory::parse(c.key()), Some(c));
        assert!(is_reserved_app_key(c.key()));
        assert!(is_reserved_app_key(&c.key().to_ascii_uppercase()));
    }
    for t in StyleTone::ALL {
        assert_eq!(StyleTone::parse(t.key()), Some(t));
        assert_eq!(StyleTone::parse(t.style_id()), Some(t));
        assert_eq!(StyleTone::from_style_id(t.style_id()), Some(t));
    }
    assert_eq!(StyleTone::parse("very-casual"), Some(StyleTone::VeryCasual));
    assert_eq!(StyleTone::parse("loud"), None);
    assert!(!is_reserved_app_key("slack"));
    let mut s = store();
    for key in ["personal", "Work", " email ", "other"] {
        assert!(
            s.set_app_style_override(key, "style-formal").is_err(),
            "{key}"
        );
    }
    assert!(s
        .set_app_style_override("com.tinyspeck.slackmacgap", "style-formal")
        .is_ok());
}

#[test]
fn excited_needs_an_instruction_following_model() {
    for model in ["s1-mini", "speakoflow-mini", "qwen3.5-2b", "qwen3.5-0.8b"] {
        assert!(!model_supports_tone(model, StyleTone::Excited), "{model}");
        for t in [
            StyleTone::Auto,
            StyleTone::Formal,
            StyleTone::Casual,
            StyleTone::VeryCasual,
        ] {
            assert!(model_supports_tone(model, t), "{model} {t:?}");
        }
    }
    assert!(model_supports_tone("gpt-4o-mini", StyleTone::Excited));
    assert!(model_supports_tone("", StyleTone::Excited));
}

#[test]
fn take_style_uses_the_category_table() {
    let mut s = store();
    s.category_styles = s
        .category_styles
        .with(StyleCategory::Work, StyleTone::Formal)
        .unwrap();
    let slack = normalize("com.tinyspeck.slackmacgap", "Slack");
    let take = resolve_take_style(&s, &slack, "", "", Some("gpt-4o-mini"));
    assert_eq!(take.category, Some(StyleCategory::Work));
    assert_eq!(take.tone, Some(StyleTone::Formal));
    assert_eq!(take.style_id, "style-formal");
    assert_eq!(take.source, StyleSource::Category);
    assert!(!take.phrases.is_empty());

    // Defaults: Auto everywhere, with the keep-your-tone phrases.
    let notes = normalize("com.notion.id", "Notion");
    let take = resolve_take_style(&s, &notes, "", "style-concise", None);
    assert_eq!(take.tone, Some(StyleTone::Auto));
    assert_eq!(take.phrases, StyleTone::Auto.phrases());
}

#[test]
fn take_style_precedence_explicit_then_app_then_category() {
    let mut s = store();
    s.set_app_style_override("com.tinyspeck.slackmacgap", "style-casual")
        .unwrap();
    let slack = normalize("com.tinyspeck.slackmacgap", "Slack");
    let take = resolve_take_style(&s, &slack, "", "", None);
    assert_eq!(take.source, StyleSource::AppOverride);
    assert_eq!(take.tone, Some(StyleTone::Casual));
    let take = resolve_take_style(&s, &slack, "style-formal", "", None);
    assert_eq!(take.source, StyleSource::Explicit);
    assert_eq!(take.tone, Some(StyleTone::Formal));
}

#[test]
fn no_style_for_code_and_turned_off_surfaces() {
    let mut s = store();
    let code = normalize("com.microsoft.VSCode", "Code");
    assert_eq!(
        resolve_take_style(&s, &code, "", "", None),
        TakeStyle::none()
    );
    s.apply_in_browsers = false;
    let chrome = normalize("com.google.Chrome", "Google Chrome");
    assert_eq!(
        resolve_take_style(&s, &chrome, "", "", None),
        TakeStyle::none()
    );
    // An explicit per-app override still wins: the user asked for it.
    s.set_app_style_override("com.google.chrome", "style-formal")
        .unwrap();
    let take = resolve_take_style(&s, &chrome, "", "", None);
    assert_eq!(take.tone, Some(StyleTone::Formal));
    assert_eq!(take.category, None);
}

#[test]
fn excited_downgrades_to_auto_on_models_that_cannot_honour_it() {
    let mut s = store();
    s.category_styles = s
        .category_styles
        .with(StyleCategory::Email, StyleTone::Excited)
        .unwrap();
    let mail = normalize("com.apple.mail", "Mail");
    let take = resolve_take_style(&s, &mail, "", "", Some("speakoflow-mini"));
    assert_eq!(take.tone, Some(StyleTone::Auto));
    assert!(take.downgraded);
    let take = resolve_take_style(&s, &mail, "", "", Some("gpt-4o-mini"));
    assert_eq!(take.tone, Some(StyleTone::Excited));
    assert!(!take.downgraded);
}

#[test]
fn a_user_made_global_style_stands_in_for_everything_else_on_auto() {
    let mut s = store();
    let mut custom = crate::style::StyleProfile::new("Pirate", "arr");
    custom.style_phrases = vec!["talk like a pirate".into()];
    let id = custom.id.clone();
    s.insert(custom).unwrap();
    let notes = normalize("com.notion.id", "Notion");
    let take = resolve_take_style(&s, &notes, "", &id, None);
    assert_eq!(take.source, StyleSource::CustomGlobal);
    assert_eq!(
        take.tone, None,
        "a user-made style has no deterministic pass"
    );
    assert_eq!(take.phrases, vec!["talk like a pirate".to_string()]);
    // It does not leak into the other categories.
    let mail = normalize("com.apple.mail", "Mail");
    assert_eq!(
        resolve_take_style(&s, &mail, "", &id, None).tone,
        Some(StyleTone::Auto)
    );
}

#[test]
fn store_without_new_fields_loads_with_defaults_and_round_trips() {
    let legacy = serde_json::json!({
        "profiles": [],
        "appStyleOverrides": {"slack": "style-casual"}
    });
    let s: StyleProfileStore = serde_json::from_value(legacy).unwrap();
    assert!(s.apply_in_browsers);
    assert!(s.apply_in_ai_chat);
    assert_eq!(s.category_styles, CategoryStyles::default());

    let mut s = store();
    s.category_styles = s
        .category_styles
        .with(StyleCategory::Personal, StyleTone::VeryCasual)
        .unwrap();
    s.apply_in_ai_chat = false;
    let json = serde_json::to_value(&s).unwrap();
    assert_eq!(json["categoryStyles"]["personal"], "veryCasual");
    assert_eq!(json["applyInAiChat"], false);
    let back: StyleProfileStore = serde_json::from_value(json).unwrap();
    assert_eq!(back.category_styles, s.category_styles);
    assert!(!back.apply_in_ai_chat);
}

#[test]
fn ensure_built_ins_adds_only_missing_profiles() {
    let mut s = StyleProfileStore::default();
    s.insert(crate::style::StyleProfile {
        id: "style-concise".into(),
        name: "Mine".into(),
        description: String::new(),
        style_phrases: vec![],
        created_at: 0,
        updated_at: 0,
    })
    .unwrap();
    let added = s.ensure_built_ins();
    assert_eq!(added, crate::style::built_ins().len() - 1);
    assert_eq!(s.get("style-concise").unwrap().name, "Mine");
    assert!(s.get("style-very-casual").is_some());
    assert_eq!(s.ensure_built_ins(), 0);
}
