//! Plaits' sine lookups, its table-lookup sine oscillator, and its
//! recursive ("magic circle") oscillator.
//!
//! Ported from `plaits/dsp/oscillator/sine_oscillator.h` and
//! `stmlib/dsp/rsqrt.h`. Copyright 2016 Emilie Gillet. MIT licence; see the
//! notice in [`crate::plaits`].

use super::dsp::{ParameterInterpolator, integral_fractional, interpolate, interpolate_wrap};
use super::resources::LUT_SINE;

/// Steps per cycle in [`LUT_SINE`].
const SINE_LUT_SIZE: f32 = 512.0;

/// `sin(2 pi phase)` from the table; `phase` wraps. Safe for `phase >= 0`.
#[inline]
pub(super) fn sine(phase: f32) -> f32 {
    interpolate_wrap(&LUT_SINE, phase, SINE_LUT_SIZE)
}

/// Bits of a 32-bit phase that index [`LUT_SINE`].
const SINE_LUT_BITS: u32 = 9;

/// `sin(2 pi phase)` for `phase` in `0.0..1.25`, without wrapping.
#[inline]
pub(super) fn sine_no_wrap(phase: f32) -> f32 {
    interpolate(&LUT_SINE, phase, SINE_LUT_SIZE)
}

/// [`sine_no_wrap`] for `phase` in `0.0..1.0`, bit for bit. The index is
/// masked into the table's first cycle, which `phase` keeps it in anyway,
/// so the lookup needs no bounds check.
#[inline]
pub(super) fn sine_below_one(phase: f32) -> f32 {
    let (integral, fractional) = integral_fractional(phase * SINE_LUT_SIZE);
    let i = integral as usize & 511;
    let a = LUT_SINE[i];
    let b = LUT_SINE[i + 1];
    a + (b - a) * fractional
}

/// [`sine`] for `phase` in `0.0..2.0`, bit for bit: one compare and
/// subtract in place of its float-to-int round trip.
#[inline]
pub(super) fn sine_below_two(phase: f32) -> f32 {
    sine_no_wrap(if phase >= 1.0 { phase - 1.0 } else { phase })
}

/// `phase` wrapped into `0.0..1.0`, as stmlib's `InterpolateWrap` does.
/// Safe for `phase >= 0`.
#[inline]
pub(super) fn wrap_phase(phase: f32) -> f32 {
    phase - (phase as i32) as f32
}

/// The sine at a 32-bit phase plus a phase modulation `pm` in cycles
/// (`-32.0..32.0`).
#[inline]
pub(super) fn sine_pm(phase: u32, pm: f32) -> f32 {
    const MAX_UINT32: f32 = 4_294_967_296.0;
    const MAX_INDEX: u32 = 32;
    const OFFSET: f32 = MAX_INDEX as f32;
    const SCALE: f32 = MAX_UINT32 / (MAX_INDEX * 2) as f32;

    let phase = phase.wrapping_add((((pm + OFFSET) * SCALE) as u32).wrapping_mul(MAX_INDEX * 2));
    let integral = (phase >> (32 - SINE_LUT_BITS)) as usize;
    let fractional = (phase << SINE_LUT_BITS) as f32 / MAX_UINT32;
    let a = LUT_SINE[integral];
    let b = LUT_SINE[integral + 1];
    a + (b - a) * fractional
}

/// The sine table entry at a 32-bit phase, uninterpolated.
#[inline]
pub(super) fn sine_raw(phase: u32) -> f32 {
    LUT_SINE[(phase >> (32 - SINE_LUT_BITS)) as usize]
}

/// stmlib's `fast_rsqrt_carmack`: `1 / sqrt(x)` to about 0.2 %.
#[inline]
fn fast_rsqrt_carmack(x: f32) -> f32 {
    let i = 0x5f37_59df_u32.wrapping_sub(x.to_bits() >> 1);
    let y = f32::from_bits(i);
    let x2 = x * 0.5;
    y * (1.5 - (x2 * y * y))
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

/// A sine and cosine pair from a two-multiply recursion rather than a
/// table: Plaits' `FastSineOscillator`.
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

    /// The block's ramps and the starting state, renormalised: the set-up
    /// both render modes share.
    fn start_block(
        &self,
        frequency: f32,
        amplitude: f32,
        size: usize,
    ) -> (ParameterInterpolator, ParameterInterpolator, f32, f32) {
        let (frequency, amplitude) = if frequency >= 0.25 {
            (0.25, 0.0)
        } else {
            (frequency, amplitude * (1.0 - frequency * 4.0))
        };
        let epsilon = ParameterInterpolator::new(self.epsilon, Self::fast_2_sin(frequency), size);
        let am = ParameterInterpolator::new(self.amplitude, amplitude, size);
        let mut x = self.x;
        let mut y = self.y;
        let norm = x * x + y * y;
        if norm <= 0.5 || norm >= 2.0 {
            let scale = fast_rsqrt_carmack(norm);
            x *= scale;
            y *= scale;
        }
        (epsilon, am, x, y)
    }

    fn end_block(
        &mut self,
        epsilon: &ParameterInterpolator,
        am: &ParameterInterpolator,
        x: f32,
        y: f32,
    ) {
        self.x = x;
        self.y = y;
        self.epsilon = epsilon.value();
        self.amplitude = am.value();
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
        let (mut epsilon, mut am, mut x, mut y) =
            self.start_block(frequency, amplitude, x_out.len());
        for (xo, yo) in x_out.iter_mut().zip(y_out.iter_mut()) {
            let e = epsilon.next();
            x += e * y;
            y -= e * x;
            let amplitude = am.next();
            *xo = x * amplitude;
            *yo = y * amplitude;
        }
        self.end_block(&epsilon, &am, x, y);
    }

    /// Adds `out.len()` samples of the cosine at `frequency`, ramping to
    /// `amplitude`, into `out`.
    pub(super) fn render_add(&mut self, frequency: f32, amplitude: f32, out: &mut [f32]) {
        let (mut epsilon, mut am, mut x, mut y) = self.start_block(frequency, amplitude, out.len());
        for o in out.iter_mut() {
            let e = epsilon.next();
            x += e * y;
            y -= e * x;
            *o += am.next() * x;
        }
        self.end_block(&epsilon, &am, x, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every phase step in `0.0..end`, and the float just above each.
    fn phases(end: f32) -> impl Iterator<Item = f32> {
        let steps = 1 << 16;
        (0..steps).flat_map(move |i| {
            let phase = end * i as f32 / steps as f32;
            let next = f32::from_bits(phase.to_bits() + 1);
            [phase, next].into_iter().filter(move |&p| p < end)
        })
    }

    #[test]
    fn a_phase_below_one_reads_the_same_sine_as_the_unwrapped_lookup() {
        for p in phases(1.0) {
            assert_eq!(
                sine_below_one(p).to_bits(),
                sine_no_wrap(p).to_bits(),
                "phase {p}"
            );
        }
    }

    #[test]
    fn a_phase_below_two_reads_the_same_sine_as_the_wrapping_lookup() {
        for p in phases(2.0) {
            assert_eq!(sine_below_two(p).to_bits(), sine(p).to_bits(), "phase {p}");
        }
    }

    #[test]
    fn a_wrapped_phase_reads_the_same_sine_as_the_wrapping_lookup() {
        for p in phases(16.0) {
            assert!((0.0..1.0).contains(&wrap_phase(p)), "phase {p}");
            assert_eq!(
                sine_below_one(wrap_phase(p)).to_bits(),
                sine(p).to_bits(),
                "phase {p}"
            );
        }
    }
}
