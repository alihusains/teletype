//! VAD-1: the Silero VAD must actually separate speech from silence and
//! noise on REAL speech from the eval corpus (`evals/corpus/audio`).
//!
//! Before VAD-1 the pure-Rust engine scored at most ~0.003 on corpus speech
//! because each 512-sample window was fed without Silero v5/v6's 64-sample
//! context. These tests pin the per-frame behaviour on real audio:
//!
//! * speech frames (loud frames inside a corpus recording) mostly >= 0.5,
//! * silence and stationary-noise frames (inserted around and between the
//!   recordings) below 0.1,
//!
//! and print a per-file table plus frame-class precision/recall so a
//! regression shows numbers, not just a red test.
//!
//! Ground truth: a corpus file is wrapped as `[1 s floor][speech][1.5 s
//! negative]`. A frame inside the recording counts as SPEECH when its RMS is
//! within 20 dB of the file's 95th-percentile frame RMS; quieter frames inside
//! the recording (pauses, breaths) are ambiguous and not scored. Frames in the
//! inserted floor/noise count as NON-SPEECH, except the first 320 ms after the
//! recording ends (Silero's LSTM hangover is legitimate there).

use std::path::{Path, PathBuf};

use silero_vad_pure::{SampleRate, SileroVad};
use std::time::Duration;

use teletype_core::vad::{speech_regions, VadDetector, VadEvent, VadPolicy};

const SR: usize = 16_000;
const CHUNK: usize = 512;

fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../evals/corpus/audio")
}

/// All 16 kHz mono corpus recordings, sorted by name.
fn corpus_files() -> Vec<(String, Vec<f32>)> {
    let mut names: Vec<_> = std::fs::read_dir(corpus_dir())
        .expect("evals/corpus/audio present")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "wav"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|p| {
            let (rate, samples) = silero_vad_pure::read_wav(&p).expect("corpus wav decodes");
            assert_eq!(rate as usize, SR, "{} must be 16 kHz", p.display());
            (
                p.file_name().unwrap().to_string_lossy().into_owned(),
                samples,
            )
        })
        .collect()
}

/// Deterministic white noise (no RNG crate in tests).
fn white(len: usize, amp: f32, seed: u32) -> Vec<f32> {
    let mut s = seed;
    (0..len)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((s >> 8) as f32 / (1 << 24) as f32 - 0.5) * 2.0 * amp
        })
        .collect()
}

/// Low-frequency "fan" rumble: leaky-integrated white noise.
fn rumble(len: usize, amp: f32, seed: u32) -> Vec<f32> {
    let w = white(len, 1.0, seed);
    let mut y = 0.0f32;
    let raw: Vec<f32> = w
        .iter()
        .map(|x| {
            y = 0.98 * y + 0.02 * x;
            y
        })
        .collect();
    let peak = raw.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-9);
    raw.iter().map(|v| v / peak * amp).collect()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// Per-chunk probabilities from a fresh engine over `samples`.
fn probs(samples: &[f32], legacy_no_context: bool) -> Vec<f32> {
    let mut vad = SileroVad::new(SampleRate::Hz16000).expect("silero init");
    samples
        .chunks_exact(CHUNK)
        .map(|c| {
            if legacy_no_context {
                vad.process_without_context(c).unwrap()
            } else {
                vad.process(c).unwrap()
            }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Label {
    Speech,
    NonSpeech,
    Ambiguous,
}

struct Take {
    name: String,
    audio: Vec<f32>,
    labels: Vec<Label>,
}

/// Wrap every corpus file as `[1 s floor][speech][1.5 s negative]`, cycling
/// the negative between a -60 dBFS floor, -35 dBFS white noise and a fan
/// rumble, and label every chunk.
fn labelled_takes() -> Vec<Take> {
    corpus_files()
        .into_iter()
        .enumerate()
        .map(|(i, (name, speech))| {
            let lead = white(SR, 0.001, 7 + i as u32);
            let tail = match i % 3 {
                0 => white(SR * 3 / 2, 0.001, 11 + i as u32),
                1 => white(SR * 3 / 2, 0.03, 13 + i as u32),
                _ => rumble(SR * 3 / 2, 0.05, 17 + i as u32),
            };
            let mut chunk_rms: Vec<f32> = speech.chunks_exact(CHUNK).map(rms).collect();
            chunk_rms.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let p95 = chunk_rms[(chunk_rms.len() * 95 / 100).min(chunk_rms.len() - 1)];
            let speech_floor = p95 * 0.1; // within 20 dB of loud speech
            let speech_start = lead.len();
            let speech_end = speech_start + speech.len();
            let hangover = 320 * SR / 1000;
            let audio: Vec<f32> = lead.iter().chain(&speech).chain(&tail).copied().collect();
            let labels = audio
                .chunks_exact(CHUNK)
                .enumerate()
                .map(|(c, chunk)| {
                    let (a, b) = (c * CHUNK, (c + 1) * CHUNK);
                    if b <= speech_start || a >= speech_end + hangover {
                        Label::NonSpeech
                    } else if a >= speech_start && b <= speech_end && rms(chunk) >= speech_floor {
                        Label::Speech
                    } else {
                        Label::Ambiguous
                    }
                })
                .collect();
            Take {
                name,
                audio,
                labels,
            }
        })
        .collect()
}

#[derive(Default)]
struct Counts {
    speech: usize,
    speech_hit: usize,
    non: usize,
    non_low: usize,
    tp: usize,
    fp: usize,
    tn: usize,
    fn_: usize,
}

/// Score every take and print the per-file table. Returns the totals.
fn score(label: &str, legacy: bool) -> Counts {
    let mut t = Counts::default();
    println!("\n== {label} ==");
    println!(
        "{:<16} {:>8} {:>8} {:>8} {:>8} {:>9}",
        "file", "sp_max", "sp_mean", "sil_max", "sil_mean", "sp>=0.5"
    );
    for take in labelled_takes() {
        let p = probs(&take.audio, legacy);
        let (mut sp, mut nn) = (Vec::new(), Vec::new());
        for (prob, lab) in p.iter().zip(&take.labels) {
            match lab {
                Label::Speech => sp.push(*prob),
                Label::NonSpeech => nn.push(*prob),
                Label::Ambiguous => {}
            }
        }
        let max = |v: &[f32]| v.iter().fold(0.0f32, |m, x| m.max(*x));
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
        let hit = sp.iter().filter(|x| **x >= 0.5).count();
        println!(
            "{:<16} {:>8.4} {:>8.4} {:>8.4} {:>8.4} {:>5}/{:<3}",
            take.name,
            max(&sp),
            mean(&sp),
            max(&nn),
            mean(&nn),
            hit,
            sp.len()
        );
        t.speech += sp.len();
        t.speech_hit += hit;
        t.non += nn.len();
        t.non_low += nn.iter().filter(|x| **x < 0.1).count();
        t.tp += hit;
        t.fn_ += sp.len() - hit;
        t.fp += nn.iter().filter(|x| **x >= 0.5).count();
        t.tn += nn.iter().filter(|x| **x < 0.5).count();
    }
    let ratio = |a: usize, b: usize| a as f64 / b.max(1) as f64;
    println!(
        "speech: recall {:.3} precision {:.3} | non-speech: recall {:.3} precision {:.3} | \
         non-speech frames < 0.1: {:.3} ({} speech / {} non-speech frames)",
        ratio(t.tp, t.tp + t.fn_),
        ratio(t.tp, t.tp + t.fp),
        ratio(t.tn, t.tn + t.fp),
        ratio(t.tn, t.tn + t.fn_),
        ratio(t.non_low, t.non),
        t.speech,
        t.non
    );
    t
}

/// The root-cause A/B on the same audio, and the acceptance bar.
///
/// Without the 64-sample context the model never crosses 0.5 on real
/// speech; with it, speech frames score high and silence/noise frames stay
/// under 0.1. Kept as one test (each pass costs a full Silero run over the
/// corpus) so the diagnosis stays reproducible: `--nocapture` prints both
/// per-file tables and the frame-class precision/recall.
#[test]
fn context_fixes_the_dead_vad_and_meets_the_corpus_bar() {
    let legacy = score("legacy: 512-sample window, no 64-sample context", true);
    assert!(
        legacy.speech_hit * 20 < legacy.speech,
        "the context-free engine should be (near) dead on speech; it hit {}/{}",
        legacy.speech_hit,
        legacy.speech
    );
    let t = score("fixed: 64-sample context + 512-sample window", false);
    let recall = t.tp as f64 / (t.tp + t.fn_) as f64;
    let precision = t.tp as f64 / (t.tp + t.fp).max(1) as f64;
    let quiet = t.non_low as f64 / t.non as f64;
    assert!(recall >= 0.80, "speech recall {recall:.3} < 0.80");
    assert!(precision >= 0.97, "speech precision {precision:.3} < 0.97");
    assert!(
        quiet >= 0.95,
        "only {quiet:.3} of silence/noise frames scored < 0.1"
    );
}

/// [`speech_regions`] on real speech: one region per wrapped recording that
/// covers every labelled speech chunk, starts no later than the pre-roll
/// before the first one, and leaves most of the 1 s leading floor out only
/// beyond the pre-roll.
#[test]
fn speech_regions_cover_real_speech_with_preroll() {
    let policy = VadPolicy::default();
    for take in labelled_takes().into_iter().take(6) {
        let p = probs(&take.audio, false);
        let regions = speech_regions(&p, CHUNK, SR as u32, policy, Duration::from_millis(150));
        assert!(!regions.is_empty(), "{}: no speech region", take.name);
        let first = take
            .labels
            .iter()
            .position(|l| *l == Label::Speech)
            .unwrap()
            * CHUNK;
        let last = (take
            .labels
            .iter()
            .rposition(|l| *l == Label::Speech)
            .unwrap()
            + 1)
            * CHUNK;
        let (start, end) = (regions[0].start, regions.last().unwrap().end);
        assert!(
            start + 512 * SR / 1000 <= first + CHUNK,
            "{}: pre-roll",
            take.name
        );
        assert!(
            start >= SR / 4,
            "{}: kept nearly all leading floor",
            take.name
        );
        assert!(end >= last, "{}: last speech chunk cut", take.name);
    }
}

/// Task 4 build-speed probe: Silero over 60 s of real speech in whatever
/// profile the test runs in. Prints the time; the loose bound only catches
/// a pathological regression (an unoptimised build was ~1.2 s per 1 s).
#[test]
fn sixty_seconds_of_speech_timing() {
    let mut audio = Vec::new();
    for (_, s) in corpus_files().into_iter().cycle() {
        audio.extend(s);
        if audio.len() >= 60 * SR {
            break;
        }
    }
    audio.truncate(60 * SR);
    let started = std::time::Instant::now();
    let p = probs(&audio, false);
    let ms = started.elapsed().as_millis();
    println!("silero over 60 s of audio: {ms} ms ({} chunks)", p.len());
    assert!(ms < 120_000, "Silero took {ms} ms over 60 s of audio");
}

/// The policy layer on real speech: a corpus recording followed by 1.5 s of
/// floor noise ends the utterance (auto-stop fires after speech), while the
/// 1 s of leading floor never does.
#[test]
fn detector_fires_after_real_speech_and_never_on_leading_silence() {
    for take in labelled_takes().into_iter().take(6) {
        let mut d = VadDetector::silero_16k().expect("silero init");
        let lead_chunks = SR / CHUNK;
        let mut fired_at = None;
        for (i, c) in take.audio.chunks_exact(CHUNK).enumerate() {
            if d.push(c) == VadEvent::UtteranceComplete {
                fired_at = Some(i);
                break;
            }
            if i < lead_chunks {
                assert!(!d.is_speech(), "{}: speech on the leading floor", take.name);
            }
        }
        let at = fired_at.unwrap_or_else(|| panic!("{}: auto-stop never fired", take.name));
        let last_speech = take
            .labels
            .iter()
            .rposition(|l| *l == Label::Speech)
            .unwrap();
        assert!(
            at > last_speech,
            "{}: fired at chunk {at}, before the last speech chunk {last_speech}",
            take.name
        );
    }
}

/// Task 3(a) on real speech: corpus recordings joined by 600 ms of mic
/// floor into a ~60 s take, scored by the real VAD and cut by the
/// pause-aware segmenter. Every segment stays under the 12 s cap, the
/// segments plus the tail tile the take exactly once, no cut is forced by
/// the cap (the old behaviour cut every ~10 to 11 s wherever the energy
/// dipped), and every cut sits on a chunk the VAD scored as non-speech:
/// in a gap between recordings, or in a short pause between words of the
/// 33 s monologue (`long-01.wav`) once a segment nears the cap.
#[test]
fn pause_aware_segmenter_cuts_real_speech_in_pauses() {
    use teletype_core::segmenter::{PausePolicy, SegmentEvent, Segmenter, SegmenterConfig};
    let gap = 600 * SR / 1000;
    let mut audio = Vec::new();
    let mut gaps: Vec<std::ops::Range<usize>> = Vec::new();
    let mut long_ranges: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, (name, s)) in corpus_files().into_iter().cycle().enumerate() {
        let start = audio.len();
        audio.extend(s);
        if s_is_long(&name) {
            long_ranges.push(start..audio.len());
        }
        let at = audio.len();
        audio.extend(white(gap, 0.001, 101 + i as u32));
        gaps.push(at..at + gap);
        if audio.len() >= 60 * SR {
            break;
        }
    }
    let mut d = VadDetector::silero_16k().expect("silero init");
    d.set_silence_duration(Duration::MAX);
    let mut seg =
        Segmenter::new(SegmenterConfig::default()).with_pause_policy(PausePolicy::default());
    let mut cuts = Vec::new();
    let mut chunk_probs = Vec::new();
    for c in audio.chunks_exact(CHUNK) {
        d.push(c);
        chunk_probs.push(d.last_probability());
        for SegmentEvent::Ready(s) in seg.push(c, d.last_probability()) {
            cuts.push(s);
        }
    }
    let tail = seg.flush();
    let in_gap = |x: usize| gaps.iter().any(|g| g.contains(&x));
    for s in &cuts {
        println!(
            "segment {:6.2}..{:6.2} s ({:5.2} s) {}",
            s.start_sample as f64 / SR as f64,
            s.next_start_sample as f64 / SR as f64,
            (s.next_start_sample - s.start_sample) as f64 / SR as f64,
            if in_gap(s.next_start_sample) {
                "cut in a pause"
            } else if s.end_sample == s.next_start_sample {
                "pause commit inside a recording"
            } else {
                "forced cut (12 s cap)"
            }
        );
    }
    let mut at = 0;
    for s in cuts.iter().chain(tail.iter()) {
        assert_eq!(s.start_sample, at, "segments must tile");
        assert!(s.end_sample - s.start_sample <= 12 * SR, "12 s cap: {s:?}");
        at = s.next_start_sample;
    }
    let gap_cuts = cuts.iter().filter(|s| in_gap(s.next_start_sample)).count();
    assert!(gap_cuts >= 3, "only {gap_cuts} cuts landed in pauses");
    for s in &cuts {
        let x = s.next_start_sample;
        assert_eq!(
            s.end_sample,
            x,
            "forced cut at {:.2} s",
            x as f64 / SR as f64
        );
        let p = chunk_probs[x / CHUNK];
        assert!(
            p < 0.5,
            "cut at {:.2} s sits on speech (p {p:.3})",
            x as f64 / SR as f64
        );
        assert!(
            in_gap(x) || long_ranges.iter().any(|r| r.contains(&x)) || p < 0.1,
            "cut at {:.2} s is inside a short recording",
            x as f64 / SR as f64
        );
    }
}

fn s_is_long(name: &str) -> bool {
    name.starts_with("long-")
}
