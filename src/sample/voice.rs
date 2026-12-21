//! A sample part's playback on the audio thread: where it is in its
//! sample and how fast it moves. Forward, once, from the start to the
//! end, at the speed the note asks for, reading between frames with
//! linear interpolation. Lock-free, allocation-free and never panicking
//! (ADR 0002).
//!
//! Each frame [`SampleVoice::next_frame`] gives is the sample's sound
//! before the part's tone: the part then runs it through its filter and
//! level, as it runs a model's output.

use super::{SampleData, SampleSettings};
use crate::plaits::semitones_to_ratio;
use crate::synth::SAMPLE_RATE;

/// The note that plays a sample at the speed it was recorded: C4.
pub(crate) const ROOT_NOTE: f32 = 60.0;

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
}

impl SampleVoice {
    /// Playing nothing.
    pub(crate) const fn silent() -> Self {
        Self {
            data: None,
            pos: 0.0,
            rate_ratio: 1.0,
        }
    }

    /// At the start of `data`, for a part of `settings`.
    pub(crate) fn start(data: &'static SampleData, _settings: &SampleSettings) -> Self {
        Self {
            data: Some(data),
            pos: 0.0,
            rate_ratio: data.rate() as f32 / SAMPLE_RATE as f32,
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
    /// twice it), and moves on. `None` once the sample has run out.
    #[inline]
    pub(crate) fn next_frame(&mut self, note: f32) -> Option<(f32, f32)> {
        let data = self.data?;
        let speed = self.rate_ratio * semitones_to_ratio(note - ROOT_NOTE);
        let i = self.pos as usize;
        if i >= data.frames() || !speed.is_finite() {
            self.data = None;
            return None;
        }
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
