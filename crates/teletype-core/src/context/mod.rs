//! Application context: which app the user is dictating into.
//!
//! Detection is best-effort and platform-provided; this module normalizes raw
//! identifiers into a stable, testable shape. `Unknown` is a valid answer —
//! the pipeline must never invent context.

use serde::{Deserialize, Serialize};

/// The kind of work the active application is most likely doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AppType {
    Email,
    Chat,
    Social,
    Coding,
    Document,
    Browser,
    Terminal,
    #[default]
    Unknown,
}

/// The active application, normalized.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ApplicationContext {
    /// Stable id: bundle id on macOS, process name on Windows, or `""`.
    pub application_id: String,
    /// Human-readable name, e.g. "Gmail".
    pub application_name: String,
    pub application_type: AppType,
    /// Window title when the platform exposes it reliably.
    pub window_title: Option<String>,
    /// 0.0..=1.0 — how confident the detection is.
    pub confidence: f32,
}

impl ApplicationContext {
    pub fn unknown() -> Self {
        Self::default()
    }

    pub fn is_known(&self) -> bool {
        !self.application_id.is_empty() && self.application_type != AppType::Unknown
    }
}

/// Normalizes a raw (id, name) pair into an [`ApplicationContext`].
///
/// The table is deliberately coarse: a few well-known apps get a category,
/// everything else falls back to name heuristics, and anything unrecognized
/// becomes `Unknown` with low confidence.
pub fn normalize(application_id: &str, application_name: &str) -> ApplicationContext {
    let id = application_id.to_ascii_lowercase();
    let name = application_name.to_ascii_lowercase();

    let (application_type, confidence) = classify(&id, &name);
    let name = if application_name.is_empty() {
        application_id.to_string()
    } else {
        application_name.to_string()
    };
    ApplicationContext {
        application_id: application_id.to_string(),
        application_name: name,
        application_type,
        window_title: None,
        confidence,
    }
}

// Known apps by bundle id / process name. Every entry is lowercase: ids and
// names are lowercased before comparison, so an entry with a capital letter
// could never match (finding F8). `every_list_entry_matches_its_own_type`
// pins this for every entry.
const EMAIL: &[&str] = &[
    "com.google.gmail",
    "gmail",
    "com.microsoft.outlook",
    "outlook",
    "thunderbird",
    "org.mozilla.thunderbird",
    "com.apple.mail",
    "mail",
];
const CHAT: &[&str] = &[
    "slack",
    "com.slackmac.slack",
    "com.slackmac.bundled",
    "com.tinyspeck.slackmacgap",
    "teams",
    "msteams",
    "com.microsoft.teams",
    "com.microsoft.teams2",
    "com.tencent.qq",
    "discord",
    "com.discord.app",
    "com.hnc.discord",
    "com.apple.imessage",
    "com.apple.mobilesms",
    "messages",
    "telegram",
    "com.telegram.desktop",
    "ru.keepcoder.telegram",
    "com.protonmail.messenger",
    "whatsapp",
    "net.whatsapp.whatsapp",
    "signal",
    "org.whispersystems.signal-desktop",
];
/// Chat apps used for work. Every entry is also in [`CHAT`]; a chat app not
/// listed here is a personal messenger.
const WORK_CHAT: &[&str] = &[
    "slack",
    "com.slackmac.slack",
    "com.slackmac.bundled",
    "com.tinyspeck.slackmacgap",
    "teams",
    "msteams",
    "com.microsoft.teams",
    "com.microsoft.teams2",
];
const SOCIAL: &[&str] = &[
    "com.linkedin.linkedin",
    "linkedin",
    "com.twitter.tweetdeck",
    "x",
    "mastodon",
    "com.tencent.wechat",
    "wechat",
];
/// Social apps used for work. Every entry is also in [`SOCIAL`].
const WORK_SOCIAL: &[&str] = &["com.linkedin.linkedin", "linkedin"];
const CODING: &[&str] = &[
    "com.microsoft.vslite",
    "com.microsoft.vscode",
    "code",
    "com.jetbrains.intellij",
    "intellij",
    "com.jetbrains.pycharm",
    "pycharm",
    "com.apple.dt.xcode",
    "xcode",
    "org.sublimehq.sublimetext",
    "subl",
    "com.google.itools.ide",
    "androidstudio",
    "com.torusoid.sublime_merge",
    "gitkraken",
    "com.github.stove",
    "zed",
    "dev.zed.zed",
    "com.rustrover.rustrover",
    "clion",
    "goland",
    // Cursor and Copilot-in-editor are code editors (finding F11): code
    // editors and terminals get the coding profile and no style.
    "com.todesktop.230313mzl4w4u92",
    "cursor",
    "github.copilot",
];
const DOCUMENT: &[&str] = &[
    "com.microsoft.word",
    "word",
    "com.apple.pages",
    "pages",
    "com.google.docs",
    "docs",
    "com.notion.id",
    "notion",
    "com.apple.keynote",
    "keynote",
    "com.microsoft.powerpoint",
    "powerpoint",
    "com.microsoft.excel",
    "excel",
    "com.apple.numbers",
    "numbers",
    "com.apple.textedit",
    "textedit",
    "com.obsidian",
    "obsidian",
    "com.obsidian.mac",
    "md.obsidian",
    "com.affinity.publisher",
];
const BROWSER: &[&str] = &[
    "com.apple.safari",
    "safari",
    "com.google.chrome",
    "chrome",
    "com.mozilla.firefox",
    "org.mozilla.firefox",
    "firefox",
    "company.thebrowser.browser",
    "arc",
    "com.brave.browser",
    "brave",
    "com.vivaldi.vivaldi",
    "vivaldi",
    "com.microsoft.edgemac",
    "msedge",
    "com.operasoftware.opera",
    "opera",
];
const TERMINAL: &[&str] = &[
    "com.apple.terminal",
    "terminal",
    "com.googlecode.iterm2",
    "iterm",
    "iterm2",
    "dev.warp.warp-stable",
    "dev.warp.warp",
    "warp",
    "com.mitchellh.ghostty",
    "ghostty",
    "com.cmuxterm.app",
    "cmux",
    "net.kovidgoyal.kitty",
    "kitty",
    "com.github.wez.wezterm",
    "wezterm",
    "wezterm-gui",
    "org.alacritty",
    "io.alacritty",
    "alacritty",
    "com.torch.openconsole",
    "app.crynta.terax",
    "terax",
    "windowsterminal",
];
/// Desktop AI assistants and AI chat clients. They have no [`AppType`] of
/// their own (most classify as `Unknown`); style routing asks
/// [`is_ai_chat`] directly. Kept in step with the AI chat rows of
/// `crate::profile::APP_PROFILE_TABLE`.
const AI_CHAT: &[&str] = &[
    "chatgpt",
    "com.openai.chat",
    "com.openai.chatgpt",
    "claude",
    "com.anthropic.claudefordesktop",
    "perplexity",
    "ai.perplexity.mac",
];

/// The lowercased, non-empty id and name tokens of one app.
fn tokens(id: &str, name: &str) -> Vec<String> {
    [id, name]
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn listed(list: &[&str], tokens: &[String]) -> bool {
    list.iter().any(|k| tokens.iter().any(|t| t == k))
}

/// True for desktop AI assistants and AI chat clients (ChatGPT, Claude,
/// Perplexity). Cursor and Copilot-in-editor are code editors, not AI chat.
pub fn is_ai_chat(app: &ApplicationContext) -> bool {
    listed(AI_CHAT, &tokens(&app.application_id, &app.application_name))
}

/// True for chat and social apps used for work (Slack, Teams, LinkedIn).
/// Every other chat or social app is personal.
pub fn is_work_messaging(app: &ApplicationContext) -> bool {
    let t = tokens(&app.application_id, &app.application_name);
    listed(WORK_CHAT, &t) || listed(WORK_SOCIAL, &t)
}

fn classify(id: &str, name: &str) -> (AppType, f32) {
    let tokens = tokens(id, name);
    let find = |list: &[&str]| listed(list, &tokens);

    if find(EMAIL) {
        (AppType::Email, 0.95)
    } else if find(CHAT) {
        (AppType::Chat, 0.95)
    } else if find(SOCIAL) {
        (AppType::Social, 0.9)
    } else if find(CODING) {
        (AppType::Coding, 0.95)
    } else if find(DOCUMENT) {
        (AppType::Document, 0.9)
    } else if find(BROWSER) {
        (AppType::Browser, 0.9)
    } else if find(TERMINAL) {
        (AppType::Terminal, 0.9)
    } else if id.is_empty() && name.is_empty() {
        (AppType::Unknown, 0.0)
    } else {
        // Detected an app but don't know its category.
        (AppType::Unknown, 0.5)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn known_apps_get_categories() {
        assert_eq!(
            normalize("com.google.Chrome", "Google Chrome").application_type,
            AppType::Browser
        );
        assert_eq!(
            normalize("com.google.gmail", "Gmail").application_type,
            AppType::Email
        );
        assert_eq!(normalize("Slack", "slack").application_type, AppType::Chat);
        assert_eq!(
            normalize("com.microsoft.VSCode", "Code").application_type,
            AppType::Coding
        );
        assert_eq!(
            normalize("com.apple.Terminal", "Terminal").application_type,
            AppType::Terminal
        );
        assert_eq!(
            normalize("com.notion.id", "Notion").application_type,
            AppType::Document
        );
        assert_eq!(
            normalize("com.linkedin.LinkedIn", "LinkedIn").application_type,
            AppType::Social
        );
    }

    #[test]
    fn unknown_app_is_honest() {
        let ctx = normalize("com.example.foo", "Foo");
        assert_eq!(ctx.application_type, AppType::Unknown);
        assert!(ctx.confidence < 0.9);
    }

    #[test]
    fn empty_is_unknown() {
        let ctx = normalize("", "");
        assert!(!ctx.is_known());
        assert_eq!(ctx.confidence, 0.0);
    }

    #[test]
    fn gmail_via_name_only() {
        let ctx = normalize("", "Gmail");
        assert_eq!(ctx.application_type, AppType::Email);
    }

    /// Finding F8: every entry in every list must be reachable. Ids and names
    /// are lowercased before comparison, so an entry with a capital letter, or
    /// one shadowed by an earlier list, would silently never match.
    #[test]
    fn every_list_entry_matches_its_own_type() {
        let lists: [(&[&str], AppType); 7] = [
            (EMAIL, AppType::Email),
            (CHAT, AppType::Chat),
            (SOCIAL, AppType::Social),
            (CODING, AppType::Coding),
            (DOCUMENT, AppType::Document),
            (BROWSER, AppType::Browser),
            (TERMINAL, AppType::Terminal),
        ];
        for (list, expected) in lists {
            for entry in list {
                assert_eq!(
                    entry.to_ascii_lowercase(),
                    *entry,
                    "{entry} has a capital and can never match"
                );
                assert_eq!(
                    normalize(entry, "").application_type,
                    expected,
                    "{entry} as an id"
                );
                assert_eq!(
                    normalize("", entry).application_type,
                    expected,
                    "{entry} as a name"
                );
                // The platform reports mixed case; the match must not care.
                assert_eq!(
                    normalize(&entry.to_ascii_uppercase(), "").application_type,
                    expected,
                    "{entry} uppercased"
                );
            }
        }
    }

    #[test]
    fn work_lists_are_subsets_and_ai_chat_entries_match() {
        for entry in WORK_CHAT {
            assert!(CHAT.contains(entry), "{entry} missing from CHAT");
            assert!(is_work_messaging(&normalize(entry, "")), "{entry}");
        }
        for entry in WORK_SOCIAL {
            assert!(SOCIAL.contains(entry), "{entry} missing from SOCIAL");
            assert!(is_work_messaging(&normalize("", entry)), "{entry}");
        }
        for entry in AI_CHAT {
            assert_eq!(entry.to_ascii_lowercase(), *entry);
            assert!(is_ai_chat(&normalize(entry, "")), "{entry} as an id");
            assert!(is_ai_chat(&normalize("", entry)), "{entry} as a name");
        }
    }

    #[test]
    fn real_bundle_ids_with_capitals_classify() {
        assert_eq!(
            normalize("dev.zed.Zed", "Zed").application_type,
            AppType::Coding
        );
        assert_eq!(
            normalize("com.microsoft.VSCode", "").application_type,
            AppType::Coding
        );
        assert_eq!(
            normalize("com.brave.Browser", "").application_type,
            AppType::Browser
        );
        assert_eq!(
            normalize("com.operasoftware.Opera", "").application_type,
            AppType::Browser
        );
        assert_eq!(
            normalize("dev.warp.Warp-Stable", "").application_type,
            AppType::Terminal
        );
        assert_eq!(
            normalize("com.tinyspeck.slackmacgap", "Slack").application_type,
            AppType::Chat
        );
    }

    #[test]
    fn personal_and_work_messaging_split() {
        assert!(is_work_messaging(&normalize(
            "com.tinyspeck.slackmacgap",
            "Slack"
        )));
        assert!(is_work_messaging(&normalize(
            "com.microsoft.teams2",
            "Microsoft Teams"
        )));
        assert!(is_work_messaging(&normalize("", "LinkedIn")));
        assert!(!is_work_messaging(&normalize(
            "com.apple.MobileSMS",
            "Messages"
        )));
        assert!(!is_work_messaging(&normalize(
            "net.whatsapp.WhatsApp",
            "WhatsApp"
        )));
        assert!(!is_work_messaging(&normalize("com.hnc.Discord", "Discord")));
        assert!(!is_work_messaging(&normalize(
            "com.google.Chrome",
            "Google Chrome"
        )));
    }

    /// The terminals people actually dictate into, by the bundle id (macOS)
    /// or process name (Windows) the platform reports, and by display name.
    /// Mixed case on purpose: the platform reports ids like
    /// `com.mitchellh.ghostty` and `net.kovidgoyal.kitty` with capitals in
    /// some APIs, and the match must not care (F8). A terminal that falls to
    /// `Unknown` loses both the terminal delivery rule and the Off profile.
    pub(crate) const REAL_TERMINALS: &[(&str, &str)] = &[
        ("com.cmuxterm.app", "cmux"),
        ("com.mitchellh.ghostty", "Ghostty"),
        ("net.kovidgoyal.kitty", "kitty"),
        ("com.github.wez.wezterm", "WezTerm"),
        ("org.alacritty", "Alacritty"),
        ("io.alacritty", "Alacritty"),
        ("dev.warp.Warp-Stable", "Warp"),
        ("dev.warp.Warp", "Warp"),
        ("com.googlecode.iterm2", "iTerm2"),
        ("com.googlecode.iterm2", "iTerm"),
        ("com.apple.Terminal", "Terminal"),
        ("app.crynta.terax", "Terax"),
        // Windows process names.
        ("WindowsTerminal", "WindowsTerminal"),
        ("wezterm-gui", "wezterm-gui"),
        ("alacritty", "alacritty"),
        ("kitty", "kitty"),
    ];

    #[test]
    fn real_terminals_classify_as_terminal_by_id_and_by_name() {
        for (id, name) in REAL_TERMINALS {
            assert_eq!(
                normalize(id, name).application_type,
                AppType::Terminal,
                "{id} / {name}"
            );
            assert_eq!(
                normalize(id, "").application_type,
                AppType::Terminal,
                "{id} as an id alone"
            );
            assert_eq!(
                normalize("", name).application_type,
                AppType::Terminal,
                "{name} as a name alone"
            );
        }
    }

    /// tmux, screen and friends run inside a terminal app: the frontmost app
    /// is the host terminal, so they need no entry of their own. Editors and
    /// AI chat apps must not be swept into the terminal list.
    #[test]
    fn editors_and_ai_chat_apps_are_not_terminals() {
        for (id, name) in [
            ("com.todesktop.230313mzl4w4u92", "Cursor"),
            ("github.copilot", ""),
            ("com.microsoft.VSCode", "Code"),
            ("com.openai.chat", "ChatGPT"),
            ("com.anthropic.claudefordesktop", "Claude"),
        ] {
            assert_ne!(
                normalize(id, name).application_type,
                AppType::Terminal,
                "{id} {name}"
            );
        }
    }

    /// F11: Cursor and Copilot-in-editor are code editors, not AI chat, so
    /// they get the coding profile (Off) and no style.
    #[test]
    fn cursor_and_copilot_are_code_editors() {
        for (id, name) in [
            ("com.todesktop.230313mzl4w4u92", "Cursor"),
            ("", "Cursor"),
            ("github.copilot", ""),
        ] {
            let app = normalize(id, name);
            assert_eq!(app.application_type, AppType::Coding, "{id} {name}");
            assert!(!is_ai_chat(&app), "{id} {name}");
        }
    }

    #[test]
    fn ai_chat_apps_are_recognised_and_others_are_not() {
        assert!(is_ai_chat(&normalize("com.openai.chat", "ChatGPT")));
        assert!(is_ai_chat(&normalize(
            "com.anthropic.claudefordesktop",
            "Claude"
        )));
        assert!(is_ai_chat(&normalize("ai.perplexity.mac", "Perplexity")));
        assert!(!is_ai_chat(&normalize(
            "com.tinyspeck.slackmacgap",
            "Slack"
        )));
        assert!(!is_ai_chat(&normalize("", "")));
    }
}
