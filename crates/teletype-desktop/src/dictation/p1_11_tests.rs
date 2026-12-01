use super::*;

/// Trim arithmetic with a fake per-chunk speech map (the real Silero model
/// is exercised in the corpus tests below). VAD-1: 512 ms of pre-roll
/// (16 chunks) before the first speech chunk, 150 ms (4 chunks) after the
/// last one.
#[test]
fn trim_keeps_preroll_before_and_150ms_after_speech() {
    let chunk = 512usize;
    let chunks = 60usize; // 1.92 s
    let samples: Vec<f32> = (0..chunk * chunks).map(|i| i as f32).collect();
    // Speech in chunks 30..=40.
    let speech: Vec<bool> = (0..chunks).map(|c| (30..=40).contains(&c)).collect();
    let trimmed = trim_silence_vad_with_probe(&samples, chunk, &speech);
    let start = trimmed[0] as usize / chunk;
    let end = start + trimmed.len() / chunk;
    assert_eq!(start, 30 - 16, "keep 512 ms (16 chunks) of pre-roll");
    assert_eq!(
        end,
        41 + 4,
        "keep 150 ms (4 chunks) after the last speech chunk"
    );
}

/// A take that is all silence must come back unchanged: the trim must
/// never drop the user's audio on a VAD miss.
#[test]
fn silent_take_is_unchanged() {
    // 1 second of digital silence at 16 kHz.
    let samples = vec![0.0f32; 16_000];
    let trimmed = trim_silence_vad(&samples);
    assert_eq!(
        trimmed.len(),
        samples.len(),
        "silence must never be trimmed away"
    );
}

/// A mid-take "speech" burst surrounded by silence must be trimmed to
/// roughly the speech region plus 150 ms of padding on each side. Uses
/// the probe-injected variant (the real Silero model does not reliably
/// flag synthetic tones as speech) so the trim arithmetic is what's
/// under test.
#[test]
fn tone_in_the_middle_is_trimmed() {
    let sr = 16_000usize;
    let chunk = 512usize; // 32 ms @ 16 kHz (Silero's chunk size)
    let chunks = 25usize; // 800 ms total
    let samples = vec![0.0f32; chunks * chunk];
    // "Speech" in chunks 7..=17 (352 ms) → tone region 224..=576 ms.
    let speech: Vec<bool> = (0..chunks).map(|c| (7..=17).contains(&c)).collect();
    let trimmed = trim_silence_vad_with_probe(&samples, chunk, &speech);
    // 352 ms of tone + 128 ms padding each side (150 ms rounds to 4
    // chunks of 32 ms) ≈ 608 ms, well under the full 800 ms.
    assert!(
        trimmed.len() < samples.len(),
        "trim should shorten the take"
    );
    assert!(trimmed.len() >= 400 * sr / 1000 && trimmed.len() <= 750 * sr / 1000);
}

/// A 16-bit PCM mono WAV from the eval corpus as f32 samples, with half a
/// second of silence on each side so the trim has something to cut.
fn corpus_take(name: &str) -> Vec<f32> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../evals/corpus/audio")
        .join(name);
    let bytes = std::fs::read(&path).expect("corpus wav present");
    // Walk the RIFF chunks to the `data` chunk (the header is not always 44 bytes).
    let mut at = 12;
    let data = loop {
        let id = &bytes[at..at + 4];
        let len = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        if id == b"data" {
            break &bytes[at + 8..at + 8 + len];
        }
        at += 8 + len + (len & 1);
    };
    let silence = vec![0.0f32; 8_000];
    let mut out = silence.clone();
    out.extend(
        data.chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32_768.0),
    );
    out.extend(silence);
    out
}

/// The pre-change release path, verbatim: two independent Silero passes,
/// one for the trim and one for the no-speech probe. The oracle the single
/// pass must match.
fn two_pass_oracle(samples: &[f32]) -> (Vec<f32>, Vec<usize>) {
    let trimmed = {
        let mut engine =
            silero_vad_pure::SileroVad::new(silero_vad_pure::SampleRate::Hz16000).unwrap();
        let chunk = engine.chunk_size();
        let speech: Vec<bool> = (0..samples.len() / chunk)
            .map(|c| {
                engine
                    .process(&samples[c * chunk..(c + 1) * chunk])
                    .unwrap()
                    >= 0.5
            })
            .collect();
        trim_silence_vad_with_probe(samples, chunk, &speech).to_vec()
    };
    let probe = {
        let mut engine =
            silero_vad_pure::SileroVad::new(silero_vad_pure::SampleRate::Hz16000).unwrap();
        let chunk = engine.chunk_size();
        (0..samples.len() / chunk)
            .filter(|&c| {
                engine
                    .process(&samples[c * chunk..(c + 1) * chunk])
                    .unwrap()
                    >= 0.5
            })
            .collect()
    };
    (trimmed, probe)
}

/// Latency fix: the whole-take release path runs ONE Silero pass for the
/// no-speech gate and the trim (it ran two). On real speech from the eval
/// corpus, the single pass must produce exactly the trim and the speech
/// chunks the two passes produced, so the decode input is unchanged.
/// (Whether Silero scores this speech above threshold is not asserted:
/// the ASRHALL-1 note in the release worker records that it often does
/// not, which is why the energy trim runs after it.)
#[test]
fn single_vad_pass_matches_the_two_pass_gate_and_trim_on_real_speech() {
    for name in ["plain-01.wav", "list-01.wav"] {
        let take = corpus_take(name);
        let (expected_trim, expected_probe) = two_pass_oracle(&take);
        let scan = vad_speech_scan(&take).expect("silero builds");
        assert_eq!(scan.speech_chunks(), expected_probe, "{name}: probe");
        assert_eq!(
            trim_silence_vad_from_scan(&take, &scan),
            &expected_trim[..],
            "{name}: trim"
        );
        assert_eq!(
            trim_silence_vad(&take),
            &expected_trim[..],
            "{name}: trim fn"
        );
    }
}

/// Under one Silero chunk there is nothing to score: the trim keeps the
/// audio and the probe reports no speech, as before.
#[test]
fn single_vad_pass_keeps_audio_shorter_than_a_chunk() {
    let short = vec![0.1f32; 300];
    let scan = vad_speech_scan(&short).expect("silero builds");
    assert!(scan.speech_chunks().is_empty());
    assert_eq!(trim_silence_vad_from_scan(&short, &scan), &short[..]);
}

/// Latency fix: the streaming release path hands the decider audio over
/// untrimmed (the full-take Silero pass was the largest release-to-paste
/// cost on long takes). When a Command take does read it, it must get
/// exactly the audio the old eager trim produced; an already trimmed
/// whole-take PCM passes through untouched.
#[test]
fn take_pcm_untrimmed_gives_the_decider_the_same_audio_as_the_eager_trim() {
    let take = corpus_take("plain-01.wav");
    let eager = trim_silence_vad(&take).to_vec();
    assert_eq!(TakePcm::Untrimmed(take.clone()).into_decider_pcm(), eager);
    assert_eq!(TakePcm::Trimmed(take.clone()).into_decider_pcm(), take);
}
