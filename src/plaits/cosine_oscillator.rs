//! A cosine from a two-pole resonator, without a table or `cos`: stmlib's
//! `CosineOscillator` in its approximate mode, for slow LFOs and for
//! spreading values along a cosine.
//!
//! Ported from `stmlib/dsp/cosine_oscillator.h`. Copyright 2014 Emilie
//! Gillet. MIT licence; see the notice in [`crate::plaits`].

#[derive(Debug, Clone, Copy)]
pub(super) struct CosineOscillator {
    y1: f32,
    y0: f32,
    iir_coefficient: f32,
}

impl CosineOscillator {
    /// An oscillator at `frequency` (cycles per sample), started: its
    /// first [`next`](Self::next) is `1.0`.
    pub(super) fn new(frequency: f32) -> Self {
        let mut sign = 16.0;
        let mut frequency = frequency - 0.25;
        if frequency < 0.0 {
            frequency = -frequency;
        } else if frequency > 0.5 {
            frequency -= 0.5;
        } else {
            sign = -16.0;
        }
        let iir_coefficient = sign * frequency * (1.0 - 2.0 * frequency);
        let initial_amplitude = iir_coefficient * 0.25;
        Self {
            y1: initial_amplitude,
            y0: 0.5,
            iir_coefficient,
        }
    }

    /// The current value, `0.0..=1.0`.
    #[inline]
    pub(super) fn value(&self) -> f32 {
        self.y1 + 0.5
    }

    /// Steps the oscillator; returns the value before the step,
    /// `0.0..=1.0`.
    #[inline]
    pub(super) fn next(&mut self) -> f32 {
        let temp = self.y0;
        self.y0 = self.iir_coefficient * self.y0 - self.y1;
        self.y1 = temp;
        temp + 0.5
    }
}
