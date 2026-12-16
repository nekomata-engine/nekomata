//! Sines from Plaits' table, and the two sine oscillators built on it.
//!
//! Ported from `plaits/dsp/oscillator/sine_oscillator.h`. Copyright 2016
//! Emilie Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::dsp::{ParameterInterpolator, fast_rsqrt_carmack, interpolate, interpolate_wrap};
use super::tables::LUT_SINE;

/// Table steps per cycle.
const SINE_LUT_SIZE: f32 = 512.0;

/// `sin(2π phase)` for any `phase >= 0`, which wraps: Plaits' `Sine`.
#[inline]
pub(super) fn sine(phase: f32) -> f32 {
    interpolate_wrap(&LUT_SINE, phase, SINE_LUT_SIZE)
}

/// `sin(2π phase)` for `phase` in `0.0..1.25`, without wrapping: Plaits'
/// `SineNoWrap`.
#[inline]
pub(super) fn sine_no_wrap(phase: f32) -> f32 {
    interpolate(&LUT_SINE, phase, SINE_LUT_SIZE)
}

/// A table-lookup sine oscillator (Plaits' `SineOscillator`).
#[derive(Debug, Clone, Copy)]
pub(super) struct SineOscillator {
    phase: f32,
}

impl SineOscillator {
    pub(super) fn new() -> Self {
        Self { phase: 0.0 }
    }

    #[inline]
    fn advance(&mut self, frequency: f32) {
        let frequency = if frequency >= 0.5 { 0.5 } else { frequency };
        self.phase += frequency;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
    }

    /// The next sample at `frequency` (cycles per sample).
    #[inline]
    pub(super) fn next(&mut self, frequency: f32) -> f32 {
        self.advance(frequency);
        sine_no_wrap(self.phase)
    }

    /// The next sample's sine and cosine at `frequency`, scaled by
    /// `amplitude`.
    #[inline]
    pub(super) fn next_quadrature(&mut self, frequency: f32, amplitude: f32) -> (f32, f32) {
        self.advance(frequency);
        (
            amplitude * sine_no_wrap(self.phase),
            amplitude * sine_no_wrap(self.phase + 0.25),
        )
    }
}

/// A sine from a rotating vector, no table: cheap, slightly detuned at high
/// pitches (Plaits' `FastSineOscillator`).
#[derive(Debug, Clone, Copy)]
pub(super) struct FastSineOscillator {
    x: f32,
    y: f32,
    epsilon: f32,
    amplitude: f32,
}

impl FastSineOscillator {
    pub(super) fn new() -> Self {
        Self {
            x: 1.0,
            y: 0.0,
            epsilon: 0.0,
            amplitude: 0.0,
        }
    }

    /// `2 sin(π f)` from a polynomial, without a call to `sin`.
    #[inline]
    fn fast_2_sin(f: f32) -> f32 {
        let f_pi = f * std::f32::consts::PI;
        f_pi * (2.0 - (2.0 * 0.96 / 6.0) * f_pi * f_pi)
    }

    /// Adds a block at `frequency`, ramping to `amplitude`, into `out`.
    pub(super) fn render_add(&mut self, frequency: f32, amplitude: f32, out: &mut [f32]) {
        let (frequency, amplitude) = if frequency >= 0.25 {
            (0.25, 0.0)
        } else {
            (frequency, amplitude * (1.0 - frequency * 4.0))
        };
        let size = out.len();
        let mut epsilon =
            ParameterInterpolator::new(self.epsilon, Self::fast_2_sin(frequency), size);
        let mut am = ParameterInterpolator::new(self.amplitude, amplitude, size);
        let mut x = self.x;
        let mut y = self.y;
        let norm = x * x + y * y;
        if norm <= 0.5 || norm >= 2.0 {
            let scale = fast_rsqrt_carmack(norm);
            x *= scale;
            y *= scale;
        }
        for o in out.iter_mut() {
            let e = epsilon.next();
            x += e * y;
            y -= e * x;
            *o += am.next() * x;
        }
        self.x = x;
        self.y = y;
        self.epsilon = epsilon.value();
        self.amplitude = am.value();
    }
}
