//! The stmlib and Plaits helpers every model uses: pitch conversion,
//! polyBLEP residuals, per-block parameter ramps, and the C++ comparison
//! and clamping idioms, written to round exactly as the C++ does.
//!
//! Ported from `stmlib/dsp/{dsp,units,polyblep,parameter_interpolator}.h`
//! and `plaits/dsp/{dsp.h,engine/engine.h}`. Copyright 2012-2017 Emilie
//! Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::tables::{LUT_PITCH_RATIO_HIGH, LUT_PITCH_RATIO_LOW};
use crate::synth::SAMPLE_RATE;

/// Frequency of MIDI note 9 (A0 x 2 = 55 Hz) in cycles per sample, at
/// nekomata's rate. Plaits derives it from the hardware's 47 872 Hz frame
/// clock; at a true 48 kHz that plays 4.6 cents sharp, so the port uses the
/// rate it runs at.
pub(super) const A0: f32 = (440.0 / 8.0) / SAMPLE_RATE as f32;

/// Values smaller than this are flushed to zero (see [`flush_denormal`]).
/// Far below 24-bit audio (6e-8) and far above the subnormal range (1e-38).
const DENORMAL_THRESHOLD: f32 = 1e-15;

/// `x` as Plaits' `MAKE_INTEGRAL_FRACTIONAL` splits it: the integral part
/// truncated toward zero, and the rest.
#[inline]
pub(super) fn integral_fractional(x: f32) -> (i32, f32) {
    let integral = x as i32;
    (integral, x - integral as f32)
}

/// `x` clamped to `lo..=hi` as stmlib's `CONSTRAIN` does.
#[inline]
pub(super) fn constrain(x: f32, lo: f32, hi: f32) -> f32 {
    if x < lo {
        lo
    } else if x > hi {
        hi
    } else {
        x
    }
}

/// `std::max(a, b)`.
#[inline]
pub(super) fn max(a: f32, b: f32) -> f32 {
    if a < b { b } else { a }
}

/// `std::min(a, b)`.
#[inline]
pub(super) fn min(a: f32, b: f32) -> f32 {
    if b < a { b } else { a }
}

/// Zero for a value too small to hear, else the value. Models call it on
/// state that decays toward zero (feedback loops, decay tails), where a
/// value would otherwise sink into the subnormal range: subnormal math is
/// many times slower on most CPUs, and wasm has no flush-to-zero mode.
#[inline]
pub(super) fn flush_denormal(x: f32) -> f32 {
    if x.abs() < DENORMAL_THRESHOLD { 0.0 } else { x }
}

/// stmlib's `SoftLimit`: a cheap saturating curve, linear near zero and
/// reaching ±1 at ±3.
#[inline]
pub(super) fn soft_limit(x: f32) -> f32 {
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

/// stmlib's `SoftClip`: [`soft_limit`] clamped to ±1 beyond ±3.
#[inline]
pub(super) fn soft_clip(x: f32) -> f32 {
    if x < -3.0 {
        -1.0
    } else if x > 3.0 {
        1.0
    } else {
        soft_limit(x)
    }
}

/// stmlib's `Interpolate`: `table` read at `index * size`, linearly
/// interpolated. `index` must keep the read inside the table.
#[inline]
pub(super) fn interpolate(table: &[f32], index: f32, size: f32) -> f32 {
    let (integral, fractional) = integral_fractional(index * size);
    let a = table[integral as usize];
    let b = table[integral as usize + 1];
    a + (b - a) * fractional
}

/// stmlib's `InterpolateWrap`: [`interpolate`] with `index` wrapped into
/// `0.0..1.0` first. Safe for `index >= 0`.
#[inline]
pub(super) fn interpolate_wrap(table: &[f32], index: f32, size: f32) -> f32 {
    let index = index - (index as i32) as f32;
    interpolate(table, index, size)
}

/// The frequency ratio of an interval in semitones, from stmlib's tables.
/// Exact to the tables in `-128.0..128.0`; outside it the index clamps.
#[inline]
pub(super) fn semitones_to_ratio(semitones: f32) -> f32 {
    let (integral, fractional) = integral_fractional(semitones + 128.0);
    let high = LUT_PITCH_RATIO_HIGH[integral.clamp(0, 255) as usize];
    let low = LUT_PITCH_RATIO_LOW[((fractional * 256.0) as i32).clamp(0, 255) as usize];
    high * low
}

/// A MIDI note's frequency in cycles per sample (57 = A3 = 220 Hz).
#[inline]
pub(super) fn note_to_frequency(midi_note: f32) -> f32 {
    let note = constrain(midi_note - 9.0, -128.0, 127.0);
    A0 * 0.25 * semitones_to_ratio(note)
}

/// `x` held to `0.0..=1.0`, a value that is no number counting as `0`: a
/// **send** level or setting, which a NaN would otherwise poison.
#[inline]
pub(crate) fn unit(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The MIDI note (fractional) of a frequency in Hz: [`note_to_frequency`]'s
/// inverse, for the mixer's Hz pitches.
#[inline]
pub(crate) fn hz_to_note(freq_hz: f32) -> f32 {
    69.0 + 12.0 * (freq_hz / 440.0).log2()
}

/// Plaits' sample rate (`kSampleRate`) as its time constants use it.
pub(super) const SAMPLE_RATE_HZ: f32 = SAMPLE_RATE as f32;

/// polyBLEP residual on the sample of a step at fractional time `t`.
#[inline]
pub(super) fn this_blep_sample(t: f32) -> f32 {
    0.5 * t * t
}

/// polyBLEP residual on the sample after a step at fractional time `t`.
#[inline]
pub(super) fn next_blep_sample(t: f32) -> f32 {
    let t = 1.0 - t;
    -0.5 * t * t
}

/// Integrated polyBLEP residual (a slope change) on the next sample.
#[inline]
pub(super) fn next_integrated_blep_sample(t: f32) -> f32 {
    let t1 = 0.5 * t;
    let t2 = t1 * t1;
    let t4 = t2 * t2;
    0.1875 - t1 + 1.5 * t2 - t4
}

/// Integrated polyBLEP residual (a slope change) on this sample.
#[inline]
pub(super) fn this_integrated_blep_sample(t: f32) -> f32 {
    next_integrated_blep_sample(1.0 - t)
}

/// A parameter ramped linearly across one block, from its value at the end
/// of the last block to this block's target: stmlib's
/// `ParameterInterpolator`. Where the C++ writes the value back through a
/// pointer when it goes out of scope, the port reads [`value`](Self::value)
/// back into the model's state after the loop.
pub(super) struct ParameterInterpolator {
    value: f32,
    increment: f32,
}

impl ParameterInterpolator {
    #[inline]
    pub(super) fn new(state: f32, new_value: f32, size: usize) -> Self {
        Self {
            value: state,
            increment: (new_value - state) / size as f32,
        }
    }

    #[inline]
    pub(super) fn next(&mut self) -> f32 {
        self.value += self.increment;
        self.value
    }

    /// Where the ramp has got to: the state to store for the next block.
    #[inline]
    pub(super) fn value(&self) -> f32 {
        self.value
    }

    /// The ramp `t` of a sample past where it has got to, without moving
    /// it (for events between samples).
    #[inline]
    pub(super) fn subsample(&self, t: f32) -> f32 {
        self.value + self.increment * t
    }
}

/// `table` read at `index` with 4-point Hermite interpolation: stmlib's
/// `InterpolateHermite`. `table[0]` is the point before index `0.0`, so
/// the C++ call on `table + 1` passes the whole table here.
#[inline]
pub(super) fn interpolate_hermite(table: &[f32], index: f32, size: f32) -> f32 {
    let (integral, f) = integral_fractional(index * size);
    let i = integral as usize;
    let xm1 = table[i];
    let x0 = table[i + 1];
    let x1 = table[i + 2];
    let x2 = table[i + 3];
    let c = (x1 - xm1) * 0.5;
    let v = x0 - x1;
    let w = c + v;
    let a = w + v + (x2 - x0) * 0.5;
    let b_neg = w + a;
    (((a * f) - b_neg) * f + c) * f + x0
}

/// stmlib's `ONE_POLE`: moves `state` toward `input` by `coefficient`.
#[inline]
pub(super) fn one_pole(state: &mut f32, input: f32, coefficient: f32) {
    *state += coefficient * (input - *state);
}

/// Snaps a `0.0..=1.0` control to one of a few steps, with hysteresis so a
/// control resting on a boundary doesn't flicker between two. stmlib's
/// `HysteresisQuantizer2`.
pub(super) struct HysteresisQuantizer {
    num_steps: i32,
    hysteresis: f32,
    scale: f32,
    offset: f32,
    quantized_value: i32,
}

impl HysteresisQuantizer {
    /// `symmetric` puts the first and last steps' centres at the ends of
    /// the range rather than half a step in.
    pub(super) fn new(num_steps: i32, hysteresis: f32, symmetric: bool) -> Self {
        Self {
            num_steps,
            hysteresis,
            scale: if symmetric { num_steps - 1 } else { num_steps } as f32,
            offset: if symmetric { 0.0 } else { -0.5 },
            quantized_value: 0,
        }
    }

    /// The step `value` falls on, `0..num_steps`.
    #[inline]
    pub(super) fn process(&mut self, value: f32) -> i32 {
        let mut value = value * self.scale;
        value += self.offset;
        let hysteresis_sign = if value > self.quantized_value as f32 {
            -1.0
        } else {
            1.0
        };
        let q =
            ((value + hysteresis_sign * self.hysteresis + 0.5) as i32).clamp(0, self.num_steps - 1);
        self.quantized_value = q;
        q
    }

    /// The step last returned.
    #[inline]
    pub(super) fn quantized_value(&self) -> i32 {
        self.quantized_value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_57_is_220_hz() {
        let hz = note_to_frequency(57.0) * SAMPLE_RATE as f32;
        assert!((hz - 220.0).abs() < 0.01, "{hz}");
        assert!((hz_to_note(220.0) - 57.0).abs() < 1e-4);
    }

    #[test]
    fn values_too_small_to_hear_flush_to_zero() {
        assert_eq!(flush_denormal(1e-30), 0.0);
        assert_eq!(flush_denormal(-1e-40), 0.0);
        assert_eq!(flush_denormal(1e-6), 1e-6);
        assert_eq!(flush_denormal(-0.5), -0.5);
    }
}
