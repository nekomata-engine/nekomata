//! Wavetable (`synth.WAVETABLE`): a grid of single-cycle waves, 8 by 8 in
//! each of four banks, read smoothly between neighbours. Timbre and morph
//! pick a column and a row, harmonics a bank; the top half of harmonics
//! goes back down the banks and snaps between waves instead of blending.
//! The aux output is the same sound at 5-bit resolution.
//!
//! Ported from `plaits/dsp/engine/wavetable_engine.{h,cc}`. Plaits' fourth
//! bank is a fixed reshuffle of the other three (its user-loadable bank
//! is not ported). Copyright 2016 Emilie Gillet. MIT licence; see the
//! notice in [`crate::plaits`].

use super::dsp::{
    A0, ParameterInterpolator, constrain, integral_fractional, max, min, note_to_frequency,
    one_pole,
};
use super::wavetable_oscillator::{Differentiator, interpolate_wave_hermite, wave};
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer};

const NUM_BANKS: usize = 4;
const NUM_WAVES_PER_BANK: usize = 64;
const NUM_WAVES: usize = 192;
const TABLE_SIZE_F: f32 = 128.0;

/// Which stored wave each grid cell (bank, row, column) plays: the first
/// three banks in order, the fourth a reshuffle of all of them.
fn wave_index(cell: usize) -> usize {
    let bank = cell / NUM_WAVES_PER_BANK;
    if bank == NUM_BANKS - 1 {
        cell * 101 % NUM_WAVES
    } else {
        cell
    }
}

/// `x` pushed away from `0.5` by `amount`, within `0.0..=1.0`.
#[inline]
fn clamp(x: f32, amount: f32) -> f32 {
    let x = (x - 0.5) * amount;
    constrain(x, -0.5, 0.5) + 0.5
}

#[inline]
fn read_wave(x: i32, y: i32, z: i32, phase_integral: i32, phase_fractional: f32) -> f32 {
    let cell = (x + y * 8 + z * NUM_WAVES_PER_BANK as i32) as usize;
    interpolate_wave_hermite(wave(wave_index(cell)), phase_integral, phase_fractional)
}

pub(super) struct Wavetable {
    phase: f32,

    x_pre_lp: f32,
    y_pre_lp: f32,
    z_pre_lp: f32,

    x_lp: f32,
    y_lp: f32,
    z_lp: f32,

    previous_x: f32,
    previous_y: f32,
    previous_z: f32,
    previous_f0: f32,

    diff_out: Differentiator,
}

impl ModelDsp for Wavetable {
    const OUT_GAIN: f32 = 0.6;
    const AUX_GAIN: f32 = 0.6;

    fn new(_work: &mut WorkAllocator) -> Self {
        Self {
            phase: 0.0,
            x_pre_lp: 0.0,
            y_pre_lp: 0.0,
            z_pre_lp: 0.0,
            x_lp: 0.0,
            y_lp: 0.0,
            z_lp: 0.0,
            previous_x: 0.0,
            previous_y: 0.0,
            previous_z: 0.0,
            previous_f0: A0,
            diff_out: Differentiator::new(),
        }
    }

    fn render(
        &mut self,
        params: &BlockParams,
        out: &mut [f32],
        aux: &mut [f32],
        _work: &mut WorkBuffer,
    ) {
        let c = &params.controls;
        let size = out.len();
        let f0 = note_to_frequency(c.note);

        one_pole(&mut self.x_pre_lp, c.timbre * 6.9999, 0.2);
        one_pole(&mut self.y_pre_lp, c.morph * 6.9999, 0.2);
        one_pole(&mut self.z_pre_lp, c.harmonics * 6.9999, 0.05);

        let x = self.x_pre_lp;
        let y = self.y_pre_lp;
        let z = self.z_pre_lp;

        let quantization = min(max(z - 3.0, 0.0), 1.0);
        let lp_coefficient = min(max(2.0 * f0 * (4.0 - 3.0 * quantization), 0.01), 0.1);

        let (x_integral, mut x_fractional) = integral_fractional(x);
        let (y_integral, mut y_fractional) = integral_fractional(y);
        let (z_integral, mut z_fractional) = integral_fractional(z);

        x_fractional += quantization * (clamp(x_fractional, 16.0) - x_fractional);
        y_fractional += quantization * (clamp(y_fractional, 16.0) - y_fractional);
        z_fractional += quantization * (clamp(z_fractional, 16.0) - z_fractional);

        let mut x_modulation =
            ParameterInterpolator::new(self.previous_x, x_integral as f32 + x_fractional, size);
        let mut y_modulation =
            ParameterInterpolator::new(self.previous_y, y_integral as f32 + y_fractional, size);
        let mut z_modulation =
            ParameterInterpolator::new(self.previous_z, z_integral as f32 + z_fractional, size);
        let mut f0_modulation = ParameterInterpolator::new(self.previous_f0, f0, size);

        for (o, a) in out.iter_mut().zip(aux.iter_mut()) {
            let f0 = f0_modulation.next();

            let gain = (1.0 / (f0 * 131_072.0)) * (0.95 - f0);
            let cutoff = min(TABLE_SIZE_F * f0, 1.0);

            one_pole(&mut self.x_lp, x_modulation.next(), lp_coefficient);
            one_pole(&mut self.y_lp, y_modulation.next(), lp_coefficient);
            one_pole(&mut self.z_lp, z_modulation.next(), lp_coefficient);

            let (x_integral, x_fractional) = integral_fractional(self.x_lp);
            let (y_integral, y_fractional) = integral_fractional(self.y_lp);
            let (z_integral, z_fractional) = integral_fractional(self.z_lp);

            self.phase += f0;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }

            let (p_integral, p_fractional) = integral_fractional(self.phase * TABLE_SIZE_F);

            let x0 = x_integral;
            let x1 = x_integral + 1;
            let y0 = y_integral;
            let y1 = y_integral + 1;
            // Above the fourth bank, harmonics goes back down the banks.
            let z0 = if z_integral >= 4 {
                7 - z_integral
            } else {
                z_integral
            };
            let z1 = if z_integral + 1 >= 4 {
                7 - (z_integral + 1)
            } else {
                z_integral + 1
            };

            let x0y0z0 = read_wave(x0, y0, z0, p_integral, p_fractional);
            let x1y0z0 = read_wave(x1, y0, z0, p_integral, p_fractional);
            let xy0z0 = x0y0z0 + (x1y0z0 - x0y0z0) * x_fractional;

            let x0y1z0 = read_wave(x0, y1, z0, p_integral, p_fractional);
            let x1y1z0 = read_wave(x1, y1, z0, p_integral, p_fractional);
            let xy1z0 = x0y1z0 + (x1y1z0 - x0y1z0) * x_fractional;

            let xyz0 = xy0z0 + (xy1z0 - xy0z0) * y_fractional;

            let x0y0z1 = read_wave(x0, y0, z1, p_integral, p_fractional);
            let x1y0z1 = read_wave(x1, y0, z1, p_integral, p_fractional);
            let xy0z1 = x0y0z1 + (x1y0z1 - x0y0z1) * x_fractional;

            let x0y1z1 = read_wave(x0, y1, z1, p_integral, p_fractional);
            let x1y1z1 = read_wave(x1, y1, z1, p_integral, p_fractional);
            let xy1z1 = x0y1z1 + (x1y1z1 - x0y1z1) * x_fractional;

            let xyz1 = xy0z1 + (xy1z1 - xy0z1) * y_fractional;

            let mix = xyz0 + (xyz1 - xyz0) * z_fractional;
            let mix = self.diff_out.process(cutoff, mix) * gain;
            *o = mix;
            *a = ((mix * 32.0) as i32) as f32 / 32.0;
        }
        self.previous_x = x_modulation.value();
        self.previous_y = y_modulation.value();
        self.previous_z = z_modulation.value();
        self.previous_f0 = f0_modulation.value();
    }
}
