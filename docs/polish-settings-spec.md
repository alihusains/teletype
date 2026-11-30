# Polish and Settings consolidation: P1 spec

Target file: `docs/polish-settings-spec.md`. Written 2026-11-29 against `main` @ `c92da8b`. Read-only pass: no file was modified, no test was run.

Shorthand used in citations:

| Short | File |
|---|---|
| CMD | `crates/teletype-desktop/src/commands.rs` |
| DPS | `ui/src/settings/DictationPolishSections.tsx` |
| SS | `ui/src/screens/SettingsScreen.tsx` |
| TS | `ui/src/screens/TransformsScreen.tsx` |
| StS | `ui/src/screens/StylesScreen.tsx` |
| PS | `ui/src/screens/PersonalizationScreen.tsx` |
| KS | `ui/src/screens/KeybindsScreen.tsx` |
| MSS | `ui/src/settings/MicrophoneSoundsSections.tsx` |
| KCS | `ui/src/settings/KeybindsClipboardSections.tsx` |
| PULS | `ui/src/settings/PermissionsUpdatesLicenseSections.tsx` |
| REACH | `crates/teletype-desktop/tests/settings_reachability.rs` |
| IPC | `crates/teletype-core/tests/ipc_contract.rs` |

## Owner decisions (2026-11-29)

Answers to section I, recorded so P2 and P3 do not re-ask.

Correction (post-ship): B1 below calls the sidebar label "AI Polish"; the shipped sidebar label is "Polish".

| Q | Decision | Consequence |
|---|---|---|
| 1 | Cleanup Off stops only fillers, backtrack and the model | Dictionary, number formatting and spoken punctuation stay on in every level |
| 2 | Default Cleanup level is Standard | Matches today's behaviour |
| 3 | No existing users (app not published or marketed). Default must wow: understand intent, remove fillers, fix grammar and verb tense, reword for clarity, reorder for readability, add structure, keep the speaker's tone | No back-compat constraint on defaults. The default is an intent-aware Standard polish with Auto style (no fixed Formal or Casual). Reword, reorder and structure are ON by default. See "Default behaviour bar" below |
| 4 | Browsers and AI chat: the user decides | Style tab gets a per-category "Apply a style in browsers" and "in AI chat" choice, not a fixed rule. Coding and terminal stay no-style |
| 5 | Yes: remove Style and Personalization sidebar items, redirect, Command Mode switch in Experimental | Caveat found in the installed Flow app: Flow keeps Style as its own sidebar item next to Transforms. We merge anyway as decided. Re-exposing Style as a sidebar item later is a one-line nav change |

### Default behaviour bar (from owner, Q3)

Polish at Standard must: remove fillers, fix grammar and verb tense, reword for clarity, reorder for readability, add structure (lists, paragraphs) where the speech implies it, and keep the speaker's tone. The existing "What Polish fixes" rules (`TransformsScreen.tsx`, concise, clarity, reorder, and others) already name most of these, so P2 turns them on by default rather than inventing new ones.

Guardrails that must still hold: never invent facts, names or numbers; raw transcript is delivered if anything fails; cleanup-only models (S1-mini, SpeakoFlow Mini) cannot reword or reorder and must say so (F4). Reordering and rewording raise the change budget (`polish_max_change_percent`), so G-series eval cases must cover meaning preservation.

### Flow reference, from the installed app (screenshot 2026-11-29)

Flow's Transforms screen: an Opt-in toggle with "Opt+O to view changes", an "Auto Apply After Dictation" row (dropdown set to Polish plus a switch), and "My Transforms" cards each bound to Opt+1, Opt+2, Opt+3: Polish ("Improve clarity and conciseness"), Prompt Engineer, Rewriter, plus "Create your own", "Reset to defaults" and "Create New". Teletype already has this model (presets, auto-apply, create your own). Parity work is the default behaviour and the "view changes" affordance, not a new screen.

## 0. Summary

1. The `Settings` struct has 79 fields. Verified by counting `pub` fields in CMD:553-887.
2. Target: 23 visible controls across Polish and Settings (21 struct fields behind them), 22 in collapsed Advanced areas, 15 internal constants, 6 auto, 15 left on their own feature screens (Models, Dictionary, AutoText, Command Mode, Notetaker). Sum is 79.
3. This is not a UI-only job. Three backend pieces are required: a settings visibility registry with guard tests, a Cleanup level that is a real ceiling, and a style category resolver. Estimated 8 to 11 working days of backend before the UI can be honest.
4. Neither Settings nor the AI Polish screen has tabs today. Settings is one flat scroll with group headings (SS:977-1194). AI Polish is a stack of bands (TS:780, 892, 1051, 1062, 1154, 1232). "Shrinks to 4 tabs" is a build, not a trim.
5. Four things in the brief do not match what I found. They are listed in section I and must be settled before P2 starts.

### Findings that change the plan (ranked)

| # | Severity | Finding | Evidence |
|---|---|---|---|
| F1 | warning | A global polish profile of Off does not turn polish off. The category table beats the global default, and the local bandit can apply a learned profile when there is no explicit per-app override. A Cleanup "Off" built as a plain write to `polish_profile` would still polish email. | `profile.rs:334-364` (table rows are tried before `default_profile`), `dictation_stages.rs:491-521` ("The global default is not an explicit override"), `profile_bandit.rs:288-293` |
| F2 | warning | Two fields pass the reachability guard only because a test file reads them. `learnNamesFromScreen` and `keepAudioForSelfTests` have no UI row and no Rust reader. The guard walks all of `ui/src`, tests included. | REACH:269-281 and REACH:393-399; only hits are `ui/src/test/learningSettings.test.tsx:160-161`; rows removed per DPS:832; no Rust reader found by grep outside CMD |
| F3 | warning | The UI guard checks that the TypeScript `Settings` interface declares a key, not that a control exists. Hiding a control today is invisible to the guard. | IPC:635-655 |
| F4 | warning | On cleanup-only models, Natural and Structured fall back to Clean. So Cleanup Light and Standard would behave the same on S1-mini and SpeakoFlow Mini. The UI must say so. | `profile.rs:468-479`, `style.rs:297-316` |
| F5 | info | `Settings.learn_from_edits` is a mirror. The engine reads `UserProfile.learn_from_edits`. | DPS:863-870, `pipeline.rs:611`, `dictation/session/learning.rs:105-108` |
| F6 | info | Five settings have two controls today: polish change limit (DPS:652, TS:1138), auto-apply (DPS:676, TS:1167), AutoText while typing (DPS:811, `AutoTextScreen.tsx:310`), per-app language (SS:597-645, PS:276-410), learn from edits (DPS:943, PS:668). | as cited |
| F7 | info | The AI Polish screen saves by reading the whole settings object and writing it back, which can revert another screen's change. A non-clobbering patch command already exists. | TS:398-399, 603-604, 679-680, 689-690; CMD:889-896; `commands/settings.rs:388` |
| F8 | info | The app classifier has entries that can never match (ids are lowercased before comparison, some list entries contain capitals), and it has no personal versus work split for chat. | `context/mod.rs:55`, `:126`, `:164`, `:178`, `:84-99` |

## A. Field table (all 79)

Dispositions:

- VISIBLE: has a control on a main tab.
- VISIBLE (merged): no control of its own. One visible control writes it.
- VISIBLE (feature screen): stays on the screen that owns the feature. Out of scope, unchanged.
- ADVANCED: inside a collapsed "Advanced" area, closed by default.
- INTERNAL-CONSTANT: no control anywhere. The saved value is still read and honoured, so nobody's behaviour changes on upgrade. New installs get the default.
- AUTO: state or a value the app derives. Never a control.

Line numbers in column 2 are in CMD. Defaults are from `impl Default for Settings` (CMD:1382-1467) and the `default_*` functions.

| # | Field (CMD line) | UI today | Disposition | Destination | Default | Reason |
|---|---|---|---|---|---|---|
| 1 | `hotkey` (554) | KS:394, shown in Settings via SS:1000; PULS:176 | VISIBLE | Settings, General, Shortcuts | empty, set in onboarding | The one shortcut everyone needs |
| 2 | `recording_mode` (555) | DPS:157-166 | VISIBLE | Settings, General | Hold | Core behaviour choice |
| 3 | `selected_speech_model` (556) | DPS:184 read-only chip; chosen on Models | VISIBLE (feature screen) | Models | host default (CMD:1387) | Remove the read-only row from Settings |
| 4 | `speech_engine` (561) | none (IPC:710-714) | AUTO | none | Whisper (CMD:1261) | Derived from the model |
| 5 | `language` (562) | DPS:169-173 | VISIBLE | Settings, General, Languages | auto | Core |
| 6 | `input_device` (563) | MSS:77-83 | VISIBLE | Settings, General, Microphone | empty, system default | Core |
| 7 | `restore_clipboard` (564) | KCS:22-27 | ADVANCED | Settings, System | true | Rarely changed |
| 8 | `keep_text_on_clipboard` (570) | KCS:33-38 | ADVANCED | Settings, System | true | Rarely changed |
| 9 | `auto_apply_transform` (571) | DPS:676-681; TS:1167 | ADVANCED | Polish, Advanced | true | Cleanup Off covers the common case |
| 10 | `show_tray_icon` (572) | DPS:804-807 | VISIBLE | Settings, System | true | System tab staple |
| 11 | `has_completed_onboarding` (573) | SS:805, button at SS:1016 | AUTO | "Run setup again" button in General | false | State, not a setting |
| 12 | `selected_llm_model` (574) | DPS:443-450 chip | VISIBLE (feature screen) | Models; read-only chip in Polish header | host default (CMD:1396) | Model ids stay out of the main flow |
| 13 | `typing_autotext_enabled` (579) | DPS:811-814; `AutoTextScreen.tsx:310` | VISIBLE (feature screen) | AutoText | true | Remove the Settings duplicate |
| 14 | `autotext_timing` (584) | `AutoTextScreen.tsx:293` | VISIBLE (feature screen) | AutoText | delimiter | Unchanged |
| 15 | `remove_filler_words` (585) | DPS:235-239 | VISIBLE (merged) | Polish, Cleanup level | true | Written by the level |
| 16 | `filler_words` (586) | DPS:303-371 | ADVANCED | Polish, Advanced, "Words to always remove" | built-in list (CMD:1681) | Power-user list |
| 17 | `filler_strength` (590) | DPS:244-248 | VISIBLE (merged) | Polish, Cleanup level | standard | Written by the level |
| 18 | `pill_position` (592) | SS:1053-1056 | VISIBLE | Settings, System | bottomCenter | Pill visibility group |
| 19 | `always_show_pill` (594) | SS:1062-1065 | VISIBLE | Settings, System | false | Pill visibility group |
| 20 | `active_style_profile` (597) | StS:201, 244 | VISIBLE (merged) | Polish, Style, "Other" row | style-concise (CMD:1087) | Becomes the fallback style |
| 21 | `scratchpad_enabled` (600) | `NotetakerScreen.tsx:214` | VISIBLE (feature screen) | Notetaker | false | Unchanged |
| 22 | `app_icon` (603) | SS:1070-1118 | ADVANCED | Settings, System | white | Cosmetic |
| 23 | `transcripts_dir` (607) | SS:1178-1186 | VISIBLE | Settings, Privacy | empty, default folder | Where your words are stored |
| 24 | `save_recordings` (616) | DPS:774-780 | VISIBLE | Settings, Privacy | true | Privacy choice |
| 25 | `selected_llm_provider` (619) | DPS:449 chip; `ModelsScreen.tsx:358` | AUTO | none | local-server | Set by picking a model |
| 26 | `openai_base_url` (622) | `ModelsScreen.tsx:315` | VISIBLE (feature screen) | Models | `https://api.openai.com/v1` | Unchanged |
| 27 | `openai_model` (625) | `ModelsScreen.tsx:316` | VISIBLE (feature screen) | Models | gpt-4o-mini | Unchanged |
| 28 | `enable_developer_tab` (628) | DPS:818-821 | VISIBLE | Settings, Experimental | false | Diagnostic |
| 29 | `send_crash_reports` (636) | PULS:224-229 | VISIBLE | Settings, Privacy | true | Privacy choice |
| 30 | `command_mode_enabled` (640) | `CommandModeScreen.tsx:149` | VISIBLE | Settings, Experimental (same field as the Command Mode screen switch) | false | Owner decision |
| 31 | `command_decider_model` (647) | `CommandModeScreen.tsx:151` | VISIBLE (feature screen) | Command Mode | neudecide-q4 | Unchanged |
| 32 | `pill_style` (652) | SS:1044-1046 | VISIBLE | Settings, System | classic | Pill visibility group |
| 33 | `vad_auto_stop` (659) | DPS:192-196 | ADVANCED | Settings, General | false | Applies only in hands-free hold (CMD:653-657) |
| 34 | `vad_silence_ms` (663) | DPS:200-207 | ADVANCED | Settings, General | 800 | Depends on 33 |
| 35 | `polish_gate_enabled` (670) | DPS:609-614 | INTERNAL-CONSTANT | none | true | Latency tuning, not a user idea |
| 36 | `polish_gate_threshold_words` (673) | DPS:617-629 | INTERNAL-CONSTANT | none | 12 | Tuned by a 520-case sweep (`gate.rs:12-16`) |
| 37 | `polish_max_change_percent` (679) | DPS:639-664; TS:1138 | ADVANCED | Polish, Advanced | 40 | The level sets the budget; raw percent is for experts |
| 38 | `polish_profile` (683) | DPS:498-503 | VISIBLE (merged) | Polish, Cleanup level | natural | Written by the level |
| 39 | `polish_app_profiles` (688) | DPS:518-594 | ADVANCED | Polish, Advanced, "Cleanup per app" | empty | Engineer-grade table |
| 40 | `app_language_overrides` (694) | SS:597-645; PS:276-410 | ADVANCED | Settings, General, Languages | empty | One home instead of two |
| 41 | `restore_emoji` (698) | DPS:255-258 | INTERNAL-CONSTANT | none | true | Nobody should need to think about it |
| 42 | `spoken_emoji` (703) | DPS:262-265 | INTERNAL-CONSTANT | none | true | Same |
| 43 | `spoken_punctuation` (708) | DPS:269-272 | INTERNAL-CONSTANT | none | true | Same |
| 44 | `enabled_packs` (712) | Dictionary packs rail (`DictionaryScreen.tsx:65`) | VISIBLE (feature screen) | Dictionary | empty | Unchanged |
| 45 | `theme` (716) | SS:1127-1148 | VISIBLE | Settings, System | system | System staple |
| 46 | `reduce_motion` (721) | SS:1151-1163 | AUTO | none | false, follows the OS | The OS preference already applies (CMD:717-719) |
| 47 | `live_preview_enabled` (726) | DPS:392-396 | ADVANCED | Settings, System | true | On for everyone; off is a battery choice |
| 48 | `play_recording_sounds` (730) | MSS:121-125 | VISIBLE | Settings, System, Sounds | true | System staple |
| 49 | `recording_sound` (735) | MSS:129-131 | ADVANCED | Settings, System | Tink | Cosmetic |
| 50 | `cancel_hotkey` (739) | KS:404 | ADVANCED | Settings, General, "More shortcuts" | Escape | Default is right for nearly everyone |
| 51 | `smart_insertion` (744) | KCS:44-49 | INTERNAL-CONSTANT | none | true | Should simply work |
| 52 | `warm_engine_policy` (752) | MSS:92-96 | INTERNAL-CONSTANT | none | always | All numeric values now mean the same thing (CMD:745-750) |
| 53 | `match_strictness` (756) | `DictionaryScreen.tsx:149` | VISIBLE (feature screen) | Dictionary | standard | Unchanged |
| 54 | `dictionary_enabled` (761) | `DictionaryScreen.tsx:150` | VISIBLE (feature screen) | Dictionary | true | Unchanged |
| 55 | `polish_rules` (767) | TS:1062 band, saved at TS:603-604 | ADVANCED | Polish, Advanced | all five on (CMD:1056) | Ignored by fixed-prompt models (TS:1064-1067) |
| 56 | `list_style` (771) | TS:1121 | ADVANCED | Polish, Advanced | bullets | Formatting detail |
| 57 | `polish_custom_instructions` (777) | TS:398-399 | ADVANCED | Polish, Advanced | empty | Expert feature (brain D012) |
| 58 | `polish_prompt_override` (784) | `PolishPlayground.tsx:48`, `:69`; TS:1051-1058 | ADVANCED | Polish, Advanced | none | Expert feature |
| 59 | `date_format` (790) | `AutoTextScreen.tsx:296` | VISIBLE (feature screen) | AutoText | empty, ISO | Unchanged |
| 60 | `quick_add_hotkey` (794) | KS:483; `DictionaryScreen.tsx:1190` | VISIBLE (feature screen) | Dictionary; listed read-only under "More shortcuts" | empty | Belongs with the dictionary |
| 61 | `show_language_coach` (798) | SS:1166-1170 | ADVANCED | Settings, System | true | Controls one Insights card |
| 62 | `command_hotkey` (803) | KS:499; `CommandModeScreen.tsx:142` | VISIBLE (feature screen) | Command Mode | Ctrl+Option+Space, Ctrl+Alt+Space on Windows | Belongs with the feature |
| 63 | `paste_last_hotkey` (808) | KS:525 | ADVANCED | Settings, General, "More shortcuts" | Cmd+Ctrl+V, Ctrl+Alt+V elsewhere | Secondary shortcut |
| 64 | `command_wake_phrase` (812) | KS:510-515 | VISIBLE (feature screen) | Command Mode | true | Belongs with the feature |
| 65 | `noise_reduction_enabled` (815) | DPS:211-215 | ADVANCED | Settings, General, Microphone | true | Troubleshooting switch |
| 66 | `pending_notice` (823) | `App.tsx:149` | AUTO | none | none | One-time banner state |
| 67 | `crash_notice` (828) | `App.tsx:150` | AUTO | none | none | One-time banner state |
| 68 | `polish_whole_text_at_end` (832) | DPS:666-671 | INTERNAL-CONSTANT | none | false | Engine detail |
| 69 | `polish_skip_when_clean` (838) | DPS:631-636 | INTERNAL-CONSTANT | none | false | Brain D050 fixed the default at "always run" |
| 70 | `instant_start` (842) | DPS:703-708 | VISIBLE | Settings, Experimental | off | Records before the key press; an opt-in experiment |
| 71 | `prefer_builtin_mic_with_bt` (847) | none (DPS:716 comment) | INTERNAL-CONSTANT | none | true | No reader yet (REACH:416-425) |
| 72 | `audio_conditioning` (851) | none (DPS:716 comment) | INTERNAL-CONSTANT | none | false | No reader yet (REACH:416-425) |
| 73 | `learn_from_edits` (856) | DPS:943-952; PS:668 | VISIBLE | Polish, Learning | true | Core learning switch (mirror, see F5) |
| 74 | `learn_undo_secs` (862) | DPS:962-980 | INTERNAL-CONSTANT | none | 12 | A timer length is not a user decision |
| 75 | `learn_names_from_screen` (866) | none (DPS:832 comment) | INTERNAL-CONSTANT | none | true | No reader (F2) |
| 76 | `keep_audio_for_self_tests` (871) | none (DPS:832 comment) | INTERNAL-CONSTANT | none | false | No reader (F2) |
| 77 | `duck_other_audio` (877) | DPS:219-223 | ADVANCED | Settings, General, Microphone | true | Good default |
| 78 | `duck_level` (881) | none | INTERNAL-CONSTANT | none | 0.2 | Already has no control |
| 79 | `pause_media_while_dictating` (886) | DPS:227-231 | ADVANCED | Settings, General, Microphone | false | macOS-only opt-in (CMD:882-884) |

Tally: VISIBLE 17, VISIBLE (merged) 4, VISIBLE (feature screen) 15, ADVANCED 22, INTERNAL-CONSTANT 15, AUTO 6. Total 79.

Rule for INTERNAL-CONSTANT: a user who saved a non-default value keeps it, but can no longer see it. Polish Advanced and Settings Advanced must each end with a line "N hidden settings differ from the defaults" and a "Reset hidden settings" button. Without this, hiding strands people on old choices.

## B. Target information architecture

### B1. Polish (sidebar label "AI Polish", screen id stays `transforms`)

Header, always visible: one status line. "Polish is on. Using: [model name]" with a link to Models. No settings in the header.

| Tab | Section | Control and label | Backing | Visible count |
|---|---|---|---|---|
| Style | How you sound | Four rows: "Personal messages", "Work messages", "Email", "Everything else". Each row is a 3-way choice. Personal: Formal, Casual, Very casual. The other three: Formal, Casual, Excited. Each row shows a one-line sample of the same sentence in that style. | Style store (not `Settings`), plus `active_style_profile` for "Everything else" | 4 |
| Style | Different for one app (secondary, collapsed list) | "Add an app" picks from apps you have dictated into, then a style. Not a text box for bundle ids. | `app_style_overrides` in the style store | 0 (action, not a setting) |
| Style | Note lines | "Code editors, terminals, browsers and AI chat apps get no style." "Styles apply to English." Both shown only if the owner confirms them (section I, Q4). | none | 0 |
| Cleanup | How much to tidy up | One 3-way choice. "Off: types exactly what you said." "Light: removes ums and false starts, fixes punctuation." "Standard: also fixes grammar and makes it read well." | `remove_filler_words`, `filler_strength`, `polish_profile` | 1 |
| Cleanup | Changing your mind mid-sentence | Read-only explainer with one example: "Say 'at five, no wait, six' and Teletype types 'at six'." On in Light and Standard, off in Off. No switch. | none (new pipeline input, section E) | 0 |
| Cleanup | Model limit notice | Shown only on cleanup-only models: "Your current model does Light cleanup. Pick a larger model for Standard." Link to Models. | `get_polish_profile_info` | 0 |
| Try it | Try it on your own words | The existing preview band (TS:892) and compare view (StS:477). Type or dictate, see before and after with the current Style and Cleanup. | none | 0 |
| Learning | Learn from my edits | Switch. "Teletype watches how you fix its text and improves." | `learn_from_edits` plus `UserProfile.learn_from_edits` | 1 |
| Learning | Add corrected words to my dictionary | Switch. "When you fix a name or term, Teletype remembers it." | `UserProfile.learn_terminology` (not a `Settings` field) | 1 |
| Learning | What Teletype learned | The lists from PS:730 and PS:829, with Forget per item, "Forget everything", and "Import names from Contacts" (DPS:954-960). | commands only | 0 |
| Advanced (collapsed) | 8 rows | "Only polish when I press a shortcut" (9), "Words to always remove" (16), "How much Polish may change" (37), "Cleanup per app" (39), "What Polish fixes" (55), "List format" (56), "Extra instructions" (57), "Custom prompt" (58). Each row that the current model ignores is hidden, not greyed. | as numbered | 0 visible, 8 advanced |

Polish visible controls: 7.

### B2. Settings (4 tabs)

| Tab | Visible controls | Advanced (collapsed) |
|---|---|---|
| General | "Dictation shortcut" (1), "Hold or tap to talk" (2), "Language" (5), "Microphone" (6). Plus the "Run setup again" button. | "Stop when I pause" (33), "Pause length" (34), "Language per app" (40), "Cancel shortcut" (50), "Paste last dictation shortcut" (63), "Reduce background noise" (65), "Lower other audio while I talk" (77), "Pause music while I talk" (79) |
| System | "Show in menu bar" (10), "Pill style" (32), "Pill position" (18), "Keep the pill on screen" (19), "Appearance" (45), "Start and stop sounds" (48) | "Put my clipboard back after pasting" (7), "Keep dictations in clipboard history" (8), "App icon" (22), "Show words while I talk" (47), "Which sound" (49), "Language coach card" (61) |
| Privacy | "Keep recordings of my dictations" (24), "Transcripts folder" (23), "Send crash reports" (29). Plus the existing Permissions rows and "Delete all learning data" (DPS:982-986), which are actions. | none |
| Experimental | "Command Mode" (30), "Start recording early" (70), "Developer tab" (28) | none |

Settings visible controls: 4 + 6 + 3 + 3 = 16.

Grand total visible: 23 controls (Polish 7, Settings 16). To reach exactly 20, the three weakest are "Keep the pill on screen", "Developer tab" and "Transcripts folder". I recommend keeping all 23.

Gaps against the Wispr-modelled System tab: Teletype has no launch-at-login, notifications or dock setting. A grep for autostart, launch at login and login item across `crates/teletype-desktop/src` and `ui/src` returned nothing. These are new features, out of scope here.

Updates and License (SS:1192-1194) stay as an "About" footer on the System tab. They are not settings.

## C. Mapping to Flow's 4 categories by 3 styles

### C1. What exists today (three overlapping systems)

| System | What it controls | Storage | Per-app routing | Evidence |
|---|---|---|---|---|
| Polish profile | How much may change: Clean 15%, Natural 30%, Structured 45%, Transform, Off | `Settings.polish_profile`, `Settings.polish_app_profiles` | `resolve_profile`: user override (bundle id, name, category), then `APP_PROFILE_TABLE`, then global | `profile.rs:36-48`, `:75-83`, `:240-312`, `:334-364` |
| Style profile | How it sounds, as prompt phrases. Built-ins: Concise, Professional, Casual | Style store file (`StyleProfileStore`), active id in `Settings.active_style_profile` | per-app override, then category default (Email and Document to Professional, Chat and Social to Casual, Coding to Concise), then active | `style.rs:47-86`, `:91-96`, `:207-228`, `:242-250`; `pipeline.rs:623-640` |
| S1 control line | Tone (casual, semi-casual, semi-formal, formal), structure, context. Read only by control-line models | `UserProfile.s1_control`, one global value | none | `prompt.rs:18-24`, `:77-94`; `personalization/mod.rs:155-159`; `pipeline.rs:653` |

Presets (Polish, Professional, Rewriter, Prompt Engineer, `transforms/mod.rs:108-156`) are a fourth concept. They are explicit transforms and are not part of the style grid. They stay behind shortcuts and the Try it tab.

The real per-app mapping source is `context::normalize` and its private `classify` (`context/mod.rs:54-71`, `:73-214`), which yields `AppType`: Email, Chat, Social, Coding, Document, Browser, Terminal, Unknown (`context/mod.rs:12-22`). `profile::category_key` turns that into the string keys used in settings maps (`profile.rs:180-191`).

### C2. Gap against Flow's categories

| Flow category | Teletype today | Gap |
|---|---|---|
| Personal messages | `Chat` contains iMessage, WhatsApp, Telegram, Discord together with Slack and Teams (`context/mod.rs:84-99`) | No personal versus work split. Needs a new table. |
| Work messages | same `Chat` list | same |
| Email | `Email` (`context/mod.rs:75-83`) | Native mail apps only. Web mail in a browser is classified `Browser` (`context/mod.rs:155-172`). |
| Other | `Document`, `Social`, `Unknown` | `Social` (LinkedIn, X, WeChat) needs a decision: Personal or Other. |
| No style | `Coding`, `Terminal`, `Browser`, plus the AI chat keys in `profile.rs:287-311` | No "no style" concept in the style resolver today. `Browser` and `Terminal` fall to the active style (`style.rs:248`), and `Coding` gets Concise (`style.rs:247`). |

Style values:

| Flow style | Flow's documented effect | Closest Teletype mechanism | Gap |
|---|---|---|---|
| Formal | Caps and punctuation | Style "Professional" phrases (`style.rs:63-69`); S1 `formal` | Close. Rename and alias. |
| Casual | Caps, less punctuation; drops the final period in messaging apps | Style "Casual" phrases (`style.rs:74-80`); S1 `casual` | No deterministic final-period rule. |
| Very casual | No caps, less punctuation | none | New. Cannot be promised by a prompt on small models; needs a code pass. |
| Excited | More exclamations | none; S1 has no such value | New. Control-line models cannot express it. |

### C3. Backend work needed (not UI-only)

1. `StyleCategory` resolver in `crates/teletype-core/src/style.rs`: a table from bundle id and app name to Personal, Work, Email, Other or None. None for coding, terminal, browser, AI chat (subject to Q4). Unknown apps go to Other. About 1 day with tests.
2. Four built-in styles: `style-formal`, `style-casual` (exists), `style-very-casual`, `style-excited`. Keep `style-concise` and `style-professional` loadable so existing users' saved ids still resolve. Category choices are stored in the existing `app_style_overrides` map under the keys `personal`, `work`, `email`, `other`, and the category key is added to the key list at `pipeline.rs:627-635`. No new `Settings` field. About 1 day.
3. Per-take tone: derive the S1 styling from the resolved style instead of the single global `self.profile.s1_control` (`pipeline.rs:653`). Formal to `formal`, Casual to `casual`. About 1 day.
4. A deterministic style formatting pass, next to the existing sentence-capitalisation pass (`transforms/capitalization.rs:1-9`): final-period handling, lowercase sentence starts for Very casual, and nothing else. This is what makes the styles work on fixed-behaviour models, where prompt phrases never reach the model (`style.rs:268-276`, `:337-339`), and it is what makes them measurable. About 2 days with a corpus.
5. "Excited" has no safe deterministic definition yet. I could not find how many exclamation marks Flow adds; the fetched article does not say. Ship Excited only on instruction-following models, and hide it on others, until a rule is agreed.

UI-only parts: the four pickers, the per-app list, the sample sentences, moving the compare view.

## D. Cleanup level design

### D1. Mapping

The level is a view over fields that already exist. No new persisted field.

| Level | `remove_filler_words` | `filler_strength` | Global `polish_profile` | Backtrack | Model call |
|---|---|---|---|---|---|
| Off | false | unchanged | off | off (new input, section E) | never |
| Light | true | standard | clean (15% budget, `profile.rs:77`) | on | yes, fix-only contract (`profile.rs:90`) |
| Standard | true | standard | natural (30%); email and long documents still get Structured from the table (`profile.rs:241-281`) | on | yes |

Standard is exactly today's default behaviour (CMD:1399-1401, 1424), so the default changes nobody's output.

Reading the level back: Off when fillers are off and the profile is off. Light when the profile is clean. Standard when the profile is natural or structured. Anything else (for example fillers off with profile natural, or strength strict) shows as "Custom" with the text "Set in Advanced", and picking a level replaces it. `filler_strength` strict stays honoured (`CMD:474`) but is no longer offered.

### D2. The level must be a ceiling (fixes F1)

Add a pure function in `profile.rs`: `cap_profile(resolved, ceiling)`, with order Off, Clean, Natural, Structured. Apply it after resolution and after the bandit, at every site that resolves a take's profile: `dictation_stages.rs:491-521`, `dictation/session/transcribe.rs:545-562`, `commands/models.rs:1100-1104`, `commands/polish_feedback.rs:89-90`. Ceiling by level: Off caps at Off, Light caps at Clean, Standard does not cap. An explicit per-app row in Advanced is also capped by Off. Transform is never capped, because it only runs on an explicit request (`profile.rs:44`).

One command, `set_cleanup_level`, writes the three fields under the settings lock in one step, so a half-applied level cannot be saved.

### D3. Raw-transcript rule

The project rule is that the pipeline never loses the user's words (brain, "Error handling", `PROJECT_BRAIN.md:705-707`). This design keeps it because:

1. The level only changes inputs to existing stages. It adds no stage that can fail.
2. `cap_profile` and the level read-back are total functions. An unknown stored value falls to today's behaviour, never to "no output". `FillerStrengthSetting` already degrades unknown to standard (CMD:457-459).
3. The existing fallbacks stay in place: rejected rewrite falls back to the spoken words (brain D032), the post-deterministic text is kept as the first fallback (`pipeline.rs:395-397`), and the no-model signal stays surfaced (IPC:727-757).
4. Required new tests: for each level, a failing model still delivers text; Off delivers the dictionary-corrected transcript unchanged by fillers, backtrack or model.

### D4. Honest limits

- On cleanup-only models Light and Standard give the same result (F4). The Cleanup tab must say so.
- The polish gate, skip-when-clean and whole-text settings stay as hidden values (35, 36, 68, 69). They change latency, not the contract.

## E. Backtrack and auto-add to dictionary

### E1. Backtrack

| Item | Status | Evidence |
|---|---|---|
| Deterministic resolver | Exists. Pure, no model, idempotent. | `transforms/backtrack.rs:1-37`, `:50` |
| Wired into dictation | Yes, voice only, before the gate and the model | `pipeline.rs:372-384` |
| Cues | "no wait", "scratch that", "never mind", "i mean", "sorry", guarded "actually" | `backtrack.rs:96-104`, `:230-245` |
| Language | English only | `backtrack.rs:41-44` |
| Tests | 172 `#[test]` markers in the file (grep count, not run) | `backtrack.rs` |
| Eval cases | 8 backtrack cases in the behaviour corpus | `evals/polish-adversarial/behavior-cases.jsonl` |
| Setting | None. Always on for voice. | `pipeline.rs:379-383` |

Missing:

1. No way to turn it off. Cleanup Off must paste what was said, so the pipeline needs one new boolean input. Small: 0.5 day, touches `pipeline.rs` and the three places that build a `Pipeline`.
2. Cancel with nothing to replace it. Teletype keeps the text when a cue has no replacement (`backtrack.rs:26`). The fetched Flow article says a clear cancellation can remove a thought with no replacement. This is a behaviour gap. Medium: 2 to 3 days, and it needs new corpus cases first because deleting words is the riskiest edit.
3. Restating without any cue word. Partly covered by the filler pass's self-repair splice (`fillers/tiers.rs:187`). Coverage against Flow is UNVERIFIED.
4. No name in the UI. Fixed by the Cleanup tab explainer. UI-only.

### E2. Auto-add corrected words to the dictionary

| Item | Status | Evidence |
|---|---|---|
| Edit watch to dictionary alias | Exists, on by default | `commands/personalization.rs:243-262`; brain D006 |
| Gate | `UserProfile.learn_from_edits` and `UserProfile.learn_terminology` | `commands/personalization.rs:250` |
| Safety rules | Two observations, phonetic floor, screen-confirmed terms promoted at once, model-written words never added blindly | brain D047 |
| Undo | "Learned" notice with Undo, window from `learn_undo_secs` | `dictation/session/learning.rs:402` |
| Live proof | macOS end-to-end script passes for one alias | brain L057 |
| Control | A sub-switch on Personalization | PS:691 |

Missing:

1. The switch is in the wrong place. Move it to Polish, Learning. UI-only, 0.5 day.
2. Flow adds words automatically; Teletype waits for a second observation unless the screen confirms the term. That is a deliberate decision (D047), not a bug. It is a visible behaviour difference and must be listed as such, not hidden.
3. Accuracy is unmeasured. The brain says so directly (L055). No parity claim can be made here.
4. `Settings.learn_from_edits` is a mirror the engine does not read (F5). Keep it in the file, keep writing both, and record it in the registry as "mirror of UserProfile". Removing the mirror is out of scope.

## F. Migration plan

### F1. Saved settings

1. No field is removed, renamed or retyped. The struct is `#[serde(default)]` (CMD:551-552), so old files keep loading.
2. Nothing is rewritten at load. A hidden field keeps its saved value and is still honoured.
3. The Cleanup level is derived, so there is no migration step that could guess wrong.
4. Style: existing `active_style_profile` values (`style-concise`, `style-professional`, user-made ids) keep resolving. A user-made style appears as an extra option on the "Everything else" row. Existing per-app style overrides stay valid.
5. Add one test in `crates/teletype-desktop/tests/migration.rs`: a v0.3.0 settings file with every hidden field set to a non-default value loads and round-trips byte-equal for those keys.

### F2. Guard tests: introduce an explicit visibility registry

New file `crates/teletype-desktop/src/commands/settings_registry.rs`:

```rust
pub enum Visibility { Visible, Merged, FeatureScreen, Advanced, Internal, Auto }
pub const SETTINGS_VISIBILITY: &[(&str /* camelCase key */, Visibility, &str /* home */, &str /* reason */)] = &[ /* 79 rows */ ];
```

Changes to REACH:

1. New assertion: every parsed `Settings` field appears exactly once in the registry, and the registry names no unknown key.
2. UI reads no longer count for `Internal` or `Auto` rows. Those need a Rust reader, or an explicit `dead` reason in the registry. This replaces `KNOWN_UNREACHABLE` (REACH:416-425).
3. `collect_ui` skips `ui/src/test`, `ui/src/dev` and `*.test.ts(x)` (closes F2).
4. Expected first-run result: `learnNamesFromScreen` and `keepAudioForSelfTests` become declared-dead rows instead of silently "reachable".

Changes to IPC:

1. `contract_04` (IPC:620-656): replace the interface-membership check for visibility with: every `Visible`, `Merged` and `Advanced` key has a control marked `data-setting="<key>"` in non-test UI source; every `Internal` and `Auto` key has none. Keep the "interface reads no unknown key" half as is (IPC:637-641).
2. Delete `SETTINGS_WITHOUT_UI` (IPC:660-721). Its reasons move into the registry.
3. `SETTINGS_UI_ONLY` (IPC:945-987) stays, but each entry must be `Visible`, `Merged` or `FeatureScreen` in the registry, or carry a dead reason.
4. `contract_04` parses the `Settings` interface out of SS (IPC:635; warning at SS:38-42). If the interface moves, the path in the test changes in the same commit.
5. `contract_08` (IPC:1083-1107): the `Screen` union and the nav list both lose `style` (and `personalization` if Q5 is yes) together.
6. The file lists at IPC:461 and IPC:1233 name `StylesScreen.tsx`. Update them when the file moves.

Add `data-setting` to the row primitive next to the existing `data-settings-label` (`ui/src/settings/primitives.tsx:126`).

### F3. Search

Today search is a fuzzy match over the labels of rows currently in the DOM (SS:822-830; `settingsSearch.ts:78-88`). With tabs, and with polish settings on another screen, that finds nothing for "filler".

1. Add `ui/src/settings/settingsIndex.ts`: one static entry per visible or advanced control: label, extra keywords, screen, tab, anchor.
2. Old labels become keywords so muscle memory still works: "Remove filler words", "How much filler to remove", "Polish profile", "Skip polish for short takes" all lead to Polish, Cleanup.
3. `search()` keeps its signature. Selecting a result navigates with a deep link and opens Advanced when needed.
4. Internal fields are not indexed. Extend `settingsSearch.test.ts` with a test that every registry row marked Visible or Advanced has an index entry.

### F4. Deep links and redirects

Existing routes: `settings` from the tray (`tray.rs:186`) and the pill (`ui/src/pill.tsx:1437`); a route passed by the pill result card (`pill.tsx:1616`, a test expects `transforms` at `ui/src/test/polishDiffCard.test.tsx:120`); `settings:shortcuts` (`App.tsx:198`, used at TS:1243, TS:1488, `DictionaryScreen.tsx:1227`); `style` from Insights (`InsightsScreen.tsx:1893`); `personalization` from Dictionary (`DictionaryScreen.tsx:1148`).

New scheme `screen:tab`: `transforms:style`, `transforms:cleanup`, `transforms:try`, `transforms:learning`, `transforms:advanced`, `settings:general`, `settings:system`, `settings:privacy`, `settings:experimental`.

Alias table in the navigate handler (`App.tsx:195-206`), so nothing lands on a blank screen:

| Old | New |
|---|---|
| `style` | `transforms:style` |
| `personalization` | `transforms:learning` |
| `settings:shortcuts` | `settings:general` scrolled to Shortcuts |
| `settings`, `transforms` | unchanged, open the first tab |

Unknown routes are already ignored with a warning (`App.tsx:203-205`). Keep that.

### F5. Onboarding

Onboarding has a Polish step with a "cleanup" or "structured" goal (`OnboardingScreen.tsx:96`, `:506-522`). It does not write `polishProfile`: that key is referenced only in DPS. I found no onboarding link to the Style screen or to a Settings section. Two changes: align the wording at `OnboardingScreen.tsx:498` with the new Cleanup levels, and optionally have the goal choice call `set_cleanup_level`.

### F6. UI tests that will break

`ui/src/test/stylesModelCapability.test.tsx`, `listScreenStates.test.tsx:285`, `settingsStates.test.tsx:254`, `learningSettings.test.tsx:136-161`, `polishChangeGuard.test.tsx:125-162`, `personalizationLegible.test.tsx:203-229`.

## G. Parity eval rubric

Rule from `usp.md:129-131`: no parity claim before measurement. Everything below measures Teletype against Flow's documented behaviour. It does not measure Flow.

Flow facts used here were fetched on 2026-11-29 from the two articles named in the brief, through a summarising fetch tool. Treat the wording as second-hand until someone reads the pages directly.

Harness pieces that exist: the deterministic polish rubric (`crates/teletype-eval/src/polish.rs:129`, weights in `evals/README.md`), the severity-graded behaviour gate (`scripts/eval/polish_behavior_gate.py`, 25 cases), the adversarial rubric cases (`evals/polish-adversarial/cases.jsonl`, 24 cases, run by `crates/teletype-eval/tests/polish_adversarial.rs`), the threshold gate (`evals/thresholds.json`), and the local zero-edit counter (`crates/teletype-core/src/insights.rs:417-438`).

New corpus: `evals/flow-parity/` with one JSONL file per row below.

| # | Check | Metric | Corpus needed | Pass threshold |
|---|---|---|---|---|
| G1 | App goes to the right category | Accuracy of the category resolver | At least 40 real (bundle id, name) pairs on macOS and Windows, plus 10 unknown apps | 100% on listed apps; all unknown apps resolve to Other |
| G2 | Formal | Share of outputs with sentence-start capitals and a final period | 30 inputs per category | 100% (deterministic pass) |
| G3 | Casual | Capitals kept; final period dropped in messaging categories | 30 inputs | 100% |
| G4 | Very casual | No sentence-start capitals; no final period; proper nouns and "I" policy stated in the case file | 30 inputs | 100% |
| G5 | Excited | At least one exclamation mark, no added words | 30 inputs | 95%, instruction-following models only |
| G6 | Style never changes content | `no_content_loss` and `no_hallucination` from the rubric | all G2 to G5 outputs | 100% |
| G7 | Cleanup Off | Output equals the dictionary-corrected transcript | 50 inputs with fillers and repairs | 100% equal |
| G8 | Cleanup Light | Filler recall; content words deleted; content change share | 100 inputs | recall at least 0.95; zero content deletions; change share at most 15% |
| G9 | Cleanup Standard | Behaviour gate severity | existing 25 cases plus 25 new | zero critical; rollup within the gate's `--max-score` |
| G10 | Backtrack, positive | Exact-match resolution, including Flow's example "Let's do coffee at 2 actually 3" to "Let's do coffee at 3" | at least 40 cases | at least 90% |
| G11 | Backtrack, negative | No retraction on emphasis, for example "I actually enjoyed the movie" | at least 20 cases | 100% |
| G12 | Spoken punctuation and breaks | Each documented command produces its mark: period, full stop, comma, question mark, exclamation point, colon, semicolon, new line, new paragraph | 2 cases per command | 100% |
| G13 | Spoken lists | "one, two" and "first, second" become a list, markers removed | 20 cases | at least 90% |
| G14 | Fail open | With the model forced to fail, text is still delivered | every level and style | 100% |
| G15 | Dictionary auto-add | End-to-end script passes; judge fixture precision | `scripts/e2e/learn_from_edits_macos.sh` plus the existing judge fixtures | pass; zero false additions on the fixture |
| G16 | Latency cost of polish | p95 added milliseconds, reported per model | existing latency series | at most the existing `latency_release_to_paste_p95_ms_max` of 700 |
| G17 | Zero-edit rate | 7-day local rate | real use | reported, not gated |

Measured gap against Flow itself: one scripted set of 60 utterances, dictated by a person into Flow and into Teletype in the same apps, outputs saved to `evals/flow-parity/flow-observed.jsonl` with date, app version and platform. Report agreement on the deterministic properties of G2 to G5, G10 and G12. This is manual. Until it is done, the gap is UNMEASURED and the words "Flow parity" must not appear in product copy.

Stays UNMEASURED:

- The quality of Flow's cloud model on free text, and its published zero-edit and latency figures (`polish-retention-strategy.md:83-88` quotes them as Wispr's own claims).
- Anything on human speech at scale. The repo corpus is synthesised audio, which the eval README says validates the harness only.
- Non-English behaviour. Styles and backtrack are English only on both sides.
- Flow's iOS and Android behaviour.
- Whether learning improves accuracy (brain L055).
- Exact Flow rules for "less punctuation" and "more exclamations". The fetched article does not define them.

## H. Work breakdown

Owner key: B = backend prerequisite (run in the primary session or with Opus; touches the engine, do not dispatch to pi), P2 = Opus UI redesign, P3 = Sonnet via pi, mechanical.

Standard verification block, called V below:

```bash
cargo fmt --check && cargo clippy --workspace -- -D warnings
cargo test -p teletype-core
cargo test -p teletype-desktop
npm --prefix ui run typecheck && npm --prefix ui test
bash scripts/check-brain-freshness.sh
```

The `ui/package.json` scripts `typecheck`, `test` and `build` exist. Which package manager the repo uses was not checked; swap `npm` if needed.

| Order | ID | Owner | Task | Files it may touch | Extra verification | Out of scope | Parallel with |
|---|---|---|---|---|---|---|---|
| 1 | B0 | B | Visibility registry, `data-setting` attribute, new guard assertions (F2). Registry reflects today's UI first, so tests pass before anything moves. | `commands/settings_registry.rs` (new), `commands.rs` (module line only), REACH, IPC, `ui/src/settings/primitives.tsx` | `cargo test -p teletype-desktop --test settings_reachability`; `cargo test -p teletype-core --test ipc_contract` | Moving any control | P3-1 |
| 1 | P3-1 | P3 | Split TS (1548 lines) into `ui/src/screens/polish/*` components with no behaviour change. | TS, new files under `ui/src/screens/polish/` | Existing vitest files pass unchanged | Any copy or layout change | B0 |
| 2 | B1 | B | Cleanup level: `cap_profile`, `set_cleanup_level`, `get_cleanup_level`, backtrack on/off input, fail-open tests (D, E1 item 1). | `teletype-core/src/profile.rs`, `pipeline.rs`, `teletype-desktop/src/dictation_stages.rs`, `dictation/session/transcribe.rs`, `commands/models.rs`, `commands/polish_feedback.rs`, `lib.rs` | New unit tests for every level; `cargo test -p teletype-eval` | Style work | none (shares `pipeline.rs` with B2) |
| 3 | B2 | B | Style categories, four built-in styles, per-take tone, deterministic style pass (C3 items 1 to 4). | `teletype-core/src/style.rs`, `context/mod.rs`, `pipeline.rs`, `transforms/capitalization.rs` or a new sibling, `commands/personalization.rs` | G1 to G4 and G6 corpus green | Excited on fixed models | P3-2 |
| 3 | P3-2 | P3 | Eval scaffolding: `evals/flow-parity/` case files for G1 to G14, wired into the existing gate script. | `evals/flow-parity/*`, `scripts/eval/polish_behavior_gate.py`, `crates/teletype-eval/tests/*` | Gate runs and reports; skips honestly without a model | Writing engine code | B2 |
| 4 | P2-1 | P2 | Polish shell: tab bar, `screen:tab` routing, alias table, header status line. | `ui/src/App.tsx`, `ui/src/screens/polish/PolishShell.tsx`, `ui/src/lib/useTauriEvent.ts` | Screenshot each tab at 1024 and 1440, light and dark; keyboard tab order | Tab contents | P2-5 |
| 5 | P2-2 | P2 | Style tab. | `ui/src/screens/polish/StyleTab.tsx`, pieces lifted from StS | vitest for 4 rows by 3 choices, model-limit states | Backend | P2-3, P2-4 |
| 5 | P2-3 | P2 | Cleanup tab, including the Custom state and the model-limit notice. | `ui/src/screens/polish/CleanupTab.tsx` | vitest for Off, Light, Standard, Custom | Backend | P2-2, P2-4 |
| 5 | P2-4 | P2 | Learning tab: two switches plus the learned lists moved from PS. | `ui/src/screens/polish/LearningTab.tsx`, PS | Existing learning tests ported | Dictionary screen | P2-2, P2-3 |
| 6 | P2-6 | P2 | Try it and Advanced tabs, hidden-settings line and reset button. Uses `update_settings_patch` for every write (F7). | `ui/src/screens/polish/TryTab.tsx`, `AdvancedTab.tsx`, `ui/src/components/PolishPlayground.tsx` | `polishChangeGuard.test.tsx` ported | New features | none |
| 4 | P2-5 | P2 | Settings: four tabs, Advanced disclosures, copy. | SS, new `ui/src/settings/tabs/*` | Screenshots as P2-1; `settingsStates.test.tsx` ported | Polish screen | P2-1 |
| 7 | P3-3 | P3 | Mechanical moves after P2: delete the moved sections from DPS, remove the Style (and, if Q5 is yes, Personalization) nav items and screens, fix `InsightsScreen.tsx:1893` and `DictionaryScreen.tsx:1148`, update registry rows to final homes, update IPC:461 and IPC:1233. | DPS, StS, PS, `App.tsx`, `InsightsScreen.tsx`, `DictionaryScreen.tsx`, `settings_registry.rs`, IPC | Both guard tests; grep shows no `navigateTo("style")` | Any redesign | P3-4 |
| 7 | P3-4 | P3 | Search index and tests (F3). | `ui/src/settings/settingsIndex.ts` (new), `settingsSearch.ts`, `settingsSearch.test.ts`, SS search box | vitest: every Visible and Advanced registry row is indexed | Guard tests | P3-3 (no shared files except SS: run P3-4 after P2-5 lands) |
| 8 | P3-5 | P3 | Onboarding wording, migration round-trip test, brain update (new decision record, status, repo map). | `OnboardingScreen.tsx`, `crates/teletype-desktop/tests/migration.rs`, `.agents/brain/PROJECT_BRAIN.md` | V | New features | none |
| 9 | B3 | B | Backtrack: cancel with no replacement (E1 item 2). Corpus first, then code. | `transforms/backtrack.rs`, `evals/flow-parity/backtrack*.jsonl` | G10 and G11 | Everything else | any UI task |

Effort, in working days: B0 1.5, B1 2, B2 5, B3 2.5, P2 total 6 to 8, P3 total 3 to 4. End to end 20 to 23 days with one stream, about 12 with the parallel pairs above.

Do not dispatch B1, B2 or B3 to pi. They change what text is delivered.

## I. Risks, open questions, and what I could not verify

### Mismatches between the brief and what I found

1. The brief cites "D044 model-scoped polish controls". In the brain, D044 is "Scratchpad is now Notetaker" (`PROJECT_BRAIN.md:1044-1046`). I found no numbered decision about polish profiles. The profile design lives in `docs/research/polish-retention-strategy.md` section 5 and in `profile.rs`. The closest decisions are D012, D032, D038, D039, D047 and D050. A new decision record is needed when this spec is accepted.
2. The brief says browsers, chatbots and dev tools get no style. The fetched Styles article puts "desktop AI assistants and terminals" in the Other category, which does have styles. The fetched Smart Formatting article says formatting is not applied in AI apps or coding-agent terminals on desktop. Browsers are not mentioned in either. UNVERIFIED and internally inconsistent on Flow's side.
3. The brief names the levels Off, Light, Standard. The fetched article names Flow's desktop levels None, Light, Medium, with Light as the default, set under Personalization, Style. It also says Android has no off switch. Teletype's current default behaviour equals Standard, not Light.
4. The brief asks for per-app style override as part of Flow parity. The fetched article says Flow assigns styles by category, not per app. Per-app override is a Teletype extra, which is fine, but it is not a parity item.

### Risks

| Risk | Why it matters | Mitigation |
|---|---|---|
| "Off" that still polishes | Breaks trust on the one setting people use to stop edits (F1) | B1 ceiling plus G7 |
| Hidden non-default values | A user cannot undo a choice they can no longer see | Hidden-settings line and reset button |
| Light equals Standard on small models | Looks like a broken control | Notice on the Cleanup tab; G8 and G9 run per model |
| Style promised but ignored by the model | The same inert-control trap the strategy doc warns about (section 7.3) | Deterministic pass (C3 item 4); hide options a model cannot honour |
| Very casual lowercases names | Visible damage in messages | Case policy written into G4 before coding |
| Guard tests weakened during the move | The registry is new and easy to "fix" by loosening | B0 lands first, with the registry describing today's UI |
| Lost updates from whole-object saves | A Polish write can revert a Settings write (F7) | New tabs use the patch command only |
| Two per-app keys for one app | Category keys and bundle ids share one map | Category keys are reserved words; reject an app key equal to one |

### Open questions for the owner (5)

1. Cleanup Off: should it also stop dictionary corrections, number formatting and spoken punctuation, or only fillers, backtrack and the model? I recommend only the latter three.
2. Default Cleanup level for new installs: Standard (today's behaviour) or Light (Flow's desktop default)? I recommend Standard, since it changes nothing for anyone.
3. Default style for new installs: Formal in every category (Flow's desktop default) or today's mix (Professional for email and documents, Casual for chat)? Existing users keep what they have either way.
4. Which apps get no style: confirm coding and terminal, and decide browsers and AI chat given mismatch 2.
5. Remove the Style and Personalization sidebar items entirely, with redirects, and show Command Mode's switch in Experimental while keeping its own screen?

### Not verified

- No test, build or app was run. Every claim about test behaviour (including F2 and F3) comes from reading the test source.
- Whether the bandit's `decide` ever proposes a change when the recommended profile is Off. I read `choose` (`profile_bandit.rs:288-293`) only.
- How much of Flow's "restating without a cue" the filler self-repair already covers.
- Flow behaviour beyond the two fetched articles, and the exact wording of those articles.
- Windows-specific UI paths. I read shared UI code only.
- The brain freshness script reported 2 warnings on this checkout. I did not investigate them.
- The CodeGraph MCP server failed to connect for this session, so all code lookups were done with grep and direct reads.

Lenses used: decomposition into atomic claims per field (found the 79 count and the five double controls); adversarial reading of the two guard tests (found F2 and F3); tracing one setting end to end from control to engine (found F1 and F5); constraint testing of "raw transcript always delivered" against the Cleanup design (found nothing that breaks it, provided the functions in D3 are total).

Next action, under two minutes: answer question 4, because it decides the category table in B2 and two note lines on the Style tab.