//! Reading Plaits' integrated wavetables: each wave is stored integrated,
//! read with interpolation and differentiated back, which keeps high notes
//! from aliasing.
//!
//! Ported from `plaits/dsp/oscillator/wavetable_oscillator.h`. Copyright 2016
//! Emilie Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::dsp::{ParameterInterpolator, constrain, integral_fractional, one_pole};
use super::oscillator::MAX_FREQUENCY;
use super::resources::WAV_INTEGRATED_WAVES;

/// Samples in one stored wave, plus the guard samples interpolation reads
/// past its end.
pub(super) const WAVE_STRIDE: usize = 132;

/// Wave `index` of Plaits' integrated wavetable.
#[inline]
pub(super) fn wave(index: usize) -> &'static [i16] {
    &WAV_INTEGRATED_WAVES[index * WAVE_STRIDE..(index + 1) * WAVE_STRIDE]
}

/// Differentiates the integrated wave back, low-passed. Plaits'
/// `Differentiator`.
pub(super) struct Differentiator {
    lp: f32,
    previous: f32,
}

impl Differentiator {
    pub(super) fn new() -> Self {
        Self {
            lp: 0.0,
            previous: 0.0,
        }
    }

    #[inline]
    pub(super) fn process(&mut self, coefficient: f32, s: f32) -> f32 {
        one_pole(&mut self.lp, s - self.previous, coefficient);
        self.previous = s;
        self.lp
    }
}

/// `table` read at `index_integral + index_fractional`, linearly
/// interpolated.
#[inline]
fn interpolate_wave(table: &[i16], index_integral: i32, index_fractional: f32) -> f32 {
    let i = index_integral as usize;
    let a = f32::from(table[i]);
    let b = f32::from(table[i + 1]);
    a + (b - a) * index_fractional
}

/// `table` read with 4-point Hermite interpolation, the first point at
/// `index_integral`.
#[inline]
pub(super) fn interpolate_wave_hermite(
    table: &[i16],
    index_integral: i32,
    index_fractional: f32,
) -> f32 {
    let i = index_integral as usize;
    let xm1 = f32::from(table[i]);
    let x0 = f32::from(table[i + 1]);
    let x1 = f32::from(table[i + 2]);
    let x2 = f32::from(table[i + 3]);
    let c = (x1 - xm1) * 0.5;
    let v = x0 - x1;
    let w = c + v;
    let a = w + v + (x2 - x0) * 0.5;
    let b_neg = w + a;
    let f = index_fractional;
    (((a * f) - b_neg) * f + c) * f + x0
}

/// A wavetable oscillator morphing through a list of 128-sample waves.
/// Plaits' `WavetableOscillator<128, N>` with its default scaling.
pub(super) struct WavetableOscillator {
    phase: f32,
    frequency: f32,
    amplitude: f32,
    waveform: f32,
    lp: f32,
    differentiator: Differentiator,
}

impl WavetableOscillator {
    const TABLE_SIZE: f32 = 128.0;

    pub(super) fn new() -> Self {
        Self {
            phase: 0.0,
            frequency: 0.0,
            amplitude: 0.0,
            waveform: 0.0,
            lp: 0.0,
            differentiator: Differentiator::new(),
        }
    }

    /// Adds `out.len()` samples at `amplitude` to `out`, `waveform`
    /// (`0.0..=1.0`) morphing across `wavetable`.
    pub(super) fn render(
        &mut self,
        frequency: f32,
        amplitude: f32,
        waveform: f32,
        wavetable: &[&[i16]],
        out: &mut [f32],
    ) {
        let frequency = constrain(frequency, 0.000_000_1, MAX_FREQUENCY);
        let mut amplitude = amplitude * (1.0 - 2.0 * frequency);
        amplitude *= 1.0 / (frequency * 131_072.0);
        let size = out.len();
        let num_waves = wavetable.len();

        let mut frequency_modulation = ParameterInterpolator::new(self.frequency, frequency, size);
        let mut amplitude_modulation = ParameterInterpolator::new(self.amplitude, amplitude, size);
        let mut waveform_modulation =
            ParameterInterpolator::new(self.waveform, waveform * (num_waves as f32 - 1.0001), size);

        let mut lp = self.lp;
        let mut phase = self.phase;
        for o in out.iter_mut() {
            let f0 = frequency_modulation.next();
            let cutoff = (Self::TABLE_SIZE * f0).min(1.0);

            phase += f0;
            if phase >= 1.0 {
                phase -= 1.0;
            }

            let (waveform_integral, waveform_fractional) =
                integral_fractional(waveform_modulation.next());
            let (p_integral, p_fractional) = integral_fractional(phase * Self::TABLE_SIZE);

            let x0 = interpolate_wave(
                wavetable[waveform_integral as usize],
                p_integral,
                p_fractional,
            );
            let x1 = interpolate_wave(
                wavetable[waveform_integral as usize + 1],
                p_integral,
                p_fractional,
            );

            let s = self
                .differentiator
                .process(cutoff, x0 + (x1 - x0) * waveform_fractional);
            one_pole(&mut lp, s, cutoff);
            *o += amplitude_modulation.next() * lp;
        }
        self.lp = lp;
        self.phase = phase;
        self.frequency = frequency_modulation.value();
        self.amplitude = amplitude_modulation.value();
        self.waveform = waveform_modulation.value();
    }
}
