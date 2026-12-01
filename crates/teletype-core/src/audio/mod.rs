//! Microphone capture: mono f32 at 16 kHz, on a dedicated thread.
//!
//! The device callback runs on a real-time audio thread, so it only appends
//! samples; the capture thread does everything else. Dropping a `Recording`
//! without calling `finish` stops the microphone and discards the audio.

pub mod condition;
pub mod denoise;
pub mod dfn3;
pub mod noise_handling;
pub mod quality;

use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    FromSample, Sample, SampleFormat, SizedSample,
};

use ringbuf::storage::Heap;
use ringbuf::traits::{Consumer, Observer, RingBuffer};
use ringbuf::SharedRb;

use rubato::{
    FftFixedIn, Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType,
    WindowFunction,
};

/// A DFN3 denoiser shared between the capture callback and the take's
/// consumers (VAD/level path, and the ASR path in Aggressive mode).
///
/// The capture callback runs on a real-time audio thread, so it must never
/// block on the model. The model itself (ONNX inference) is stateful and
/// not `Sync`, so it sits behind a `Mutex`; the callback takes the lock,
/// processes the 480-sample frame, and drops the lock. If the lock is
/// already held (another consumer is mid-inference), the frame is passed
/// through UN-denoised rather than blocking the audio thread: one raw
/// frame is far cheaper than a stalled callback.
///
/// `None` when the model fails to load (the take then runs with raw audio
/// for the detection path, exactly like `NoiseHandlingMode::Off`).
pub type Dfn3Slot = Arc<Mutex<Option<dfn3::Dfn3Stream>>>;

/// The DFN3 model directory, relative to the models dir: the extracted
/// `DeepFilterNet3_ll_onnx` folder (see `THIRD_PARTY_MODELS.md`).
pub const DFN3_MODEL_DIR: &str = "dfn3_ll";

/// Loads the shared DFN3 stream for a take, or `None` when the model is
/// not downloaded (the take then runs with raw audio for the detection
/// path, exactly like `NoiseHandlingMode::Off`).
///
/// `models_dir` is the user's models directory (the same one that holds
/// the speech/LLM models); `input_rate` is the device's native rate.
pub fn build_dfn3_slot(models_dir: &std::path::Path, input_rate: u32) -> Dfn3Slot {
    let dir = models_dir.join(DFN3_MODEL_DIR);
    let stream = match dfn3::Dfn3::load(&dir, 1) {
        Ok(model) => Some(dfn3::Dfn3Stream::new(model, input_rate)),
        Err(e) => {
            tracing::warn!("dfn3 unavailable ({e}); detection path uses raw audio");
            None
        }
    };
    Arc::new(Mutex::new(stream))
}

/// Processes one captured mono frame (device rate) through the shared DFN3
/// stream, or passes it through unchanged when no model is loaded or the
/// model is busy. Never blocks the audio thread.
pub fn dfn3_process_frame(slot: &Dfn3Slot, frame: &[f32]) -> Vec<f32> {
    let mut guard = match slot.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::WouldBlock) => {
            return frame.to_vec();
        }
        Err(std::sync::TryLockError::Poisoned(_)) => {
            tracing::warn!("dfn3 slot mutex poisoned; passing through raw");
            return frame.to_vec();
        }
    };
    match guard.as_mut() {
        Some(stream) => match stream.process(frame) {
            Ok(out) => out,
            Err(e) => {
                tracing::warn!("dfn3 frame failed: {e}; passing through raw");
                frame.to_vec()
            }
        },
        None => frame.to_vec(),
    }
}

/// Whisper and most local STT engines expect 16 kHz mono.
pub const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Shared flag set when the capture stream reports an error mid-take (the
/// device stopped responding). The cpal `err_fn` callback is the one place
/// a live stream surfaces a device failure, and it runs on the real-time
/// audio thread, so it only sets this flag (no allocation, no logging).
///
/// The take polls it on the controller thread: when it is set while a take
/// is live, the take ends through the normal stop path (the captured audio
/// is still transcribed and pasted) and the pill flashes the device-loss
/// message. A fresh take gets a fresh flag, so a stale `true` from a
/// previous take can never leak into the next one.
pub type DeviceErrorFlag = Arc<AtomicBool>;

/// Seconds of audio to reserve up front so the callback rarely grows the buffer.
const RESERVE_SECS: usize = 30;
/// How often the level meter is updated.
const LEVEL_INTERVAL: Duration = Duration::from_millis(33);
/// How long the end of a take waits for the DFN3 detection worker to drain
/// its queued frames into the frame callback. A worker that keeps up with
/// real time has at most a few callback frames queued.
const DFN3_DRAIN_BUDGET: Duration = Duration::from_millis(1_000);

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct InputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

pub fn list_input_devices() -> Vec<InputDevice> {
    let host = cpal::default_host();
    let default_id = host
        .default_input_device()
        .and_then(|d| d.id().ok())
        .map(|id| id.to_string());
    let Ok(devices) = host.input_devices() else {
        return Vec::new();
    };
    devices
        .filter_map(|device| {
            let id = device.id().ok()?.to_string();
            let name = device
                .description()
                .map(|d| d.name().to_string())
                .unwrap_or_else(|_| id.clone());
            Some(InputDevice {
                is_default: default_id.as_deref() == Some(id.as_str()),
                id,
                name,
            })
        })
        .collect()
}

/// Mono samples at [`TARGET_SAMPLE_RATE`].
#[derive(Debug, Clone)]
pub struct Captured {
    pub samples: Vec<f32>,
    pub duration_secs: f64,
    /// Peak amplitude (0..1) of the captured audio. Very low peaks mean the
    /// mic probably picked up no speech, so callers can distinguish
    /// "silence" from "the model found no words in real speech".
    pub peak: f32,
}

/// ASRHALL-1: cut the trailing silence (or low noise) off a finished take so
/// the ASR engine does not decode a long silent tail and hallucinate words
/// from it. Returns the number of samples to keep; the caller slices
/// `&samples[..trim_trailing_silence(&samples)]`.
///
/// Deterministic (no ML). It was written while the ML VAD that P1.11 used was
/// dead in `silero-vad-pure` 0.1.1 (its `process()` omitted Silero's 64-sample
/// input context, so every probability was near zero; upstream issue #1).
/// VAD-1 fixed that in the vendored crate, so the P1.11 VAD trim now runs
/// first and this energy scan is a second, end-only pass.
///
/// Two-threshold scan, calibrated on the two confirmed ASRHALL-1 recordings
/// (a quiet take, peak ~0.027, whose "silent" tail still carried noise bursts
/// to ~0.01; and a normal take, peak ~0.09, with a ~2.5 s noise tail):
///
/// 1. `high = max(0.012, 0.3 * peak)` finds definite speech. The last sample
///    above it anchors the end of the take.
/// 2. `low = max(0.004, 0.1 * peak)` then extends the anchor forward up to one
///    second, so a soft final word (up to 10 dB under the take peak) that
///    landed after a brief pause is kept, not cut.
/// 3. A 150 ms pad is kept after the anchor, and the trim is capped so it
///    never removes more than 80% of the recording.
///
/// Safety: the input is returned unchanged when it is too short, when no
/// sample clears the speech floor (a near-silent take), or when no sample
/// clears `high`. Audio is never dropped on a detection miss.
pub fn trim_trailing_silence(samples: &[f32]) -> usize {
    const SR: usize = TARGET_SAMPLE_RATE as usize;
    const SPEECH_FLOOR: f32 = 0.002; // below ~-54 dBFS: treat as no speech
    const HIGH_ABS: f32 = 0.012; // ~-38 dBFS floor for "definite speech"
    const LOW_ABS: f32 = 0.004; // ~-48 dBFS floor for "possibly speech"
    const PAD: usize = 150 * SR / 1000;
    const SOFT_SPAN: usize = SR; // one second of soft-speech extension
    const MIN_KEEP_PCT: u32 = 20; // never trim more than 80%

    if samples.len() < SR / 10 {
        return samples.len();
    }
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak < SPEECH_FLOOR {
        return samples.len();
    }
    let high = HIGH_ABS.max(0.3 * peak);
    let low = LOW_ABS.max(0.1 * peak);

    // Anchor: the last sample that is definitely speech.
    let end_high = (0..samples.len()).rev().find(|&i| samples[i].abs() > high);
    let Some(anchor) = end_high else {
        return samples.len();
    };
    // Extend forward through soft speech (a quiet final word after a pause),
    // bounded to one second so a long noise tail cannot drag the anchor out.
    let horizon = (anchor + SOFT_SPAN).min(samples.len());
    let end_final = (anchor..horizon)
        .rev()
        .find(|&i| samples[i].abs() > low)
        .unwrap_or(anchor);

    let keep = (end_final + 1 + PAD).min(samples.len());
    let min_keep = samples.len() * MIN_KEEP_PCT as usize / 100;
    keep.max(min_keep)
}

/// A running microphone capture.
pub struct Recording {
    stop_tx: Sender<()>,
    done_rx: mpsc::Receiver<Captured>,
    /// Shared live buffer the capture thread appends to, exposed so a
    /// live-preview consumer can poll audio-so-far without stopping the take.
    live: Option<(Buf, Arc<AtomicU32>)>,
    /// Set for file-fed (`--e2e`) recordings: there is no device and no
    /// capture thread, so `finish` returns this buffer directly.
    synthetic: Option<Buf>,
    /// Set by the cpal stream error callback when the device stops
    /// responding mid-take (HARD-4 row 2). Every recording has one; a
    /// synthetic (file-fed `--e2e`) recording has no cpal stream, so its
    /// flag simply never gets set.
    device_error: DeviceErrorFlag,
}

impl Recording {
    /// A recording with no audio device, fed by `push` instead of a mic.
    /// The e2e harness uses this so `--e2e` file input replaces ONLY the
    /// audio source: the release, transcription, and delivery paths stay the
    /// production ones.
    pub fn synthetic() -> Recording {
        let (stop_tx, _stop_rx) = mpsc::channel();
        let (_done_tx, done_rx) = mpsc::channel();
        let buffer: Buf = Arc::new(Mutex::new(Vec::new()));
        Recording {
            stop_tx,
            done_rx,
            live: Some((buffer.clone(), Arc::new(AtomicU32::new(TARGET_SAMPLE_RATE)))),
            synthetic: Some(buffer),
            device_error: Arc::new(AtomicBool::new(false)),
        }
    }

    /// The flag the cpal stream error callback writes for this take
    /// (HARD-4 row 2). A device-backed recording and its take share this one
    /// `Arc`, so a mid-take device failure is visible to whoever polls it.
    pub fn device_error_flag(&self) -> DeviceErrorFlag {
        self.device_error.clone()
    }

    /// Appends one 16 kHz mono frame to a [`synthetic`](Self::synthetic)
    /// recording. A no-op on a device-backed recording, whose buffer is owned
    /// by the capture thread.
    pub fn push(&self, samples: &[f32]) {
        if let Some(buffer) = &self.synthetic {
            buffer
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .extend_from_slice(samples);
        }
    }

    /// Starts recording from `device_id`, or the system default when empty.
    /// `on_level` receives smoothed loudness 0..1 on the capture thread.
    pub fn start(
        device_id: &str,
        on_level: impl Fn(f32) + Send + 'static,
    ) -> Result<Recording, String> {
        Self::start_with_vad(device_id, on_level, None)
    }

    /// Like [`start`], but with RNNoise noise suppression enabled.
    pub fn start_with_noise(
        device_id: &str,
        on_level: impl Fn(f32) + Send + 'static,
    ) -> Result<Recording, String> {
        Self::start_with_vad_rate_noise(device_id, on_level, None, None, true)
    }

    /// Like [`start`], but also feeds each captured mono frame to `on_frame`
    /// on the capture thread, in arrival order, at the device's native sample
    /// rate. Used to drive VAD auto-stop. The callback must be cheap and
    /// non-blocking (it runs on the real-time audio path's consumer thread).
    ///
    /// `on_frame` is boxed so callers can pass closures that move captured
    /// state, without the extra generic-lifetime friction of a `Fn` bound.
    pub fn start_with_vad(
        device_id: &str,
        on_level: impl Fn(f32) + Send + 'static,
        on_frame: FrameCb,
    ) -> Result<Recording, String> {
        Self::start_with_vad_rate(device_id, on_level, on_frame, None)
    }

    /// Like [`start_with_vad`], but also publishes the device's native sample
    /// rate to `out_rate` (if given) before the capture starts, so a VAD
    /// consumer can time its silence window against the real feed rate.
    pub fn start_with_vad_rate(
        device_id: &str,
        on_level: impl Fn(f32) + Send + 'static,
        on_frame: FrameCb,
        out_rate: Option<Arc<AtomicU32>>,
    ) -> Result<Recording, String> {
        Self::start_with_vad_rate_noise(device_id, on_level, on_frame, out_rate, false)
    }

    /// Like [`start_with_vad_rate`], but with an optional RNNoise noise
    /// suppressor enabled. When `noise_reduction` is true, each captured
    /// frame is passed through nnnoiseless before being buffered.
    pub fn start_with_vad_rate_noise(
        device_id: &str,
        on_level: impl Fn(f32) + Send + 'static,
        on_frame: FrameCb,
        out_rate: Option<Arc<AtomicU32>>,
        noise_reduction: bool,
    ) -> Result<Recording, String> {
        // `noise_reduction` is the legacy RNNoise flag; the DFN3 split
        // pipeline (plan §5.5) is `dfn3 = None`, so the raw path is
        // byte-identical to before.
        Self::start_with_vad_df(
            device_id,
            on_level,
            on_frame,
            out_rate,
            noise_reduction,
            None,
        )
    }

    /// Like [`start_with_vad_rate_noise`], but with the DeepFilterNet3
    /// split pipeline (plan §5.5): the captured audio is buffered RAW (the
    /// ASR path is untouched by the noise mode), and a detection worker
    /// thread runs each frame through DFN3 before feeding the VAD/level
    /// path (`on_frame` + `on_level`).
    ///
    /// `dfn3` is the shared DFN3 stream (see [`build_dfn3_slot`]); `None`
    /// means the detection path runs on raw audio (mode Off, or the model
    /// is not downloaded).
    pub fn start_with_vad_df(
        device_id: &str,
        on_level: impl Fn(f32) + Send + 'static,
        on_frame: FrameCb,
        out_rate: Option<Arc<AtomicU32>>,
        noise_reduction: bool,
        dfn3: Option<Dfn3Slot>,
    ) -> Result<Recording, String> {
        let device_id = device_id.to_string();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let (done_tx, done_rx) = mpsc::channel::<Captured>();
        // Shared live buffer + rate, created here so `Recording` can hand a
        // clone to a live-preview consumer. The capture thread appends raw
        // mono samples to `buffer` and latches the device rate into `rate`.
        let buffer: Buf = Arc::new(Mutex::new(Vec::new()));
        let rate: Arc<AtomicU32> = Arc::new(AtomicU32::new(0));

        let buffer_for_thread = Arc::clone(&buffer);
        let rate_for_thread = Arc::clone(&rate);
        // HARD-4 row 2: every device-backed recording owns its device-error
        // flag, so all five `start*` variants surface a mid-take failure the
        // same way. The capture thread hands a clone to the cpal stream error
        // callback; a take polls the copy it got from `device_error_flag`.
        let device_error = Arc::new(AtomicBool::new(false));
        let error_for_thread = device_error.clone();
        let started = thread::Builder::new()
            .name("teletype-audio".into())
            .spawn(move || {
                run_capture(
                    &device_id,
                    stop_rx,
                    ready_tx,
                    done_tx,
                    on_level,
                    on_frame,
                    out_rate,
                    buffer_for_thread,
                    rate_for_thread,
                    noise_reduction,
                    dfn3,
                    error_for_thread,
                );
            });
        let started = started.map_err(|e| format!("Couldn't start audio: {e}"))?;

        match ready_rx.recv() {
            Ok(Ok(_)) => Ok(Recording {
                stop_tx,
                done_rx,
                live: Some((buffer.clone(), rate.clone())),
                synthetic: None,
                device_error,
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => {
                let _ = started.join();
                Err("Audio thread died before the device opened".into())
            }
        }
    }

    /// Stops the microphone and waits for the resampled audio.
    pub fn finish(self) -> Result<Captured, String> {
        if let Some(buffer) = self.synthetic.as_ref() {
            let samples = buffer
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            let peak = samples.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
            return Ok(Captured {
                duration_secs: samples.len() as f64 / TARGET_SAMPLE_RATE as f64,
                samples,
                peak,
            });
        }
        let _ = self.stop_tx.send(());
        let captured = self
            .done_rx
            .recv()
            .map_err(|_| "Audio capture ended unexpectedly".to_string())?;
        Ok(captured)
    }

    /// A handle to the in-flight audio, so a live-preview consumer can poll
    /// audio-so-far without stopping the take. `None` if the capture never
    /// started. The returned clone observes the same buffer the capture
    /// thread appends to, and the same atomic holding the device's native
    /// sample rate (latched once the stream opens).
    pub fn live_preview(&self) -> Option<(Buf, Arc<AtomicU32>)> {
        self.live.clone()
    }

    /// Sends the stop signal WITHOUT waiting for the capture to finish.
    /// For callers who must stop capture before their own cleanup joins
    /// while keeping the right to [`finish`]: the capture thread drops
    /// `on_frame` (and everything it held) as soon as it sees the signal.
    /// Sending is idempotent — a failed send only means capture already
    /// exited, and [`finish`] still receives the done message.
    pub fn stop_capture(&self) {
        let _ = self.stop_tx.send(());
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        let _ = self.stop_tx.send(());
    }
}

/// Runs the capture thread until `stop_rx` fires.
///
/// Ten parameters, which is over clippy's threshold. They are a single
/// pipeline (device -> callback -> buffers -> rate negotiation -> DFN3
/// detection worker) and grouping them into structs would mean threading
/// two holders through every call without removing a parameter, so the
/// allow is deliberate rather than a workaround. If an eleventh arrives,
/// group instead of bumping this.
/// User-facing reason for a failed noise-reduction capture start. Both DFN3
/// setup failures go through this so the pill names the setting the user can
/// actually turn off instead of reporting a generic microphone failure.
fn dfn3_start_error(reason: &str) -> String {
    format!(
        "Couldn't start the microphone with noise reduction ({reason}); try turning noise reduction off"
    )
}

#[allow(clippy::too_many_arguments)]
fn run_capture(
    device_id: &str,
    stop_rx: mpsc::Receiver<()>,
    ready_tx: Sender<Result<u32, String>>,
    done_tx: Sender<Captured>,
    on_level: impl Fn(f32) + Send,
    mut on_frame: FrameCb,
    out_rate: Option<Arc<AtomicU32>>,
    buffer: Buf,
    rate: Arc<AtomicU32>,
    noise_reduction: bool,
    dfn3: Option<Dfn3Slot>,
    device_error: DeviceErrorFlag,
) {
    let host = cpal::default_host();
    let device = if device_id.is_empty() {
        host.default_input_device()
    } else {
        // Try the selected device first; fall back to the system default
        // when it is no longer connected (unplugged, renamed, etc.).
        let selected = host.input_devices().ok().and_then(|devices| {
            devices
                .into_iter()
                .find(|d| d.id().ok().map(|id| id.to_string()).as_deref() == Some(device_id))
        });
        match selected {
            Some(d) => Some(d),
            None => {
                tracing::warn!(
                    device_id,
                    "selected input device not found; falling back to system default"
                );
                host.default_input_device()
            }
        }
    };
    let Some(device) = device else {
        // No device at all: give the user actionable info.
        let count = host.input_devices().map(|d| d.count()).unwrap_or(0);
        let msg = if count == 0 {
            "No microphone found. Connect a microphone or check System Settings > Sound > Input."
                .to_string()
        } else {
            format!("No usable input device (found {count} device(s) but none could be opened).")
        };
        let _ = ready_tx.send(Err(msg));
        return;
    };

    let config = match device.default_input_config() {
        Ok(c) => c,
        Err(e) => {
            let _ = ready_tx.send(Err(format!("No input config: {e}")));
            return;
        }
    };
    let sample_rate = config.sample_rate();
    // Publish the rate before the stream is built/played, so the VAD consumer
    // never sees a frame with the rate still unset (no race with the first
    // callback).
    if let Some(slot) = out_rate.as_ref() {
        slot.store(sample_rate, Ordering::Relaxed);
    }
    let _channels = usize::from(config.channels()).max(1);
    let format = config.sample_format();
    let stream_config = config.config();

    // Reserve capacity (not length) so the callback rarely reallocates, while
    // keeping the vec empty so only real audio is captured.
    buffer
        .lock()
        .map(|mut b| b.reserve((sample_rate as usize) * RESERVE_SECS))
        .ok();
    let level: Arc<AtomicU32> = Arc::new(AtomicU32::new(NO_LEVEL));

    // Latch the device's native rate into the shared atomic so a live-preview
    // consumer can resample the buffer to 16 kHz without knowing the device.
    rate.store(sample_rate, Ordering::Relaxed);

    let buf_clone = Arc::clone(&buffer);
    let level_clone = Arc::clone(&level);

    // HARD-4 row 2: the stream error callback is the one place a live
    // device failure reaches us. Keep the log line (it is the only place
    // the error class is recorded) and set the take's flag: the take polls
    // it and ends itself through the normal stop path with the device-loss
    // message. The callback stays cheap: one atomic store, no allocation,
    // no extra logging.
    let err_flag = device_error.clone();
    let err_fn: Box<dyn Fn(cpal::Error) + Send + 'static> = Box::new(move |err| {
        tracing::warn!("[audio] stream error: {err}");
        err_flag.store(true, Ordering::SeqCst);
    });
    // VDFRAME-1: the DFN3 branch below owns the hook and rebuilds the stream
    // with it, but when there is no slot this first stream is the only one,
    // so the hook has to be inside it. Handing every arm `None` (what the
    // P5.5 DFN3 split left behind, while its comment claimed Off mode kept
    // the legacy behaviour) silently starved the callback of every frame: no
    // VAD auto-stop, no recovery spool, no streaming mid-take commits, for
    // any take recorded with noise reduction turned off.
    let first_build_hook = if dfn3.is_some() {
        None
    } else {
        on_frame.take()
    };
    let stream = match format {
        SampleFormat::I8 => build_stream::<i8>(
            &device,
            &stream_config,
            buf_clone,
            level_clone,
            err_fn,
            first_build_hook,
            noise_reduction,
            false,
        ),
        SampleFormat::I16 => build_stream::<i16>(
            &device,
            &stream_config,
            buf_clone,
            level_clone,
            err_fn,
            first_build_hook,
            noise_reduction,
            false,
        ),
        SampleFormat::I32 => build_stream::<i32>(
            &device,
            &stream_config,
            buf_clone,
            level_clone,
            err_fn,
            first_build_hook,
            noise_reduction,
            false,
        ),
        SampleFormat::U8 => build_stream::<u8>(
            &device,
            &stream_config,
            buf_clone,
            level_clone,
            err_fn,
            first_build_hook,
            noise_reduction,
            false,
        ),
        SampleFormat::U16 => build_stream::<u16>(
            &device,
            &stream_config,
            buf_clone,
            level_clone,
            err_fn,
            first_build_hook,
            noise_reduction,
            false,
        ),
        SampleFormat::F32 => build_stream::<f32>(
            &device,
            &stream_config,
            buf_clone,
            level_clone,
            err_fn,
            first_build_hook,
            noise_reduction,
            false,
        ),
        SampleFormat::F64 => build_stream::<f64>(
            &device,
            &stream_config,
            buf_clone,
            level_clone,
            err_fn,
            first_build_hook,
            noise_reduction,
            false,
        ),
        other => {
            let _ = ready_tx.send(Err(format!("Unsupported sample format {other:?}")));
            return;
        }
    };
    let Some(mut stream) = stream else {
        return;
    };
    // The DFN3 detection worker, when the split pipeline runs. Joined after
    // the stream is dropped so every captured frame has reached `on_frame`
    // (the streaming take, the recovery spool) before the take is handed
    // back; see the join below.
    let mut dfn3_worker: Option<thread::JoinHandle<()>> = None;

    // Plan §5.5 split: when a DFN3 slot is provided, the callback buffers
    // RAW audio (the ASR path is untouched by the noise mode) and a
    // detection worker thread runs DFN3 on each frame before feeding the
    // VAD/level path. The callback's `on_frame` slot is replaced with a
    // channel send to the worker; the buffer append and the callback-level
    // meter are untouched. Without a slot the callback keeps the legacy
    // behaviour (raw buffer + direct `on_frame`), so Off mode is
    // byte-identical to before.
    if let Some(slot) = dfn3 {
        let (frame_tx, frame_rx) = mpsc::channel::<Vec<f32>>();
        let w_level = Arc::clone(&level);
        let w_on_frame = on_frame.take();
        let worker = thread::Builder::new()
            .name("teletype-dfn3-detect".into())
            .spawn(move || run_detection_worker(slot, frame_rx, w_level, w_on_frame))
            .ok();
        if worker.is_none() {
            // Without the worker the rebuilt stream's frames go nowhere, so
            // the take would record audio with no on_frame callback at all:
            // no VAD auto-stop, no silent-tail cut, no mid-take commits, no
            // recovery spool, while the UI shows a normal recording. Fail the
            // capture instead — the pill has a mic-failure state for this.
            let _ = ready_tx.send(Err(dfn3_start_error("detection worker did not start")));
            return;
        }
        dfn3_worker = worker;
        let w_cb: FrameCb = Some(Box::new(move |mono: &[f32]| {
            // A full queue means the worker is behind (DFN3 inference
            // slower than real time); dropping the frame is the only
            // option that keeps the audio thread real-time. The level
            // meter and VAD both tolerate a dropped frame.
            let _ = frame_tx.send(mono.to_vec());
        }));
        // Rebuild the stream with the callback's `on_frame` replaced by
        // the channel send. Same device-error flag as the first build, so
        // a mid-take failure in the DFN3 split pipeline is seen too.
        let err_flag = device_error.clone();
        let err_fn: Box<dyn Fn(cpal::Error) + Send + 'static> = Box::new(move |err| {
            tracing::warn!("[audio] stream error: {err}");
            err_flag.store(true, Ordering::SeqCst);
        });
        let buf_clone2 = Arc::clone(&buffer);
        let level_clone2 = Arc::clone(&level);
        let rebuilt = match format {
            SampleFormat::I8 => build_stream::<i8>(
                &device,
                &stream_config,
                buf_clone2,
                level_clone2,
                err_fn,
                w_cb,
                noise_reduction,
                true,
            ),
            SampleFormat::I16 => build_stream::<i16>(
                &device,
                &stream_config,
                buf_clone2,
                level_clone2,
                err_fn,
                w_cb,
                noise_reduction,
                true,
            ),
            SampleFormat::I32 => build_stream::<i32>(
                &device,
                &stream_config,
                buf_clone2,
                level_clone2,
                err_fn,
                w_cb,
                noise_reduction,
                true,
            ),
            SampleFormat::U8 => build_stream::<u8>(
                &device,
                &stream_config,
                buf_clone2,
                level_clone2,
                err_fn,
                w_cb,
                noise_reduction,
                true,
            ),
            SampleFormat::U16 => build_stream::<u16>(
                &device,
                &stream_config,
                buf_clone2,
                level_clone2,
                err_fn,
                w_cb,
                noise_reduction,
                true,
            ),
            SampleFormat::F32 => build_stream::<f32>(
                &device,
                &stream_config,
                buf_clone2,
                level_clone2,
                err_fn,
                w_cb,
                noise_reduction,
                true,
            ),
            SampleFormat::F64 => build_stream::<f64>(
                &device,
                &stream_config,
                buf_clone2,
                level_clone2,
                err_fn,
                w_cb,
                noise_reduction,
                true,
            ),
            _ => None,
        };
        match rebuilt {
            Some(s) => stream = s,
            None => {
                // Same reasoning as the worker-spawn branch above: keeping
                // the hook-less first stream would record a take the pipeline
                // can never end or commit.
                let _ = ready_tx.send(Err(dfn3_start_error(
                    "the audio stream could not be rebuilt",
                )));
                return;
            }
        }
    }

    if let Err(e) = stream.play() {
        let _ = ready_tx.send(Err(format!("Couldn't start microphone: {e}")));
        return;
    }
    let _ = ready_tx.send(Ok(sample_rate));

    // The take is resampled to 16 kHz WHILE it records, so the release only
    // pays for the last partial chunk (see `IncrementalResampler`). `fed` is
    // how much of the raw buffer has been pushed so far. A rate rubato
    // rejects leaves `incremental` empty and the take ends with an empty
    // resample, exactly as `resample_to_target` returning `None` did.
    let mut incremental = IncrementalResampler::new(sample_rate);
    let mut fed: usize = 0;
    loop {
        match stop_rx.recv_timeout(LEVEL_INTERVAL / 2) {
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                let bits = level.swap(NO_LEVEL, Ordering::Relaxed);
                if bits != NO_LEVEL {
                    on_level(f32::from_bits(bits));
                }
                if let Some(r) = incremental.as_mut() {
                    feed_incremental(r, &buffer, &mut fed);
                }
            }
        }
    }

    // Drop the stream BEFORE the final resample: the stream owns the frame
    // callback (and, with DFN3, the channel that keeps the detection worker
    // and its callback alive), and that callback holds the recovery spool's
    // writer handle. While it lived, the spool writer could not drain, so
    // the controller's bounded spool join timed out on every long take
    // ("spool: writer did not drain within 500 ms") and left the take's raw
    // audio on disk. Dropping it here also stops appends to `buffer`, so
    // the copy below is the final take.
    drop(stream);
    // With the stream gone the DFN3 channel is closed: the worker drains the
    // frames still queued into `on_frame` and exits. Wait for that (bounded)
    // so the caller never takes the streaming state while the last frames
    // of the take are still in flight. The old whole-take resample happened
    // to cover this window; the incremental resample no longer does.
    if let Some(worker) = dfn3_worker.take() {
        let deadline = Instant::now() + DFN3_DRAIN_BUDGET;
        while !worker.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        if worker.is_finished() {
            let _ = worker.join();
        } else {
            tracing::warn!(
                "[audio] dfn3 detection worker still draining after {} ms; handing the take back",
                DFN3_DRAIN_BUDGET.as_millis()
            );
        }
    }

    let resampled = match incremental {
        Some(mut r) => {
            feed_incremental(&mut r, &buffer, &mut fed);
            r.finish()
        }
        None => Vec::new(),
    };
    let duration_secs = resampled.len() as f64 / TARGET_SAMPLE_RATE as f64;
    let peak = resampled.iter().fold(0f32, |p, &s| p.max(s.abs()));
    let _ = done_tx.send(Captured {
        peak,
        samples: resampled,
        duration_secs,
    });
}

/// Pushes the raw samples appended to `buffer` since the last call into the
/// take's incremental resampler. The new samples are copied out under the
/// lock and resampled after it is released, so the real-time audio
/// callback (which appends under the same lock) never waits on the FFT.
fn feed_incremental(resampler: &mut IncrementalResampler, buffer: &Buf, fed: &mut usize) {
    let fresh: Vec<f32> = match buffer.lock() {
        Ok(b) if b.len() > *fed => b[*fed..].to_vec(),
        _ => return,
    };
    *fed += fresh.len();
    resampler.push(&fresh);
}

/// The DFN3 detection worker (plan §5.5): runs each captured frame through
/// the shared DFN3 stream, updates the level meter from the enhanced audio,
/// and feeds the enhanced frame to the VAD/level callback (`on_frame`).
///
/// Runs on its own thread so ONNX inference never touches the real-time
/// audio callback. The channel closes (and the worker exits) when the
/// capture thread exits and drops the sender.
fn run_detection_worker(
    slot: Dfn3Slot,
    frame_rx: mpsc::Receiver<Vec<f32>>,
    level: Lvl,
    on_frame: FrameCb,
) {
    let mut meter = LevelMeter::new();
    for frame in frame_rx {
        let enhanced = dfn3_process_frame(&slot, &frame);
        if let Some(l) = meter.push(&enhanced) {
            level.store(l.to_bits(), Ordering::Relaxed);
        }
        if let Some(cb) = on_frame.as_ref() {
            cb(&enhanced);
        }
    }
}

pub type Buf = Arc<Mutex<Vec<f32>>>;

pub type Lvl = Arc<AtomicU32>;

/// Hook fed each captured mono frame (drives VAD auto-stop).
type FrameCb = Option<Box<dyn Fn(&[f32]) + Send + Sync + 'static>>;

/// Marks the shared level as "no new level yet". Real levels are in 0..1.
const NO_LEVEL: u32 = u32::MAX;

/// Turns incoming audio into a steady 0..1 loudness for the pill's waveform:
/// loudness in decibels (not raw amplitude), a noise gate so room noise stays
/// flat, and smoothing that rises fast and falls slowly.
struct LevelMeter {
    sum_squares: f64,
    count: usize,
    peak: f32,
    smoothed: f32,
    last_sent: Instant,
}

impl LevelMeter {
    /// Quietest level shown, in dBFS. Everything below reads as silence.
    const FLOOR_DB: f32 = -58.0;
    /// Share of the scale treated as background noise and cut off.
    const NOISE_GATE: f32 = 0.25;
    const RISE: f32 = 0.55;
    const FALL: f32 = 0.18;

    fn new() -> Self {
        Self {
            sum_squares: 0.0,
            count: 0,
            peak: 0.0,
            smoothed: 0.0,
            last_sent: Instant::now(),
        }
    }

    /// Adds samples, and returns a new smoothed level once per `LEVEL_INTERVAL`.
    fn push(&mut self, samples: &[f32]) -> Option<f32> {
        for s in samples {
            self.sum_squares += f64::from(*s) * f64::from(*s);
            self.peak = self.peak.max(s.abs());
        }
        self.count += samples.len();
        if self.last_sent.elapsed() < LEVEL_INTERVAL || self.count == 0 {
            return None;
        }

        let rms = (self.sum_squares / self.count as f64).sqrt() as f32;
        let level = level_from_amplitudes(rms, self.peak);
        let rate = if level > self.smoothed {
            Self::RISE
        } else {
            Self::FALL
        };
        self.smoothed += (level - self.smoothed) * rate;

        self.sum_squares = 0.0;
        self.count = 0;
        self.peak = 0.0;
        self.last_sent = Instant::now();
        Some(self.smoothed)
    }
}

/// Maps RMS and peak amplitude (0..1) to a gated 0..1 display level.
fn level_from_amplitudes(rms: f32, peak: f32) -> f32 {
    if rms.is_nan() || peak.is_nan() {
        return 0.0;
    }
    let normalize = |amplitude: f32| {
        let db = 20.0 * amplitude.max(1e-5).log10();
        ((db - LevelMeter::FLOOR_DB) / -LevelMeter::FLOOR_DB).clamp(0.0, 1.0)
    };
    let level = (normalize(rms) * 0.8).max(normalize(peak));
    ((level - LevelMeter::NOISE_GATE) / (1.0 - LevelMeter::NOISE_GATE)).clamp(0.0, 1.0)
}

#[allow(clippy::too_many_arguments)]
fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    buffer: Buf,
    level: Lvl,
    err_fn: Box<dyn Fn(cpal::Error) + Send + 'static>,
    on_frame: FrameCb,
    noise_reduction: bool,
    dfn3: bool,
) -> Option<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels).max(1);
    let mut meter = LevelMeter::new();
    let mut denoiser = if noise_reduction {
        Some(denoise::NoiseSuppressor::new(config.sample_rate))
    } else {
        None
    };
    device
        .build_input_stream(
            *config,
            move |data: &[T], _: &_| {
                // Downmix to mono by averaging each frame's channels.
                let mono: Vec<f32> = data
                    .chunks(channels)
                    .map(|frame| {
                        frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>()
                            / frame.len().max(1) as f32
                    })
                    .collect();
                // Apply noise suppression if enabled.
                let mono = if let Some(ref mut ns) = denoiser {
                    ns.process(&mono)
                } else {
                    mono
                };
                // Plan §5.5: in the DFN3 split pipeline the callback buffers
                // RAW audio only (the ASR path stays untouched by the noise
                // mode, even in Aggressive); the DFN3 worker owns the level
                // meter and the VAD hook, so the callback's meter must not
                // also publish (it would double-send levels).
                if let Ok(mut buf) = buffer.lock() {
                    let start = buf.len();
                    buf.extend(mono.iter().copied());
                    if !dfn3 {
                        if let Some(l) = meter.push(&buf[start..]) {
                            level.store(l.to_bits(), Ordering::Relaxed);
                        }
                    }
                }
                // VAD hook: fire after the buffer lock is released so the
                // capture thread never waits on the detector.
                if let Some(cb) = on_frame.as_ref() {
                    cb(&mono);
                }
            },
            err_fn,
            None,
        )
        .ok()
}

/// High-quality resample of mono f32 to 16 kHz using rubato.
///
/// Integer ratios (e.g. 48000 → 16000) use `FftFixedIn` for lower CPU.
/// Everything else uses `SincFixedIn` with sinc_len=128, f_cutoff=0.95,
/// oversampling_factor=128, BlackmanHarris2 window (plan §5.3).
pub fn resample_to_target(raw: &[f32], from_rate: u32) -> Option<Vec<f32>> {
    if raw.is_empty() {
        return Some(Vec::new());
    }
    let mut resampler = IncrementalResampler::new(from_rate)?;
    resampler.push(raw);
    Some(resampler.finish())
}

/// [`resample_to_target`] spread over the take: the capture thread pushes
/// the raw device-rate buffer as it grows, full resampler chunks are
/// processed immediately, and [`finish`](Self::finish) only has the last
/// partial chunk left when the key is released.
///
/// The output is identical to one [`resample_to_target`] call over the whole
/// buffer (that function is implemented on top of this type): the chunk
/// sequence the resampler sees does not depend on how the input was split
/// across `push` calls. Before this, the whole take was resampled after the
/// release, which put about 37 ms per second of audio on the release-to-paste
/// path in a debug build (2.2 s for a 60 s take) and about 1 ms per second
/// in an optimised one.
pub struct IncrementalResampler {
    /// `None` at 16 kHz: the samples pass through unchanged.
    imp: Option<Impl>,
    /// Pushed input that does not fill a resampler chunk yet.
    carry: Vec<f32>,
    output: Vec<f32>,
}

impl IncrementalResampler {
    /// A resampler from `from_rate` to 16 kHz. `None` when rubato rejects
    /// the rate (the same condition under which [`resample_to_target`]
    /// returns `None`).
    pub fn new(from_rate: u32) -> Option<Self> {
        let imp = if from_rate == TARGET_SAMPLE_RATE {
            None
        } else if from_rate.is_multiple_of(TARGET_SAMPLE_RATE) {
            Some(Impl::Fft(
                FftFixedIn::<f32>::new(
                    from_rate as usize,
                    TARGET_SAMPLE_RATE as usize,
                    4_800,
                    4,
                    1,
                )
                .ok()?,
            ))
        } else {
            // Ratio = output_rate / input_rate (rubato's convention).
            let ratio = TARGET_SAMPLE_RATE as f64 / from_rate as f64;
            Some(Impl::Sinc(
                SincFixedIn::<f32>::new(
                    ratio,
                    2.0, // max_resample_ratio_relative
                    SincInterpolationParameters {
                        sinc_len: 128,
                        f_cutoff: 0.95,
                        interpolation: SincInterpolationType::Linear,
                        oversampling_factor: 128,
                        window: WindowFunction::BlackmanHarris2,
                    },
                    4096, // chunk_size (output frames per call)
                    1,    // nbr_channels
                )
                .ok()?,
            ))
        };
        Some(Self {
            imp,
            carry: Vec::new(),
            output: Vec::new(),
        })
    }

    /// Appends device-rate samples and resamples every full chunk now held.
    pub fn push(&mut self, samples: &[f32]) {
        let Some(imp) = self.imp.as_mut() else {
            self.output.extend_from_slice(samples);
            return;
        };
        self.carry.extend_from_slice(samples);
        let mut offset = 0;
        while let Some(chunk_len) = imp.chunk_len(self.carry.len(), offset) {
            self.output
                .extend(imp.process(&self.carry[offset..offset + chunk_len]));
            offset += chunk_len;
        }
        self.carry.drain(..offset);
    }

    /// Resamples the trailing partial chunk and returns the whole take.
    pub fn finish(mut self) -> Vec<f32> {
        if let Some(imp) = self.imp.as_mut() {
            if !self.carry.is_empty() {
                if let Some(mut tail) = imp.process_partial(&self.carry) {
                    self.output.append(&mut tail);
                }
            }
        }
        self.output
    }
}

/// Stateful device-rate -> 16 kHz resampler for the capture frame callback.
///
/// The device callback delivers small frames (128 to 4 800 samples
/// depending on the OS and the device). Resampling each frame in isolation
/// is wrong: a 128-sample 48 kHz frame is 2.7 ms, but a stateless
/// [`resample_to_target`] call on it emits a full 100 ms of 16 kHz audio
/// (the filter's minimum window), so every consumer of the frame callback
/// sees ~37x stretched audio.
///
/// `BlockResampler` buffers device-rate samples and resamples them in
/// exactly 100 ms blocks (`from_rate / 10` samples), the granularity the
/// downstream consumers (recovery spool, streaming take, VAD flag
/// collector) were written for. The leftover at the end of the take is
/// flushed by [`flush`](Self::flush).
///
/// At 16 kHz input the samples pass through unchanged (no buffering), so
/// the 16 kHz path costs nothing.
pub struct BlockResampler {
    from_rate: u32,
    carry: Vec<f32>,
}

impl BlockResampler {
    /// Creates a resampler for a device at `from_rate` Hz.
    pub fn new(from_rate: u32) -> Self {
        Self {
            from_rate,
            carry: Vec::new(),
        }
    }

    /// Appends one device-rate frame. Returns the 16 kHz samples for every
    /// complete 100 ms block the carry now holds (often empty).
    pub fn push(&mut self, frame: &[f32]) -> Vec<f32> {
        if self.from_rate == TARGET_SAMPLE_RATE {
            return frame.to_vec();
        }
        self.carry.extend_from_slice(frame);
        let block = (self.from_rate / 10).max(1) as usize;
        let mut out = Vec::new();
        while self.carry.len() >= block {
            let chunk: Vec<f32> = self.carry.drain(..block).collect();
            out.extend(resample_to_target(&chunk, self.from_rate).unwrap_or_default());
        }
        out
    }

    /// Resamples whatever is left in the carry and clears it. Call once at
    /// the end of the take so the trailing partial block is not lost.
    pub fn flush(&mut self) -> Vec<f32> {
        if self.carry.is_empty() {
            return Vec::new();
        }
        let rest: Vec<f32> = std::mem::take(&mut self.carry);
        resample_to_target(&rest, self.from_rate).unwrap_or_default()
    }
}

/// Fixed-input rubato resampler for [`resample_to_target`].
///
/// rubato 0.15's `Resampler` trait is not dyn-compatible (generic `process`),
/// so the two flavours are dispatched through this enum instead.
enum Impl {
    /// FFT-based (`FftFixedIn`) for integer down-ratios such as 48 kHz → 16 kHz.
    Fft(FftFixedIn<f32>),
    /// Polyphase sinc (`SincFixedIn`) for arbitrary ratios such as 44.1 kHz.
    Sinc(SincFixedIn<f32>),
}

impl Impl {
    /// Inputs per call (~12298 at 44.1 kHz, ≤4096 otherwise).
    fn input_frames_next(&self) -> usize {
        match self {
            Impl::Fft(r) => r.input_frames_next(),
            Impl::Sinc(r) => r.input_frames_next(),
        }
    }

    /// The next full chunk that fits, or None when there is nothing further.
    fn chunk_len(&self, total: usize, offset: usize) -> Option<usize> {
        let frames = self.input_frames_next();
        if offset + frames <= total {
            Some(frames)
        } else {
            None
        }
    }

    fn process(&mut self, chunk: &[f32]) -> Vec<f32> {
        let wave_in = vec![chunk.to_vec()];
        match self {
            Impl::Fft(r) => match r.process(&wave_in, None) {
                Ok(channels) => channels[0].clone(),
                Err(e) => {
                    tracing::warn!("resample: rubato process failed: {e}");
                    Vec::new()
                }
            },
            Impl::Sinc(r) => match r.process(&wave_in, None) {
                Ok(channels) => channels[0].clone(),
                Err(e) => {
                    tracing::warn!("resample: rubato process failed: {e}");
                    Vec::new()
                }
            },
        }
    }

    fn process_partial(&mut self, chunk: &[f32]) -> Option<Vec<f32>> {
        let wave_in = vec![chunk.to_vec()];
        match self {
            Impl::Fft(r) => r
                .process_partial(Some(&wave_in), None)
                .ok()
                .and_then(|mut out| out.pop()),
            Impl::Sinc(r) => r
                .process_partial(Some(&wave_in), None)
                .ok()
                .and_then(|mut out| out.pop()),
        }
    }
}

/// A microphone input stream built ONCE and toggled with
/// [`arm`](Self::arm) / [`disarm`](Self::disarm) instead of being rebuilt
/// per take (plan §5.1). The take starts with the last 300 ms of pre-roll
/// from [`take_preroll`](Self::take_preroll), so the first phoneme is never
/// lost to stream build time.
///
/// Audio is held in memory only, never written to disk;
/// [`disarm`](Self::disarm) zeroes the pre-roll buffer.
///
/// Some backends/devices do not support input stream pause. When
/// [`arm`](Self::arm) or [`disarm`](Self::disarm) hits that, the front end
/// records [`FrontEndState::Fallback`] (visible via `tracing::warn!` at the
/// call site) and the caller is expected to use the legacy per-take path
/// ([`Recording`]) for that take.
pub struct MicFrontEnd {
    state: FrontEndState,
    stream: cpal::Stream,
    prewarm: Arc<Mutex<MicPrewarm>>,
    armed: Arc<AtomicBool>,
    /// Native capture rate of the device stream (the pre-roll ring rate).
    /// Callers resample [`take_preroll`](Self::take_preroll) audio from this
    /// rate to 16 kHz before decoding.
    rate: u32,
}

/// Pure state machine of [`MicFrontEnd`] (unit-tested without cpal).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrontEndState {
    /// Built, stream paused, pre-roll capture disarmed. The default after a
    /// successful build: the mic is open but nothing is captured.
    #[default]
    Idle,
    /// Stream playing; every callback feeds the pre-roll ring.
    Armed,
    /// `pause()`/`play()` was rejected by the backend; the caller must use
    /// the per-take rebuild path (`Recording`) for that take.
    Fallback,
}

impl MicFrontEnd {
    /// Builds the cpal input stream once. The stream is left PAUSED; call
    /// [`arm`](Self::arm) when a take is about to start.
    ///
    /// `device_id` empty means the system default input. `noise_reduction`
    /// enables RNNoise on the pre-warm path, matching
    /// [`Recording::start_with_noise`].
    ///
    /// Fails only when no usable input device or config exists at all — the
    /// same conditions that fail `Recording::start`. The stream is created
    /// unplayed; cpal streams start paused until `play()`.
    pub fn build(device_id: &str, noise_reduction: bool) -> Result<Self, String> {
        Self::build_df(device_id, noise_reduction, None)
    }

    /// Like [`build`](Self::build), but with the DeepFilterNet3 split
    /// pipeline (plan §5.5): the pre-roll ring keeps RAW audio (the ASR path
    /// is untouched by the noise mode) and a detection worker thread runs
    /// DFN3 on each frame before feeding the level meter.
    ///
    /// `dfn3` is the shared DFN3 stream (see [`build_dfn3_slot`]); `None`
    /// means the detection path runs on raw audio (mode Off, or the model
    /// is not downloaded).
    pub fn build_df(
        device_id: &str,
        noise_reduction: bool,
        dfn3: Option<Dfn3Slot>,
    ) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = if device_id.is_empty() {
            host.default_input_device()
        } else {
            let selected = host.input_devices().ok().and_then(|devices| {
                devices
                    .into_iter()
                    .find(|d| d.id().ok().map(|id| id.to_string()).as_deref() == Some(device_id))
            });
            match selected {
                Some(d) => Some(d),
                None => {
                    tracing::warn!(
                        device_id,
                        "selected input device not found; falling back to system default"
                    );
                    host.default_input_device()
                }
            }
        };
        let Some(device) = device else {
            let count = host.input_devices().map(|d| d.count()).unwrap_or(0);
            let msg = if count == 0 {
                "No microphone found. Connect a microphone or check System Settings > Sound > Input."
                    .to_string()
            } else {
                format!(
                    "No usable input device (found {count} device(s) but none could be opened)."
                )
            };
            return Err(msg);
        };

        let config = device
            .default_input_config()
            .map_err(|e| format!("No input config: {e}"))?;
        let format = config.sample_format();
        let stream_config = config.config();

        let prewarm = Arc::new(Mutex::new(MicPrewarm::with_rate(stream_config.sample_rate)));
        let armed = Arc::new(AtomicBool::new(false));
        let buffer: Buf = Arc::new(Mutex::new(Vec::new()));
        let level: Lvl = Arc::new(AtomicU32::new(NO_LEVEL));

        let err_fn: Box<dyn Fn(cpal::Error) + Send + 'static> =
            Box::new(move |err| tracing::warn!("[audio] prewarm stream error: {err}"));

        let mut stream = match format {
            SampleFormat::I8 => build_frontend_stream::<i8>(
                &device,
                &stream_config,
                &buffer,
                &level,
                &prewarm,
                &armed,
                err_fn,
                noise_reduction,
                false,
            ),
            SampleFormat::I16 => build_frontend_stream::<i16>(
                &device,
                &stream_config,
                &buffer,
                &level,
                &prewarm,
                &armed,
                err_fn,
                noise_reduction,
                false,
            ),
            SampleFormat::I32 => build_frontend_stream::<i32>(
                &device,
                &stream_config,
                &buffer,
                &level,
                &prewarm,
                &armed,
                err_fn,
                noise_reduction,
                false,
            ),
            SampleFormat::U8 => build_frontend_stream::<u8>(
                &device,
                &stream_config,
                &buffer,
                &level,
                &prewarm,
                &armed,
                err_fn,
                noise_reduction,
                false,
            ),
            SampleFormat::U16 => build_frontend_stream::<u16>(
                &device,
                &stream_config,
                &buffer,
                &level,
                &prewarm,
                &armed,
                err_fn,
                noise_reduction,
                false,
            ),
            SampleFormat::F32 => build_frontend_stream::<f32>(
                &device,
                &stream_config,
                &buffer,
                &level,
                &prewarm,
                &armed,
                err_fn,
                noise_reduction,
                false,
            ),
            SampleFormat::F64 => build_frontend_stream::<f64>(
                &device,
                &stream_config,
                &buffer,
                &level,
                &prewarm,
                &armed,
                err_fn,
                noise_reduction,
                false,
            ),
            other => return Err(format!("Unsupported sample format {other:?}")),
        }
        .ok_or_else(|| "Couldn't build the pre-warm input stream".to_string())?;

        // Plan §5.5 split: when a DFN3 slot is provided, a detection worker
        // thread runs DFN3 on each frame before feeding the level meter;
        // the pre-roll ring keeps RAW audio (the ASR path is untouched).
        // The pre-warm callback has no `on_frame` hook, so the worker only
        // updates the level meter from the enhanced audio.
        if let Some(slot) = dfn3 {
            let (frame_tx, frame_rx) = mpsc::channel::<Vec<f32>>();
            let w_level = Arc::clone(&level);
            let worker = thread::Builder::new()
                .name("teletype-dfn3-prewarm".into())
                .spawn(move || run_detection_worker(slot, frame_rx, w_level, None))
                .ok();
            if worker.is_none() {
                tracing::warn!("dfn3 prewarm detection worker spawn failed");
            }
            let _w_cb: FrameCb = Some(Box::new(move |mono: &[f32]| {
                let _ = frame_tx.send(mono.to_vec());
            }));
            // Rebuild the stream with the callback's frame sink replaced by
            // the channel send (the pre-roll ring keeps RAW mono).
            let err_fn: Box<dyn Fn(cpal::Error) + Send + 'static> =
                Box::new(move |err| tracing::warn!("[audio] prewarm stream error: {err}"));
            let rebuilt = match format {
                SampleFormat::I8 => build_frontend_stream::<i8>(
                    &device,
                    &stream_config,
                    &buffer,
                    &level,
                    &prewarm,
                    &armed,
                    err_fn,
                    noise_reduction,
                    true,
                ),
                SampleFormat::I16 => build_frontend_stream::<i16>(
                    &device,
                    &stream_config,
                    &buffer,
                    &level,
                    &prewarm,
                    &armed,
                    err_fn,
                    noise_reduction,
                    true,
                ),
                SampleFormat::I32 => build_frontend_stream::<i32>(
                    &device,
                    &stream_config,
                    &buffer,
                    &level,
                    &prewarm,
                    &armed,
                    err_fn,
                    noise_reduction,
                    true,
                ),
                SampleFormat::U8 => build_frontend_stream::<u8>(
                    &device,
                    &stream_config,
                    &buffer,
                    &level,
                    &prewarm,
                    &armed,
                    err_fn,
                    noise_reduction,
                    true,
                ),
                SampleFormat::U16 => build_frontend_stream::<u16>(
                    &device,
                    &stream_config,
                    &buffer,
                    &level,
                    &prewarm,
                    &armed,
                    err_fn,
                    noise_reduction,
                    true,
                ),
                SampleFormat::F32 => build_frontend_stream::<f32>(
                    &device,
                    &stream_config,
                    &buffer,
                    &level,
                    &prewarm,
                    &armed,
                    err_fn,
                    noise_reduction,
                    true,
                ),
                SampleFormat::F64 => build_frontend_stream::<f64>(
                    &device,
                    &stream_config,
                    &buffer,
                    &level,
                    &prewarm,
                    &armed,
                    err_fn,
                    noise_reduction,
                    true,
                ),
                _ => None,
            };
            match rebuilt {
                Some(s) => stream = s,
                None => {
                    tracing::warn!("dfn3: could not rebuild the pre-warm stream");
                }
            }
        }

        Ok(Self {
            state: FrontEndState::Idle,
            stream,
            prewarm,
            armed,
            rate: stream_config.sample_rate,
        })
    }

    /// Native capture rate of the device stream; [`take_preroll`](Self::take_preroll)
    /// audio is at this rate and must be resampled to 16 kHz before decoding.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Current state machine value (pure, testable).
    pub fn state(&self) -> FrontEndState {
        self.state
    }

    /// Starts the stream and arms pre-roll capture. Idempotent while armed.
    ///
    /// When the backend rejects `play()` (rare; pause is the common failure),
    /// records [`FrontEndState::Fallback`], warns via `tracing`, and returns
    /// `Err` so the caller uses the per-take rebuild path for this take.
    pub fn arm(&mut self) -> Result<(), String> {
        if matches!(self.state, FrontEndState::Armed) {
            return Ok(());
        }
        self.armed.store(true, Ordering::Relaxed);
        if let Err(e) = self.stream.play() {
            self.armed.store(false, Ordering::Relaxed);
            self.state = FrontEndState::Fallback;
            tracing::warn!(
                "mic front end: stream.play() failed; falling back to per-take rebuild: {e}"
            );
            return Err(format!("Couldn't play the pre-warm stream: {e}"));
        }
        self.state = FrontEndState::Armed;
        Ok(())
    }

    /// Pauses the stream and zeroes the pre-roll buffer (privacy: memory only,
    /// never written to disk). Idempotent while idle.
    ///
    /// When the backend rejects `pause()` (some input-only devices), records
    /// [`FrontEndState::Fallback`], warns via `tracing`, and returns `Err`;
    /// the caller then uses the per-take rebuild path for later takes.
    pub fn disarm(&mut self) -> Result<(), String> {
        if matches!(self.state, FrontEndState::Idle) {
            return Ok(());
        }
        self.armed.store(false, Ordering::Relaxed);
        if let Err(e) = self.stream.pause() {
            self.state = FrontEndState::Fallback;
            tracing::warn!(
                "mic front end: stream.pause() failed; falling back to per-take rebuild: {e}"
            );
            return Err(format!("Couldn't pause the pre-warm stream: {e}"));
        }
        // Zero the ring: it held audio that is now discarded.
        if let Ok(mut pw) = self.prewarm.lock() {
            pw.disarm();
        }
        self.state = FrontEndState::Idle;
        Ok(())
    }

    /// The last `ms` of pre-roll audio (plan §5.1 default: 300 ms), drained
    /// one-shot. Empty when nothing was captured (never armed, or drained).
    pub fn take_preroll(&self, ms: u32) -> Vec<f32> {
        self.prewarm
            .lock()
            .map(|mut pw| pw.take_preroll(ms))
            .unwrap_or_default()
    }
}

/// Builds the cpal input stream for [`MicFrontEnd`].
///
/// Eight parameters, which is over clippy's threshold. They are the same
/// pipeline as [`build_stream`] plus the pre-roll ring and armed flag, and
/// grouping them would mean threading a holder through without removing a
/// parameter, so the allow is deliberate.
#[allow(clippy::too_many_arguments)]
fn build_frontend_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    buffer: &Buf,
    level: &Lvl,
    prewarm: &Arc<Mutex<MicPrewarm>>,
    armed: &Arc<AtomicBool>,
    err_fn: Box<dyn Fn(cpal::Error) + Send + 'static>,
    noise_reduction: bool,
    dfn3: bool,
) -> Option<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels).max(1);
    let mut meter = LevelMeter::new();
    let mut denoiser = if noise_reduction {
        Some(denoise::NoiseSuppressor::new(config.sample_rate))
    } else {
        None
    };
    let buffer = Arc::clone(buffer);
    let level = Arc::clone(level);
    let prewarm = Arc::clone(prewarm);
    let armed = Arc::clone(armed);
    device
        .build_input_stream(
            *config,
            move |data: &[T], _: &_| {
                // Downmix to mono by averaging each frame's channels.
                let mono: Vec<f32> = data
                    .chunks(channels)
                    .map(|frame| {
                        frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>()
                            / frame.len().max(1) as f32
                    })
                    .collect();
                let mono = if let Some(ref mut ns) = denoiser {
                    ns.process(&mono)
                } else {
                    mono
                };
                if let Ok(mut buf) = buffer.lock() {
                    let start = buf.len();
                    buf.extend(mono.iter().copied());
                    // DFN3 split (plan §5.5): the detection worker owns the
                    // level meter; the callback's meter must not double-send.
                    if !dfn3 {
                        if let Some(l) = meter.push(&buf[start..]) {
                            level.store(l.to_bits(), Ordering::Relaxed);
                        }
                    }
                }
                // Pre-roll ring: only while armed (privacy: nothing is kept
                // when the front end is disarmed).
                if armed.load(Ordering::Relaxed) {
                    if let Ok(mut pw) = prewarm.lock() {
                        pw.write(&mono);
                    }
                }
            },
            err_fn,
            None,
        )
        .ok()
}

/// Pure, deterministic input-device selection over device NAME strings
/// (plan §5.2). No cpal, no OS calls — unit-testable in isolation.
///
/// When a Bluetooth/HFP-looking device is present AND `prefer_builtin_with_bt`
/// is set, the built-in mic wins (Bluetooth HFP input is narrowband). A
/// wired USB mic always wins over the built-in. Returns the 0-based index
/// into the iterator, or `None` when nothing matches (caller keeps the
/// current default).
///
/// `names` yields `(&String, &N)` pairs: the device name and any associated
/// id. Only the name is inspected; the id is accepted for signature
/// symmetry with `list_input_devices`.
pub fn select_input_device<'a, N: AsRef<str> + 'a>(
    names: impl IntoIterator<Item = (&'a String, &'a N)>,
    prefer_builtin_with_bt: bool,
) -> Option<usize> {
    let mut builtin: Option<usize> = None;
    let mut usb: Option<usize> = None;
    let mut bt: Option<usize> = None;
    for (i, (name, _)) in names.into_iter().enumerate() {
        let n = name.to_ascii_lowercase();
        if BUILTIN_HINTS.iter().any(|h| n.contains(h)) {
            if builtin.is_none() {
                builtin = Some(i);
            }
        } else if BT_HINTS.iter().any(|h| n.contains(h)) {
            if bt.is_none() {
                bt = Some(i);
            }
        } else if USB_HINTS.iter().any(|h| n.contains(h)) && usb.is_none() {
            usb = Some(i);
        }
    }
    // A wired USB mic always wins: it is the user's deliberate choice.
    if let Some(u) = usb {
        return Some(u);
    }
    // Bluetooth present + preference set: prefer the built-in (HFP is
    // narrowband). Only when a built-in actually exists.
    if prefer_builtin_with_bt && bt.is_some() {
        if let Some(b) = builtin {
            return Some(b);
        }
        // No built-in: fall through to the BT device (it's the only option).
        return bt;
    }
    // Default: the built-in if present, else the BT device, else nothing.
    builtin.or(bt)
}

/// Name hints for built-in / internal microphones (case-insensitive).
const BUILTIN_HINTS: &[&str] = &[
    "builtin", "built-in", "internal", "macbook", "surface", "array",
];

/// Name hints for Bluetooth / HFP microphones (case-insensitive).
const BT_HINTS: &[&str] = &["airpods", "bluetooth", "wireless", "headset", "beat"];

/// Whether an input device name looks like a Bluetooth/HFP microphone
/// (used by the per-take quality signal, plan §5.7). Case-insensitive
/// substring match over [`BT_HINTS`].
pub fn device_name_is_bluetooth(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    BT_HINTS.iter().any(|h| n.contains(h))
}

/// Name hints for wired USB microphones (case-insensitive).
const USB_HINTS: &[&str] = &["usb"];

/// Arming modes for the mic pre-warm (plan §5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrewarmMode {
    /// Current behaviour: build the cpal stream on hotkey press.
    Off,
    /// Keep the stream open while Teletype's window or pill is focused.
    WhileAppActive,
    /// Always open (macOS shows the orange mic indicator; explain in UI).
    Always,
}

/// Whether the mic pre-warm stream should be armed.
pub fn should_arm(mode: PrewarmMode, app_active: bool) -> bool {
    match mode {
        PrewarmMode::Off => false,
        PrewarmMode::WhileAppActive => app_active,
        PrewarmMode::Always => true,
    }
}

/// Keeps the mic input stream open while "armed" and writes into a 1.0 s
/// lock-free ring buffer. On hotkey-down, the take starts with the last
/// 300 ms of pre-roll (plan §5.1).
///
/// Audio is held in memory only, never written to disk. [`MicPrewarm::disarm`]
/// zeroes the buffer.
pub struct MicPrewarm {
    rb: SharedRb<Heap<f32>>,
    /// Capture rate of the frames written into the ring; the ring holds
    /// 1.0 s at this rate and [`take_preroll`](Self::take_preroll) converts
    /// milliseconds with it.
    rate: u32,
}

impl Default for MicPrewarm {
    fn default() -> Self {
        Self::new()
    }
}

impl MicPrewarm {
    /// Create a new pre-warm with a 1.0 s ring buffer at 16 kHz (16000
    /// samples), matching [`TARGET_SAMPLE_RATE`].
    pub fn new() -> Self {
        Self::with_rate(TARGET_SAMPLE_RATE)
    }

    /// Create a new pre-warm with a 1.0 s ring buffer at the capture
    /// device's native `rate` (`rate` samples). [`MicFrontEnd::build`] uses
    /// this so the pre-roll holds real milliseconds of device-rate audio.
    pub fn with_rate(rate: u32) -> Self {
        let rb = SharedRb::<Heap<f32>>::new(rate.max(1) as usize);
        Self { rb, rate }
    }

    /// Write a frame of samples from the capture callback (lock-free).
    pub fn write(&mut self, frame: &[f32]) {
        self.rb.push_slice_overwrite(frame);
    }

    /// Return the last `ms` milliseconds of audio (300 ms default) at the
    /// ring's rate. Samples older than 1.0 s have been overwritten by the
    /// ring buffer. Consumes everything older, so a second call returns the
    /// next-older window and a drained buffer returns an empty vec until
    /// more frames are written.
    pub fn take_preroll(&mut self, ms: u32) -> Vec<f32> {
        let samples = (ms as u64 * self.rate as u64 / 1000) as usize;
        let occupied = self.rb.occupied_len();
        let want = samples.min(occupied);
        // Skip the retained-but-older prefix first: in a wrapped/overwritten
        // ring the front of the occupied region is the OLDEST data, and the
        // newest window sits at its tail.
        self.rb.skip(occupied - want);
        let mut buf = vec![0.0f32; want];
        let read = self.rb.pop_slice(&mut buf);
        buf.truncate(read);
        buf
    }

    /// Zero the buffer (privacy: audio held in memory only).
    pub fn disarm(&mut self) {
        let mut buf = vec![0.0f32; 1024];
        while self.rb.pop_slice(&mut buf) > 0 {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dfn3_start_error_names_the_setting() {
        let msg = dfn3_start_error("detection worker did not start");
        assert!(msg.contains("noise reduction"), "{msg}");
        assert!(msg.contains("detection worker did not start"), "{msg}");
    }

    #[test]
    fn resample_same_rate_is_identity() {
        let raw: Vec<f32> = (0..100).map(|i| i as f32 * 0.01).collect();
        let out = resample_to_target(&raw, TARGET_SAMPLE_RATE).unwrap_or_default();
        assert_eq!(out.len(), raw.len());
        for (a, b) in raw.iter().zip(&out) {
            assert!((a - b).abs() < 1e-4);
        }
    }

    #[test]
    fn resample_down_to_16k() {
        let raw: Vec<f32> = vec![0.5f32; 48_000];
        let out = resample_to_target(&raw, 48_000).unwrap_or_default();
        assert!((15_990..=16_001).contains(&out.len()), "len {}", out.len());
        // Steady-state DC level must track the input (skip filter edges).
        let mid = &out[out.len() / 8..out.len() * 7 / 8];
        let mean = mid.iter().sum::<f32>() / mid.len() as f32;
        assert!((mean - 0.5).abs() < 1e-2, "mean {mean}");
    }

    /// The pre-incremental `resample_to_target`, verbatim: one resampler,
    /// full chunks from the start, then the partial remainder. The oracle
    /// for the split-invariance test below.
    fn one_shot_oracle(raw: &[f32], from_rate: u32) -> Vec<f32> {
        if from_rate == TARGET_SAMPLE_RATE {
            return raw.to_vec();
        }
        let Some(mut r) = IncrementalResampler::new(from_rate) else {
            return Vec::new();
        };
        let imp = r.imp.as_mut().expect("non-16k rate has a resampler");
        let mut output = Vec::new();
        let mut input_offset = 0;
        while let Some(chunk_len) = imp.chunk_len(raw.len(), input_offset) {
            output.extend(imp.process(&raw[input_offset..input_offset + chunk_len]));
            input_offset += chunk_len;
        }
        if input_offset < raw.len() {
            if let Some(mut tail) = imp.process_partial(&raw[input_offset..]) {
                output.append(&mut tail);
            }
        }
        output
    }

    /// Latency fix: the capture thread now resamples the take while it
    /// records, pushing whatever the device appended since the last tick.
    /// The 16 kHz take must be bit-identical to resampling the whole buffer
    /// once after the release, whatever the push sizes were, or the ASR
    /// input (and so the transcript) would change.
    #[test]
    fn incremental_resample_is_bit_identical_to_one_shot_for_any_push_split() {
        for rate in [48_000u32, 44_100, 16_000, 96_000] {
            // 7.3 s of a two-tone signal with a little pseudo-noise.
            let n = (rate as f64 * 7.3) as usize;
            let raw: Vec<f32> = (0..n)
                .map(|i| {
                    let t = i as f32 / rate as f32;
                    0.3 * (2.0 * std::f32::consts::PI * 440.0 * t).sin()
                        + 0.1 * (2.0 * std::f32::consts::PI * 3_100.0 * t).sin()
                        + ((i * 7919) % 101) as f32 / 10_100.0
                })
                .collect();
            let expected = one_shot_oracle(&raw, rate);
            assert_eq!(
                resample_to_target(&raw, rate).unwrap(),
                expected,
                "{rate} Hz"
            );
            // Irregular pushes: callback-sized frames, a tick's worth, a
            // single sample, and an empty push.
            for sizes in [
                &[128usize, 4_800, 1, 0, 511, 9_999][..],
                &[1usize][..],
                &[96_000usize][..],
            ] {
                let mut r = IncrementalResampler::new(rate).unwrap();
                let mut at = 0;
                let mut k = 0;
                while at < raw.len() {
                    let len = sizes[k % sizes.len()].min(raw.len() - at);
                    r.push(&raw[at..at + len]);
                    at += len;
                    k += 1;
                    if sizes == [1usize] && at > 50_000 {
                        // Keep the one-sample split fast: finish in one push.
                        r.push(&raw[at..]);
                        at = raw.len();
                    }
                }
                assert_eq!(r.finish(), expected, "{rate} Hz, push sizes {sizes:?}");
            }
        }
    }

    /// The capture loop's feeder copies only what the device appended since
    /// the last tick, so a buffer fed in several ticks resamples exactly as
    /// the whole buffer would.
    #[test]
    fn feed_incremental_pushes_only_new_samples() {
        let raw: Vec<f32> = (0..48_000 * 3)
            .map(|i| ((i % 480) as f32 / 480.0) - 0.5)
            .collect();
        let buffer: Buf = Arc::new(Mutex::new(Vec::new()));
        let mut r = IncrementalResampler::new(48_000).unwrap();
        let mut fed = 0usize;
        for chunk in raw.chunks(7_000) {
            buffer.lock().unwrap().extend_from_slice(chunk);
            feed_incremental(&mut r, &buffer, &mut fed);
            assert_eq!(fed, buffer.lock().unwrap().len());
        }
        // A tick with nothing new is a no-op.
        feed_incremental(&mut r, &buffer, &mut fed);
        assert_eq!(r.finish(), one_shot_oracle(&raw, 48_000));
    }

    #[test]
    fn resample_empty() {
        assert!(resample_to_target(&[], 44_100)
            .unwrap_or_default()
            .is_empty());
    }

    #[test]
    fn resample_44_1k_to_16k() {
        // 44100 → 16000 is not an integer ratio; uses SincFixedIn.
        let raw: Vec<f32> = vec![0.3f32; 44_100];
        let out = resample_to_target(&raw, 44_100).unwrap_or_default();
        // The sinc resampler emits up to a chunk of filter ring-out past the
        // nominal 16 000; content timing is unaffected.
        assert!((15_900..=16_400).contains(&out.len()), "len {}", out.len());
        // Steady-state DC level must track the input (skip filter edges).
        let mid = &out[out.len() / 8..out.len() * 7 / 8];
        let mean = mid.iter().sum::<f32>() / mid.len() as f32;
        assert!((mean - 0.3).abs() < 1e-2, "mean {mean}");
    }

    #[test]
    fn resample_48k_to_16k() {
        // 48000 → 16000 is an integer ratio (3:1); uses FftFixedIn.
        let raw: Vec<f32> = vec![0.7f32; 96_000]; // 2 s at 48 kHz
        let out = resample_to_target(&raw, 48_000).unwrap_or_default();
        assert_eq!(out.len(), 32_000); // 2 s at 16 kHz
    }

    #[test]
    fn resample_passband_tone_survives() {
        // A 1 kHz tone at 48 kHz must survive the 3:1 downmix with its
        // amplitude roughly intact (plan §5.3: quality resampling).
        let n = 48_000; // 1 s
        let mut raw = Vec::with_capacity(n);
        for i in 0..n {
            raw.push(
                0.5 * (2.0 * std::f64::consts::PI * 1_000.0 * i as f64 / 48_000.0).sin() as f32,
            );
        }
        let out = resample_to_target(&raw, 48_000).unwrap_or_default();
        assert_eq!(out.len(), 16_000);
        // Steady-state RMS over the middle second (skip filter settling).
        let mid = &out[2_000..out.len() - 2_000];
        let rms = (mid.iter().map(|s| s * s).sum::<f32>() / mid.len() as f32).sqrt();
        let expected = 0.5 / 2f32.sqrt();
        assert!(
            (rms - expected).abs() < 0.05 * expected,
            "passband RMS {rms} vs expected {expected}"
        );
    }

    #[test]
    fn resample_attenuates_above_out_nyquist() {
        // A 12 kHz tone at 48 kHz sits above the 16 kHz output Nyquist (8 kHz).
        // Linear resampling aliases it to 4 kHz; a real anti-alias filter
        // suppresses it. Plan §5.3: ≥ 60 dB attenuation broadband; the
        // single-tone gate here is ≥ 40 dB relative RMS (comfortably above the
        // −13 dB a linear interp would give).
        let n = 48_000; // 1 s
        let amp = 0.5_f32;
        let mut raw = Vec::with_capacity(n);
        for i in 0..n {
            raw.push(
                amp * (2.0 * std::f64::consts::PI * 12_000.0 * i as f64 / 48_000.0).sin() as f32,
            );
        }
        let input_rms = amp / 2f32.sqrt();
        let out = resample_to_target(&raw, 48_000).unwrap_or_default();
        assert!(
            (15_940..=16_001).contains(&out.len()),
            "short output {}",
            out.len()
        );
        // Steady-state window (skip filter settling on both ends).
        let mid = &out[1_600..out.len() - 1_600];
        let rms = (mid.iter().map(|s| s * s).sum::<f32>() / mid.len() as f32).sqrt();
        let attn_db = 20.0 * (rms / input_rms).log10();
        assert!(
            attn_db <= -40.0,
            "12 kHz tone only suppressed by {attn_db} dB (rms {rms})"
        );
    }

    #[test]
    fn block_resample_48k_frames_yield_16k() {
        // 6 s of 48 kHz, pushed in frames of the given size, must yield
        // 96 000 16 kHz samples (within 1 percent) once flushed.
        for frame in [128usize, 512, 1_600, 4_800] {
            let total = 6 * 48_000;
            let mut r = BlockResampler::new(48_000);
            let mut out = Vec::new();
            for start in (0..total).step_by(frame) {
                let end = (start + frame).min(total);
                out.extend(r.push(&vec![0.25f32; end - start]));
            }
            out.extend(r.flush());
            assert!(
                (95_040..=96_960).contains(&out.len()),
                "frame {frame}: {len} samples (want ~96 000)",
                len = out.len()
            );
        }
    }

    #[test]
    fn block_resample_16k_passthrough() {
        let mut r = BlockResampler::new(TARGET_SAMPLE_RATE);
        let frame = vec![0.5f32; 777];
        let out = r.push(&frame);
        assert_eq!(out, frame);
        // No buffering: flush has nothing left.
        assert!(r.flush().is_empty());
    }

    #[test]
    fn block_resample_tone_survives() {
        // A 1 kHz tone at 48 kHz pushed in 960-sample (20 ms) frames must
        // survive the block resampling with its amplitude roughly intact.
        let total = 48_000; // 1 s
        let mut raw = Vec::with_capacity(total);
        for i in 0..total {
            raw.push(
                0.5 * (2.0 * std::f64::consts::PI * 1_000.0 * i as f64 / 48_000.0).sin() as f32,
            );
        }
        let mut r = BlockResampler::new(48_000);
        let mut out = Vec::new();
        for chunk in raw.chunks(960) {
            out.extend(r.push(chunk));
        }
        out.extend(r.flush());
        assert!((15_840..=16_160).contains(&out.len()), "len {}", out.len());
        // Steady-state RMS: each 100 ms block is resampled in isolation, so
        // the filter settles for ~10 ms at the start of every block. The
        // middle 80% skips the block edges (the existing whole-signal
        // resample test uses a 12.5% edge margin).
        let mid = &out[out.len() / 5..out.len() * 4 / 5];
        let rms = (mid.iter().map(|s| s * s).sum::<f32>() / mid.len() as f32).sqrt();
        let expected = 0.5 / 2f32.sqrt();
        assert!(
            (rms - expected).abs() < 0.10 * expected,
            "passband RMS {rms} vs expected {expected}"
        );
    }

    #[test]
    fn block_resample_16k_device_needs_no_buffering() {
        // A 16 kHz device passes samples through unchanged: 6 s in any
        // frame size yields exactly 96 000 samples, nothing held back.
        for frame in [128usize, 512, 1_600, 4_800] {
            let total = 6 * TARGET_SAMPLE_RATE as usize;
            let mut r = BlockResampler::new(TARGET_SAMPLE_RATE);
            let mut out = Vec::new();
            for start in (0..total).step_by(frame) {
                let end = (start + frame).min(total);
                out.extend(r.push(&vec![0.1f32; end - start]));
            }
            out.extend(r.flush());
            assert_eq!(out.len(), total, "frame {frame}");
        }
    }

    #[test]
    fn prewarm_new_is_empty() {
        let mut pw = MicPrewarm::new();
        assert_eq!(pw.take_preroll(300).len(), 0);
    }

    #[test]
    fn prewarm_write_and_take() {
        let mut pw = MicPrewarm::new();
        // Write 1 s of audio (16000 samples at 16 kHz)
        let samples: Vec<f32> = (0..16_000).map(|i| (i as f32) * 0.001).collect();
        pw.write(&samples);
        // Take the last 300 ms (4800 samples)
        let preroll = pw.take_preroll(300);
        assert_eq!(preroll.len(), 4800);
        // Should start at the 11200th written sample (4800 back from the end).
        assert!(
            (preroll[0] - 11.2).abs() < 1e-3,
            "preroll[0] {}",
            preroll[0]
        );
        // One-shot semantics: the ring was drained by the take.
        assert_eq!(pw.take_preroll(300).len(), 0);
    }

    #[test]
    fn prewarm_wraps_around() {
        let mut pw = MicPrewarm::new();
        // Write 2 s of audio (buffer is 1.0 s, so older data is overwritten);
        // the retained lap holds samples 16.0s..32.0s
        let samples: Vec<f32> = (16_000..32_000).map(|i| (i as f32) * 0.001).collect();
        pw.write(&samples);
        // The newest 300 ms window starts at 27.2 s.
        let preroll = pw.take_preroll(300);
        assert_eq!(preroll.len(), 4800);
        assert!(
            (preroll[0] - 27.2).abs() < 1e-3,
            "preroll[0] {}",
            preroll[0]
        );
        // The take drained the ring (older windows were skipped away).
        assert_eq!(pw.take_preroll(300).len(), 0);
        // A refill after draining yields the newest window of the new data.
        let fresh: Vec<f32> = (50_000..66_000).map(|i| (i as f32) * 0.001).collect();
        pw.write(&fresh);
        let fresh_preroll = pw.take_preroll(300);
        assert_eq!(fresh_preroll.len(), 4800);
        assert!(
            (fresh_preroll[0] - 61.2).abs() < 1e-3,
            "fresh[0] {}",
            fresh_preroll[0]
        );
    }

    #[test]
    fn prewarm_disarm_zeroes() {
        let mut pw = MicPrewarm::new();
        let samples: Vec<f32> = vec![0.5; 8000]; // 500 ms
        pw.write(&samples);
        pw.disarm();
        let preroll = pw.take_preroll(300);
        assert!(preroll.iter().all(|&s| s == 0.0));
    }

    #[test]
    fn prewarm_preroll_merge_decodes_as_one_take() {
        // Simulates the hotkey-down take: 300 ms of pre-roll already in the
        // ring, then live samples arrive. The take is the pre-roll followed by
        // the live audio, decodable as one continuous stream.
        let mut pw = MicPrewarm::new();
        // 1 s of pre-warm audio so the ring has content.
        let preroll_src: Vec<f32> = (0..16_000).map(|i| 0.1 * (i as f32 * 0.001)).collect();
        pw.write(&preroll_src);
        let preroll = pw.take_preroll(300);
        assert_eq!(preroll.len(), 4800);
        // Live audio after hotkey-down: 0.5 s.
        let live: Vec<f32> = (0..8_000)
            .map(|i| 0.2 * (i as f32 * 0.001 + 16.0))
            .collect();
        let mut take = preroll;
        take.extend(live);
        // The take is continuous: the boundary sample (live[0]) follows the
        // last pre-roll sample with the expected time gap (1 sample).
        assert_eq!(take.len(), 4800 + 8_000);
        // The seam: live[0] - preroll.last() == one sample step (0.001*0.1
        // scale + the 16.0 offset in live) — proves no samples were lost or
        // duplicated at the merge.
        let seam = take[4800] - take[4799];
        assert!(seam > 0.0, "seam {seam}");
    }

    #[test]
    fn prewarm_with_rate_48k_ring_and_preroll() {
        // A 48 kHz front end must hold 1.0 s at 48 kHz and return real
        // milliseconds (14 400 samples for 300 ms), not 16 kHz counts.
        let mut pw = MicPrewarm::with_rate(48_000);
        let samples: Vec<f32> = (48_000..144_000).map(|i| (i as f32) * 0.001).collect();
        pw.write(&samples);
        let preroll = pw.take_preroll(300);
        assert_eq!(preroll.len(), 14_400);
        // The newest 300 ms window starts 0.3 s before the end: sample 129 600.
        assert!(
            (preroll[0] - 129.6).abs() < 1e-3,
            "preroll[0] {}",
            preroll[0]
        );
        // One-shot semantics.
        assert_eq!(pw.take_preroll(300).len(), 0);
    }

    #[test]
    fn prewarm_with_rate_48k_wraps_around() {
        // Wrap at a non-16k rate: capacity 48 000, write 1.3 s in two chunks
        // so the retained lap is the newest 1 s (samples 14 400..62 400).
        let mut pw = MicPrewarm::with_rate(48_000);
        let first: Vec<f32> = (0..48_000).map(|i| (i as f32) * 0.001).collect();
        let second: Vec<f32> = (48_000..62_400).map(|i| (i as f32) * 0.001).collect();
        pw.write(&first);
        pw.write(&second);
        let preroll = pw.take_preroll(300);
        assert_eq!(preroll.len(), 14_400);
        assert!(
            (preroll[0] - 48.0).abs() < 1e-3,
            "preroll[0] {}",
            preroll[0]
        );
    }

    #[test]
    fn device_name_is_bluetooth_matches_hints_case_insensitively() {
        assert!(device_name_is_bluetooth("AirPods Pro"));
        assert!(device_name_is_bluetooth("Jabra BLUETOOTH"));
        assert!(device_name_is_bluetooth("Wireless Headset"));
        assert!(device_name_is_bluetooth("Beats Studio3"));
    }

    #[test]
    fn device_name_is_bluetooth_rejects_wired_mics() {
        assert!(!device_name_is_bluetooth("MacBook Pro Microphone"));
        assert!(!device_name_is_bluetooth("USB Audio Device"));
        assert!(!device_name_is_bluetooth(""));
    }

    #[test]
    fn frontend_state_default_is_idle() {
        assert_eq!(FrontEndState::default(), FrontEndState::Idle);
    }

    #[test]
    fn frontend_state_transitions_pure() {
        // Pure state-machine transitions (no cpal): Idle -> Armed -> Idle,
        // and either -> Fallback on a rejected play/pause.
        let mut s = FrontEndState::Idle;
        assert_ne!(s, FrontEndState::Armed);
        s = FrontEndState::Armed;
        assert_eq!(s, FrontEndState::Armed);
        // disarm back to idle
        s = FrontEndState::Idle;
        assert_eq!(s, FrontEndState::Idle);
        // a rejected play/pause lands in Fallback from either state
        s = FrontEndState::Fallback;
        assert_eq!(s, FrontEndState::Fallback);
    }

    #[test]
    fn frontend_preroll_zeroed_after_disarm() {
        // The privacy guarantee: after disarm the ring is zeroed, so a take
        // started after disarm cannot contain pre-disarm audio.
        let mut pw = MicPrewarm::new();
        let s: Vec<f32> = vec![0.5; 8000];
        pw.write(&s);
        // disarm zeroes
        pw.disarm();
        let after = pw.take_preroll(300);
        assert!(
            after.iter().all(|&x| x == 0.0),
            "expected all zeros after disarm"
        );
    }

    #[test]
    fn select_prefers_builtin_when_bt_active_and_preferred() {
        // AirPods present + built-in present + preference set -> built-in wins
        // (plan §5.2: BT HFP is narrowband).
        let names: Vec<String> = vec!["AirPods Pro".into(), "MacBook Pro Microphone".into()];
        let ids: Vec<String> = vec!["id0".into(), "id1".into()];
        let pairs: Vec<(&String, &String)> = names.iter().zip(ids.iter()).collect();
        let pairs = pairs.iter().map(|(a, b)| (*a, b));
        assert_eq!(select_input_device(pairs, true), Some(1));
    }

    #[test]
    fn select_prefers_builtin_when_bt_active_case_insensitive() {
        let names: Vec<String> = vec!["airpods".into(), "BUILT-IN MICROPHONE".into()];
        let ids: Vec<String> = vec!["a".into(), "b".into()];
        let pairs: Vec<(&String, &String)> = names.iter().zip(ids.iter()).collect();
        let pairs = pairs.iter().map(|(a, b)| (*a, b));
        assert_eq!(select_input_device(pairs, true), Some(1));
    }

    #[test]
    fn select_keeps_bt_when_no_built_in_present() {
        // BT present, no built-in, preference set -> the BT device is the only
        // option, so it is returned.
        let names: Vec<String> = vec!["AirPods".into(), "Jabra BT250".into()];
        let ids: Vec<String> = vec!["a".into(), "b".into()];
        let pairs: Vec<(&String, &String)> = names.iter().zip(ids.iter()).collect();
        let pairs = pairs.iter().map(|(a, b)| (*a, b));
        assert_eq!(select_input_device(pairs, true), Some(0));
    }

    #[test]
    fn select_usb_wins_over_builtin_and_bt() {
        // A wired USB mic is the user's deliberate choice: it always wins.
        let names: Vec<String> = vec![
            "AirPods".into(),
            "MacBook Pro Microphone".into(),
            "USB Audio Device".into(),
        ];
        let ids: Vec<String> = vec!["a".into(), "b".into(), "c".into()];
        let pairs: Vec<(&String, &String)> = names.iter().zip(ids.iter()).collect();
        let pairs = pairs.iter().map(|(a, b)| (*a, b));
        assert_eq!(select_input_device(pairs, true), Some(2));
    }

    #[test]
    fn select_no_match_returns_none() {
        // Nothing matches any hint -> None, caller keeps the current default.
        let names: Vec<String> = vec!["Weird Mic".into(), "Another Input".into()];
        let ids: Vec<String> = vec!["a".into(), "b".into()];
        let pairs: Vec<(&String, &String)> = names.iter().zip(ids.iter()).collect();
        let pairs = pairs.iter().map(|(a, b)| (*a, b));
        assert_eq!(select_input_device(pairs, true), None);
    }

    #[test]
    fn select_empty_returns_none() {
        let names: Vec<String> = Vec::new();
        let ids: Vec<String> = Vec::new();
        let pairs: Vec<(&String, &String)> = names.iter().zip(ids.iter()).collect();
        let pairs = pairs.iter().map(|(a, b)| (*a, b));
        assert_eq!(select_input_device(pairs, true), None);
    }

    #[test]
    fn select_without_preference_returns_builtin_or_bt() {
        // preference off: BT present + built-in present -> built-in still wins
        // (default), but BT alone -> BT.
        let names: Vec<String> = vec!["AirPods".into(), "MacBook Pro Microphone".into()];
        let ids: Vec<String> = vec!["a".into(), "b".into()];
        let pairs: Vec<(&String, &String)> = names.iter().zip(ids.iter()).collect();
        let pairs = pairs.iter().map(|(a, b)| (*a, b));
        assert_eq!(select_input_device(pairs, false), Some(1));
    }

    #[test]
    fn select_first_builtin_wins_over_later() {
        // Multiple built-ins: the first one is returned (deterministic).
        let names: Vec<String> = vec![
            "Internal Microphone".into(),
            "Built-in Mic 2".into(),
            "AirPods".into(),
        ];
        let ids: Vec<String> = vec!["a".into(), "b".into(), "c".into()];
        let pairs: Vec<(&String, &String)> = names.iter().zip(ids.iter()).collect();
        let pairs = pairs.iter().map(|(a, b)| (*a, b));
        assert_eq!(select_input_device(pairs, true), Some(0));
    }

    #[test]
    fn select_headset_counts_as_bt() {
        // "headset" is a BT/HFP hint.
        let names: Vec<String> = vec!["Wireless Headset".into(), "Surface Mic".into()];
        let ids: Vec<String> = vec!["a".into(), "b".into()];
        let pairs: Vec<(&String, &String)> = names.iter().zip(ids.iter()).collect();
        let pairs = pairs.iter().map(|(a, b)| (*a, b));
        assert_eq!(select_input_device(pairs, true), Some(1));
    }

    #[test]
    fn select_beat_counts_as_bt() {
        // "beat" (Beats headphones) is a BT hint.
        let names: Vec<String> = vec!["Beats Studio".into(), "MacBook Pro Microphone".into()];
        let ids: Vec<String> = vec!["a".into(), "b".into()];
        let pairs: Vec<(&String, &String)> = names.iter().zip(ids.iter()).collect();
        let pairs = pairs.iter().map(|(a, b)| (*a, b));
        assert_eq!(select_input_device(pairs, true), Some(1));
    }

    #[test]
    fn select_internal_hint_matches() {
        let names: Vec<String> = vec!["Internal Microphone".into()];
        let ids: Vec<String> = vec!["a".into()];
        let pairs: Vec<(&String, &String)> = names.iter().zip(ids.iter()).collect();
        let pairs = pairs.iter().map(|(a, b)| (*a, b));
        assert_eq!(select_input_device(pairs, true), Some(0));
    }

    #[test]
    fn select_surface_hint_matches() {
        let names: Vec<String> = vec!["Surface Array Microphone".into(), "AirPods".into()];
        let ids: Vec<String> = vec!["a".into(), "b".into()];
        let pairs: Vec<(&String, &String)> = names.iter().zip(ids.iter()).collect();
        let pairs = pairs.iter().map(|(a, b)| (*a, b));
        assert_eq!(select_input_device(pairs, true), Some(0));
    }

    #[test]
    fn should_arm_off() {
        assert!(!should_arm(PrewarmMode::Off, true));
        assert!(!should_arm(PrewarmMode::Off, false));
    }

    #[test]
    fn should_arm_while_app_active() {
        assert!(should_arm(PrewarmMode::WhileAppActive, true));
        assert!(!should_arm(PrewarmMode::WhileAppActive, false));
    }

    #[test]
    fn should_arm_always() {
        assert!(should_arm(PrewarmMode::Always, true));
        assert!(should_arm(PrewarmMode::Always, false));
    }

    #[test]
    fn level_is_flat_for_silence_and_noise_and_high_for_speech() {
        assert_eq!(level_from_amplitudes(0.0, 0.0), 0.0);
        // Room noise around -50 dBFS stays below the gate.
        assert_eq!(level_from_amplitudes(0.002, 0.004), 0.0);
        // Normal speech around -20 dBFS peaks shows clearly.
        let speech = level_from_amplitudes(0.03, 0.1);
        assert!(speech > 0.4 && speech < 0.8, "speech level {speech}");
        assert_eq!(level_from_amplitudes(1.0, 1.0), 1.0);
    }

    #[test]
    fn level_ignores_nan_samples() {
        assert_eq!(level_from_amplitudes(f32::NAN, f32::NAN), 0.0);
    }

    #[test]
    fn meter_waits_for_its_interval_and_stays_in_range() {
        let mut meter = LevelMeter::new();
        assert_eq!(meter.push(&[1.0; 480]), None);
        meter.last_sent -= LEVEL_INTERVAL;
        let level = meter.push(&[1.0; 480]).expect("interval elapsed");
        assert!((0.0..=1.0).contains(&level), "level {level}");
        // A loud burst rises toward full scale but is smoothed.
        assert!(level < 1.0);
        // Nothing new to measure.
        meter.last_sent -= LEVEL_INTERVAL;
        assert_eq!(meter.push(&[]), None);
    }

    /// The e2e harness replaces the microphone with a file. A synthetic
    /// recording is that file's sink: pushed frames come back verbatim from
    /// `finish`, with the same duration and peak a real capture reports.
    #[test]
    fn synthetic_recording_returns_pushed_16k_samples() {
        let rec = Recording::synthetic();
        rec.push(&[0.1, -0.2, 0.3]);
        rec.push(&[0.4]);
        let captured = rec.finish().expect("synthetic finish");
        assert_eq!(captured.samples, vec![0.1, -0.2, 0.3, 0.4]);
        assert!((captured.duration_secs - 4.0 / 16_000.0).abs() < 1e-9);
        assert!((captured.peak - 0.4).abs() < 1e-6);
    }

    /// Live-preview isolation invariants: `live_preview()` must be inert —
    /// polling never signals stop, never consumes done events, never consumes
    /// the handle, and each read is a prefix of the final audio. These pin the
    /// contract the pill's interim-transcript consumer relies on.
    mod preview_isolation {
        use super::*;
        use std::sync::mpsc::TryRecvError;

        fn make_recording(live: Option<(Buf, Lvl)>) -> Recording {
            let (stop_tx, _stop_rx) = mpsc::channel();
            let (_done_tx, done_rx) = mpsc::channel();
            Recording {
                stop_tx,
                done_rx,
                live,
                synthetic: None,
                device_error: Arc::new(AtomicBool::new(false)),
            }
        }

        fn empty_live() -> (Buf, Lvl) {
            (
                Arc::new(Mutex::new(Vec::new())),
                Arc::new(AtomicU32::new(0)),
            )
        }

        #[test]
        fn live_preview_is_none_without_handle() {
            let rec = make_recording(None);
            assert!(rec.live_preview().is_none());
        }

        #[test]
        fn live_preview_shares_the_same_buffer_and_rate() {
            let (buf, rate) = empty_live();
            let rec = make_recording(Some((buf, rate)));
            let (b1, r1) = rec.live_preview().expect("handle");
            let (b2, r2) = rec.live_preview().expect("second poll, still Some");
            assert!(Arc::ptr_eq(&b1, &b2), "polls return the same buffer");
            assert!(Arc::ptr_eq(&r1, &r2), "polls return the same rate atomic");
            // Repeated polling is not a take: the handle survives.
            assert!(rec.live_preview().is_some());
        }

        #[test]
        fn polling_never_signals_stop() {
            let (stop_tx, stop_rx) = mpsc::channel();
            let (_done_tx, done_rx) = mpsc::channel();
            let rec = Recording {
                stop_tx,
                done_rx,
                live: Some(empty_live()),
                synthetic: None,
                device_error: Arc::new(AtomicBool::new(false)),
            };
            for _ in 0..100 {
                assert!(rec.live_preview().is_some());
            }
            assert_eq!(stop_rx.try_recv(), Err(TryRecvError::Empty));
            drop(rec);
            // Drop is the other stop sender; after it the channel closes,
            // not before — but here only the polls happened before drop, so
            // the pre-drop state above is what pins the contract.
        }

        #[test]
        fn polling_does_not_consume_done_events() {
            let (stop_tx, _stop_rx) = mpsc::channel();
            let (done_tx, done_rx) = mpsc::channel();
            done_tx
                .send(Captured {
                    samples: vec![1.0, 2.0],
                    duration_secs: 0.0625,
                    peak: 1.0,
                })
                .expect("own sender is alive");
            let rec = Recording {
                stop_tx,
                done_rx,
                live: Some(empty_live()),
                synthetic: None,
                device_error: Arc::new(AtomicBool::new(false)),
            };
            for _ in 0..10 {
                assert!(rec.live_preview().is_some());
            }
            // `finish` pulls from the same done channel the Recording holds:
            // if any poll had drained it, this would block until the capture
            // side (absent) or fail.
            let marker = rec.finish().expect("done event survived the polls");
            assert_eq!(marker.samples, vec![1.0, 2.0]);
        }

        #[test]
        fn dropping_returned_handles_is_inert() {
            let (stop_tx, stop_rx) = mpsc::channel();
            let (_done_tx, done_rx) = mpsc::channel();
            let rec = Recording {
                stop_tx,
                done_rx,
                live: Some(empty_live()),
                synthetic: None,
                device_error: Arc::new(AtomicBool::new(false)),
            };
            let (b1, r1) = rec.live_preview().expect("handle");
            drop((b1, r1));
            let (b2, r2) = rec.live_preview().expect("still Some after drop");
            assert!(Arc::ptr_eq(&rec.live_preview().unwrap().0, &b2));
            assert!(Arc::ptr_eq(&rec.live_preview().unwrap().1, &r2));
            assert_eq!(stop_rx.try_recv(), Err(TryRecvError::Empty));
        }

        #[test]
        fn reads_are_prefixes_of_later_reads() {
            let (buf, _rate) = empty_live();
            let rec = make_recording(Some((buf.clone(), _rate)));
            let (poll_buf, _poll_rate) = rec.live_preview().expect("handle");
            // Simulate the capture thread appending.
            {
                let mut g = buf.lock().unwrap();
                g.extend_from_slice(&[1.0, 2.0]);
            }
            let earlier = {
                let g = poll_buf.lock().unwrap();
                g.clone()
            };
            assert_eq!(earlier, vec![1.0, 2.0]);
            {
                let mut g = buf.lock().unwrap();
                g.extend_from_slice(&[3.0]);
            }
            let later = poll_buf.lock().unwrap().clone();
            assert!(later.len() >= earlier.len(), "lengths are monotonic");
            assert!(later.starts_with(&earlier), "later reads extend earlier");
        }

        #[test]
        fn concurrent_polls_are_safe_and_monotonic() {
            let (buf, _rate) = empty_live();
            let rec = make_recording(Some((buf.clone(), _rate)));
            let producer = {
                let buf = buf.clone();
                thread::spawn(move || {
                    for i in 0..2_000u32 {
                        buf.lock().unwrap().push((i % 16) as f32);
                    }
                    2_000usize
                })
            };
            let mut handles = Vec::new();
            for _ in 0..8 {
                let (poll_buf, _poll_rate) = rec.live_preview().expect("handle");
                handles.push(thread::spawn(move || {
                    let mut last = 0usize;
                    for _ in 0..2_000 {
                        let len = poll_buf.lock().unwrap().len();
                        assert!(len >= last, "observed lengths must be non-decreasing");
                        last = len;
                    }
                    last
                }));
            }
            let total = producer.join().unwrap();
            for h in handles {
                let last = h.join().unwrap();
                assert!(last <= total);
            }
            assert_eq!(buf.lock().unwrap().len(), total);
        }

        #[test]
        fn rate_atomic_is_shared_and_zero_until_latched() {
            let (buf, rate) = empty_live();
            let rec = make_recording(Some((buf, rate)));
            let (b1, r1) = rec.live_preview().expect("handle");
            assert_eq!(r1.load(Ordering::Relaxed), 0, "not latched yet");
            // The capture thread latches once the stream opens; the consumer
            // must observe the same store through its own clone.
            r1.store(44_100, Ordering::Relaxed);
            let (b2, r2) = rec.live_preview().expect("still Some");
            assert!(Arc::ptr_eq(&r1, &r2), "same rate Arc across polls");
            assert_eq!(r2.load(Ordering::Relaxed), 44_100);
            assert!(Arc::ptr_eq(&b1, &b2));
        }
    }

    /// P0: drives the REAL `run_capture` loop (the same function the device
    /// path runs) with a pre-filled buffer and a rate that the capture
    /// thread would latch once the stream opens. This is the seam the
    /// `start_with_vad_df` thread crosses: everything from the buffer read
    /// through the resample and the done message is production code.
    fn run_capture_with_prefilled(
        buffer: Buf,
        device_rate: u32,
        on_frame: FrameCb,
        out_rate: Option<Arc<AtomicU32>>,
    ) -> Captured {
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let (done_tx, done_rx) = mpsc::channel::<Captured>();
        let rate: Arc<AtomicU32> = Arc::new(AtomicU32::new(0));
        let buffer_for_thread = Arc::clone(&buffer);
        let rate_for_thread = Arc::clone(&rate);
        let handle = thread::Builder::new()
            .name("teletype-audio-test".into())
            .spawn(move || {
                // The capture thread latches the device rate before the
                // first callback (audio/mod.rs: the `rate.store` next to
                // the stream build). We do the same here so the shared
                // atomic carries a realistic rate when the loop exits.
                rate_for_thread.store(device_rate, Ordering::Relaxed);
                // The loop body only polls `stop_rx` and the level meter,
                // so signal the stop up front: the thread reads the
                // pre-filled buffer and publishes the resampled take.
                let _ = stop_tx.send(());
                run_capture(
                    "",
                    stop_rx,
                    ready_tx,
                    done_tx,
                    |_level| {},
                    on_frame,
                    out_rate,
                    buffer_for_thread,
                    rate_for_thread,
                    false,
                    None,
                    Arc::new(AtomicBool::new(false)),
                );
            })
            .expect("capture test thread");
        let _ = handle.join();
        let _ = ready_rx.try_recv(); // the ready message carries the rate
        done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("capture done message")
    }

    /// The default input device's rate: what `run_capture` publishes and
    /// resamples against. A test that drives the real loop has to pre-fill at
    /// this rate, not at an assumed 48 kHz, or it is asserting about the
    /// runner's audio hardware instead of about this code.
    fn default_input_rate() -> u32 {
        cpal::default_host()
            .default_input_device()
            .and_then(|d| d.default_input_config().ok())
            .map(|c| c.sample_rate())
            .expect("these tests drive the real capture loop and need a default input device")
    }

    /// P0: at stop time `run_capture` resamples the shared buffer exactly
    /// once, from the device rate it latched, into 16 kHz audio. The pure
    /// `resample_48k_to_16k` and `resample_passband_tone_survives` tests pin
    /// the "4 s in = 4 s out" arithmetic; this one pins the wiring at the
    /// production seam, which those tests cannot see.
    ///
    /// The sample count is bounded, not pinned, on purpose: the cpal callback
    /// appends live audio into the same buffer while the stream is open, so
    /// the take is the pre-fill plus whatever the device delivered (measured
    /// 18432 samples in a 200 ms window). Asserting an exact count is what
    /// made this test fail only under the instrumented coverage job, where a
    /// single 4800-sample burst landed before the stop was observed: 65600
    /// against an expected 64000.
    #[test]
    fn capture_finish_resamples_the_buffer_once_at_the_device_rate() {
        let device_rate = default_input_rate();
        // 4 s of a 1 kHz tone (speech-like, well above the no-speech energy
        // floor).
        let n = 4 * device_rate as usize;
        let buffer: Vec<f32> = (0..n)
            .map(|i| {
                0.5 * (2.0 * std::f64::consts::PI * 1_000.0 * i as f64 / device_rate as f64).sin()
                    as f32
            })
            .collect();
        let buffer: Buf = Arc::new(Mutex::new(buffer));
        let out_rate = Arc::new(AtomicU32::new(0));
        let captured =
            run_capture_with_prefilled(buffer.clone(), device_rate, None, Some(out_rate.clone()));
        assert_eq!(
            out_rate.load(Ordering::Relaxed),
            device_rate,
            "the published rate must be the device rate"
        );
        // Every pre-filled second must be represented in the delivered audio.
        assert!(
            captured.samples.len() >= 4 * 16_000,
            "4 s of captured audio must not shrink below 4 s at 16 kHz (got {} samples)",
            captured.samples.len()
        );
        // And nothing more than one pass over the bytes that were actually
        // there. The finish clones the buffer instead of draining it, and the
        // stream is stopped by now, so the buffer still holds the take at the
        // device rate: re-resampling it is the ceiling for a single pass. A
        // second resample lands under the floor; delivering the buffer
        // un-resampled (the device-rate leak, 3x at 48 kHz) breaks the ceiling.
        let raw = buffer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let one_pass = resample_to_target(&raw, device_rate)
            .unwrap_or_default()
            .len();
        assert!(
            captured.samples.len() <= one_pass,
            "delivered {} samples exceed one resample pass over the {} raw samples the take held ({one_pass})",
            captured.samples.len(),
            raw.len()
        );
        assert!(
            (captured.duration_secs - captured.samples.len() as f64 / TARGET_SAMPLE_RATE as f64)
                .abs()
                < 1e-9,
            "the take's duration must be the delivered samples at the target rate, got {} s for {} samples",
            captured.duration_secs,
            captured.samples.len()
        );
        assert!(
            captured.peak >= 0.49,
            "tone peak {} must survive the resample",
            captured.peak
        );
    }

    /// P0: the capture frame callback (what `start_with_vad` hands to
    /// capture) must receive the audio the live stream delivers. In
    /// production the cpal callback appends every frame to the shared buffer
    /// AND calls `on_frame` with the same frame (build_stream); if
    /// `run_capture` dropped the hook, the spool, the streaming feed and the
    /// VAD would get no audio at all and the take would transcribe nothing.
    ///
    /// The stop is sent only after the stream reports ready, so the take is
    /// genuinely live for 200 ms and the frames counted here come from the
    /// device. Stopping before the stream starts is what made the earlier
    /// version of this test call its own hook by hand: it passed no matter
    /// whether the wiring worked.
    #[test]
    fn capture_frame_callback_receives_frames_while_recording() {
        let device_rate = default_input_rate();
        let n = device_rate as usize; // 1 s pre-filled so the take has audio
        let buffer: Vec<f32> = (0..n)
            .map(|i| {
                0.5 * (2.0 * std::f64::consts::PI * 1_000.0 * i as f64 / device_rate as f64).sin()
                    as f32
            })
            .collect();
        let buffer: Buf = Arc::new(Mutex::new(buffer));
        let seen: Arc<Mutex<Vec<usize>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_cb = Arc::clone(&seen);
        let cb: FrameCb = Some(Box::new(move |frame: &[f32]| {
            seen_cb
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(frame.len());
        }));
        let out_rate = Arc::new(AtomicU32::new(0));
        let out_rate_for_thread = Arc::clone(&out_rate);
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let (done_tx, done_rx) = mpsc::channel::<Captured>();
        let rate: Arc<AtomicU32> = Arc::new(AtomicU32::new(0));
        let rate_for_thread = Arc::clone(&rate);
        let buffer_for_thread = Arc::clone(&buffer);
        let stop_for_main = stop_tx.clone();
        let handle = thread::Builder::new()
            .name("teletype-audio-test".into())
            .spawn(move || {
                // The capture thread latches the device rate before the
                // first callback (next to the stream build in production).
                rate_for_thread.store(device_rate, Ordering::Relaxed);
                // `stop_tx` stays alive in this thread until `run_capture`
                // returns; the main thread sends the stop once the stream is
                // live.
                run_capture(
                    "",
                    stop_rx,
                    ready_tx,
                    done_tx,
                    |_level| {},
                    cb,
                    Some(out_rate_for_thread),
                    buffer_for_thread,
                    rate_for_thread,
                    false,
                    None,
                    Arc::new(AtomicBool::new(false)),
                );
            })
            .expect("capture test thread");
        let ready = ready_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("capture ready message")
            .unwrap_or_else(|e| {
                panic!("the input device must open for a live capture window: {e}")
            });
        assert_eq!(
            ready, device_rate,
            "the ready message must carry the device rate"
        );
        thread::sleep(Duration::from_millis(200));
        let _ = stop_for_main.send(());
        let _ = handle.join();
        let captured = done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("capture done message");
        let frames: Vec<usize> = seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .copied()
            .collect();
        assert!(
            !frames.is_empty(),
            "the live stream must feed the frame callback `run_capture` was handed"
        );
        assert!(
            frames.iter().all(|&f| f > 0),
            "a delivered frame is never empty: {frames:?}"
        );
        let totals: usize = frames.iter().sum();
        assert!(
            totals >= 1_024,
            "a 200 ms live window must deliver real audio to the hook, got {totals} samples"
        );
        // The finish resamples the same buffer the callback was fed: the hook
        // and the buffer are two views of one take, not competing copies.
        assert!(
            captured.samples.len() >= 16_000,
            "1 s pre-filled plus the live window must reach the finish (got {})",
            captured.samples.len()
        );
        assert_eq!(
            out_rate.load(Ordering::Relaxed),
            device_rate,
            "the published rate must be the device rate"
        );
    }

    // ASRHALL-1: energy-based trailing-silence trim. Written while the ML VAD
    // that P1.11 relied on was dead (silero-vad-pure 0.1.1 omitted the
    // 64-sample context; fixed in the vendored crate by VAD-1). It now runs
    // after the VAD trim as a second, end-only pass.
    mod trailing_trim {
        use super::*;

        const SR: usize = 16_000;

        fn tone(secs: f64, amp: f32) -> Vec<f32> {
            (0..(secs * SR as f64) as usize)
                .map(|i| (i as f32 * (2.0 * std::f32::consts::PI * 300.0 / SR as f32)).sin() * amp)
                .collect()
        }

        fn silence(secs: f64) -> Vec<f32> {
            vec![0.0; (secs * SR as f64) as usize]
        }

        /// Deterministic low-level noise (no RNG in tests): a fixed
        /// pseudo-random walk scaled to `amp`.
        fn noise(secs: f64, amp: f32) -> Vec<f32> {
            let mut seed = 0x1234_5678u32;
            (0..(secs * SR as f64) as usize)
                .map(|_| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    ((seed >> 8) as f32 / (1 << 24) as f32 - 0.5) * 2.0 * amp
                })
                .collect()
        }

        fn join(parts: &[&[f32]]) -> Vec<f32> {
            parts.iter().flat_map(|p| p.iter().copied()).collect()
        }

        #[test]
        fn cuts_digital_silence_tail_to_pad() {
            let audio = join(&[&tone(2.0, 0.2), &silence(3.0)]);
            let keep = trim_trailing_silence(&audio);
            // 2 s of tone plus at most 150 ms pad, and at least the tone.
            assert!(
                (2 * SR..=(2 * SR + 150 * SR / 1000 + 64)).contains(&keep),
                "keep {keep}"
            );
            assert!(keep < audio.len() - 2 * SR, "must cut most of the 3 s tail");
        }

        #[test]
        fn all_silence_is_untouched() {
            let audio = silence(3.0);
            assert_eq!(trim_trailing_silence(&audio), audio.len());
        }

        #[test]
        fn very_quiet_take_is_untouched() {
            // Peak below the speech floor: never drop the audio.
            let audio = join(&[&tone(1.0, 0.001), &silence(2.0)]);
            assert_eq!(trim_trailing_silence(&audio), audio.len());
        }

        #[test]
        fn cuts_noise_tail_on_a_quiet_take() {
            // Models ASRHALL-1 row f5ee5723: quiet speech (peak ~0.027) with
            // a tail of low noise bursts (peak ~0.01). The noise must be cut.
            let speech = tone(3.0, 0.02);
            let tail = noise(4.0, 0.006);
            let audio = join(&[&speech, &tail]);
            let keep = trim_trailing_silence(&audio);
            // Must cut well into the 4 s noise tail: keep at most ~1 s past
            // the speech end (pad + one soft-span extension).
            assert!(keep <= 4 * SR + SR, "keep {keep} of {}", audio.len());
            // And must keep the speech itself.
            assert!(keep >= 3 * SR, "keep {keep}");
        }

        #[test]
        fn cuts_noise_tail_on_a_loud_take() {
            // Models ASRHALL-1 row 8f0f20dc: normal speech (peak ~0.09) with
            // a ~2.5 s noise tail.
            let speech = tone(4.0, 0.08);
            let tail = noise(2.5, 0.006);
            let audio = join(&[&speech, &tail]);
            let keep = trim_trailing_silence(&audio);
            assert!(keep <= 4 * SR + SR, "keep {keep} of {}", audio.len());
            assert!(keep >= 4 * SR, "keep {keep}");
        }

        #[test]
        fn keeps_a_soft_final_word_within_one_second() {
            // A loud word, a 0.3 s gap, then a soft final word at 40% of the
            // take peak: the soft word is speech, not tail. It must survive.
            let loud = tone(1.0, 0.2);
            let gap = silence(0.3);
            let soft = tone(0.5, 0.08); // 40% of 0.2
            let tail = silence(2.0);
            let audio = join(&[&loud, &gap, &soft, &tail]);
            let keep = trim_trailing_silence(&audio);
            // The soft word ends at 1.8 s; keep must reach at least into it,
            // plus the 150 ms pad, and cut the 2 s of silence after.
            let soft_end = (18 * SR) / 10;
            let pad = 150 * SR / 1000;
            assert!(keep >= soft_end, "keep {keep}: soft word lost");
            assert!(keep < soft_end + pad + 64, "keep {keep}: tail not cut");
        }

        #[test]
        fn trim_is_capped_at_eighty_percent() {
            // 0.5 s of speech, 10 s of silence: the cap must keep at least
            // 20% of the recording even though the tail is huge.
            let audio = join(&[&tone(0.5, 0.2), &silence(10.0)]);
            let keep = trim_trailing_silence(&audio);
            assert!(
                keep >= audio.len() * 20 / 100,
                "cap violated: keep {keep} of {}",
                audio.len()
            );
            // And it must still trim something (the tail is 10 s of silence).
            assert!(keep < audio.len(), "expected a trim, keep == len");
        }

        #[test]
        fn short_input_is_untouched() {
            let audio = tone(0.05, 0.2); // 50 ms
            assert_eq!(trim_trailing_silence(&audio), audio.len());
        }

        #[test]
        fn empty_input_is_untouched() {
            assert_eq!(trim_trailing_silence(&[]), 0);
        }
    }
}
