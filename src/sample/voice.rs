//! A sample part's playback on the audio thread: where it is in its
//! sample and how fast it moves. Forward, once, from the start to the
//! end, at the speed the note asks for, reading between frames with
//! linear interpolation, or, degraded, holding each frame it reads for
//! longer, with no interpolation. Lock-free, allocation-free and never
//! panicking (ADR 0002).
//!
//! Each frame [`SampleVoice::next_frame`] gives is the sample's sound
//! before the part's tone: the part then runs it through its filter and
//! level, as it runs a model's output.

use super::{SampleData, SampleSettings};
use crate::plaits::semitones_to_ratio;
use crate::synth::SAMPLE_RATE;

/// The note that plays a sample at the speed it was recorded: C4.
pub(crate) const ROOT_NOTE: f32 = 60.0;

/// How many octaves full degrade lowers the rate: each frame read is held
/// for `2^6 = 64` mixer samples, 750 Hz at 48 kHz.
const DEGRADE_OCTAVES: f32 = 6.0;

/// How many mixer samples a part at `degrade` (`0.0..=1.0`) holds each
/// frame it reads: 1 at 0, doubling each sixth of the way to 64 at 1.
pub(crate) fn hold_samples(degrade: f32) -> f32 {
    (DEGRADE_OCTAVES * degrade).exp2()
}

/// A sample part's place in its sample.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SampleVoice {
    /// The sample playing; `None` for a part that plays none, or one that
    /// has run out.
    data: Option<&'static SampleData>,
    /// Where it is, in frames from the start.
    pos: f64,
    /// How many frames a mixer sample moves at the recorded speed: the
    /// file's rate over the mixer's.
    rate_ratio: f32,
    /// The part's degrade before modulators.
    degrade: f32,
    /// The frame a degraded part holds, and how many mixer samples it
    /// holds it still; `0` reads a new one.
    held: (f32, f32),
    hold_left: f32,
}

impl SampleVoice {
    /// Playing nothing.
    pub(crate) const fn silent() -> Self {
        Self {
            data: None,
            pos: 0.0,
            rate_ratio: 1.0,
            degrade: 0.0,
            held: (0.0, 0.0),
            hold_left: 0.0,
        }
    }

    /// At the start of `data`, for a part of `settings`.
    pub(crate) fn start(data: &'static SampleData, settings: &SampleSettings) -> Self {
        Self {
            data: Some(data),
            rate_ratio: data.rate() as f32 / SAMPLE_RATE as f32,
            degrade: settings.degrade,
            ..Self::silent()
        }
    }

    /// Whether a sample is playing, not run out.
    pub(crate) fn is_playing(&self) -> bool {
        self.data.is_some()
    }

    /// Whether the sample has two channels.
    pub(crate) fn is_stereo(&self) -> bool {
        self.data.is_some_and(SampleData::is_stereo)
    }

    /// The next frame, left and right, at `note` (a fractional MIDI
    /// note: [`ROOT_NOTE`] plays the recorded speed, each octave up
    /// twice it), with the part's degrade moved by `degrade_offset`
    /// (its modulators), and moves on. `None` once the sample has run
    /// out.
    #[inline]
    pub(crate) fn next_frame(&mut self, note: f32, degrade_offset: f32) -> Option<(f32, f32)> {
        let data = self.data?;
        let speed = self.rate_ratio * semitones_to_ratio(note - ROOT_NOTE);
        let i = self.pos as usize;
        if i >= data.frames() || !speed.is_finite() {
            self.data = None;
            return None;
        }
        // A NaN offset plays undegraded rather than hold forever.
        let degrade = (self.degrade + degrade_offset).clamp(0.0, 1.0);
        if degrade > 0.0 {
            if self.hold_left <= 0.0 {
                self.held = data.frame(i);
                self.hold_left += hold_samples(degrade);
            }
            self.hold_left -= 1.0;
            self.pos += f64::from(speed);
            return Some(self.held);
        }
        self.hold_left = 0.0;
        let frac = (self.pos - i as f64) as f32;
        let (l0, r0) = data.frame(i);
        let (l1, r1) = if i + 1 < data.frames() {
            data.frame(i + 1)
        } else {
            (l0, r0)
        };
        self.pos += f64::from(speed);
        Some((l0 + (l1 - l0) * frac, r0 + (r1 - r0) * frac))
    }
}
