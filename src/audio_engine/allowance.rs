//! The **voice allowance** (ADR 0046): how many voices the mixer lets sound
//! on this device now. It starts at the voice limit, `MAX_VOICES`, and comes
//! down when the mix takes so much of its time that the next buffers would
//! be late, so a slow device plays fewer voices instead of crackling. It
//! goes back up when the mix is light again, and never under the voice
//! budget, which every target plays.
//!
//! The bookkeeping only: the audio callback times each buffer and hands the
//! time over, so this is tested without a clock.

use super::MAX_VOICES;
use crate::synth::SAMPLE_RATE;

/// The fewest voices the allowance goes down to: the voice budget (ADR
/// 0021), what a game can rely on.
pub(crate) const VOICE_BUDGET: usize = 16;

/// The share of real time the mix may take on average before voices go.
/// The rest is for the buffers that take longer than the average: on a
/// phone's slow cores the slowest 1% take a third more. On the web the
/// mixer shares the page's main thread with the game, so it gets less.
const HIGH: f32 = if cfg!(web) { 0.5 } else { 0.75 };

/// What the mix should come down to when voices go, as a share of
/// [`HIGH`]: low enough that the next note doesn't cost another voice.
const TARGET: f32 = 0.85;

/// Under this share of [`HIGH`], more voices are let in again.
const LOW: f32 = 0.7;

/// How many seconds the average looks back, about. Short, since every
/// buffer over real time is a crackle; long enough that a single late
/// buffer costs no voice.
const AVERAGE_SECONDS: f32 = 0.1;

/// The most one buffer counts for, as a share of real time. A buffer the
/// system interrupted says nothing about the voices.
const MOST_COUNTED: f32 = 2.0;

/// How many more voices are let in per second while the mix is light.
const REGAINED_PER_SECOND: f32 = 60.0;

/// The voice allowance and the average it follows.
pub(super) struct Allowance {
    /// The mix's average share of real time.
    load: f32,
    /// The voices let in, in fractions while it climbs.
    voices: f32,
}

impl Allowance {
    pub(super) const fn new() -> Self {
        Self {
            load: 0.0,
            voices: MAX_VOICES as f32,
        }
    }

    /// How many voices may sound.
    pub(super) fn voices(&self) -> usize {
        self.voices as usize
    }

    /// Counts a buffer of `frames` frames that took `seconds` to mix while
    /// `sounding` voices sounded. Returns how many of them have to go for
    /// the mixer to keep up, 0 nearly always.
    pub(super) fn count_buffer(&mut self, seconds: f32, frames: usize, sounding: usize) -> usize {
        if frames == 0 {
            return 0;
        }
        let duration = frames as f32 / SAMPLE_RATE as f32;
        let share = (seconds / duration).min(MOST_COUNTED);
        self.load += (share - self.load) * (1.0 - (-duration / AVERAGE_SECONDS).exp());
        if self.load > HIGH && sounding > VOICE_BUDGET {
            let keep = (sounding as f32 * TARGET * HIGH / self.load) as usize;
            let keep = keep.max(VOICE_BUDGET);
            self.voices = keep as f32;
            // The average still holds the buffers from before: it goes down
            // with the voices, or the next buffers would drop more of them.
            self.load *= keep as f32 / sounding as f32;
            return sounding - keep;
        }
        if self.load < LOW * HIGH {
            self.voices = (self.voices + REGAINED_PER_SECOND * duration).min(MAX_VOICES as f32);
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAMES: usize = 480;
    const BUFFER: f32 = FRAMES as f32 / SAMPLE_RATE as f32;

    /// Plays a game that wants `wanted` voices for `buffers` buffers, on a
    /// device where each takes `cost` of real time. Returns how many sound
    /// at the end, and how many buffers were late.
    fn play(a: &mut Allowance, wanted: usize, cost: f32, buffers: usize) -> (usize, usize) {
        let mut late = 0;
        let mut sounding = 0;
        for _ in 0..buffers {
            sounding = wanted.min(a.voices());
            let share = sounding as f32 * cost;
            late += usize::from(share > 1.0);
            sounding -= a.count_buffer(share * BUFFER, FRAMES, sounding);
        }
        (sounding, late)
    }

    #[test]
    fn a_device_that_keeps_up_plays_every_voice() {
        let mut a = Allowance::new();
        assert_eq!(play(&mut a, MAX_VOICES, 0.3 / 128.0, 1000), (MAX_VOICES, 0));
    }

    #[test]
    fn a_slow_device_settles_on_the_voices_it_can_play() {
        let mut a = Allowance::new();
        // Each voice takes 1.8%, as a light one on a Galaxy S23's slow cores.
        let (sounding, late) = play(&mut a, MAX_VOICES, 0.018, 1000);
        let load = sounding as f32 * 0.018;
        assert!((LOW * HIGH..=HIGH).contains(&load), "{load}");
        assert!(late <= 15, "{late} late buffers before it settled");
        assert_eq!(play(&mut a, MAX_VOICES, 0.018, 1000), (sounding, 0));
    }

    #[test]
    fn the_voice_budget_is_never_cut() {
        let mut a = Allowance::new();
        assert_eq!(play(&mut a, MAX_VOICES, 0.2, 1000).0, VOICE_BUDGET);
        assert_eq!(a.count_buffer(BUFFER * 10.0, FRAMES, 3), 0);
    }

    #[test]
    fn one_late_buffer_costs_no_voice() {
        let mut a = Allowance::new();
        play(&mut a, 40, 0.6 * HIGH / 40.0, 200);
        assert_eq!(a.count_buffer(BUFFER * 5.0, FRAMES, 40), 0);
        assert_eq!(play(&mut a, 40, 0.6 * HIGH / 40.0, 200).0, 40);
    }

    #[test]
    fn voices_come_back_when_the_mix_is_light_again() {
        let mut a = Allowance::new();
        let (few, _) = play(&mut a, MAX_VOICES, 0.018, 500);
        assert!(few < 64);
        // The audio thread moved to a fast core.
        assert_eq!(play(&mut a, MAX_VOICES, 0.002, 500), (MAX_VOICES, 0));
    }

    #[test]
    fn short_buffers_settle_like_long_ones() {
        for frames in [128, 192, 1024] {
            let mut a = Allowance::new();
            let duration = frames as f32 / SAMPLE_RATE as f32;
            let mut sounding = 0;
            for _ in 0..2000 {
                sounding = a.voices();
                sounding -= a.count_buffer(sounding as f32 * 0.018 * duration, frames, sounding);
            }
            let load = sounding as f32 * 0.018;
            assert!((LOW * HIGH..=HIGH).contains(&load), "{frames}: {load}");
        }
    }

    #[test]
    fn an_empty_buffer_changes_nothing() {
        let mut a = Allowance::new();
        assert_eq!(a.count_buffer(1.0, 0, MAX_VOICES), 0);
        assert_eq!(a.voices(), MAX_VOICES);
    }
}
