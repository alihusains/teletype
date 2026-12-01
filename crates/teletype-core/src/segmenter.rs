//! Segmenter: split long audio into commit-able segments while the user
//! is still talking.
//!
//! Input: 16 kHz frames (32 ms hops) plus per-frame Silero VAD
//! probabilities (0..=1). Output: [`Segment`] ranges when speech is
//! followed by `commit_pause_ms` of silence, or when the segment reaches
//! `max_segment_secs` (cut at lowest-energy 20 ms frame within the last
//! 2 s, with 0.4 s overlap into the next segment).
//!
//! Pure logic — no I/O, no threads, no platform code. Sample indices are
//! relative to take start; the caller slices audio accordingly.

use std::collections::VecDeque;

/// One segment ready for transcription.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    /// Start sample (inclusive) relative to take start.
    pub start_sample: usize,
    /// End sample (exclusive) — includes any 0.4 s overlap tail.
    pub end_sample: usize,
    /// Where the next segment starts (overlap boundary). Equal to
    /// `end_sample` when no overlap was applied.
    pub next_start_sample: usize,
}

/// Events produced by the segmenter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentEvent {
    /// A segment is ready to be transcribed.
    Ready(Segment),
}

/// Configuration for the segmenter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmenterConfig {
    /// Silence duration after speech that triggers a segment commit (ms).
    pub commit_pause_ms: u32,
    /// Maximum segment length before a forced cut (seconds).
    pub max_segment_secs: u32,
}

impl Default for SegmenterConfig {
    fn default() -> Self {
        Self {
            commit_pause_ms: 350,
            max_segment_secs: 12,
        }
    }
}

/// VAD-1: pause-aware streaming policy (opt-in via
/// [`Segmenter::with_pause_policy`]).
///
/// Without it the segmenter commits on EVERY `commit_pause_ms` pause and
/// starts the next segment at the next speech onset (the gap is dropped).
/// With it:
///
/// * a pause commits only once the segment holds at least `min_segment_ms`
///   (so ASR gets sentence-sized context, not a segment per breath),
/// * the cut lands in the middle of the detected pause, and the next
///   segment starts exactly there: segments tile the take with no gap and
///   no overlap, so the concatenated segment audio is the take audio,
/// * in the last 2 s before the cap a shorter pause (`late_pause_ms`) is
///   enough, so a fluent speaker is still cut between words,
/// * `max_segment_secs` stays the hard cap; a forced cut prefers a
///   VAD-silent frame in the last 2 s over a merely quiet speech frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PausePolicy {
    /// Shortest segment a pause may commit (ms).
    pub min_segment_ms: u32,
    /// Pause that commits once the segment is within 2 s of the cap (ms).
    pub late_pause_ms: u32,
}

impl Default for PausePolicy {
    fn default() -> Self {
        Self {
            min_segment_ms: 6_000,
            late_pause_ms: 128,
        }
    }
}

/// Probability under which a frame counts as a pause candidate for a forced
/// cut (the VAD's hysteresis offset threshold).
const CUT_PAUSE_PROB: f32 = 0.35;

/// State of the segmenter state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Waiting for speech to begin.
    Idle,
    /// Speech is active; counting silence since last speech frame.
    Speaking,
}

/// Frame energy sample for cut-point selection.
struct FrameEnergy {
    sample_offset: usize,
    rms: f32,
    /// The VAD probability the frame arrived with.
    prob: f32,
}

/// Splits long audio into commit-able segments.
pub struct Segmenter {
    config: SegmenterConfig,
    sample_rate: u32,
    /// Absolute sample index of the next frame to process.
    next_sample: usize,
    /// Sample index where the current segment began.
    segment_start: usize,
    /// State machine.
    state: State,
    /// Consecutive silent samples since last speech frame.
    silence_samples: usize,
    /// Frame energies for the last 2 seconds (for max-length cut).
    frame_energies: VecDeque<FrameEnergy>,
    /// Pending events.
    events: Vec<SegmentEvent>,
    /// VAD-1 pause-aware policy; `None` keeps the original behaviour.
    pause_policy: Option<PausePolicy>,
}

impl Segmenter {
    pub fn new(config: SegmenterConfig) -> Self {
        Self::with_rate(config, 16_000)
    }

    pub fn with_rate(config: SegmenterConfig, sample_rate: u32) -> Self {
        Self {
            config,
            sample_rate,
            next_sample: 0,
            segment_start: 0,
            state: State::Idle,
            silence_samples: 0,
            frame_energies: VecDeque::new(),
            events: Vec::new(),
            pause_policy: None,
        }
    }

    /// VAD-1: switch to the pause-aware streaming policy (see
    /// [`PausePolicy`]).
    pub fn with_pause_policy(mut self, policy: PausePolicy) -> Self {
        self.pause_policy = Some(policy);
        self
    }

    /// Feed one 32 ms frame of audio with its VAD probability (0..=1).
    /// Returns segment events produced by this frame.
    pub fn push(&mut self, frame: &[f32], vad_prob: f32) -> Vec<SegmentEvent> {
        self.events.clear();
        let frame_start = self.next_sample;
        self.next_sample += frame.len();

        // Track frame energy for max-length cut decisions.
        let rms = if frame.is_empty() {
            0.0
        } else {
            (frame.iter().map(|&s| s * s).sum::<f32>() / frame.len() as f32).sqrt()
        };
        self.frame_energies.push_back(FrameEnergy {
            sample_offset: frame_start,
            rms,
            prob: vad_prob,
        });
        // Prune energies older than 2 seconds.
        let cutoff = self
            .next_sample
            .saturating_sub(self.sample_rate as usize * 2);
        while let Some(front) = self.frame_energies.front() {
            if front.sample_offset < cutoff {
                self.frame_energies.pop_front();
            } else {
                break;
            }
        }

        let is_speech = vad_prob >= 0.5;

        match self.state {
            State::Idle => {
                if is_speech {
                    self.state = State::Speaking;
                    // Pause-aware mode keeps the segment contiguous with the
                    // previous one (no dropped gap, no clipped onset).
                    if self.pause_policy.is_none() {
                        self.segment_start = frame_start;
                    }
                    self.silence_samples = 0;
                }
            }
            State::Speaking => {
                if is_speech {
                    self.silence_samples = 0;
                } else {
                    self.silence_samples += frame.len();
                    let pause_samples = (self.config.commit_pause_ms as f64
                        * self.sample_rate as f64
                        / 1000.0) as usize;
                    if let Some(policy) = self.pause_policy {
                        let silence_start = self.next_sample - self.silence_samples;
                        let min_samples = (policy.min_segment_ms as u64 * self.sample_rate as u64
                            / 1000) as usize;
                        let held = silence_start.saturating_sub(self.segment_start);
                        let late_from = (self.config.max_segment_secs as usize).saturating_sub(2)
                            * self.sample_rate as usize;
                        let needed = if held >= late_from {
                            pause_samples.min(
                                (policy.late_pause_ms as u64 * self.sample_rate as u64 / 1000)
                                    as usize,
                            )
                        } else {
                            pause_samples
                        };
                        if self.silence_samples >= needed && held >= min_samples {
                            // Cut mid-pause: the word before keeps its
                            // release, the word after keeps its onset.
                            let cut = silence_start + self.silence_samples / 2;
                            self.events.push(SegmentEvent::Ready(Segment {
                                start_sample: self.segment_start,
                                end_sample: cut,
                                next_start_sample: cut,
                            }));
                            self.segment_start = cut;
                            self.silence_samples = 0;
                            self.state = State::Idle;
                        }
                    } else if self.silence_samples >= pause_samples {
                        // Commit at the start of the silence. Skip past all
                        // silence samples so the next segment starts fresh.
                        let commit_point = self.next_sample - self.silence_samples;
                        let segment = Segment {
                            start_sample: self.segment_start,
                            end_sample: commit_point,
                            next_start_sample: commit_point,
                        };
                        self.events.push(SegmentEvent::Ready(segment));
                        self.segment_start = self.next_sample;
                        self.silence_samples = 0;
                        self.state = State::Idle;
                    }
                }
            }
        }

        // Check for max-length forced cut.
        let max_samples = (self.config.max_segment_secs as u64 * self.sample_rate as u64) as usize;
        if self.next_sample - self.segment_start >= max_samples {
            let cut_point = self.find_best_cut_point();
            let overlap_samples = (self.sample_rate as f64 * 0.4 / 1000.0) as usize;
            let segment_end = (cut_point + overlap_samples).min(self.next_sample);
            let segment = Segment {
                start_sample: self.segment_start,
                end_sample: segment_end,
                next_start_sample: cut_point,
            };
            self.events.push(SegmentEvent::Ready(segment));
            // Next segment starts at the cut point; samples from cut_point
            // onward are already buffered and belong to it. Keep Speaking so
            // that silence after the cut still counts toward the next pause.
            self.segment_start = cut_point;
            self.silence_samples = 0;
        }

        self.events.clone()
    }

    /// Find the lowest-energy 20 ms frame within the last 2 seconds,
    /// preferring frames the VAD scored as a pause (below
    /// [`CUT_PAUSE_PROB`]) over any speech frame. With a constant VAD
    /// probability this is exactly the lowest-energy frame.
    fn find_best_cut_point(&self) -> usize {
        let frame_20ms = (self.sample_rate as f64 * 0.02) as usize;
        if frame_20ms == 0 {
            return self.segment_start;
        }

        let search_start = self.segment_start;
        let search_end = self.next_sample.saturating_sub(frame_20ms);

        if search_end <= search_start {
            return self.segment_start;
        }

        let mut best_offset = search_start;
        // (is_speech, rms): a pause frame beats every speech frame.
        let mut best = (true, f32::MAX);

        for fe in &self.frame_energies {
            if fe.sample_offset < search_start {
                continue;
            }
            if fe.sample_offset + frame_20ms > self.next_sample {
                break;
            }
            let key = (fe.prob >= CUT_PAUSE_PROB, fe.rms);
            let pause_beats_speech = !key.0 && best.0;
            if pause_beats_speech || (key.0 == best.0 && key.1 < best.1) {
                best = key;
                best_offset = fe.sample_offset;
            }
        }

        best_offset
    }

    /// Flush any remaining audio as a final segment.
    pub fn flush(&mut self) -> Option<Segment> {
        if self.next_sample <= self.segment_start {
            return None;
        }
        let segment = Segment {
            start_sample: self.segment_start,
            end_sample: self.next_sample,
            next_start_sample: self.next_sample,
        };
        self.segment_start = self.next_sample;
        self.silence_samples = 0;
        self.state = State::Idle;
        self.frame_energies.clear();
        Some(segment)
    }

    /// Number of samples in the current (uncommitted) segment.
    pub fn current_segment_samples(&self) -> usize {
        self.next_sample - self.segment_start
    }

    /// Drain pending events.
    pub fn pending_events(&mut self) -> Vec<SegmentEvent> {
        let events = self.events.clone();
        self.events.clear();
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn silence(len: usize) -> Vec<f32> {
        vec![0.0; len]
    }

    fn speech(len: usize) -> Vec<f32> {
        vec![0.5; len]
    }

    #[test]
    fn pause_after_speech_emits_segment() {
        let mut seg = Segmenter::new(SegmenterConfig::default());
        // 1 s speech, then 500 ms silence (> 350 ms threshold at 16 kHz).
        let events = seg.push(&speech(16000), 0.9);
        assert!(events.is_empty(), "no segment during speech");
        let events = seg.push(&silence(8000), 0.0); // 500 ms silence
        assert_eq!(events.len(), 1);
        match events[0] {
            SegmentEvent::Ready(s) => {
                assert_eq!(s.start_sample, 0);
                assert_eq!(s.end_sample, 16000); // cut at silence start
                assert_eq!(s.next_start_sample, 16000);
            }
        }
    }

    #[test]
    fn short_pause_does_not_split() {
        let mut seg = Segmenter::new(SegmenterConfig::default());
        // 1 s speech, then 300 ms silence (< 350 ms threshold).
        seg.push(&speech(16000), 0.9);
        let events = seg.push(&silence(4800), 0.0); // 300 ms
        assert!(events.is_empty(), "300 ms pause should not split");
    }

    #[test]
    fn max_length_cut_with_overlap() {
        let mut seg = Segmenter::new(SegmenterConfig {
            commit_pause_ms: 350,
            max_segment_secs: 2, // 2 seconds for fast test
        });
        // First second: normal speech
        let events = seg.push(&speech(16000), 0.9);
        assert!(events.is_empty(), "no cut at 1 s");
        // Second second: very low energy (good cut point) — triggers cut at 2 s
        let events = seg.push(&vec![0.001; 16000], 0.9);
        assert!(!events.is_empty(), "max length should trigger cut at 2 s");
        match &events[0] {
            SegmentEvent::Ready(s) => {
                assert_eq!(s.start_sample, 0);
                assert!(s.next_start_sample > 0, "cut point should be > 0");
                assert!(
                    s.end_sample > s.next_start_sample,
                    "overlap should extend past cut point"
                );
                assert!(s.end_sample <= 32000, "end should not exceed 2 s + overlap");
            }
        }
    }

    #[test]
    fn flush_returns_remaining() {
        let mut seg = Segmenter::new(SegmenterConfig::default());
        seg.push(&speech(8000), 0.9); // 500 ms
        let segment = seg.flush().expect("flush should return segment");
        assert_eq!(segment.start_sample, 0);
        assert_eq!(segment.end_sample, 8000);
        assert_eq!(segment.next_start_sample, 8000);
    }

    #[test]
    fn flush_empty_returns_none() {
        let mut seg = Segmenter::new(SegmenterConfig::default());
        assert!(seg.flush().is_none());
    }

    #[test]
    fn multiple_segments_in_order() {
        let mut seg = Segmenter::new(SegmenterConfig::default());
        let mut all_events = Vec::new();
        // Three utterances separated by long pauses.
        for _ in 0..3 {
            all_events.extend(seg.push(&speech(16000), 0.9));
            all_events.extend(seg.push(&silence(8000), 0.0));
        }
        assert_eq!(all_events.len(), 3);
        // Segments should be non-overlapping and in order.
        for (i, ev) in all_events.iter().enumerate() {
            match ev {
                SegmentEvent::Ready(s) => {
                    assert_eq!(s.start_sample, i * 24000, "segment {i} start");
                    assert_eq!(s.end_sample, i * 24000 + 16000, "segment {i} end");
                }
            }
        }
    }

    #[test]
    fn current_segment_samples_tracks_buffer() {
        let mut seg = Segmenter::new(SegmenterConfig::default());
        assert_eq!(seg.current_segment_samples(), 0);
        seg.push(&speech(8000), 0.9);
        assert_eq!(seg.current_segment_samples(), 8000);
        seg.push(&silence(8000), 0.0); // triggers commit at 350ms silence
        assert_eq!(seg.current_segment_samples(), 0);
    }

    /// Feeds 400 frames of 20 ms each (8 s total), each frame quieter than
    /// the one before, so the newest eligible frame is always the
    /// lowest-energy cut point. This is the case a "cut at the newest frame"
    /// fallback livelocks on: it would re-emit a 6-sample segment every
    /// frame and never advance the segment start.
    fn quieting_frames(frames: usize) -> Vec<Vec<f32>> {
        (0..frames)
            .map(|i| vec![1.0 / (i as f32 + 1.0); 320])
            .collect()
    }

    #[test]
    fn forced_cut_advances_when_newest_frame_is_quietest() {
        let mut seg = Segmenter::new(SegmenterConfig {
            commit_pause_ms: 350,
            max_segment_secs: 1,
        });
        let mut prev_start: Option<usize> = None;
        let mut ready = 0;
        for frame in quieting_frames(400) {
            for ev in seg.push(&frame, 0.9) {
                match ev {
                    SegmentEvent::Ready(s) => {
                        ready += 1;
                        let len = s.end_sample - s.start_sample;
                        assert!(
                            len >= 320,
                            "a committed segment must be at least one frame long; got {len} samples"
                        );
                        if let Some(p) = prev_start {
                            assert!(
                                s.start_sample > p,
                                "every cut must advance the segment start; {p} -> {}",
                                s.start_sample
                            );
                        }
                        prev_start = Some(s.start_sample);
                    }
                }
            }
        }
        assert!(
            ready >= 3,
            "a 1 s max segment over 8 s of speech must cut repeatedly; got {ready}"
        );
    }

    #[test]
    fn forced_cut_covers_large_frame_feed() {
        // One frame larger than max_segment_secs: no 20 ms frame exists
        // inside the segment, so the cut falls back to the segment start
        // (find_best_cut_point's initialisation). The deleted guard also
        // fired here and livelocked: it re-emitted a 6-sample segment every
        // frame and never advanced the start. With the guard gone, the cut
        // still advances the start over multiple frames (the second frame
        // has 20 ms frames in the segment, so the cut picks one and the
        // start finally moves), so the feed is covered.
        let mut seg = Segmenter::new(SegmenterConfig {
            commit_pause_ms: 350,
            max_segment_secs: 1,
        });
        let mut first_start: Option<usize> = None;
        let mut last_start: Option<usize> = None;
        let mut ready = 0;
        // Feed 4 oversized frames (8 s total, 4x the 1 s max).
        for _ in 0..4 {
            for SegmentEvent::Ready(s) in seg.push(&vec![0.5f32; 32_000], 0.9) {
                ready += 1;
                if first_start.is_none() {
                    first_start = Some(s.start_sample);
                }
                last_start = Some(s.start_sample);
            }
        }
        assert!(
            ready >= 2,
            "oversized frames must still cut repeatedly; got {ready}"
        );
        // The start must have advanced: the deleted guard kept it stuck at
        // 0 forever (351 cuts, 350 non-advancing starts on the probe).
        assert!(
            last_start.unwrap() > first_start.unwrap(),
            "the segment start must advance over multiple frames; first {:?} last {:?}",
            first_start,
            last_start
        );
        // The tail must hold audio (the feed is covered, not lost).
        let tail = seg.flush().expect("the tail must flush");
        assert!(
            tail.end_sample - tail.start_sample > 0,
            "the flushed tail must hold audio"
        );
    }

    #[test]
    fn forced_cut_covers_most_of_the_take() {
        let mut seg = Segmenter::new(SegmenterConfig {
            commit_pause_ms: 350,
            max_segment_secs: 1,
        });
        let mut committed = 0usize;
        for frame in quieting_frames(400) {
            for SegmentEvent::Ready(s) in seg.push(&frame, 0.9) {
                committed += s.end_sample - s.start_sample;
            }
        }
        let total = 400 * 320;
        // The uncommitted tail is at most one max segment (1 s = 16 000
        // samples); everything else must be covered by a commit.
        assert!(
            committed > total - 16_000,
            "the cuts must cover the take; committed {committed} of {total} samples"
        );
    }

    // VAD-1: pause-aware streaming policy.

    /// Feed `ms` of 32 ms frames at a constant probability and amplitude.
    fn feed(seg: &mut Segmenter, ms: usize, prob: f32, amp: f32, out: &mut Vec<Segment>) {
        for _ in 0..(ms * 16 / 512) {
            for SegmentEvent::Ready(s) in seg.push(&vec![amp; 512], prob) {
                out.push(s);
            }
        }
    }

    fn pause_aware() -> Segmenter {
        Segmenter::new(SegmenterConfig::default()).with_pause_policy(PausePolicy::default())
    }

    #[test]
    fn pause_aware_ignores_pauses_before_the_minimum_length() {
        // 2 s speech, 500 ms pause, 2 s speech, 500 ms pause: both pauses
        // come before 6 s, so nothing commits (legacy mode would cut twice).
        let mut seg = pause_aware();
        let mut out = Vec::new();
        for _ in 0..2 {
            feed(&mut seg, 2_016, 0.95, 0.3, &mut out);
            feed(&mut seg, 512, 0.02, 0.001, &mut out);
        }
        assert!(out.is_empty(), "short segments must not commit: {out:?}");
    }

    #[test]
    fn pause_aware_cuts_mid_pause_after_the_minimum_and_stays_contiguous() {
        // 7 s speech, 600 ms pause, 3 s speech, then flush.
        let mut seg = pause_aware();
        let mut out = Vec::new();
        feed(&mut seg, 7_008, 0.95, 0.3, &mut out);
        feed(&mut seg, 608, 0.02, 0.001, &mut out);
        feed(&mut seg, 3_008, 0.95, 0.3, &mut out);
        assert_eq!(out.len(), 1, "one pause commit: {out:?}");
        let s = out[0];
        let speech_end = 7_008 * 16;
        assert_eq!(s.start_sample, 0);
        // The cut sits inside the pause, not at its first sample.
        assert!(s.end_sample > speech_end && s.end_sample < speech_end + 608 * 16);
        assert_eq!(s.next_start_sample, s.end_sample);
        // The tail starts exactly at the cut: no gap, no overlap.
        let tail = seg.flush().expect("tail");
        assert_eq!(tail.start_sample, s.end_sample);
        assert_eq!(tail.end_sample, (7_008 + 608 + 3_008) * 16);
    }

    #[test]
    fn pause_aware_segments_tile_a_long_take_and_respect_the_hard_cap() {
        // 60 s: 4.5 s phrases separated by 400 ms pauses. Every segment is
        // under the 12 s cap, cuts land on pauses, and the segments plus
        // the flushed tail tile the whole take exactly once.
        let mut seg = pause_aware();
        let mut out = Vec::new();
        let mut total = 0;
        while total < 60_000 {
            feed(&mut seg, 4_512, 0.97, 0.3, &mut out);
            feed(&mut seg, 416, 0.03, 0.001, &mut out);
            total += 4_512 + 416;
        }
        out.extend(seg.flush());
        assert!(
            out.len() >= 5,
            "a 60 s take must cut on pauses: {}",
            out.len()
        );
        let mut at = 0;
        for s in &out {
            assert_eq!(s.start_sample, at, "segments must tile: {out:?}");
            assert!(s.end_sample - s.start_sample <= 12 * 16_000, "cap: {s:?}");
            at = s.end_sample;
        }
        assert_eq!(at, seg.next_sample, "the whole take is covered");
        // Pause commits, not forced cuts: each cut is inside a pause.
        let period = (4_512 + 416) * 16;
        for s in &out[..out.len() - 1] {
            let phase = s.end_sample % period;
            assert!(
                phase >= 4_512 * 16,
                "cut {} is not in a pause",
                s.end_sample
            );
        }
    }

    #[test]
    fn forced_cut_prefers_a_vad_pause_over_a_quiet_speech_frame() {
        // Continuous speech to the 12 s cap, except one 96 ms VAD pause at
        // 11 s that is LOUDER (noise) than a whispered speech frame at
        // 11.5 s. The cut must land on the pause.
        let mut seg = Segmenter::new(SegmenterConfig::default());
        let mut out = Vec::new();
        feed(&mut seg, 11_008, 0.95, 0.3, &mut out);
        feed(&mut seg, 96, 0.05, 0.05, &mut out);
        feed(&mut seg, 384, 0.95, 0.3, &mut out);
        feed(&mut seg, 32, 0.95, 0.01, &mut out);
        feed(&mut seg, 1_024, 0.95, 0.3, &mut out);
        assert!(!out.is_empty(), "the cap must force a cut");
        let cut = out[0].next_start_sample;
        assert!(
            (11_008 * 16..(11_008 + 96) * 16).contains(&cut),
            "cut at {cut} is not inside the VAD pause"
        );
    }

    #[test]
    fn pause_aware_takes_a_short_pause_near_the_cap() {
        // Fluent speech with only 160 ms pauses: none commits before 10 s,
        // the first one after 10 s does (no forced mid-word cut at 12 s).
        let mut seg = pause_aware();
        let mut out = Vec::new();
        let mut t = 0;
        while t < 12_000 && out.is_empty() {
            feed(&mut seg, 1_504, 0.95, 0.3, &mut out);
            feed(&mut seg, 160, 0.02, 0.001, &mut out);
            t += 1_664;
        }
        assert_eq!(out.len(), 1, "one late pause commit: {out:?}");
        let s = out[0];
        assert_eq!(
            s.end_sample, s.next_start_sample,
            "a pause commit, not a forced cut"
        );
        let secs = s.end_sample as f64 / 16_000.0;
        assert!((10.0..12.0).contains(&secs), "cut at {secs:.2} s");
    }
}
