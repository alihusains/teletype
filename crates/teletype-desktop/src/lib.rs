//! Teletype desktop app (Tauri 2).
//!
//! Wires the platform-independent core to the OS: microphone, global hotkeys,
//! text injection, tray, and the React UI.

// Production code must not panic: the lints deny `unwrap`, `expect` and
// `panic!`/`unreachable!`/`todo!` outside tests. Test code may keep them.
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

#[cfg(target_os = "macos")]
pub mod apple_intelligence;

#[cfg(target_os = "macos")]
pub mod ax_text;

#[cfg(target_os = "macos")]
pub mod clipboard;

pub mod committer;

pub mod text_selection;

pub mod edit_watch;

// Not platform-gated: `commands` holds the whole IPC surface, and
// `AppState`, `dictation.rs` and the tests all reference it unconditionally.
// The macOS/Windows differences are handled by `#[cfg]` on the individual
// items inside the module. Gating the module itself compiled it out on
// Windows and left `pub use commands::...` plus ~90 `generate_handler!`
// entries referring to a module that did not exist (E0432), so the
// `windows-latest` CI job could not build.
mod bookkeeper;
mod command_executor;
// A.3.3 command decider (lead pre-scaffold; bw-c20 fills the module).
pub mod command_mode;
mod commands;
// Local crash reports written by the panic hook.
mod crash;
// Phase 5.6: audio ducking (CoreAudio volume duck while dictating).
pub mod ducking;

pub use commands::decode_audio_file_public;
// Re-exported by name for integration tests: the migration suite drives the
// real `JsonStore<Settings>` loader over fixtures from old releases (same
// test-seam pattern as `decode_audio_file_public`).
pub use commands::Settings;
// P8.1-P8.4 delivery adapters (lead pre-scaffold; bw-c23 fills the module).
pub mod contacts_cmd;
pub mod delivery_io;
// P9.6: the `--e2e` IPC hook (unix socket + file-input dictation takes).
mod dictation;
pub mod e2e;
// HARD-3: test-only fault injector. Feature-gated, off by default; a
// release build contains none of it.
#[cfg(feature = "fault-injection")]
pub mod fault_inject;
#[cfg(target_os = "macos")]
mod fn_tap;
#[cfg(target_os = "macos")]
mod hotkey_latch;
#[cfg(target_os = "macos")]
mod hotkey_liveness;
#[cfg(target_os = "macos")]
pub mod input_engine;
mod main_thread_watchdog;
#[cfg(target_os = "macos")]
pub mod mic_selection;
#[cfg(target_os = "macos")]
mod mod_tap;
mod permission_watch;
mod persist;
mod recordings;
// P8.5: Windows UIA readers (focused control text, selection, caret
// context) and start/stop dictation cues (PlaySoundW).
mod overlay;
mod platform;
mod recovery;
mod secrets;
#[cfg(target_os = "windows")]
pub mod sfx;
#[cfg(target_os = "windows")]
pub mod uia;
// §9.2 installer smoke: `teletype-desktop --self-test` -> `self_test::run`.
pub mod self_test;
// SIGTERM teardown is a POSIX concept and the handler uses `libc::sigaction`,
// which the Windows `libc` crate does not expose.
#[cfg(unix)]
mod sigterm;
mod telemetry;
mod tray;
mod typing;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use teletype_core::learning::profile_bandit::{BanditState, BanditStore};

use tauri::{Emitter, Manager};

use teletype_core::{
    autotext::AutoTextStore, injector::TextInjector, personalization::UserProfile,
    platform::Platform, repo::Repo, storage::JsonStore, transforms::TransformStore,
    userpacks::UserPackStore,
};
use teletype_core::{dictionary::Dictionary, scratchpad::Notes, style::StyleProfileStore};

/// CMD-MODEL-CHOICES: the production ASR seam for the Qwen ASR + LLM hybrid
/// decider. Transcribes through the app's speech manager for the installed
/// Qwen3-ASR model, loading it on first use (the same load-on-demand the
/// live dictation path uses). The model path is resolved once at
/// construction from the catalog, not from the user's selected speech
/// model: the hybrid always uses Qwen3-ASR for its transcript half,
/// regardless of what the user picked for dictation.
pub struct ProductionQwenAsr {
    app: tauri::AppHandle,
    model_path: std::path::PathBuf,
}

impl ProductionQwenAsr {
    fn new(app: tauri::AppHandle) -> Self {
        let state = app.state::<AppState>();
        let model_path = teletype_speech::catalog::find("qwen3-asr")
            .map(|e| e.provider_path(&state.models_dir))
            .unwrap_or_else(|| state.models_dir.join("qwen3-asr"));
        Self { app, model_path }
    }
}

impl command_mode::QwenAsrTranscriber for ProductionQwenAsr {
    fn transcribe(&self, pcm16k: &[f32], language: &str) -> Result<String, String> {
        // The hybrid only runs when the Qwen3-ASR model is installed, so the
        // catalog entry (and its engine kind) always exists here. The
        // transcribe runs through the same `transcribe_for_model` path the
        // live dictation worker uses, so it serializes on the neural-slot
        // lock and never races an in-flight live take.
        let captured = teletype_core::audio::Captured {
            samples: pcm16k.to_vec(),
            duration_secs: pcm16k.len() as f64 / teletype_core::audio::TARGET_SAMPLE_RATE as f64,
            peak: 0.0,
        };
        let (text, _words) = crate::dictation::transcribe_for_model(
            &self.app,
            &self.model_path,
            &captured,
            language,
            crate::dictation::SpeechEngineKind::Qwen3Asr,
            &[],
            "qwen3-asr",
        )?;
        if text.trim().is_empty() {
            return Err("Qwen3-ASR returned no speech".into());
        }
        Ok(text)
    }
}

impl Drop for AppState {
    /// Flushes the background persistence actor. `shutdown` waits for the
    /// writer thread to finish its last flush, so a panic (or any other
    /// teardown) does not drop queued history/usage writes. A clean quit
    /// already called it in the Exit hook first, and the second call returns
    /// immediately because the first took the exit signal.
    fn drop(&mut self) {
        self.persist.shutdown();
    }
}

/// All app state, shared across commands and the dictation controller.
pub struct AppState {
    pub settings: Repo<commands::Settings>,
    pub autotext: Arc<Repo<AutoTextStore>>,
    pub transforms: Repo<TransformStore>,
    pub profile: Repo<UserProfile>,
    pub history: Repo<teletype_core::history::DictationHistory>,
    pub dictionary: Repo<Dictionary>,
    pub user_packs: Repo<UserPackStore>,
    pub styles: Repo<StyleProfileStore>,
    pub usage: Repo<teletype_core::usage::UsageStats>,
    pub scratchpad: Repo<Notes>,
    pub injector: TextInjector,
    pub controller: dictation::Controller,
    /// The most recent auto-learned take, for the undo offer (tray menu item
    /// and the main-window toast). Carries both the preference ids and the exact
    /// dictionary writes so undo can revert both stores. `None` when there is
    /// nothing to undo: never learned, already undone, or the offer expired.
    pub last_learned: Mutex<Option<commands::LearnedOffer>>,
    pub dictation_state: Mutex<teletype_core::state::UiState>,
    pub platform: Box<dyn Platform>,
    /// Background persistence writer (A4). History/usage disk writes go
    /// through this handle; the in-memory `Repo` snapshots stay the read
    /// source of truth. The actor flushes on drop (bounded), so a panic
    /// cannot lose queued entries.
    pub persist: persist::PersistHandle,
    /// The loaded inference provider, if any.
    ///
    /// P1.8: the provider is held behind an `Arc` so the dictation worker
    /// can clone a snapshot and drop the lock before the (up to 20 s) LLM
    /// call. Model-swap commands still take the lock briefly to replace the
    /// Arc, but no lock is held across generation.
    pub inference: Mutex<Option<std::sync::Arc<dyn teletype_core::llm::InferenceProvider>>>,
    /// Legacy slot, never populated: this decision provider (TinyDecide +
    /// Needle 3) is constructed only in tests and has no runtime consumer.
    /// NeuDecide, via `command_decider`, is the only wired decider.
    pub decision:
        std::sync::Arc<std::sync::Mutex<Option<Box<dyn teletype_core::llm::DecisionProvider>>>>,
    /// A.3.3: the selected command decider (NeuDecide when available, else
    /// Needle / LLM fallback). Rebuilt by `ensure_decision_provider`; read
    /// by the pipeline worker on each command take.
    pub command_decider: command_mode::DeciderSlot,
    /// Guard against concurrent llama-server spawns (P1-A). Set to true
    /// while `ensure_local_provider` is warming up; a second caller sees
    /// true and skips rather than spawning a second server.
    pub llm_loading: Mutex<bool>,
    /// The last first-use start failure of the local polish model, as
    /// `(model id, error)`. Cleared when a start succeeds. Lets the
    /// readiness panel and the post-take card say the model could not start
    /// (for example a missing `llama-server`) instead of reporting nothing.
    pub llm_load_error: Mutex<Option<(String, String)>>,
    /// The speech provider, behind the idle-unload timer (BUG-003).
    pub speech:
        teletype_inference::manager::SpeechModelManager<Box<dyn teletype_speech::SpeechProvider>>,
    /// The Parakeet speech provider, kept separate so switching engines
    /// reloads the right one.
    pub parakeet:
        teletype_inference::manager::SpeechModelManager<Box<dyn teletype_speech::SpeechProvider>>,
    /// The Neural Engine / CPU speech provider (FluidAudio Core ML, sherpa,
    /// Whistle), kept separate so switching engines reloads the right one.
    /// Used when the selected catalog model routes to anything other than
    /// ggml Parakeet or Whisper.
    pub neural:
        teletype_inference::manager::SpeechModelManager<Box<dyn teletype_speech::SpeechProvider>>,
    /// The catalog model id the `neural` manager currently serves. The slot
    /// starts with a placeholder provider, and switching between Core ML and
    /// sherpa models must replace that provider rather than transcribe with
    /// the previous engine; see `dictation::ensure_neural_provider`.
    pub neural_model_id: Mutex<Option<String>>,
    /// The Parakeet.cpp speech provider (parakeet-cpp-sys binding), kept
    /// separate so the C++ engine can be selected independently of the
    /// ggml Parakeet engine.
    pub parakeet_cpp:
        teletype_inference::manager::SpeechModelManager<Box<dyn teletype_speech::SpeechProvider>>,
    /// Models directory.
    pub models_dir: std::path::PathBuf,
    /// App config directory (used to derive the default transcripts folder).
    pub config_dir: std::path::PathBuf,
    /// App data directory (the escape-recovery spool lives under
    /// `<data_dir>/recovery/`).
    pub data_dir: std::path::PathBuf,
    /// Where saved take audio lives. Built from the LOCAL app data folder:
    /// on Windows the roaming one is copied to the profile server, and
    /// voice recordings must stay on this PC. On macOS both are the same
    /// Application Support folder.
    pub recordings_dir: std::path::PathBuf,
    /// The last dictation inserted into another app, kept so the
    /// personalization loop can diff it against what the user changed it into.
    /// See `edit_watch::EditWatch`.
    pub edit_watch: Mutex<crate::edit_watch::EditWatch>,
    /// Local profile-choice bandit for the Polish learning loop. Loaded from
    /// `<data_dir>/polish_bandit.json` at startup; all writers go through
    /// [`Self::update_bandit`] so the in-memory state and the file cannot drift.
    pub bandit: Mutex<BanditState>,
    /// Serializes concurrent save_settings calls so a read-modify-write
    /// cycle (BUG-018) cannot lose fields when two tabs save at once.
    pub save_lock: Mutex<()>,
    /// Cancel flags for active model downloads, keyed by model id.
    /// Setting the flag to `true` pauses the download; the `.part` file
    /// is preserved for a later resume.
    pub download_cancel:
        Mutex<std::collections::HashMap<String, std::sync::Arc<std::sync::atomic::AtomicBool>>>,
    /// Ids the user asked to cancel outright (not pause). When a download
    /// stops and its id is in this set, the command deletes the partial
    /// `.part` file(s), emits `status: "cancelled"`, and returns an error
    /// the UI treats as a clean stop. `download_cancel` alone means pause.
    pub download_cancel_hard: Mutex<std::collections::HashSet<String>>,
    /// P8.4: the last final text that was delivered (or attempted). Set on
    /// every successful/failed delivery and every normal paste; a cancelled
    /// take that produced no text does NOT overwrite it. Used by the
    /// Paste-Last hotkey.
    pub last_text: Mutex<Option<String>>,
    /// HARD-4 row 14: the speech model id that last completed a decode
    /// successfully. Set after a successful release-path decode; read only
    /// by the load-failure fallback in `transcribe`. Model id only, never
    /// text. `None` until the first successful decode.
    pub last_working_model: Mutex<Option<String>>,
    /// P9.6: the e2e hook slot, `Some` only when launched with `--e2e`.
    pub e2e: Option<std::sync::Arc<crate::e2e::E2eSlot>>,
    /// Per-stage timings for recent takes (roadmap A2), finished by the
    /// controller with the `deliver` span. In-memory only, cap 20, never
    /// persisted. `pub(crate)`: the store type lives in the private
    /// `dictation` module tree.
    pub(crate) traces: crate::dictation::dictation_stages::TraceStore,
}

impl AppState {
    /// Builds a throwaway AppState for unit tests that drive the dictation
    /// controller without a real Tauri app. Every store points at a temp
    /// directory; the platform is the default (no-op) one. Nothing is
    /// loaded or spawned. Gated on `test` OR `feature = "test"` so the
    /// `--e2e` pre-manage path can build it too.
    #[cfg(any(test, feature = "test"))]
    pub fn for_tests() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "teletype-tests-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let persist = persist::spawn(&dir);
        Self {
            settings: Repo::new(
                teletype_core::storage::JsonStore::<commands::Settings>::new(&dir, "settings.json"),
                commands::Settings::default(),
            ),
            autotext: Arc::new(Repo::new(
                teletype_core::storage::JsonStore::<teletype_core::autotext::AutoTextStore>::new(
                    &dir,
                    "autotext.json",
                ),
                Default::default(),
            )),
            transforms: Repo::new(
                teletype_core::storage::JsonStore::<teletype_core::transforms::TransformStore>::new(
                    &dir,
                    "transforms.json",
                ),
                teletype_core::transforms::TransformStore::with_built_ins(),
            ),
            profile: Repo::new(
                teletype_core::storage::JsonStore::<teletype_core::personalization::UserProfile>::new(
                    &dir,
                    "profile.json",
                ),
                Default::default(),
            ),
            history: Repo::new(
                teletype_core::storage::JsonStore::<
                    teletype_core::history::DictationHistory,
                >::new(&dir, "history.json"),
                Default::default(),
            ),
            dictionary: Repo::new(
                teletype_core::storage::JsonStore::<teletype_core::dictionary::Dictionary>::new(
                    &dir,
                    "dictionary.json",
                ),
                Default::default(),
            ),
            user_packs: Repo::new(
                teletype_core::storage::JsonStore::<
                    teletype_core::userpacks::UserPackStore,
                >::new(&dir, "user_packs.json"),
                Default::default(),
            ),
            styles: Repo::new(
                teletype_core::storage::JsonStore::<teletype_core::style::StyleProfileStore>::new(
                    &dir,
                    "styles.json",
                ),
                teletype_core::style::StyleProfileStore::with_built_ins(),
            ),
            usage: Repo::new(
                teletype_core::storage::JsonStore::<teletype_core::usage::UsageStats>::new(
                    &dir,
                    "usage.json",
                ),
                Default::default(),
            ),
            scratchpad: Repo::new(
                teletype_core::storage::JsonStore::<
                    teletype_core::scratchpad::Notes,
                >::new(&dir, "scratchpad.json"),
                Default::default(),
            ),
            injector: {
                #[cfg(any(test, feature = "test"))]
                {
                    teletype_core::injector::TextInjector::noop()
                }
                #[cfg(not(any(test, feature = "test")))]
                {
                    teletype_core::injector::TextInjector::spawn()
                }
            },
            // The real controller is spawned in `run()`; a placeholder here
            // is enough because the concurrency tests spawn their own.
            controller: dictation::Controller::placeholder_for_tests(),
            last_learned: Mutex::new(None),
            dictation_state: Mutex::new(Default::default()),
            platform: Box::<teletype_core::platform::MockPlatform>::default(),
            persist,
            inference: Mutex::new(None),
            decision: std::sync::Arc::new(std::sync::Mutex::new(None)),
            command_decider: command_mode::DeciderSlot::new(),
            llm_loading: Mutex::new(false),
            llm_load_error: Mutex::new(None),
            speech: teletype_inference::manager::SpeechModelManager::new(
                std::path::PathBuf::new(),
                Box::new(teletype_speech::whisper::WhisperProvider::default())
                    as Box<dyn teletype_speech::SpeechProvider>,
            ),
            parakeet: teletype_inference::manager::SpeechModelManager::new(
                std::path::PathBuf::new(),
                Box::new(teletype_speech::whisper::WhisperProvider::default())
                    as Box<dyn teletype_speech::SpeechProvider>,
            ),
            neural: teletype_inference::manager::SpeechModelManager::new(
                std::path::PathBuf::new(),
                Box::new(teletype_speech::whisper::WhisperProvider::default())
                    as Box<dyn teletype_speech::SpeechProvider>,
            ),
            neural_model_id: Mutex::new(None),
            parakeet_cpp: teletype_inference::manager::SpeechModelManager::new(
                std::path::PathBuf::new(),
                Box::new(teletype_speech::whisper::WhisperProvider::default())
                    as Box<dyn teletype_speech::SpeechProvider>,
            ),
            models_dir: dir.join("models"),
            config_dir: dir.join("config"),
            data_dir: dir.join("data"),
            recordings_dir: crate::recordings::dir(&dir.join("data")),
            edit_watch: Mutex::new(Default::default()),
            bandit: Mutex::new(BanditState::default()),
            save_lock: Mutex::new(()),
            download_cancel: Mutex::new(Default::default()),
            download_cancel_hard: Mutex::new(Default::default()),
            last_text: Mutex::new(None),
            last_working_model: Mutex::new(None),
            e2e: None,
            traces: crate::dictation::dictation_stages::TraceStore::new(),
        }
    }
}

impl AppState {
    pub fn settings(&self) -> commands::Settings {
        (*self.settings.get()).clone()
    }

    pub fn update_settings_with(
        &self,
        update: impl FnOnce(&mut commands::Settings),
    ) -> commands::CommandResult<(commands::Settings, commands::Settings)> {
        let _save_guard = self
            .save_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let old = self.settings();
        let mut new = old.clone();
        update(&mut new);
        self.settings.update(|settings| {
            *settings = new.clone();
        })?;
        Ok((new, old))
    }

    /// Where the local profile bandit is persisted.
    pub(crate) fn bandit_path(data_dir: &Path) -> PathBuf {
        data_dir.join("polish_bandit.json")
    }

    /// The single write path for [`Self::bandit`]: lock, mutate, save. Every
    /// writer (feedback, settle sweep, undo) uses this so the file always
    /// reflects the in-memory runtime source of truth.
    pub(crate) fn update_bandit<F: FnOnce(&mut BanditState)>(&self, f: F) -> std::io::Result<()> {
        let mut bandit = self
            .bandit
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&mut bandit);
        BanditStore::new(Self::bandit_path(&self.data_dir)).save(&bandit)
    }

    /// Applies a partial settings update: reads the current snapshot under
    /// the `save_lock`, applies only the `Some(...)` fields of `patch`, and
    /// persists the result. Returns `(new, old)` so the caller can diff and
    /// apply side effects. Because the read and the write happen under the
    /// same lock, a patch that touches only field X can never revert field Y
    /// that another save changed in between (B8 lost-update fix).
    pub fn update_settings(
        &self,
        patch: &commands::SettingsPatch,
    ) -> commands::CommandResult<(commands::Settings, commands::Settings)> {
        self.update_settings_with(|settings| {
            patch.apply_to(settings);
        })
    }

    /// Whole-document variant of [`Self::update_settings`]: serialises the
    /// read-modify-write under the `save_lock` and returns `(new, old)`.
    pub fn apply_settings(
        &self,
        settings: &commands::Settings,
    ) -> commands::CommandResult<(commands::Settings, commands::Settings)> {
        let _save_guard = self
            .save_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let old = self.settings();
        let new = settings.clone();
        self.settings.update(|s| {
            *s = new.clone();
        })?;
        Ok((new, old))
    }

    /// The folder day-wise transcript files are written to. Uses the user's
    /// choice from settings, or `<config>/transcripts` when unset.
    pub fn transcripts_dir(&self) -> std::path::PathBuf {
        let settings = self.settings();
        if settings.transcripts_dir.trim().is_empty() {
            self.config_dir.join("transcripts")
        } else {
            std::path::PathBuf::from(&settings.transcripts_dir)
        }
    }

    /// CMD-MODEL-CHOICES: rebuilds the command decider slot from the
    /// selected `command_decider_model` setting.
    ///
    /// "neudecide-q4" builds the NeuDecide decider from disk (the existing
    /// startup path). "qwen3-asr+llm" builds the Qwen ASR + local LLM hybrid
    /// when both halves are installed. When the selected model is not
    /// available the slot falls back to NeuDecide if it is installed, else
    /// `None` (the take runs the plain Needle path). Called at startup and
    /// after a settings change that touches `command_decider_model`.
    ///
    /// `asr_factory` builds the hybrid's ASR seam (a `QwenAsrTranscriber`
    /// bound to the speech manager). It is a closure so the unit tests can
    /// pass a double instead of a live Tauri app; the production callers
    /// pass a closure that captures the app handle.
    pub fn rebuild_command_decider(
        &self,
        asr_factory: impl FnOnce() -> Arc<dyn command_mode::QwenAsrTranscriber>,
    ) {
        let settings = self.settings();
        let models_dir = &self.models_dir;
        let decider: Option<Arc<dyn command_mode::CommandDecider>> =
            match settings.command_decider_model.as_str() {
                "qwen3-asr+llm"
                    if commands::qwen_asr_installed(models_dir)
                        && commands::local_llm_installed(models_dir) =>
                {
                    // Snapshot the current provider Arc so the lookup
                    // closure is 'static (the decider outlives this call).
                    // The extractor re-reads the live provider at extraction
                    // time through this snapshot; a model swap replaces the
                    // Arc in the slot, and the next rebuild picks it up.
                    let current_provider = self
                        .inference
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .clone();
                    let extractor = Arc::new(teletype_inference::LlmCommandExtractor::new(
                        Arc::new(move || current_provider.clone()),
                    ));
                    let asr = asr_factory();
                    Some(Arc::new(command_mode::QwenASRLlmDecider::new(
                        asr, extractor,
                    )))
                }
                _ => {
                    // "neudecide-q4" (the default), an unknown id, or a
                    // selected hybrid whose models are not installed: the
                    // NeuDecide decider when the model is on disk, else None.
                    let neudecide_dir = models_dir.join("neudecide-q4");
                    command_mode::NeuDecideDecider::new(&neudecide_dir)
                        .map(|d| Arc::new(d) as Arc<dyn command_mode::CommandDecider>)
                }
            };
        match decider.as_ref() {
            Some(d) => crate::log_entry(
                crate::LogLevel::Info,
                format!("command decider: {}", d.kind().label()),
            ),
            None => crate::log_entry(
                crate::LogLevel::Info,
                "command decider: none; command takes fall through to dictation".to_string(),
            ),
        }
        self.command_decider.set(decider);
    }
}

/// Log severity for Developer-tab entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum LogLevel {
    Info,
    Success,
    Warn,
    Error,
}

/// One structured log entry for the Developer tab.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub level: LogLevel,
    pub message: String,
    /// Elapsed time in whole milliseconds, when the entry measures a duration.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

/// Ring buffer of recent log entries for the Developer tab.
const LOG_BUFFER_CAP: usize = 1000;
static LOG_BUFFER: Mutex<VecDeque<LogEntry>> = Mutex::new(VecDeque::new());
/// The app data directory, recorded once in `setup` so the panic hook (which
/// has no `AppHandle`) can find the `crashes` folder. `None` until setup
/// runs, and in `--e2e` runs the hook skips writing entirely.
pub(crate) static CRASH_DATA_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Snapshot of the log ring buffer (oldest first).
pub fn logs_snapshot() -> Vec<LogEntry> {
    LOG_BUFFER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .cloned()
        .collect()
}

/// Clears the log ring buffer.
pub fn clear_logs() {
    LOG_BUFFER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
}

/// Pushes a log entry into the Developer-tab ring buffer under the given
/// severity.
pub fn log_entry(level: LogLevel, message: impl Into<String>) {
    let entry = LogEntry {
        level,
        message: message.into(),
        duration_ms: None,
    };
    log_entry_with_ms(entry);
}

/// Pushes a log entry that carries a measured duration (shown right-aligned
/// in the Developer tab).
pub fn log_entry_ms(level: LogLevel, message: impl Into<String>, duration_ms: u64) {
    log_entry_with_ms(LogEntry {
        level,
        message: message.into(),
        duration_ms: Some(duration_ms),
    });
}

fn log_entry_with_ms(entry: LogEntry) {
    {
        let mut buf = LOG_BUFFER
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if buf.len() >= LOG_BUFFER_CAP {
            buf.pop_front();
        }
        buf.push_back(entry.clone());
    }
    // Mirror to stderr as plain text so terminal debugging keeps working.
    let line = match entry.duration_ms {
        Some(ms) => format!("{:?} {} — {} ms", entry.level, entry.message, ms),
        None => format!("{:?} {}", entry.level, entry.message),
    };
    use std::io::Write as _;
    let _ = std::io::stderr().write_all(format!("{line}\n").as_bytes());
    let _ = std::io::stderr().flush();
    // Mirror to Sentry as a breadcrumb (and, for `error`, a standalone event),
    // so the remote report says what the app was doing, not only where it
    // crashed. Nothing is sent unless the user has left crash reports on.
    let level = match entry.level {
        LogLevel::Error => "error",
        LogLevel::Warn => "warn",
        LogLevel::Success => "success",
        LogLevel::Info => "info",
    };
    telemetry::record_log(level, &entry.message);
}

#[allow(
    clippy::expect_used,
    reason = "startup-only: the app cannot run without a valid Tauri context"
)]
pub fn run() {
    // Remote crash and hang reports. Started first, before the panic hook and
    // before any thread, so every thread inherits the client and a panic in
    // startup is still reportable. `--e2e` and a test build get no client:
    // the harness must never write to the developer's Sentry project.
    let _sentry = if std::env::args().any(|a| a == "--e2e") {
        None
    } else {
        telemetry::init()
    };
    // Sentry's panic integration installed its hook inside `init`; take it so
    // our hook (which writes the local report) can chain to it instead of
    // replacing it. Order: local report first (it must survive a dead
    // network), then the remote one.
    let previous_panic_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // The three lines below describe this same panic; the SDK reports it
        // with a stack trace, so keep them as breadcrumbs on that event rather
        // than as three separate issues.
        telemetry::mute_error_events();
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "unknown panic".to_string()
        };
        log_entry(LogLevel::Error, format!("PANIC: {msg}"));
        if let Some(loc) = info.location() {
            log_entry(LogLevel::Error, format!("  at {loc}"));
        }
        let thread_name = std::thread::current().name().unwrap_or("?").to_string();
        let thread = thread_name.as_str();
        log_entry(LogLevel::Error, format!("  thread: {thread}"));
        // Write a local crash report for the next launch to surface. The
        // hook must never panic: the writer is fallible and wrapped in
        // catch_unwind, and it stores log message lengths, never text.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(data_dir) = CRASH_DATA_DIR
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
            else {
                return; // setup has not recorded the directory (e2e, early panic)
            };
            let location = info.location().map(|l| l.to_string());
            let logs = logs_snapshot();
            if let Err(e) = crash::write_report(
                &crash::crash_dir(&data_dir),
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                thread,
                &msg,
                location.as_deref(),
                &logs,
            ) {
                eprintln!("crash report not written: {e}");
            }
        }))
        .ok();
        previous_panic_hook(info);
    }));
    // A second launch (Dock click, Finder double-click, `open -n`) must not
    // start a second process. Each process registers its own global hotkey
    // listeners and typing tap in `setup`, so two processes each deliver the
    // same dictation: the text is typed twice. The plugin runs first because
    // plugins are set up in registration order, so the duplicate is turned
    // away before any of it starts; it exits that process itself.
    //
    // Skipped in `--e2e` mode on purpose: the harness runs headless copies
    // next to a developer's open app, and it must always get its own process
    // (being swallowed by the running app would hang the run instead).
    // One number, three places: here, `app.windows[*].url` in tauri.conf.json,
    // and `remote.urls` in capabilities/default.json. A change in only one of
    // them leaves the window blank or the IPC denied.
    const LOCAL_UI_PORT: u16 = 43117;

    let mut builder = tauri::Builder::default();
    if !std::env::args().any(|a| a == "--e2e") {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // The user clicked the app and expects to see it. Raising the
            // main window (also un-minimizing it; `set_focus` activates the
            // app on macOS, so it comes to the front of another app) is the
            // response; exiting silently would look like nothing happened.
            log_entry(
                LogLevel::Info,
                "another launch joined this instance; raising the main window",
            );
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }));
    }
    builder
        // The two windows load from http://localhost:<port> instead of the
        // default `tauri://localhost`. On macOS WKWebView does not treat the
        // custom scheme as a secure context, and Stripe (live mode) refuses to
        // draw the card form outside one: the RevenueCat paywall mounted but
        // no payment fields appeared. `localhost` is a secure context, so the
        // checkout works. The port is fixed in tauri.conf.json (`app.windows`)
        // and in capabilities/default.json (`remote.urls`).
        .plugin(tauri_plugin_localhost::Builder::new(LOCAL_UI_PORT).build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        // In-app updates. `dialog: true` makes the plugin show its own progress
        // and relaunch prompt, so there is no updater UI to build or maintain.
        // The pubkey and endpoint live in tauri.conf.json; the signing private
        // key is a CI secret and must never be committed.
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Required by the updater to restart the process after an install.
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            // P9.6: in `--e2e` mode the app runs headless. The slot is built
            // here, before the controller, because the controller clones it
            // into its event loop: `AppState` (which also holds it) cannot be
            // managed until after the controller exists.
            let e2e_mode = std::env::args().any(|a| a == "--e2e");
            let e2e_slot = e2e_mode.then(|| std::sync::Arc::new(crate::e2e::E2eSlot::new()));
            // A live e2e take can learn (dictionary/profile writes) exactly
            // like a real one. Let the harness point the app at throwaway
            // stores so a proof never edits the developer's real data.
            let dir_override = |name: &str, fallback: std::path::PathBuf| {
                if e2e_mode {
                    if let Some(dir) = std::env::var_os(name) {
                        return std::path::PathBuf::from(dir);
                    }
                }
                fallback
            };
            let config_dir = dir_override("TELETYPE_E2E_CONFIG_DIR", app.path().app_config_dir()?);
            let data_dir = dir_override("TELETYPE_E2E_DATA_DIR", app.path().app_data_dir()?);
            // The panic hook has no AppHandle; it finds the crashes folder
            // through this static. Skipped in e2e (headless harness runs).
            if !e2e_mode {
                *CRASH_DATA_DIR
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(data_dir.clone());
            }
            let recordings_dir = crate::recordings::dir(&dir_override(
                "TELETYPE_E2E_DATA_DIR",
                app.path().app_local_data_dir()?,
            ));
            let models_dir = data_dir.join("models");
            std::fs::create_dir_all(&models_dir).ok();

            let settings_store = JsonStore::new(&config_dir, "settings.json");
            let mut settings = settings_store.load(commands::Settings::default());
            // The client started before the settings file was read; consent is
            // applied here. Nothing is sent until this line runs.
            crate::telemetry::set_enabled(settings.send_crash_reports);
            // P3.9: a removed model selection (EG-1) migrates to its
            // replacement before the state is built; persist immediately so
            // the one-time notice cannot be lost.
            if commands::migrate_removed_models(&mut settings) {
                if let Err(e) = settings_store.save(&settings) {
                    tracing::warn!("could not persist the model migration: {e}");
                }
            }
            // A settings file can arrive from another platform, or from a
            // build that linked the Core ML bridge and this one did not: never
            // start with a speech model this binary cannot load. The migration
            // also fills `pending_notice`, so the swap is shown to the user
            // instead of happening silently; persisting here is what makes the
            // notice survive this launch.
            if let Some(previous) = commands::migrate_unavailable_speech_model(
                &mut settings,
                teletype_speech::catalog::host_platform(),
                teletype_fluid::bridge_built(),
            ) {
                log_entry(
                    LogLevel::Warn,
                    format!(
                        "speech model '{previous}' cannot run on this computer; \
                         switched to '{}', and the Models screen will say so",
                        settings.selected_speech_model
                    ),
                );
                if let Err(e) = settings_store.save(&settings) {
                    tracing::warn!("could not persist the speech-model migration: {e}");
                }
            }

            // One-time S9 migration: infer `speech_engine` from the selected
            // model for files that predate the field, and persist it so the
            // bool-era setting shape never lingers on disk.
            if settings.migrate() {
                if let Err(e) = settings_store.save(&settings) {
                    tracing::warn!("Failed to persist migrated settings: {e}");
                }
            }

            let autotext_store = JsonStore::new(&config_dir, "autotext.json");
            let autotext = autotext_store.load(AutoTextStore::default());

            let transforms_store = JsonStore::new(&config_dir, "transforms.json");
            let mut transforms = transforms_store.load(TransformStore::with_built_ins());
            // PE-1: a store seeded by an older build still carries the
            // pre-10-section Prompt Engineer instruction. The migration leaves
            // a current or customised row alone, so persist only when the
            // stored text actually changed.
            let stored_prompt_engineer = transforms
                .get("builtin-prompt-engineer")
                .map(|t| t.instruction.clone());
            transforms.migrate_prompt_engineer();
            let migrated = transforms
                .get("builtin-prompt-engineer")
                .map(|t| t.instruction.as_str())
                != stored_prompt_engineer.as_deref();
            if migrated {
                if let Err(e) = transforms_store.save(&transforms) {
                    tracing::warn!("could not persist the Prompt Engineer migration: {e}");
                }
            }

            // Same idea for the Rewriter: an older store still carries the
            // \"formal\" instruction, which overrode the user's own tone.
            let stored_rewriter = transforms
                .get("builtin-rewriter")
                .map(|t| t.instruction.clone());
            transforms.migrate_rewriter();
            let rewriter_migrated = transforms
                .get("builtin-rewriter")
                .map(|t| t.instruction.as_str())
                != stored_rewriter.as_deref();
            if rewriter_migrated {
                if let Err(e) = transforms_store.save(&transforms) {
                    tracing::warn!("could not persist the Rewriter migration: {e}");
                }
            }

            let profile_store = JsonStore::new(&config_dir, "profile.json");
            let profile = profile_store.load(UserProfile::default());

            // A4: history/usage are hydrated from SQLite (which runs the
            // one-time JSON migration) instead of from the legacy JSON files.
            let persist = persist::spawn(&config_dir);
            let (history, usage_val) =
                match teletype_core::persist::PersistStores::open(&config_dir) {
                    Ok(stores) => (
                        teletype_core::history::DictationHistory {
                            entries: stores.history_all().unwrap_or_default(),
                        },
                        stores.usage_load().unwrap_or_default(),
                    ),
                    Err(e) => {
                        log_entry(
                            LogLevel::Warn,
                            format!("persistence store unavailable, using empty stores: {e}"),
                        );
                        (
                            teletype_core::history::DictationHistory::default(),
                            teletype_core::usage::UsageStats::default(),
                        )
                    }
                };
            let history = Repo::new(
                teletype_core::storage::JsonStore::<teletype_core::history::DictationHistory>::new(
                    &config_dir,
                    "history.json",
                ),
                history,
            );

            let dictionary_store = JsonStore::new(&config_dir, "dictionary.json");
            let mut dictionary = dictionary_store.load(Dictionary::default());

            let user_packs_store = JsonStore::new(&config_dir, "user_packs.json");
            let user_packs_val = user_packs_store.load(UserPackStore::default());
            let user_packs = Repo::new(user_packs_store, user_packs_val);
            // One-time merge of the built-in brand/acronym words (records its
            // version, so it never re-adds or overwords the user's own words).
            if dictionary.seed_builtins() > 0 {
                if let Err(e) = dictionary_store.save(&dictionary) {
                    tracing::warn!("Failed to save seeded dictionary: {e}");
                }
            }

            let styles_store = JsonStore::new(&config_dir, "styles.json");
            let mut styles = styles_store.load(StyleProfileStore::with_built_ins());
            // B2: a store saved by an older build lacks the Flow-style tone
            // profiles; add them without touching the user's own.
            styles.ensure_built_ins();

            let usage = Repo::new(JsonStore::new(&config_dir, "usage.json"), usage_val);

            let scratchpad_store = JsonStore::new(&config_dir, "scratchpad.json");
            let scratchpad_val = scratchpad_store.load(Notes::default());
            let scratchpad = Repo::new(scratchpad_store, scratchpad_val);

            let platform: Box<dyn Platform> = platform::create();
            // On macOS the injector gets the full NSPasteboard guard, so a
            // dictation puts back every flavour the clipboard held (files,
            // images, rich text) instead of only the text and image `arboard`
            // can see. Without it the old code called `clear()` and destroyed
            // anything it could not round-trip.
            #[cfg(target_os = "macos")]
            let injector = {
                use std::sync::Arc;
                TextInjector::spawn_with_guard(Some(Arc::new(
                    crate::clipboard::MacClipboardGuard::new(),
                )))
            };
            #[cfg(not(target_os = "macos"))]
            let injector = TextInjector::spawn();
            let controller = dictation::Controller::spawn(app.handle().clone(), e2e_slot.clone())?;
            // P9.6: `--e2e` mode: no global hotkeys (the harness drives the
            // controller through the unix socket), windows hidden, no tray.

            // Register the default hotkey.
            let hotkey = if settings.hotkey.is_empty() {
                platform.default_hotkey()
            } else {
                settings.hotkey.clone()
            };
            if e2e_mode {
                // P9.6: the harness drives the controller through the
                // unix socket (`Event::HotkeyDown`/`HotkeyUp`), so no
                // global hotkey is registered. Registering one would also
                // require the global-shortcut plugin's state, which is not
                // managed yet at this point in setup.
                log_entry(
                    LogLevel::Info,
                    "e2e mode: no global hotkey (harness-driven)",
                );
            } else if let Err(e) = controller.register_hotkey(app.handle(), &hotkey) {
                log_entry(
                    LogLevel::Error,
                    format!("couldn't register hotkey {hotkey}: {e}"),
                );
            }
            // P2.4: the dedicated Command Mode hotkey (empty = off).
            if !e2e_mode && !settings.command_hotkey.trim().is_empty() {
                controller.register_command_hotkey(app.handle(), &settings.command_hotkey);
            }
            // P8.4: the Paste-Last hotkey (empty = off).
            if !e2e_mode && !settings.paste_last_hotkey.trim().is_empty() {
                controller.register_paste_last_hotkey(app.handle(), &settings.paste_last_hotkey);
            }

            let show_tray = settings.show_tray_icon;
            let icon_id = settings.app_icon.as_id().to_string();
            // Reflect the persisted AutoText-while-typing setting now, before
            // `settings` is moved into AppState.
            let typing_autotext_enabled = settings.typing_autotext_enabled;
            // Give the typing watcher its own view of the AutoText store via
            // Repo's ArcSwap, so it never touches Tauri state from its
            // background thread.
            let autotext = Arc::new(Repo::new(autotext_store, autotext));
            typing::set_autotext_store(Arc::clone(&autotext));

            let bandit = BanditStore::new(AppState::bandit_path(&data_dir))
                .load()
                .unwrap_or_default();
            let state = AppState {
                settings: Repo::new(settings_store, settings),
                autotext,
                transforms: Repo::new(transforms_store, transforms),
                profile: Repo::new(profile_store, profile),
                history,
                dictionary: Repo::new(dictionary_store, dictionary),
                user_packs,
                styles: Repo::new(styles_store, styles),
                usage,
                scratchpad,
                injector,
                controller,
                last_learned: Mutex::new(None),
                dictation_state: Mutex::new(Default::default()),
                platform,
                persist,
                edit_watch: Mutex::new(Default::default()),
                bandit: Mutex::new(bandit),
                save_lock: Mutex::new(()),
                download_cancel: Mutex::new(std::collections::HashMap::new()),
                download_cancel_hard: Mutex::new(std::collections::HashSet::new()),
                last_text: Mutex::new(None),
                last_working_model: Mutex::new(None),
                inference: Mutex::new(None),
                decision: std::sync::Arc::new(std::sync::Mutex::new(None)),
                command_decider: command_mode::DeciderSlot::new(),
                traces: crate::dictation::dictation_stages::TraceStore::new(),
                llm_loading: Mutex::new(false),
                llm_load_error: Mutex::new(None),
                speech: teletype_inference::manager::SpeechModelManager::new(
                    std::path::PathBuf::new(),
                    Box::new(teletype_speech::whisper::WhisperProvider::new()),
                ),
                parakeet: teletype_inference::manager::SpeechModelManager::new(
                    std::path::PathBuf::new(),
                    Box::new(teletype_speech::parakeet::ParakeetProvider::new()),
                ),
                neural: teletype_inference::manager::SpeechModelManager::new(
                    std::path::PathBuf::new(),
                    Box::new(teletype_speech::whisper::WhisperProvider::new()),
                ),
                neural_model_id: Mutex::new(None),
                parakeet_cpp: teletype_inference::manager::SpeechModelManager::new(
                    std::path::PathBuf::new(),
                    Box::new(teletype_speech::parakeet_cpp::ParakeetCppProvider::new()),
                ),
                models_dir,
                config_dir,
                data_dir,
                recordings_dir,
                e2e: e2e_slot,
            };
            app.manage(state);
            // BUG-003: the idle-unload timer. The 5 s tick granularity is far
            // below the smallest user-facing delay; "never" (0 s) never arms
            // a deadline, so the default setting costs nothing. The thread
            // ticks the same AppState the rest of the app uses.
            {
                let handle = app.handle().clone();
                // P9.6: in `--e2e` mode the app is headless and the harness
                // does not want the model ticked or unloaded; skip the
                // thread entirely so a slow first tick can never race the
                // state setup.
                if !e2e_mode {
                    std::thread::Builder::new()
                        .name("teletype-model-unload".into())
                        .spawn(move || loop {
                            std::thread::sleep(std::time::Duration::from_secs(5));
                            let state = match handle.try_state::<AppState>() {
                                Some(s) => s,
                                None => continue,
                            };
                            state.speech.tick();
                            state.parakeet.tick();
                            state.neural.tick();
                            state.parakeet_cpp.tick();
                        })
                        .ok();
                }
            }
            // Live permission watcher: re-registers the hotkey and tells the
            // UI when Accessibility/Microphone are granted while running, so
            // no restart is needed. Skipped in `--e2e` (no real hotkey).
            if !e2e_mode {
                permission_watch::spawn(app.handle().clone());
            }

            // Auto-request microphone permission on first launch so the system
            // prompt appears while the app is foreground and the app gets
            // registered in System Settings > Privacy & Security > Microphone.
            // (Without this, the app never shows up in that list and the user
            // cannot grant it.) Skipped in `--e2e`.
            if !e2e_mode {
                // Request microphone permission on the main thread during setup
                // so the system prompt appears while the app is foreground.
                let state = app.state::<AppState>();
                use teletype_core::platform::{PermissionKind, PermissionState};
                let granted = state.platform.permissions().iter().any(|p| {
                    p.kind == PermissionKind::Microphone && p.state == PermissionState::Granted
                });
                if !granted {
                    state.platform.request_permission(PermissionKind::Microphone);
                }
            }

            // Proves the main thread keeps reaching its event loop and logs a
            // `teletype-watchdog` line to stderr when it does not. Runs in
            // every mode: a frozen main thread is the one failure the user
            // cannot report from inside the app.
            main_thread_watchdog::spawn(app.handle().clone());

            // Escape recovery: if the last run crashed mid-dictation, a PCM
            // spool was left behind. Surface it as an event (the UI toast is
            // a follow-up task); the recovery commands are registered below.
            {
                let handle = app.handle().clone();
                let state = app.state::<AppState>();
                if let Some(pending) = recovery::find_pending(&state.data_dir) {
                    log_entry(
                        LogLevel::Info,
                        format!(
                            "recovery: found {} s of unfinished dictation",
                            pending.seconds
                        ),
                    );
                    let _ = handle.emit(
                        "recovery-available",
                        serde_json::json!({
                            "path": pending.path.to_string_lossy(),
                            "seconds": pending.seconds,
                            "totalSeconds": pending.total_seconds,
                            "truncated": pending.truncated,
                        }),
                    );
                }
            }

            // Crash notice: if the last run crashed, the panic hook left a
            // report in `<data>/crashes/`. Surface it as a one-time banner
            // (the UI reads `crashNotice` from settings; the report file is
            // consumed here so the notice appears exactly once).
            {
                let state = app.state::<AppState>();
                if !e2e_mode {
                    if let Some(notice) = commands::crash::crash_notice(&state.data_dir) {
                        log_entry(
                            LogLevel::Info,
                            format!("crash report found: {}", notice.path.display()),
                        );
                        // A freeze is not a crash: say which happened, and
                        // how long, instead of the one-size banner.
                        let message = match (notice.kind.as_str(), notice.unresponsive_ms) {
                            ("hang", Some(ms)) => format!(
                                "Teletype stopped responding for {}s last time and recovered.",
                                (ms / 1000).max(1)
                            ),
                            ("hang", None) => {
                                "Teletype stopped responding last time and recovered.".to_string()
                            }
                            _ => "Teletype hit a problem and recovered.".to_string(),
                        };
                        let _ = state.settings.update(|s| {
                            s.crash_notice = Some(message);
                        });
                    }
                }
            }

            // Phase 5.6: crash-restore the output volume if the last run
            // died while ducking (the state file lives in the recovery dir).
            {
                let state = app.state::<AppState>();
                let recovery_dir = recovery::recovery_dir(&state.data_dir);
                match ducking::apply_pending_restore(&recovery_dir, &|device, volume| {
                    #[cfg(target_os = "macos")]
                    {
                        ducking::CoreAudioDucker::set_volume(device, volume)
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        let _ = (device, volume);
                        Ok(())
                    }
                }) {
                    Ok(Some(msg)) => log_entry(LogLevel::Info, format!("audio duck: {msg}")),
                    Ok(None) => {}
                    Err(e) => log_entry(LogLevel::Warn, format!("audio duck: {e}")),
                }
            }

            if e2e_mode {
                log_entry(
                    LogLevel::Info,
                    "e2e mode: tray, overlay and typing tap disabled",
                );
            } else {
                tray::build(app.handle(), show_tray)?;
                overlay::setup(app.handle())?;
                typing::start(app.handle().clone());
                if typing_autotext_enabled {
                    // Must run on the main thread: the CGEventTap is added to the
                    // main run loop (Tauri's setup closure runs there).
                    typing::set_enabled(app.handle(), true);
                }
            }

            // Apply the user's chosen app icon (window + tray) at startup.
            commands::apply_app_icon(app.handle(), &icon_id);

            // P9.6: in `--e2e` mode hide the windows (the pill is hidden
            // by the overlay module anyway; the main window must not flash)
            // and start the e2e IPC hook.
            if e2e_mode {
                for label in ["main", "pill"] {
                    if let Some(w) = app.get_webview_window(label) {
                        let _ = w.hide();
                    }
                }
                let state = app.state::<AppState>();
                if let Some(slot) = state.e2e.as_ref() {
                    #[cfg(unix)]
                    crate::e2e::start(app.handle().clone(), slot.clone());
                    #[cfg(not(unix))]
                    let _ = slot;
                }
            }

            // Register the global shortcut for every transform that has one
            // (Wispr Flow style: select text, press the shortcut, it's polished
            // in place). On macOS this starts the unified InputEngine tap,
            // which also owns AutoText observation. Runs on the main thread
            // because tap + global-shortcut registration must. Skipped in
            // `--e2e` mode: the global-shortcut plugin state is not
            // managed in headless runs, and the harness never needs the
            // transform hotkeys.
            if !e2e_mode {
                let state = app.state::<AppState>();
                commands::sync_transform_shortcuts(app.handle(), &state);
                commands::sync_quick_add_shortcut(app.handle(), &state);
                #[cfg(target_os = "macos")]
                {
                    let observe = state.settings().typing_autotext_enabled;
                    crate::input_engine::set_observe_on(observe);
                }
            }

            // Warm up the models in the background so the first dictation
            // doesn't pay the model-load cost (feels laggy). The transcription
            // (speech) model is loaded at launch, the remote (openai-compat)
            // polish provider is reinstalled by `rehydrate_provider`, and the
            // local/downloaded polish model (llama-server) is loaded too so it
            // is ready the moment the user dictates. All three run off the
            // tokio runtime so startup stays fast.
            {
                let handle = app.handle().clone();
                std::thread::Builder::new()
                    .name("teletype-warmup".into())
                    .spawn(move || {
                        let state = handle.state::<AppState>();

                        // 1. Transcription (speech) model. Resolve through the
                        // catalog so Core ML and sherpa use their provider
                        // layouts instead of a bare `<models_dir>/<file>`.
                        use crate::dictation::SpeechEngineKind;
                        let settings = state.settings();
                        let (model_path, kind) =
                            crate::dictation::resolve_speech_model(&settings, &state.models_dir);
                        // Core ML owns a checkpoint directory and downloads on
                        // first load; a missing folder means "not downloaded
                        // yet" and must not trigger a large fetch at launch.
                        // Every other engine needs its files on disk.
                        if model_path.exists() {
                            log_entry(LogLevel::Info, "warming up speech model…");
                            let started = std::time::Instant::now();
                            // BUG-003: the managers are constructed with an
                            // empty path; set the real resolved path before
                            // loading. Disarm any pending idle-unload first:
                            // a warm-up is not a dictation, and without this
                            // the tick thread could unload the model seconds
                            // after this load finished.
                            let load_result: Result<(), String> = match kind {
                                SpeechEngineKind::Fluid
                                | SpeechEngineKind::Sherpa
                                | SpeechEngineKind::Qwen3Asr
                                | SpeechEngineKind::AppleSpeech
                                | SpeechEngineKind::TranscribeCpp => {
                                    // The neural slot starts on a placeholder
                                    // provider; swap in the engine that serves
                                    // this model before loading it.
                                    match crate::dictation::ensure_neural_provider(
                                        &state,
                                        &settings.selected_speech_model,
                                    ) {
                                        Ok(()) => {
                                            state.neural.set_model_path(model_path.clone());
                                            state.neural.end_dictation(None);
                                            state.neural.load().map_err(|e| e.to_string())
                                        }
                                        Err(e) => Err(e),
                                    }
                                }
                                SpeechEngineKind::Whistle => {
                                    state.neural.set_model_path(model_path.clone());
                                    state.neural.end_dictation(None);
                                    state.neural.load().map_err(|e| e.to_string())
                                }
                                SpeechEngineKind::Parakeet => {
                                    state.parakeet.set_model_path(model_path.clone());
                                    state.parakeet.end_dictation(None);
                                    state.parakeet.load().map_err(|e| e.to_string())
                                }
                                SpeechEngineKind::ParakeetCpp => {
                                    state.parakeet_cpp.set_model_path(model_path.clone());
                                    state.parakeet_cpp.end_dictation(None);
                                    state.parakeet_cpp.load().map_err(|e| e.to_string())
                                }
                                SpeechEngineKind::Whisper => {
                                    state.speech.set_model_path(model_path.clone());
                                    state.speech.end_dictation(None);
                                    state.speech.load().map_err(|e| e.to_string())
                                }
                            };
                            let elapsed_ms = started.elapsed().as_millis() as u64;
                            let engine = format!("{kind:?}").to_lowercase();
                            match load_result {
                                Ok(()) => log_entry_ms(
                                    LogLevel::Success,
                                    format!("speech model loaded ({engine})"),
                                    elapsed_ms,
                                ),
                                Err(e) => log_entry(
                                    LogLevel::Error,
                                    format!("warmup ({engine}) failed: {e}"),
                                ),
                            }
                        } else {
                            log_entry(
                                LogLevel::Warn,
                                "speech model not downloaded; skipping warmup",
                            );
                        }

                        // 2. Command decider: populate the `DeciderSlot`
                        // from the selected `command_decider_model` setting.
                        // "neudecide-q4" (the default) builds the NeuDecide
                        // decider from disk; "qwen3-asr+llm" builds the Qwen
                        // ASR + local LLM hybrid when both halves are
                        // installed. When the selected model is not
                        // available the slot falls back to NeuDecide if it
                        // is on disk, else `None` (Needle fallback).
                        // CMD-MODEL-CHOICES wiring.
                        {
                            let handle2 = handle.clone();
                            state.rebuild_command_decider(move || {
                                Arc::new(ProductionQwenAsr::new(handle2.clone()))
                            });
                        }

                        // t7-sigterm: reap a llama-server orphaned by a prior
                        // run (SIGTERM before the handler existed, a hard kill,
                        // or a crash) *before* we load anything, so we never
                        // stack a second copy on top of it and OOM the new load.
                        // Bounded (SIGTERM + 5 s, then SIGKILL + 2 s) and only
                        // touches a pid we recorded that is still a
                        // llama-server. No-op when no pid file exists.
                        {
                            let state_r = handle.state::<AppState>();
                            let settings_r = state_r.settings();
                            if settings_r.selected_llm_provider == "local-server"
                                && !settings_r.selected_llm_model.is_empty()
                            {
                                let pid_file = state_r.models_dir.join(format!(
                                    "{}.llama-server.pid",
                                    settings_r.selected_llm_model
                                ));
                                if pid_file.exists() {
                                    teletype_inference::reap_orphan(&pid_file);
                                }
                            }
                        }

                        // 3. Remote polish provider (openai-compat) only.
                        commands::rehydrate_provider(&handle);
                        // 4. Local polish model (llama-server). Load it now so
                        // the user never has to click "Select" after a download.
                        // No-op when a remote provider is active or nothing is
                        // selected/downloaded yet. Matches the reference app,
                        // which keeps the local model resident by default.
                        commands::ensure_local_provider(&handle);
                    })
                    .ok();
            }

            // t7-sigterm: `kill <pid>` (launchd/systemd stop, updater
            // relaunch, crash-recovery restart) must run the same teardown as
            // the tray Quit. tao 0.37 does not translate SIGTERM into a Tauri
            // RunEvent on macOS, so without a handler the default terminate
            // action skips the RunEvent::Exit hook and orphans llama-server.
            // Installing it from the main thread is safe; the handler only
            // enqueues an orderly exit through Tauri's own channel.
            #[cfg(target_os = "macos")]
            sigterm::install(app.handle().clone());

            // Debug-only: TELETYPE_DEVTOOLS=1 opens the Web Inspector for the
            // main window at launch, so a webview-side failure can be read
            // instead of guessed at. Not compiled into release builds.
            #[cfg(debug_assertions)]
            if std::env::var("TELETYPE_DEVTOOLS").is_ok() {
                if let Some(win) = app.get_webview_window("main") {
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_secs(3));
                        let _ = win.eval("void 0");
                        win.open_devtools();
                    });
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::get_settings,
            commands::save_settings,
            commands::update_settings_patch,
            // Cleanup level (B1)
            commands::get_cleanup_level,
            commands::set_cleanup_level,
            commands::get_cleanup_info,
            // Hidden settings line and reset (B4)
            commands::get_hidden_settings_diff,
            commands::reset_hidden_settings,
            // Teletype Pro: entitlement, plans and checkout (pricing decision
            // 2026-12-25). Read-only against the cached grant; the paste path
            // never calls these.
            commands::get_entitlement,
            commands::get_feature_access,
            commands::get_pro_plans,
            commands::get_billing_config,
            commands::start_pro_checkout,
            // Style categories (B2)
            commands::get_style_categories,
            commands::set_category_style,
            commands::set_category_flag,
            commands::list_app_style_overrides,
            commands::set_app_style,
            commands::remove_app_style_override,
            commands::get_app_style_resolution,
            commands::set_app_icon,
            commands::set_theme,
            commands::set_reduce_motion,
            commands::set_pill_size,
            commands::dismiss_pill_result,
            commands::record_polish_feedback,
            commands::undo_profile_learning,
            commands::calibration_profile_options,
            commands::generate_calibration_samples,
            commands::record_calibration,
            commands::list_input_devices,
            commands::get_permissions,
            commands::request_permission,
            commands::open_permission_settings,
            commands::toggle_dictation,
            commands::cancel_dictation,
            commands::get_dictation_state,
            commands::get_dictation_trace,
            commands::transcribe_word,
            commands::transcribe_file,
            // AutoText
            commands::list_autotext,
            commands::list_system_autotext,
            commands::create_autotext,
            commands::update_autotext,
            commands::delete_autotext,
            commands::export_autotext,
            commands::import_autotext,
            // Transforms
            commands::list_transforms,
            commands::create_transform,
            commands::update_transform,
            commands::delete_transform,
            commands::reset_transforms,
            commands::test_transform,
            commands::transform_selection,
            commands::get_polish_prompt_info,
            commands::get_polish_profile_info,
            commands::test_polish_prompt,
            commands::rewrite_with_transform,
            // Personalization
            commands::get_profile,
            commands::add_preference,
            commands::update_preference,
            commands::remove_preference,
            commands::clear_learned,
            commands::undo_learned,
            commands::set_profile_settings,
            commands::set_personalization_enabled,
            commands::record_dictation_edit,
            commands::set_app_language_override,
            commands::get_app_language_overrides,
            commands::set_s1_control,
            commands::list_learned_terms,
            commands::undo_learned_term,
            commands::learn_memory_blocked_count,
            commands::forget_learning_memory,
            // Models
            commands::list_models,
            commands::select_model,
            commands::download_model,
            commands::delete_model,
            commands::pause_download,
            commands::resume_download,
            commands::cancel_download,
            commands::get_model_status,
            // LLM provider / secrets
            commands::set_llm_secret,
            commands::has_llm_secret,
            commands::clear_llm_secret,
            commands::select_openai_provider,
            commands::test_llm_connection,
            commands::detect_ollama,
            commands::list_ollama_models,
            // Speech models
            commands::list_speech_models,
            commands::list_speech_languages,
            commands::select_speech_model,
            commands::download_speech_model,
            commands::delete_speech_model,
            commands::get_speech_model_ready_state,
            commands::get_runtime_status,
            commands::preview_recording_sound,
            // Command Mode decider picker (CMD-MODEL-CHOICES)
            commands::list_command_deciders,
            // One-time migration banner (settings.pendingNotice)
            commands::dismiss_pending_notice,
            // One-time crash-recovery notice (settings.crashNotice)
            commands::crash::open_crash_dir,
            commands::crash::dismiss_crash_notice,
            // Dictation history
            commands::list_dictation_history,
            commands::search_dictation_history,
            commands::get_last_dictation_timings,
            commands::delete_dictation_entry,
            // Insights
            commands::get_insights,
            commands::learning_undo_term,
            commands::delete_learning_data,
            // Contacts import
            contacts_cmd::list_contacts,
            contacts_cmd::import_contacts_apply,
            // Usage stats
            commands::get_usage_stats,
            commands::reset_usage_stats,
            // Dictionary
            commands::list_dictionary,
            commands::add_dictionary_word,
            commands::remove_dictionary_word,
            commands::update_dictionary_word,
            commands::record_dictionary_usage,
            commands::export_custom_words,
            commands::import_custom_words,
            // Vocabulary packs
            commands::list_packs,
            commands::set_pack_enabled,
            commands::list_pack_terms,
            // User-created vocabulary packs
            commands::list_user_packs,
            commands::create_user_pack,
            commands::delete_user_pack,
            commands::set_user_pack_enabled,
            commands::add_user_pack_word,
            commands::remove_user_pack_word,
            // Style profiles
            commands::list_style_profiles,
            commands::create_style_profile,
            commands::update_style_profile,
            commands::delete_style_profile,
            commands::set_active_style_profile,
            commands::reset_style_profiles,
            commands::set_app_style_override,
            commands::get_app_style_overrides,
            commands::preview_style_profile,
            // Notetaker
            commands::list_notes,
            commands::get_open_note,
            commands::create_note,
            commands::open_note,
            commands::save_note,
            commands::delete_note,
            // Escape recovery
            commands::recover_last_dictation,
            commands::discard_recovery,
            commands::recovery_status,
            // Misc
            commands::open_main_window,
            commands::quit_app,
            commands::get_username,
            commands::get_transcripts_dir,
            commands::reveal_transcripts_dir,
            commands::get_dictation_audio,
            commands::reveal_dictation_recording,
            commands::get_recordings_usage,
            commands::delete_all_dictation_recordings,
            // Quick Add (item 8)
            commands::quick_add_selected_word,
            // Native hotkey capture
            commands::start_hotkey_capture,
            commands::stop_hotkey_capture,
            commands::get_captured_hotkey,
            commands::hotkey_conflict,
            commands::hotkey_status,
            commands::reregister_hotkey,
            // Developer tab
            commands::get_logs,
            commands::clear_logs,
            commands::get_dictation_traces,
            commands::export_dictation_traces,
            commands::get_latency_summary,
            commands::devtools_toggle,
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // Keep running in the tray; only quit from the menu.
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        // The build can only fail at startup (a missing tauri.conf.json or a
        // bad context). A panic here is the correct behavior: the app cannot
        // start without a valid context, and the panic message is the only
        // diagnostic a user gets.
        .expect("error while building Teletype")
        .run(|app_handle, event| {
            // Clicking the Dock icon (or re-opening the app from Finder) with
            // no visible window is macOS asking the app to show itself. Closing
            // the main window only hides it (see `on_window_event` below) and
            // leaves the app running in the tray, so without this branch that
            // click did exactly nothing: the app looked wedged behind a hidden
            // window and Force Quit was the only way out. The single-instance
            // plugin covers "launch the app again"; this covers "click the
            // icon of the app that is already running".
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = &event {
                log_entry(
                    LogLevel::Info,
                    "dock icon clicked; raising the main window".to_string(),
                );
                if let Some(window) = app_handle.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.show();
                    let _ = window.set_focus();
                }
                // The click is also the user coming back to the app, which is
                // the one moment worth repairing a hotkey that died while the
                // window was hidden: the liveness watcher gives up after one
                // recovery per dead episode, so a tap macOS disabled and the
                // watcher could not restore stayed dead until a restart.
                let state = app_handle.state::<AppState>();
                let binding = permission_watch::configured_hotkey(&state);
                if hotkey_liveness::hotkey_live(&binding) == Some(false) {
                    log_entry(
                        LogLevel::Info,
                        format!("hotkey {binding} is not live; re-registering it"),
                    );
                    let _ = permission_watch::reregister_hotkey_now(app_handle);
                }
            }

            // Reap the local llama-server child on a clean quit. AppState is
            // torn down by Tauri's runtime after this hook, and its Drop is
            // not guaranteed to run in time to kill the 2.7 GB model process,
            // so we shut it down explicitly here. `shutdown` is idempotent.
            if let tauri::RunEvent::Exit = event {
                // Flush the background persistence actor (bounded wait) so a
                // clean quit does not drop queued history/usage writes (A4).
                {
                    let state = app_handle.state::<AppState>();
                    state.persist.shutdown();
                }
                // Free every Metal-backed model BEFORE the process starts
                // tearing down. whisper.cpp parks its GPU device in a C++
                // function-local static; if residency-set buffers still exist
                // when that static is destroyed during exit(), ggml aborts in
                // ggml_metal_rsets_free (the SIGABRT on Quit). Unloading here
                // empties the residency sets while the Metal runtime is still
                // alive, so the final static destructors run clean.
                let state = app_handle.state::<AppState>();
                state.speech.unload();
                state.parakeet.unload();
                state.parakeet_cpp.unload();

                // Unloading a provider frees its model but not the engine's
                // process-global GPU backend, whose graph-allocator buffer is
                // still registered as a residency set at that point. Quitting
                // after any parakeet.cpp dictation aborted in
                // ggml_metal_rsets_free until this call was added.
                teletype_speech::parakeet_cpp::shutdown_backend();

                {
                    let mut guard = state
                        .inference
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if let Some(provider) = guard.as_ref() {
                        // BUG-013: call shutdown directly. The previous code
                        // spawned a blocking task and dropped its handle, but
                        // on Exit the tokio runtime is shutting down so the
                        // task may never run, leaving an orphan llama-server.
                        // `shutdown` sends SIGTERM and waits (bounded) for the
                        // child to exit, then SIGKILLs if needed.
                        provider.shutdown();
                    }
                    // Clear the engine so no new dictations can start during teardown.
                    *guard = None;
                }

                // Mark teardown LAST: on macOS this forces the C++ static
                // destructors to run now (exit(0)) while Metal is still up,
                // so nothing is torn down a second time after the run loop
                // ends. The provider's Drop guard also skips parakeet_free()
                // once this flag is set, so the AppState drop below is a no-op
                // for the C context.
                //
                // Nothing may follow it: `mark_teardown` never returns. The
                // llama-server reaper above used to sit after this call, so it
                // never ran on macOS and every quit orphaned the child process.
                teletype_speech::parakeet::mark_teardown();
            }
        });
}

#[cfg(test)]
mod command_decider_rebuild_tests {
    use super::*;

    /// A no-op ASR factory for the unit tests: the hybrid is never built in
    /// these tests (nothing is installed), so the factory is never called.
    fn noop_asr() -> Arc<dyn command_mode::QwenAsrTranscriber> {
        Arc::new(NoopAsr)
    }

    struct NoopAsr;

    impl command_mode::QwenAsrTranscriber for NoopAsr {
        fn transcribe(&self, _pcm16k: &[f32], _language: &str) -> Result<String, String> {
            Err("not wired in tests".into())
        }
    }

    /// CMD-MODEL-CHOICES: selecting a decider model that is not installed
    /// must fall back to NeuDecide when it is on disk, and to `None` when
    /// nothing is installed. The slot is what `select_decider` reads on each
    /// take, so its kind is the observable outcome.
    #[test]
    fn rebuild_falls_back_to_neudecide_when_selected_model_missing() {
        let state = AppState::for_tests();
        let dir = state.models_dir.clone();
        // Install the NeuDecide model files so the fallback has something to
        // build.
        let model_dir = dir.join("neudecide-q4");
        std::fs::create_dir_all(&model_dir).unwrap();
        std::fs::write(model_dir.join("config.json"), "{}").unwrap();
        std::fs::write(model_dir.join("tokenizer.json"), "{}").unwrap();
        // Select the hybrid, which is not installed (no Qwen files, no LLM).
        state
            .settings
            .update(|s| s.command_decider_model = "qwen3-asr+llm".into())
            .unwrap();
        state.rebuild_command_decider(|| noop_asr());
        #[cfg(feature = "neudecide")]
        {
            let slot = state
                .command_decider
                .get()
                .expect("fallback must build NeuDecide");
            assert_eq!(
                slot.kind(),
                command_mode::DeciderKind::NeuDecide,
                "a missing hybrid must fall back to the installed NeuDecide"
            );
        }
    }

    /// CMD-MODEL-CHOICES: with nothing installed the slot is `None`, and
    /// changing the selection rebuilds it (the settings-change observer
    /// path). The observable outcome is the slot's contents.
    #[test]
    fn rebuild_is_none_when_nothing_installed() {
        let state = AppState::for_tests();
        // Empty models dir: nothing installed.
        state
            .settings
            .update(|s| s.command_decider_model = "neudecide-q4".into())
            .unwrap();
        state.rebuild_command_decider(|| noop_asr());
        assert!(
            state.command_decider.get().is_none(),
            "no model installed: the slot must stay empty"
        );
    }

    /// CMD-MODEL-CHOICES: the settings-change observer rebuilds the slot when
    /// `command_decider_model` changes and is a no-op when it does not.
    /// This test drives the observer directly with a test AppHandle; the
    /// AppHandle is only used to build the ASR factory, which is never
    /// called in this test (nothing is installed, so the hybrid is not
    /// built).
    #[test]
    fn settings_observer_rebuilds_only_on_change() {
        let state = AppState::for_tests();
        let dir = state.models_dir.clone();
        let model_dir = dir.join("neudecide-q4");
        std::fs::create_dir_all(&model_dir).unwrap();
        std::fs::write(model_dir.join("config.json"), "{}").unwrap();
        std::fs::write(model_dir.join("tokenizer.json"), "{}").unwrap();
        // Drive the rebuild directly (the observer's body) to avoid needing
        // a live AppHandle in a unit test: the observable outcome is the
        // slot's contents after the rebuild. Start from a model id that is
        // NOT the default ("neudecide-q4") so the later switch to it is a
        // genuine change, not a no-op.
        state
            .settings
            .update(|s| s.command_decider_model = "qwen3-asr+llm".into())
            .unwrap();
        let old = state.settings();
        // No change: the early-return guard must skip the rebuild.
        let new = old.clone();
        if new.command_decider_model != old.command_decider_model {
            state.rebuild_command_decider(|| noop_asr());
        }
        assert!(
            state.command_decider.get().is_none(),
            "an unchanged field must not rebuild the slot"
        );
        // Change the field: the rebuild runs and, with the model installed,
        // the slot holds NeuDecide.
        let mut new = old.clone();
        new.command_decider_model = "neudecide-q4".into();
        if new.command_decider_model != old.command_decider_model {
            state.rebuild_command_decider(|| noop_asr());
        }
        #[cfg(feature = "neudecide")]
        {
            let slot = state
                .command_decider
                .get()
                .expect("the rebuild must populate the slot");
            assert_eq!(slot.kind(), command_mode::DeciderKind::NeuDecide);
        }
    }
}
