//! Plaits' sine lookups and its recursive ("magic circle") quadrature
//! oscillator.
//!
//! Ported from `plaits/dsp/oscillator/sine_oscillator.h` and
//! `stmlib/dsp/rsqrt.h`. Copyright 2016 Emilie Gillet. MIT licence; see the
//! notice in [`crate::plaits`].

use super::dsp::{ParameterInterpolator, interpolate_wrap};
use super::resources::LUT_SINE;

/// Steps per cycle in [`LUT_SINE`].
const SINE_LUT_SIZE: f32 = 512.0;

/// `sin(2 pi phase)` from the table; `phase` wraps. Safe for `phase >= 0`.
#[inline]
pub(super) fn sine(phase: f32) -> f32 {
    interpolate_wrap(&LUT_SINE, phase, SINE_LUT_SIZE)
}

/// stmlib's `fast_rsqrt_carmack`: `1 / sqrt(x)` to about 0.2 %.
#[inline]
fn fast_rsqrt_carmack(x: f32) -> f32 {
    let i = 0x5f37_59df_u32.wrapping_sub(x.to_bits() >> 1);
    let y = f32::from_bits(i);
    let x2 = x * 0.5;
    y * (1.5 - (x2 * y * y))
}

/// A sine and cosine pair from a two-multiply recursion rather than a
/// table: Plaits' `FastSineOscillator` (its quadrature mode).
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

    /// `2 sin(pi f)`, approximated by a corrected cubic.
    #[inline]
    fn fast_2_sin(f: f32) -> f32 {
        let f_pi = f * std::f32::consts::PI;
        f_pi * (2.0 - (2.0 * 0.96 / 6.0) * f_pi * f_pi)
    }

    /// Renders `x.len()` samples of the cosine into `x` and the sine into
    /// `y`, at `frequency` (cycles per sample) and `amplitude`.
    pub(super) fn render_quadrature(
        &mut self,
        frequency: f32,
        amplitude: f32,
        x_out: &mut [f32],
        y_out: &mut [f32],
    ) {
        let (frequency, amplitude) = if frequency >= 0.25 {
            (0.25, 0.0)
        } else {
            (frequency, amplitude * (1.0 - frequency * 4.0))
        };

        let size = x_out.len();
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

        for (xo, yo) in x_out.iter_mut().zip(y_out.iter_mut()) {
            let e = epsilon.next();
            x += e * y;
            y -= e * x;
            let amplitude = am.next();
            *xo = x * amplitude;
            *yo = y * amplitude;
        }
        self.x = x;
        self.y = y;
        self.epsilon = epsilon.value();
        self.amplitude = am.value();
    }
}
