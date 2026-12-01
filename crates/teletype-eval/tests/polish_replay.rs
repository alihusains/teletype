//! Polish replay harness: the owner's long takes through the real pipeline.
//!
//! Ignored by default: it needs the owner's app data, a built llama-server
//! and the model GGUFs, and it takes minutes. Run it on the owner's machine:
//!
//! ```text
//! TELETYPE_LLAMA_SERVER="$PWD/target/debug/llama-server" \
//!   cargo test -p teletype-eval --test polish_replay -- --ignored --nocapture
//! ```
//!
//! Optional environment:
//! - `REPLAY_MODELS`: comma list of model ids (default `qwen3.5-2b,qwen3.5-0.8b`).
//! - `REPLAY_MIN_WORDS`: minimum `word_count` of a take (default 25).
//! - `REPLAY_LIMIT`: replay at most this many takes (default all).
//!
//! Privacy contract. Everything the owner said stays in memory: the history
//! database is opened read-only and immutable, every settings/store file is
//! parsed from bytes (never through `JsonStore::load`, which moves an
//! unreadable file aside), and the harness prints only the take id prefix,
//! counts, ratios, token numbers, finish reasons and the rejection reason.
//! It never prints, logs or writes transcript or model text.
//!
//! Each take runs through `Pipeline::run` exactly as the live
//! `stage_transform` assembles it (same settings fields, same take-profile
//! encoding, the app context recorded with the take), against a
//! `ServerProvider` started the way the app starts it. A thin recording
//! wrapper around the provider measures each model request.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use teletype_core::autotext::AutoTextStore;
use teletype_core::context::ApplicationContext;
use teletype_core::dictionary::Dictionary;
use teletype_core::llm::{GenerationParams, InferenceProvider};
use teletype_core::personalization::UserProfile;
use teletype_core::pipeline::{InputSource, Pipeline, UnifiedInput};
use teletype_core::platform::MockPlatform;
use teletype_core::profile::PolishProfile;
use teletype_core::style::StyleProfileStore;
use teletype_core::transforms::{ListStyle, TransformStore};
use teletype_inference::server::ServerProvider;

fn app_dir() -> PathBuf {
    let home = std::env::var("HOME").expect("HOME");
    Path::new(&home).join("Library/Application Support/com.teletype.app")
}

/// Parses a store from bytes, falling back to `default` without touching
/// the file (unlike `JsonStore::load`, which quarantines a corrupt file).
fn read_store<T: serde::de::DeserializeOwned>(dir: &Path, name: &str, default: T) -> T {
    std::fs::read(dir.join(name))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(default)
}

/// One model request, measured. The output is kept in memory only.
struct Call {
    system_and_user: String,
    /// The transcript part of the request (control line and override cut).
    transcript: String,
    max_tokens: u32,
    output: Result<String, String>,
    ms: u128,
}

/// Cuts the transcript out of a recorded request: the text after the
/// control line, without the 0.8B override tail, or the `<<<`/`>>>` body of
/// the generic prompt.
fn transcript_of(prompt: &str) -> String {
    if let (Some(a), Some(b)) = (prompt.rfind("<<<\n"), prompt.rfind("\n>>>")) {
        if b > a + 4 {
            return prompt[a + 4..b].to_string();
        }
    }
    let after = prompt
        .find("[Styling:")
        .and_then(|i| prompt[i..].find('\n').map(|j| &prompt[i + j + 1..]))
        .unwrap_or(prompt);
    after
        .split("\n\nExtra instruction from the user:")
        .next()
        .unwrap_or(after)
        .to_string()
}

/// Delegates to the real provider and records every request.
struct Recording<'a> {
    inner: &'a ServerProvider,
    calls: Mutex<Vec<Call>>,
}

impl Recording<'_> {
    fn record(
        &self,
        prompt: String,
        params: &GenerationParams,
        run: impl FnOnce() -> Result<String, String>,
    ) -> Result<String, String> {
        let started = Instant::now();
        let output = run();
        self.calls.lock().expect("calls").push(Call {
            transcript: transcript_of(&prompt),
            system_and_user: prompt,
            max_tokens: params.max_tokens,
            output: output.clone(),
            ms: started.elapsed().as_millis(),
        });
        output
    }
}

impl InferenceProvider for Recording<'_> {
    fn model_id(&self) -> &str {
        self.inner.model_id()
    }
    fn model_name(&self) -> &str {
        self.inner.model_name()
    }
    fn context_tokens(&self) -> Option<u32> {
        self.inner.context_tokens()
    }
    fn is_local(&self) -> bool {
        true
    }
    fn generate(&self, prompt: &str, params: GenerationParams) -> Result<String, String> {
        self.record(prompt.to_string(), &params, || {
            self.inner.generate(prompt, params)
        })
    }
    fn generate_with_system(
        &self,
        system: &str,
        user: &str,
        params: GenerationParams,
    ) -> Result<String, String> {
        self.record(format!("{system}\n{user}"), &params, || {
            self.inner.generate_with_system(system, user, params)
        })
    }
    fn generate_stream(
        &self,
        prompt: &str,
        params: GenerationParams,
        on_token: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        self.record(prompt.to_string(), &params, || {
            self.inner.generate_stream(prompt, params, on_token)
        })
    }
    fn generate_with_system_stream(
        &self,
        system: &str,
        user: &str,
        params: GenerationParams,
        on_token: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        self.record(format!("{system}\n{user}"), &params, || {
            self.inner
                .generate_with_system_stream(system, user, params, on_token)
        })
    }
}

/// The owner's settings fields the live `stage_transform` reads.
struct Settings {
    polish_profile: PolishProfile,
    app_profiles: BTreeMap<String, PolishProfile>,
    prompt_override: Option<String>,
    remove_fillers: bool,
    filler_words: Vec<String>,
    filler_strength: teletype_core::fillers::tiers::FillerStrength,
    restore_emoji: bool,
    spoken_emoji: bool,
    spoken_punctuation: bool,
    auto_apply: bool,
    gate_enabled: bool,
    skip_when_clean: bool,
    gate_threshold: usize,
    list_style: ListStyle,
    max_change: u8,
    date_format: String,
    active_style: String,
    enabled_packs: Vec<String>,
}

fn load_settings(dir: &Path) -> Settings {
    let v: serde_json::Value = read_store(dir, "settings.json", serde_json::Value::Null);
    let b = |k: &str, d: bool| v[k].as_bool().unwrap_or(d);
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let strength = match v["fillerStrength"].as_str() {
        Some("light") => teletype_core::fillers::tiers::FillerStrength::Hesitations,
        Some("strict") => teletype_core::fillers::tiers::FillerStrength::Full,
        _ => teletype_core::fillers::tiers::FillerStrength::Fillers,
    };
    Settings {
        polish_profile: serde_json::from_value(v["polishProfile"].clone()).unwrap_or_default(),
        app_profiles: serde_json::from_value(v["polishAppProfiles"].clone()).unwrap_or_default(),
        // REPLAY_NO_OVERRIDE=1 is an experiment switch: the same take
        // without the user's polish prompt, to isolate its effect.
        prompt_override: v["polishPromptOverride"]
            .as_str()
            .filter(|_| std::env::var("REPLAY_NO_OVERRIDE").is_err())
            .map(str::to_string),
        remove_fillers: b("removeFillerWords", true),
        filler_words: serde_json::from_value(v["fillerWords"].clone()).unwrap_or_default(),
        filler_strength: strength,
        restore_emoji: b("restoreEmoji", true),
        spoken_emoji: b("spokenEmoji", true),
        spoken_punctuation: b("spokenPunctuation", true),
        auto_apply: b("autoApplyTransform", true),
        gate_enabled: b("polishGateEnabled", false),
        skip_when_clean: b("polishSkipWhenClean", true),
        gate_threshold: v["polishGateThresholdWords"].as_u64().unwrap_or(8) as usize,
        list_style: ListStyle::from_str_lenient(v["listStyle"].as_str().unwrap_or("")),
        max_change: v["polishMaxChangePercent"].as_u64().unwrap_or(40).min(100) as u8,
        date_format: s("dateFormat"),
        active_style: s("activeStyleProfile"),
        enabled_packs: serde_json::from_value(v["enabledPacks"].clone()).unwrap_or_default(),
    }
}

struct Take {
    id: String,
    raw: String,
    words: usize,
    app: ApplicationContext,
}

fn load_takes(dir: &Path, min_words: usize) -> Vec<Take> {
    let uri = format!("file:{}?immutable=1", dir.join("teletype.db").display());
    let conn = rusqlite::Connection::open_with_flags(
        uri,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    )
    .expect("open history read-only");
    let mut stmt = conn
        .prepare(
            "SELECT id, raw_text, word_count, context_json FROM history \
             WHERE word_count >= ?1 AND raw_text IS NOT NULL AND raw_text != '' \
             ORDER BY created_at DESC",
        )
        .expect("prepare");
    stmt.query_map([min_words as i64], |r| {
        let ctx: Option<String> = r.get(3)?;
        Ok(Take {
            id: r.get(0)?,
            raw: r.get(1)?,
            words: r.get::<_, i64>(2)? as usize,
            app: ctx
                .and_then(|c| serde_json::from_str(&c).ok())
                .unwrap_or_default(),
        })
    })
    .expect("query")
    .filter_map(Result::ok)
    .collect()
}

/// The highest count of any repeated word 4-gram: a looping model repeats
/// the same phrase, ordinary prose rarely repeats one more than twice.
fn loop_score(text: &str) -> usize {
    let w: Vec<String> = text.split_whitespace().map(|t| t.to_lowercase()).collect();
    let mut counts: HashMap<&[String], usize> = HashMap::new();
    for g in w.windows(4) {
        *counts.entry(g).or_insert(0) += 1;
    }
    counts.values().copied().max().unwrap_or(0)
}

struct Row {
    accepted: bool,
    reason: String,
    chunks: usize,
    chunks_ok: usize,
    retries: usize,
    retries_ok: usize,
    polish_ms: u128,
    words: usize,
}

/// The engine's own trace events for one take, counted (field values that
/// could carry text are never read; only the event name and the numeric or
/// boolean fields below).
#[derive(Default)]
struct Events {
    chunks: Option<(usize, usize)>,
    retries: usize,
    retries_ok: usize,
}

struct Capture(std::sync::Arc<Mutex<Events>>);

#[derive(Default)]
struct Fields {
    message: String,
    chunks: Option<u64>,
    accepted_n: Option<u64>,
    accepted_b: Option<bool>,
}

impl tracing::field::Visit for Fields {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.message = format!("{value:?}");
        }
    }
    fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
        match field.name() {
            "chunks" => self.chunks = Some(value),
            "accepted" => self.accepted_n = Some(value),
            _ => {}
        }
    }
    fn record_bool(&mut self, field: &tracing::field::Field, value: bool) {
        if field.name() == "accepted" {
            self.accepted_b = Some(value);
        }
    }
}

impl tracing::Subscriber for Capture {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        let mut f = Fields::default();
        event.record(&mut f);
        let mut e = self.0.lock().expect("events");
        match f.message.as_str() {
            "chunked_polish" => {
                e.chunks = Some((
                    f.chunks.unwrap_or(0) as usize,
                    f.accepted_n.unwrap_or(0) as usize,
                ));
            }
            "polish_fix_retry" => {
                e.retries += 1;
                if f.accepted_b == Some(true) {
                    e.retries_ok += 1;
                }
            }
            _ => {}
        }
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

/// Function words skipped by the diagnostics (the fact check's own list).
const STOP: &[&str] = &[
    "about",
    "above",
    "actually",
    "after",
    "again",
    "all",
    "also",
    "and",
    "any",
    "anyway",
    "are",
    "basically",
    "because",
    "been",
    "before",
    "being",
    "both",
    "but",
    "can",
    "could",
    "did",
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
    "going",
    "got",
    "had",
    "has",
    "have",
    "having",
    "hello",
    "her",
    "here",
    "hers",
    "hey",
    "him",
    "his",
    "honestly",
    "how",
    "into",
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
    "might",
    "mine",
    "more",
    "most",
    "much",
    "must",
    "need",
    "now",
    "off",
    "okay",
    "once",
    "one",
    "only",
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
    "too",
    "very",
    "want",
    "was",
    "way",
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

/// Lowercased content words (3+ letters, not function words) of `s`.
fn content(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3)
        .map(str::to_lowercase)
        .filter(|w| !STOP.contains(&w.as_str()))
        .collect()
}

/// A word is supported when the input has a word sharing its first four
/// letters (a crude stem that covers tense and plural edits).
fn supported(w: &str, input: &std::collections::HashSet<String>) -> bool {
    let key: String = w.chars().take(4).collect();
    input.contains(&key)
}

fn negations(s: &str) -> usize {
    let lower = s.to_lowercase();
    lower
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| {
            matches!(
                *w,
                "not" | "never" | "no" | "nothing" | "none" | "without" | "nobody"
            ) || w.ends_with("n't")
        })
        .count()
}

/// Numeric shape of one request: how much of the input the output covers,
/// how much of the output the input supports, where unsupported words sit,
/// whether they come from the prompt, and negation counts. Text never leaves
/// this function.
fn diag(transcript: &str, prompt_text: &str, output: &str) -> String {
    let input_keys: std::collections::HashSet<String> = content(transcript)
        .iter()
        .map(|w| w.chars().take(4).collect())
        .collect();
    let prompt_keys: std::collections::HashSet<String> = content(prompt_text)
        .iter()
        .map(|w| w.chars().take(4).collect())
        .collect();
    let out = content(output);
    let out_keys: std::collections::HashSet<String> =
        out.iter().map(|w| w.chars().take(4).collect()).collect();
    let in_words = content(transcript);
    let cov = in_words
        .iter()
        .filter(|w| out_keys.contains(&w.chars().take(4).collect::<String>()))
        .count() as f64
        / in_words.len().max(1) as f64;
    let unsupported: Vec<usize> = out
        .iter()
        .enumerate()
        .filter(|(_, w)| !supported(w, &input_keys))
        .map(|(i, _)| i)
        .collect();
    let sup = 1.0 - unsupported.len() as f64 / out.len().max(1) as f64;
    let n = out.len().max(1);
    let head = unsupported.iter().filter(|&&i| i * 5 < n).count();
    let tail = unsupported.iter().filter(|&&i| i * 5 >= n * 4).count();
    let leak = unsupported
        .iter()
        .filter(|&&i| supported(&out[i], &prompt_keys))
        .count();
    let zero_sent = output
        .split(['.', '?', '!', '\n'])
        .filter(|s| {
            let c = content(s);
            c.len() >= 3 && c.iter().all(|w| !supported(w, &input_keys))
        })
        .count();
    let lines = output.lines().filter(|l| !l.trim().is_empty()).count();
    // Which output sentences the fact check calls invented, and what they
    // are made of: content words, words the input supports by prefix, and
    // words that only the prompt (rules, override) contains.
    let mut flagged = Vec::new();
    for s in output.split_inclusive(['.', '?', '!', '\n']) {
        if let teletype_core::transforms::guard::GuardResult::Reject { reason } =
            teletype_core::transforms::guard::restore_or_reject(transcript, s, &[])
        {
            if reason.contains("absent") {
                let c = content(s);
                let sup = c.iter().filter(|w| supported(w, &input_keys)).count();
                let lk = c
                    .iter()
                    .filter(|w| !supported(w, &input_keys) && supported(w, &prompt_keys))
                    .count();
                let kind = if reason.contains("sentence") {
                    "S"
                } else if reason.contains("phrase") {
                    "P"
                } else if reason.contains("number") {
                    "N"
                } else {
                    "M"
                };
                flagged.push(format!("{kind}:{}/{sup}/{lk}", c.len()));
            }
        }
    }
    // Each input negation, judged by the next content word after it: kept
    // (that word sits next to a negation in the output), dropped (the word
    // is gone, the clause was condensed away) or flipped (the word stays,
    // with no negation near it).
    let (mut kept, mut dropped, mut flipped) = (0, 0, 0);
    let tw: Vec<String> = transcript
        .split_whitespace()
        .map(|w| w.to_lowercase())
        .collect();
    let ow: Vec<String> = output
        .split_whitespace()
        .map(|w| w.to_lowercase())
        .collect();
    let is_neg = |w: &str| negations(w) > 0;
    let mut idioms: Vec<&str> = Vec::new();
    for (i, w) in tw.iter().enumerate() {
        if !is_neg(w) {
            continue;
        }
        // Which known rewrite-safe idiom this negation is part of, if any
        // (a label, never the text).
        let prev = if i > 0 { tw[i - 1].as_str() } else { "" };
        let next: String = tw.get(i + 1).map_or(String::new(), |n| {
            n.trim_matches(|c: char| !c.is_alphanumeric()).to_string()
        });
        let id = match (prev, w.as_str(), next.as_str()) {
            ("why", _, _) => "why-dont",
            (_, _, "forget") => "dont-forget",
            (_, "not", "only") => "not-only",
            (_, _, "sure") => "not-sure",
            (_, "no", _) => "no",
            (_, _, "worry") => "dont-worry",
            (_, _, "matter") => "doesnt-matter",
            (_, _, "know") => "dont-know",
            (_, _, "think") => "dont-think",
            (_, _, "want") => "dont-want",
            (_, _, "need") => "dont-need",
            (_, _, "have") => "dont-have",
            (_, _, "work" | "working" | "works") => "not-work",
            _ if w.ends_with('?') || next.is_empty() => "tag",
            _ => "other",
        };
        idioms.push(id);
        let Some(target) = tw[i + 1..].iter().flat_map(|t| content(t)).find(|t| {
            !["the", "and", "that", "this", "have", "really", "just"].contains(&t.as_str())
        }) else {
            continue;
        };
        let key: String = target.chars().take(4).collect();
        let positions: Vec<usize> = ow
            .iter()
            .enumerate()
            .filter(|(_, o)| {
                content(o)
                    .iter()
                    .any(|c| c.chars().take(4).collect::<String>() == key)
            })
            .map(|(j, _)| j)
            .collect();
        if positions.is_empty() {
            dropped += 1;
        } else if positions
            .iter()
            .any(|&j| ow[j.saturating_sub(5)..j].iter().any(|o| is_neg(o)))
        {
            kept += 1;
        } else {
            flipped += 1;
        }
    }
    format!(
        "cov={cov:.2} sup={sup:.2} unsup={} head={head} tail={tail} leak={leak} \
         zero_sent={zero_sent} neg_in={} neg_out={} lines={lines} \
         neg_kept={kept} neg_dropped={dropped} neg_flipped={flipped} idioms=[{}] flagged=[{}]",
        unsupported.len(),
        negations(transcript),
        negations(output),
        idioms.join(","),
        flagged.join(" ")
    )
}

#[allow(clippy::too_many_arguments)]
fn replay_model(model_id: &str, takes: &[Take], dir: &Path, settings: &Settings) -> Vec<Row> {
    let path = dir.join("models").join(format!("{model_id}.gguf"));
    let provider = ServerProvider::new(model_id, model_id, &path);
    provider.warm_up().expect("llama-server warm-up");
    let autotext: AutoTextStore = read_store(dir, "autotext.json", AutoTextStore::default());
    let transforms: TransformStore =
        read_store(dir, "transforms.json", TransformStore::with_built_ins());
    let profile: UserProfile = read_store(dir, "profile.json", UserProfile::default());
    let dictionary: Dictionary = read_store(dir, "dictionary.json", Dictionary::default());
    let mut styles: StyleProfileStore =
        read_store(dir, "styles.json", StyleProfileStore::with_built_ins());
    styles.ensure_built_ins();
    let user_packs: teletype_core::userpacks::UserPackStore =
        read_store(dir, "user_packs.json", Default::default());
    let mut pack_terms = teletype_core::vocab::terms_for(&settings.enabled_packs);
    pack_terms.extend(user_packs.terms_for());

    println!("\n== {model_id} ==");
    println!(
        "{:<8} {:>5} {:>5} {:>5} {:>4} {:<9} {:>6} {:>6} {:>6} {:>5} {:>6} {:<7} {:>6} {:>4}  reason",
        "take",
        "words",
        "chunk",
        "retry",
        "req",
        "verdict",
        "ratio",
        "p_tok",
        "c_tok",
        "cap",
        "max_ms",
        "finish",
        "tot_ms",
        "loop"
    );
    let mut rows = Vec::new();
    for take in takes {
        let recording = Recording {
            inner: &provider,
            calls: Mutex::new(Vec::new()),
        };
        let platform = MockPlatform::with_app(take.app.clone());
        let take_profile = teletype_core::profile::resolve_take_profile(
            &take.app,
            &settings.app_profiles,
            settings.polish_profile,
            take.raw.split_whitespace().count(),
            false,
            |p| p,
        );
        let mut pipeline = Pipeline {
            platform: &platform,
            autotext: &autotext,
            transforms: &transforms,
            profile: &profile,
            polish_prompt_override: teletype_core::profile::encode_instruction(
                take_profile,
                settings.prompt_override.as_deref(),
            ),
            inference: Some(&recording),
            decision: None,
            force_command: false,
            dictionary: &dictionary,
            word_checker: &teletype_core::dictionary::EDIT_DISTANCE_CHECKER,
            styles: &styles,
            active_style: &settings.active_style,
            explicit_style: "",
            auto_apply: settings.auto_apply,
            restore_clipboard: false,
            remove_filler_words: settings.remove_fillers,
            backtrack_enabled: take_profile != PolishProfile::Off,
            filler_words: settings.filler_words.clone(),
            filler_strength: settings.filler_strength,
            restore_emoji: settings.restore_emoji,
            spoken_emoji: settings.spoken_emoji,
            spoken_punctuation: settings.spoken_punctuation,
            system_autotext: teletype_core::autotext::system::entries(),
            token_sink: None,
            polish_gate_enabled: settings.gate_enabled,
            polish_skip_when_clean: settings.skip_when_clean,
            polish_gate_threshold_words: settings.gate_threshold,
            pack_terms: &pack_terms,
            list_style: settings.list_style,
            polish_max_change_percent: settings.max_change,
            screen_terms: &[],
            date_format: &settings.date_format,
        };
        let started = Instant::now();
        let events = std::sync::Arc::new(Mutex::new(Events::default()));
        let result = tracing::subscriber::with_default(Capture(events.clone()), || {
            pipeline.run(
                UnifiedInput {
                    source: InputSource::Voice,
                    text: take.raw.clone(),
                },
                None,
            )
        });
        let events = std::mem::take(&mut *events.lock().expect("events"));
        let total_ms = started.elapsed().as_millis();
        let calls = recording.calls.into_inner().expect("calls");
        let transform = result.transform.as_ref();
        let accepted = transform.is_some_and(|t| t.transformed);
        let reason = transform
            .and_then(|t| t.metrics.skip_reason.as_ref())
            .map(|r| r.to_string())
            .unwrap_or_default();
        let input_words = result.post_itn.split_whitespace().count().max(1);
        // Final delivered text against the text the model saw.
        let out_words = result.final_text.split_whitespace().count();
        let (chunks, chunks_ok) = events.chunks.unwrap_or((1, usize::from(accepted)));
        let polish_ms = transform.map_or(0, |t| t.metrics.latency_ms);
        let p_tok: usize = calls
            .iter()
            .map(|c| provider.count_tokens(&c.system_and_user).unwrap_or(0))
            .sum();
        let c_tok: usize = calls
            .iter()
            .map(|c| {
                c.output
                    .as_ref()
                    .map_or(0, |o| provider.count_tokens(o).unwrap_or(0))
            })
            .sum();
        let cap: u32 = calls.iter().map(|c| c.max_tokens).sum();
        let max_ms = calls.iter().map(|c| c.ms).max().unwrap_or(0);
        let finish = if calls.is_empty() {
            "none"
        } else if calls.iter().all(|c| c.output.is_ok()) {
            "stop"
        } else if calls
            .iter()
            .any(|c| c.output.as_ref().is_err_and(|e| e.contains("max_tokens")))
        {
            "length"
        } else {
            "error"
        };
        let looping = calls
            .iter()
            .map(|c| c.output.as_ref().map_or(0, |o| loop_score(o)))
            .max()
            .unwrap_or(0);
        println!(
            "{:<8} {:>5} {:>5} {:>5} {:>4} {:<9} {:>6.2} {:>6} {:>6} {:>5} {:>6} {:<7} {:>6} {:>4}  {}",
            &take.id[..8.min(take.id.len())],
            take.words,
            format!("{chunks_ok}/{chunks}"),
            format!("{}/{}", events.retries_ok, events.retries),
            calls.len(),
            if accepted { "accepted" } else { "rejected" },
            out_words as f64 / input_words as f64,
            p_tok,
            c_tok,
            cap,
            max_ms,
            finish,
            total_ms,
            looping,
            reason
        );
        if std::env::var("REPLAY_DIAG").is_ok() {
            for c in &calls {
                if let Ok(o) = &c.output {
                    let prompt_only = c.system_and_user.replace(&c.transcript, "");
                    println!(
                        "    diag in_w={} out_w={} {}",
                        c.transcript.split_whitespace().count(),
                        o.split_whitespace().count(),
                        diag(&c.transcript, &prompt_only, o)
                    );
                }
            }
        }
        rows.push(Row {
            accepted,
            reason,
            chunks,
            chunks_ok,
            retries: events.retries,
            retries_ok: events.retries_ok,
            polish_ms,
            words: input_words,
        });
    }
    rows
}

#[test]
#[ignore = "needs the owner's app data, llama-server and model files"]
fn replay_owner_long_takes() {
    let dir = app_dir();
    let min_words = std::env::var("REPLAY_MIN_WORDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(25);
    let mut takes = load_takes(&dir, min_words);
    if let Some(limit) = std::env::var("REPLAY_LIMIT")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        takes.truncate(limit);
    }
    let settings = load_settings(&dir);
    let models =
        std::env::var("REPLAY_MODELS").unwrap_or_else(|_| "qwen3.5-2b,qwen3.5-0.8b".to_string());
    println!("takes: {} (word_count >= {min_words})", takes.len());
    for model in models.split(',').map(str::trim).filter(|m| !m.is_empty()) {
        let rows = replay_model(model, &takes, &dir, &settings);
        let ok = rows.iter().filter(|r| r.accepted).count();
        let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
        for r in rows.iter().filter(|r| !r.accepted) {
            *reasons.entry(r.reason.as_str()).or_insert(0) += 1;
        }
        println!(
            "SUMMARY {model}: accepted {ok}/{} ({:.0}%)",
            rows.len(),
            100.0 * ok as f64 / rows.len().max(1) as f64
        );
        for (reason, n) in reasons {
            println!("  {n:>3}  {reason}");
        }
        let full = rows.iter().filter(|r| r.chunks_ok == r.chunks).count();
        let chunks: usize = rows.iter().map(|r| r.chunks).sum();
        let chunks_ok: usize = rows.iter().map(|r| r.chunks_ok).sum();
        let retries: usize = rows.iter().map(|r| r.retries).sum();
        let retries_ok: usize = rows.iter().map(|r| r.retries_ok).sum();
        let first_pass = chunks_ok.saturating_sub(retries_ok);
        println!(
            "  takes fully polished {full}/{}; pieces polished {chunks_ok}/{chunks} \
             ({first_pass} first pass, {retries_ok} by the fix-only retry of {retries})",
            rows.len()
        );
        let mut per60: Vec<f64> = rows
            .iter()
            .filter(|r| r.words > 0)
            .map(|r| r.polish_ms as f64 * 60.0 / r.words as f64)
            .collect();
        per60.sort_by(f64::total_cmp);
        if !per60.is_empty() {
            let pick = |q: f64| per60[((per60.len() - 1) as f64 * q).round() as usize];
            println!(
                "  polish ms per 60 words: p50 {:.0}, p90 {:.0}, max {:.0}",
                pick(0.5),
                pick(0.9),
                per60[per60.len() - 1]
            );
        }
    }
}
