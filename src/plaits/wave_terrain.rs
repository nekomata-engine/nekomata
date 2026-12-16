//! Wave terrain (`synth.WAVE_TERRAIN`): a point circles over a landscape
//! of heights and the heights it passes over are the sound. Harmonics
//! picks the landscape (five made of sines, then three made of stacked
//! wavetables), timbre sets the circle's size, morph slides it sideways.
//! The aux output reads the heights through a sine, a brighter, folded
//! tone.
//!
//! Ported from `plaits/dsp/engine2/wave_terrain_engine.{h,cc}`, without the
//! user-loaded terrain. Copyright 2021 Emilie Gillet. MIT licence; see the
//! notice in [`crate::plaits`].

use super::dsp::{ParameterInterpolator, integral_fractional, max, min, note_to_frequency};
use super::resources::WAV_INTEGRATED_WAVES;
use super::sine_oscillator::{FastSineOscillator, sine};
use super::{BlockParams, MAX_BLOCK_SIZE, ModelDsp, WorkAllocator, WorkBuffer, WorkSlice};

/// The path is traced at twice the output rate.
const OVERSAMPLING: usize = 2;

/// Landscapes harmonics sweeps through.
const NUM_TERRAINS: usize = 8;

pub(super) struct WaveTerrain {
    path: FastSineOscillator,
    offset: f32,
    terrain: f32,
    /// The path's x then y coordinates, for one block.
    temp: WorkSlice,
}

/// Sample `i` of [`WAV_INTEGRATED_WAVES`]. Past the table's end it reads
/// zero: Plaits reads on into whatever follows the table there, which a
/// path that overshoots the terrain's edge can just reach.
#[inline]
fn wave_sample(i: usize) -> f32 {
    f32::from(WAV_INTEGRATED_WAVES.get(i).copied().unwrap_or(0))
}

/// One sample of a wave from its integrated form, differentiated on the
/// fly: Plaits' `InterpolateIntegratedWave`.
#[inline]
fn interpolate_integrated_wave(start: usize, index_integral: i32, index_fractional: f32) -> f32 {
    let i = start.wrapping_add_signed(index_integral as isize);
    let a = wave_sample(i);
    let b = wave_sample(i + 1);
    let c = wave_sample(i + 2);
    let t = index_fractional;
    (b - a) + (c - b - b + a) * t
}

/// The terrain made of one bank of wavetables: x picks the wave, y the
/// sample. Plaits' `TerrainLookupWT`.
fn terrain_lookup_wt(x: f32, y: f32, bank: usize) -> f32 {
    const TABLE_SIZE: usize = 128;
    // Includes 4 wrapped samples.
    const TABLE_SIZE_FULL: usize = TABLE_SIZE + 4;
    const NUM_WAVES: usize = 64;
    const VALUE_SCALE: f32 = 1.0 / 1024.0;

    let sample = (y + 1.0) * 0.5 * TABLE_SIZE as f32;
    let wt = (x + 1.0) * 0.5 * (NUM_WAVES - 1) as f32;
    let (sample_integral, sample_fractional) = integral_fractional(sample);
    let (wt_integral, wt_fractional) = integral_fractional(wt);

    let waves = (bank * NUM_WAVES * TABLE_SIZE_FULL)
        .wrapping_add_signed(wt_integral as isize * TABLE_SIZE_FULL as isize);
    let xy0 = interpolate_integrated_wave(waves, sample_integral, sample_fractional);
    let xy1 = interpolate_integrated_wave(
        waves.wrapping_add(TABLE_SIZE_FULL),
        sample_integral,
        sample_fractional,
    );
    (xy0 + (xy1 - xy0) * wt_fractional) * VALUE_SCALE
}

/// Plaits' `Squash`: a soft saturation.
#[inline]
fn squash(x: f32, a: f32) -> f32 {
    let x = x * a;
    x / (1.0 + x.abs())
}

/// The height of landscape `terrain_index` at `(x, y)`.
fn terrain(x: f32, y: f32, terrain_index: i32) -> f32 {
    // `sine` only takes a positive phase, hence the offset on every call.
    const K: f32 = 4.0;
    match terrain_index {
        0 => (squash(sine(K + x * 1.273), 2.0) - sine(K + y * (x + 1.571) * 0.637)) * 0.57,
        1 => {
            let xy = x * y;
            sine(K + sine(K + (x + y) * 0.637) / (0.2 + xy * xy) * 0.159)
        }
        2 => {
            let xy = x * y;
            sine(K + sine(K + 2.387 * xy) / (0.350 + xy * xy) * 0.159)
        }
        3 => {
            let xy = x * y;
            let xys = (x - 0.25) * (y + 0.25);
            sine(K + xy / (2.0 + (5.0 * xys).abs()) * 6.366)
        }
        4 => sine(
            0.159 / (0.170 + (y - 0.25).abs())
                + 0.477 / (0.350 + ((x + 0.5) * (y + 1.5)).abs())
                + K,
        ),
        5..=7 => terrain_lookup_wt(x, y, (2 - (terrain_index - 5)) as usize),
        _ => 0.0,
    }
}

impl ModelDsp for WaveTerrain {
    const OUT_GAIN: f32 = 0.7;
    const AUX_GAIN: f32 = 0.7;

    fn new(work: &mut WorkAllocator) -> Self {
        Self {
            path: FastSineOscillator::new(),
            offset: 0.0,
            terrain: 0.0,
            temp: work.allocate(MAX_BLOCK_SIZE * 4),
        }
    }

    fn render(
        &mut self,
        params: &BlockParams,
        out: &mut [f32],
        aux: &mut [f32],
        work: &mut WorkBuffer,
    ) {
        const SCALE: f32 = 1.0 / OVERSAMPLING as f32;
        let c = &params.controls;
        let size = out.len();
        let (path_x, path_y) =
            work.get_mut(self.temp)[..2 * OVERSAMPLING * size].split_at_mut(OVERSAMPLING * size);

        let f0 = note_to_frequency(c.note);
        let attenuation = max(1.0 - 8.0 * f0, 0.0);
        let radius = 0.1 + 0.9 * c.timbre * attenuation * (2.0 - attenuation);

        // The "magic circle" traces the path's sine and cosine.
        self.path
            .render_quadrature(f0 * SCALE, radius, path_x, path_y);

        let mut offset = ParameterInterpolator::new(self.offset, 1.9 * c.morph - 1.0, size);
        let mut terrain_modulation = ParameterInterpolator::new(
            self.terrain,
            min(c.harmonics * 1.05, 1.0) * (NUM_TERRAINS as f32 - 1.0001),
            size,
        );

        let mut ij = 0;
        for (o, a) in out.iter_mut().zip(aux.iter_mut()) {
            let x_offset = offset.next();
            let (z_integral, z_fractional) = integral_fractional(terrain_modulation.next());

            let mut out_s = 0.0;
            let mut aux_s = 0.0;
            for _ in 0..OVERSAMPLING {
                let x = path_x[ij] * (1.0 - x_offset.abs()) + x_offset;
                let y = path_y[ij];
                ij += 1;

                let z0 = terrain(x, y, z_integral);
                let z1 = terrain(x, y, z_integral + 1);
                let z = z0 + (z1 - z0) * z_fractional;
                out_s += z;
                aux_s += y + z;
            }
            *o = SCALE * out_s;
            *a = sine(1.0 + 0.5 * SCALE * aux_s);
        }
        self.offset = offset.value();
        self.terrain = terrain_modulation.value();
    }
}
