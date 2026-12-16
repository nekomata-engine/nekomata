//! Sine reads from Plaits' sine table: by phase in cycles, by 32-bit phase,
//! and with phase modulation.
//!
//! Ported from `plaits/dsp/oscillator/sine_oscillator.h`. Copyright 2016
//! Emilie Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::dsp::{interpolate, interpolate_wrap};
use super::resources::LUT_SINE;

const SINE_LUT_SIZE: f32 = 512.0;
const SINE_LUT_BITS: u32 = 9;

/// `sin(2 pi phase)` for any `phase >= 0.0` (it wraps).
#[inline]
pub(super) fn sine(phase: f32) -> f32 {
    interpolate_wrap(&LUT_SINE, phase, SINE_LUT_SIZE)
}

/// `sin(2 pi phase)` for `phase` in `0.0..1.25`, without wrapping.
#[inline]
pub(super) fn sine_no_wrap(phase: f32) -> f32 {
    interpolate(&LUT_SINE, phase, SINE_LUT_SIZE)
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
