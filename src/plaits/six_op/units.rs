//! The DX7's conversions from its 0-99 parameter values to rates, levels
//! and ratios, the fast powers of two the 6-op FM model runs on, and the
//! sine lookups its operators and LFO read.
//!
//! Ported from `plaits/dsp/fm/dx_units.{h,cc}`,
//! `plaits/dsp/oscillator/sine_oscillator.h` and `stmlib/dsp/{dsp,units}.h`.
//! Copyright 2021 Emilie Gillet. MIT licence; see the notice in
//! [`crate::plaits`].

// The tables are Plaits', digit for digit.
#![allow(clippy::excessive_precision)]

use super::super::dsp::{integral_fractional, min, semitones_to_ratio};
use super::dx7::Dx7Voice;
use super::sine_table::LUT_SINE;

/// Semitones of each coarse frequency setting (ratio 0.5, 1, 2, 3...).
const LUT_COARSE: [f32; 32] = [
    -12.000000, 0.000000, 12.000000, 19.019550, 24.000000, 27.863137, 31.019550, 33.688259,
    36.000000, 38.039100, 39.863137, 41.513180, 43.019550, 44.405276, 45.688259, 46.882687,
    48.000000, 49.049554, 50.039100, 50.975130, 51.863137, 52.707809, 53.513180, 54.282743,
    55.019550, 55.726274, 56.405276, 57.058650, 57.688259, 58.295772, 58.882687, 59.450356,
];

const LUT_AMP_MOD_SENSITIVITY: [f32; 4] = [0.0, 0.2588, 0.4274, 1.0];

const LUT_PITCH_MOD_SENSITIVITY: [f32; 8] = [
    0.0, 0.0781250, 0.1562500, 0.2578125, 0.4296875, 0.7187500, 1.1953125, 2.0,
];

const LUT_CUBE_ROOT: [f32; 17] = [
    0.0,
    0.39685062976,
    0.50000000000,
    0.57235744065,
    0.62996081605,
    0.67860466725,
    0.72112502092,
    0.75914745216,
    0.79370070937,
    0.82548197054,
    0.85498810729,
    0.88258719406,
    0.90856038354,
    0.93312785379,
    0.95646563396,
    0.97871693135,
    1.0,
];

/// The slowest LFO rate, in Hz.
const MIN_LFO_FREQUENCY: f32 = 0.005865;

/// `2^x` straight from the exponent bits: Plaits' `Pow2Fast<1>`.
#[inline]
pub(super) fn pow2_fast_1(x: f32) -> f32 {
    f32::from_bits(((1 << 23) as f32 * (127.0 + x)) as i32 as u32)
}

/// `2^x` with a quadratic for the fraction: Plaits' `Pow2Fast<2>`.
#[inline]
pub(super) fn pow2_fast_2(x: f32) -> f32 {
    let mut x_integral = x as i32;
    if x < 0.0 {
        x_integral -= 1;
    }
    let x = x - x_integral as f32;
    let r = 1.0 + x * (0.6565 + x * 0.3435);
    f32::from_bits((r.to_bits() as i32).wrapping_add(x_integral.wrapping_shl(23)) as u32)
}

/// stmlib's `SemitonesToRatioSafe`: [`semitones_to_ratio`] stepping by
/// ten octaves past its table's range.
#[inline]
pub(super) fn semitones_to_ratio_safe(mut semitones: f32) -> f32 {
    let mut scale = 1.0;
    while semitones > 120.0 {
        semitones -= 120.0;
        scale *= 1024.0;
    }
    while semitones < -120.0 {
        semitones += 120.0;
        scale *= 1.0 / 1024.0;
    }
    scale * semitones_to_ratio(semitones)
}

/// stmlib's `SoftClip`.
#[inline]
pub(super) fn soft_clip(x: f32) -> f32 {
    if x < -3.0 {
        -1.0
    } else if x > 3.0 {
        1.0
    } else {
        x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
    }
}

/// A sine at `phase` cycles (wrapped), interpolated: Plaits' `Sine`.
#[inline]
pub(super) fn sine(phase: f32) -> f32 {
    let index = phase - phase as i32 as f32;
    let (integral, fractional) = integral_fractional(index * 512.0);
    let a = LUT_SINE[integral as usize];
    let b = LUT_SINE[integral as usize + 1];
    a + (b - a) * fractional
}

/// A sine at a 32-bit `phase` shifted by `pm`, phase modulation of index
/// up to 32 either way: Plaits' `SinePM`.
#[inline]
pub(super) fn sine_pm(phase: u32, pm: f32) -> f32 {
    const MAX_UINT32: f32 = 4294967296.0;
    const MAX_INDEX: u32 = 32;
    const OFFSET: f32 = MAX_INDEX as f32;
    const SCALE: f32 = MAX_UINT32 / (MAX_INDEX * 2) as f32;
    let phase = phase.wrapping_add((((pm + OFFSET) * SCALE) as u32).wrapping_mul(MAX_INDEX * 2));
    let integral = (phase >> (32 - 9)) as usize;
    let fractional = (phase << 9) as f32 / MAX_UINT32;
    let a = LUT_SINE[integral];
    let b = LUT_SINE[integral + 1];
    a + (b - a) * fractional
}

/// An operator or envelope level from 0-99 to the complement of the DX7's
/// "TL" value (0 to 127).
#[inline]
pub(super) fn operator_level(level: u8) -> i32 {
    let tlc = level as i32;
    if level < 20 {
        if tlc < 15 {
            (tlc * (36 - tlc)) >> 3
        } else {
            27 + tlc
        }
    } else {
        tlc + 28
    }
}

/// A pitch envelope level from 0-99 to octaves (50 = none).
#[inline]
pub(super) fn pitch_envelope_level(level: u8) -> f32 {
    let l = (level as f32 - 50.0) / 32.0;
    let tail = (l + 0.02).abs() - 1.0;
    let tail = if tail < 0.0 { 0.0 } else { tail };
    l * (1.0 + tail * tail * 5.3056)
}

/// An operator envelope rate from 0-99 to a per-sample increment.
#[inline]
pub(super) fn operator_envelope_increment(rate: u8) -> f32 {
    let rate_scaled = (rate as i32 * 41) >> 6;
    let mantissa = 4 + (rate_scaled & 3);
    let exponent = 2 + (rate_scaled >> 2);
    (mantissa << exponent) as f32 / (1 << 24) as f32
}

/// A pitch envelope rate from 0-99 to a per-sample increment.
#[inline]
pub(super) fn pitch_envelope_increment(rate: u8) -> f32 {
    let r = rate as f32 * 0.01;
    (1.0 + 192.0 * r * (r * r * r * r + 0.3333)) / (21.3 * 44100.0)
}

/// An LFO rate from 0-99 to Hz.
#[inline]
pub(super) fn lfo_frequency(rate: u8) -> f32 {
    let mut rate_scaled = if rate == 0 {
        1
    } else {
        (rate as i32 * 165) >> 6
    };
    rate_scaled *= if rate_scaled < 160 {
        11
    } else {
        11 + ((rate_scaled - 160) >> 4)
    };
    rate_scaled as f32 * MIN_LFO_FREQUENCY
}

/// An LFO delay from 0-99 to the increments (in Hz) of its two halves.
#[inline]
pub(super) fn lfo_delay(delay: u8) -> [f32; 2] {
    if delay == 0 {
        [100000.0, 100000.0]
    } else {
        let d = 99 - delay as i32;
        let d = (16 + (d & 15)) << (1 + (d >> 4));
        [
            d as f32 * MIN_LFO_FREQUENCY,
            (d & 0xff80).max(0x80) as f32 * MIN_LFO_FREQUENCY,
        ]
    }
}

/// A velocity (`0.0..=1.0`) as the level offset a velocity sensitivity of 1
/// adds.
#[inline]
pub(super) fn normalize_velocity(velocity: f32) -> f32 {
    // stmlib's `Interpolate`; at velocity 1 the C++ reads one past the
    // table with a zero weight, which here reads the last entry alone.
    let (integral, fractional) = integral_fractional(velocity * 16.0);
    let i = integral as usize;
    let a = LUT_CUBE_ROOT[i];
    let b = LUT_CUBE_ROOT.get(i + 1).copied().unwrap_or(a);
    let cube_root = a + (b - a) * fractional;
    16.0 * (cube_root - 0.918)
}

/// How much faster a note's envelopes run at `rate_scaling` (0-7).
#[inline]
pub(super) fn rate_scaling(note: f32, rate_scaling: u8) -> f32 {
    pow2_fast_1(rate_scaling as f32 * (note * 0.33333 - 7.0) * 0.03125)
}

/// An operator's amplitude modulation sensitivity (0-3) as a depth.
#[inline]
pub(super) fn amp_mod_sensitivity(sensitivity: u8) -> f32 {
    LUT_AMP_MOD_SENSITIVITY[sensitivity as usize]
}

/// The voice's pitch modulation sensitivity (0-7) as a depth.
#[inline]
pub(super) fn pitch_mod_sensitivity(sensitivity: u8) -> f32 {
    LUT_PITCH_MOD_SENSITIVITY[sensitivity as usize]
}

/// An operator's keyboard level scaling: its level offset at `note`.
#[inline]
pub(super) fn keyboard_scaling(note: f32, op: &Operator) -> f32 {
    let x = note - op.break_point as f32 - 15.0;
    let curve = if x > 0.0 {
        op.right_curve
    } else {
        op.left_curve
    };
    let mut t = x.abs();
    if curve == 1 || curve == 2 {
        t = min(t * 0.010467, 1.0);
        t = t * t * t;
        t *= 96.0;
    }
    if curve < 2 {
        t = -t;
    }
    let depth = if x > 0.0 {
        op.right_depth
    } else {
        op.left_depth
    } as f32;
    t * depth * 0.02677
}

/// An operator's frequency: a ratio of the note's, or (negative) a fixed
/// frequency in Hz.
#[inline]
pub(super) fn frequency_ratio(op: &Operator) -> f32 {
    let detune = if op.mode == 0 && op.fine != 0 {
        1.0 + 0.01 * op.fine as f32
    } else {
        1.0
    };
    let mut base = if op.mode == 0 {
        LUT_COARSE[op.coarse as usize]
    } else {
        ((op.coarse & 3) as i32 * 100 + op.fine as i32) as f32 * 0.39864
    };
    base += (op.detune as f32 - 7.0) * 0.015;
    semitones_to_ratio_safe(base) * detune
}

/// One operator of a [`Patch`], its fields named.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Operator {
    pub rates: [u8; 4],
    pub levels: [u8; 4],
    pub break_point: u8,
    pub left_depth: u8,
    pub right_depth: u8,
    pub left_curve: u8,
    pub right_curve: u8,
    pub rate_scaling: u8,
    pub amp_mod_sensitivity: u8,
    pub velocity_sensitivity: u8,
    pub level: u8,
    pub mode: u8,
    pub coarse: u8,
    pub fine: u8,
    pub detune: u8,
}

/// The voice's LFO settings.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Modulations {
    pub rate: u8,
    pub delay: u8,
    pub pitch_mod_depth: u8,
    pub amp_mod_depth: u8,
    pub reset_phase: u8,
    pub waveform: u8,
    pub pitch_mod_sensitivity: u8,
}

/// A [`Dx7Voice`] with its fields named, as the model reads it: Plaits'
/// `fm::Patch`. Operator 6 is `op[0]`.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Patch {
    pub op: [Operator; 6],
    pub pitch_rates: [u8; 4],
    pub pitch_levels: [u8; 4],
    pub algorithm: u8,
    pub feedback: u8,
    pub reset_phase: u8,
    pub modulations: Modulations,
}

impl From<&Dx7Voice> for Patch {
    fn from(v: &Dx7Voice) -> Self {
        let b = v.vced();
        let mut op = [Operator::default(); 6];
        for (i, o) in op.iter_mut().enumerate() {
            let d = &b[i * 21..i * 21 + 21];
            *o = Operator {
                rates: [d[0], d[1], d[2], d[3]],
                levels: [d[4], d[5], d[6], d[7]],
                break_point: d[8],
                left_depth: d[9],
                right_depth: d[10],
                left_curve: d[11],
                right_curve: d[12],
                rate_scaling: d[13],
                amp_mod_sensitivity: d[14],
                velocity_sensitivity: d[15],
                level: d[16],
                mode: d[17],
                coarse: d[18],
                fine: d[19],
                detune: d[20],
            };
        }
        let g = &b[126..];
        Self {
            op,
            pitch_rates: [g[0], g[1], g[2], g[3]],
            pitch_levels: [g[4], g[5], g[6], g[7]],
            algorithm: g[8],
            feedback: g[9],
            reset_phase: g[10],
            modulations: Modulations {
                rate: g[11],
                delay: g[12],
                pitch_mod_depth: g[13],
                amp_mod_depth: g[14],
                reset_phase: g[15],
                waveform: g[16],
                pitch_mod_sensitivity: g[17],
            },
        }
    }
}
