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
use super::resources::WAV_INTEGRATED_WAVES;
use super::wavetable_oscillator::{Differentiator, WAVE_STRIDE, hermite};
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer};

const NUM_BANKS: usize = 4;
const NUM_WAVES_PER_BANK: usize = 64;
const NUM_WAVES: usize = 192;
const TABLE_SIZE_F: f32 = 128.0;

const NUM_CELLS: usize = NUM_BANKS * NUM_WAVES_PER_BANK;

/// Which stored wave each grid cell (bank, row, column) plays: the first
/// three banks in order, the fourth a reshuffle of all of them.
const fn wave_index(cell: usize) -> usize {
    let bank = cell / NUM_WAVES_PER_BANK;
    if bank == NUM_BANKS - 1 {
        cell * 101 % NUM_WAVES
    } else {
        cell
    }
}

/// Where each grid cell's wave starts in [`WAV_INTEGRATED_WAVES`], so no
/// read works out the fourth bank's reshuffle.
const CELL_OFFSETS: [usize; NUM_CELLS] = {
    let mut offsets = [0; NUM_CELLS];
    let mut cell = 0;
    while cell < NUM_CELLS {
        offsets[cell] = wave_index(cell) * WAVE_STRIDE;
        cell += 1;
    }
    offsets
};

/// The eight waves around a grid point, x fastest, then y, then z.
const CORNERS: usize = 8;

/// Where the eight corner waves of the grid point at column `x` and row
/// `y` start, between banks `z0` and `z1`.
fn corner_offsets(x: i32, y: i32, z0: i32, z1: i32) -> [usize; CORNERS] {
    let mut offsets = [0; CORNERS];
    for (k, offset) in offsets.iter_mut().enumerate() {
        let k = k as i32;
        let z = if k & 4 == 0 { z0 } else { z1 };
        let cell = x + (k & 1) + (y + ((k >> 1) & 1)) * 8 + z * NUM_WAVES_PER_BANK as i32;
        *offset = CELL_OFFSETS[cell as usize];
    }
    offsets
}

/// The eight corner waves starting at `offsets`, each read at
/// `p_integral + p_fractional` with [`hermite`]. The reads are lanes of
/// one loop, so they run side by side instead of one after another.
#[inline]
fn read_corners(
    offsets: &[usize; CORNERS],
    p_integral: usize,
    p_fractional: f32,
) -> [f32; CORNERS] {
    let mut xm1 = [0.0; CORNERS];
    let mut x0 = [0.0; CORNERS];
    let mut x1 = [0.0; CORNERS];
    let mut x2 = [0.0; CORNERS];
    for k in 0..CORNERS {
        let start = offsets[k] + p_integral;
        let points = &WAV_INTEGRATED_WAVES[start..start + 4];
        xm1[k] = f32::from(points[0]);
        x0[k] = f32::from(points[1]);
        x1[k] = f32::from(points[2]);
        x2[k] = f32::from(points[3]);
    }
    let mut out = [0.0; CORNERS];
    for k in 0..CORNERS {
        out[k] = hermite(xm1[k], x0[k], x1[k], x2[k], p_fractional);
    }
    out
}

/// `x` pushed away from `0.5` by `amount`, within `0.0..=1.0`.
#[inline]
fn clamp(x: f32, amount: f32) -> f32 {
    let x = (x - 0.5) * amount;
    constrain(x, -0.5, 0.5) + 0.5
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

    /// The x, y and z integrals `corners` was found for.
    corners_at: Option<[i32; 3]>,
    corners: [usize; CORNERS],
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
            corners_at: None,
            corners: [0; CORNERS],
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

            // The grid point moves only now and then: look its corner
            // waves up again when it does.
            let at = [x_integral, y_integral, z_integral];
            if self.corners_at != Some(at) {
                // Above the fourth bank, harmonics goes back down the banks.
                let fold = |z: i32| if z >= 4 { 7 - z } else { z };
                self.corners = corner_offsets(
                    x_integral,
                    y_integral,
                    fold(z_integral),
                    fold(z_integral + 1),
                );
                self.corners_at = Some(at);
            }
            let [
                x0y0z0,
                x1y0z0,
                x0y1z0,
                x1y1z0,
                x0y0z1,
                x1y0z1,
                x0y1z1,
                x1y1z1,
            ] = read_corners(&self.corners, p_integral as usize, p_fractional);

            let xy0z0 = x0y0z0 + (x1y0z0 - x0y0z0) * x_fractional;
            let xy1z0 = x0y1z0 + (x1y1z0 - x0y1z0) * x_fractional;
            let xyz0 = xy0z0 + (xy1z0 - xy0z0) * y_fractional;

            let xy0z1 = x0y0z1 + (x1y0z1 - x0y0z1) * x_fractional;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_run_x_then_y_then_z_and_the_fourth_bank_reshuffles() {
        // Column 2, row 5, banks 2 and 3: cells 170, 171, 178 and 179 play
        // their own waves; the fourth bank's 234, 235, 242 and 243 play
        // wave `cell * 101 % 192`.
        let offsets = corner_offsets(2, 5, 2, 3);
        let waves = offsets.map(|o| o / WAVE_STRIDE);
        assert_eq!(waves, [170, 171, 178, 179, 18, 119, 58, 159]);
    }
}
