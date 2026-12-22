//! Additive (`synth.ADDITIVE`): a sum of 24 harmonics whose levels form a
//! peak. Timbre moves the peak up the harmonic series, morph narrows it
//! (from a flat spread to a single harmonic), harmonics adds ripples to it.
//! The aux output does the same with the eight harmonics of an organ's
//! drawbars.
//!
//! Ported from `plaits/dsp/engine/additive_engine.{h,cc}` and
//! `plaits/dsp/oscillator/harmonic_oscillator.h`. Copyright 2016 Emilie
//! Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::dsp::{ParameterInterpolator, flush_denormal, note_to_frequency, one_pole};
use super::sine_oscillator::{sine, sine_no_wrap};
use super::{BlockParams, MAX_BLOCK_SIZE, ModelDsp, WorkAllocator, WorkBuffer};

/// Harmonics in one bank: one of Plaits' `HarmonicOscillator<12>`s.
const HARMONIC_BATCH_SIZE: usize = 12;
const NUM_HARMONICS: usize = 36;

/// Harmonics 1 to 24, for the main output.
const INTEGER_HARMONICS: [usize; 24] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
];

/// A drawbar organ's harmonics, for the aux output.
const ORGAN_HARMONICS: [usize; 8] = [0, 1, 2, 3, 5, 7, 9, 11];

/// The three banks of [`HARMONIC_BATCH_SIZE`] harmonics Plaits renders
/// with a `HarmonicOscillator<12>` each: harmonics 1 to 12 and 13 to 24 for
/// the main output, 1 to 12 for the aux.
const NUM_BANKS: usize = NUM_HARMONICS / HARMONIC_BATCH_SIZE;

/// One bank's levels across a block: `[harmonic][sample]`.
type BankLevels = [[f32; MAX_BLOCK_SIZE]; HARMONIC_BATCH_SIZE];

/// Plaits' three `HarmonicOscillator<12>`s, rendered together. They are
/// fed the same frequency from the same starting state, so they share one
/// phase, and the main output's first bank and the aux bank share their
/// Chebyshev recurrence (harmonics 1 to 12 of that phase): only the levels
/// differ. The recurrences run a harmonic at a time across the block, so
/// each step is independent from sample to sample rather than a chain of
/// twelve within each sample, and the loops vectorise.
struct HarmonicOscillators {
    phase: f32,
    frequency: f32,
    /// Each bank's per-harmonic level ramps, where they got to.
    amplitude: [[f32; HARMONIC_BATCH_SIZE]; NUM_BANKS],
}

impl HarmonicOscillators {
    fn new() -> Self {
        Self {
            phase: 0.0,
            frequency: 0.0,
            amplitude: [[0.0; HARMONIC_BATCH_SIZE]; NUM_BANKS],
        }
    }

    /// Ramps bank `bank`, whose first harmonic is `first_harmonic_index`,
    /// toward `amplitudes` across `size` samples into `levels`.
    fn ramp_levels(
        &mut self,
        bank: usize,
        first_harmonic_index: usize,
        frequency: f32,
        amplitudes: &[f32],
        size: usize,
        levels: &mut BankLevels,
    ) {
        let state = &mut self.amplitude[bank];
        let increment: [f32; HARMONIC_BATCH_SIZE] = std::array::from_fn(|i| {
            let f = (frequency * (first_harmonic_index + i) as f32).min(0.5);
            (amplitudes[i] * (1.0 - f * 2.0) - state[i]) / size as f32
        });
        let mut value = *state;
        for s in 0..size {
            for (i, level) in levels.iter_mut().enumerate() {
                value[i] += increment[i];
                level[s] = value[i];
            }
        }
        *state = value;
    }

    /// Renders harmonics 1 to 24 at `amplitudes[..24]` into `out` and
    /// harmonics 1 to 12 at `amplitudes[24..]` into `aux`.
    fn render(&mut self, frequency: f32, amplitudes: &[f32], out: &mut [f32], aux: &mut [f32]) {
        let frequency = if frequency >= 0.5 { 0.5 } else { frequency };
        let size = out.len();
        debug_assert!(size <= MAX_BLOCK_SIZE && aux.len() == size);

        let mut levels = [[[0.0; MAX_BLOCK_SIZE]; HARMONIC_BATCH_SIZE]; NUM_BANKS];
        self.ramp_levels(0, 1, frequency, &amplitudes[0..], size, &mut levels[0]);
        self.ramp_levels(1, 13, frequency, &amplitudes[12..], size, &mut levels[1]);
        self.ramp_levels(2, 1, frequency, &amplitudes[24..], size, &mut levels[2]);

        // The phase, and the first two Chebyshev terms of harmonics 1 to 12
        // (`low_`) and 13 to 24 (`high_`).
        let mut fm = ParameterInterpolator::new(self.frequency, frequency, size);
        let mut two_x = [0.0; MAX_BLOCK_SIZE];
        let mut low_previous = [1.0; MAX_BLOCK_SIZE];
        let mut low_current = [0.0; MAX_BLOCK_SIZE];
        let mut high_previous = [0.0; MAX_BLOCK_SIZE];
        let mut high_current = [0.0; MAX_BLOCK_SIZE];
        for s in 0..size {
            self.phase += fm.next();
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            two_x[s] = 2.0 * sine_no_wrap(self.phase);
            low_current[s] = two_x[s] * 0.5;
            high_previous[s] = sine(self.phase * 12.0 + 0.25);
            high_current[s] = sine(self.phase * 13.0);
        }
        self.frequency = fm.value();

        let two_x = &two_x[..size];
        let mut low_sum = [0.0; MAX_BLOCK_SIZE];
        let mut aux_sum = [0.0; MAX_BLOCK_SIZE];
        let mut high_sum = [0.0; MAX_BLOCK_SIZE];
        for i in 0..HARMONIC_BATCH_SIZE {
            let main = &levels[0][i][..size];
            let organ = &levels[2][i][..size];
            for s in 0..size {
                let current = low_current[s];
                low_sum[s] += main[s] * current;
                aux_sum[s] += organ[s] * current;
                low_current[s] = two_x[s] * current - low_previous[s];
                low_previous[s] = current;
            }
            let high = &levels[1][i][..size];
            for s in 0..size {
                let current = high_current[s];
                high_sum[s] += high[s] * current;
                high_current[s] = two_x[s] * current - high_previous[s];
                high_previous[s] = current;
            }
        }
        // Plaits writes the first bank's sum, then adds the second's.
        for s in 0..size {
            out[s] = low_sum[s] + high_sum[s];
            aux[s] = aux_sum[s];
        }
    }
}

pub(super) struct Additive {
    harmonic_oscillators: HarmonicOscillators,
    /// Smoothed harmonic levels: 24 for the main output, then 8 (and 4
    /// unused) for the aux.
    amplitudes: [f32; NUM_HARMONICS],
}

/// Moves the levels of `harmonic_indices` in `amplitudes` toward a peak at
/// `centroid` of width `1 / slope` with `bumps` ripples, normalised.
fn update_amplitudes(
    centroid: f32,
    slope: f32,
    bumps: f32,
    amplitudes: &mut [f32],
    harmonic_indices: &[usize],
) {
    let n = harmonic_indices.len() as f32 - 1.0;
    let margin = (1.0 / slope - 1.0) / (1.0 + bumps);
    let center = centroid * (n + margin) - 0.5 * margin;

    let mut sum = 0.001;
    for (i, &j) in harmonic_indices.iter().enumerate() {
        let order = (i as f32 - center).abs() * slope;
        let mut gain = 1.0 - order;
        gain += gain.abs();
        gain *= gain;

        let b = 0.25 + order * bumps;
        let bump_factor = 1.0 + sine(b);

        gain *= bump_factor;
        gain *= gain;
        gain *= gain;

        // Not a proper low-pass because of the normalisation, but Plaits
        // finds it the least annoying option.
        one_pole(&mut amplitudes[j], gain, 0.001);
        // A level falling toward zero would otherwise sink into subnormals.
        amplitudes[j] = flush_denormal(amplitudes[j]);
        sum += amplitudes[j];
    }

    let sum = 1.0 / sum;
    for &j in harmonic_indices {
        amplitudes[j] *= sum;
    }
}

impl ModelDsp for Additive {
    const OUT_GAIN: f32 = 0.8;
    const AUX_GAIN: f32 = 0.8;

    fn new(_work: &mut WorkAllocator) -> Self {
        Self {
            harmonic_oscillators: HarmonicOscillators::new(),
            amplitudes: [0.0; NUM_HARMONICS],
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
        let f0 = note_to_frequency(c.note);

        let centroid = c.timbre;
        let raw_bumps = c.harmonics;
        let raw_slope = (1.0 - 0.6 * raw_bumps) * c.morph;
        let slope = 0.01 + 1.99 * raw_slope * raw_slope * raw_slope;
        let bumps = 16.0 * raw_bumps * raw_bumps;

        update_amplitudes(
            centroid,
            slope,
            bumps,
            &mut self.amplitudes,
            &INTEGER_HARMONICS,
        );
        update_amplitudes(
            centroid,
            slope,
            bumps,
            &mut self.amplitudes[24..],
            &ORGAN_HARMONICS,
        );
        self.harmonic_oscillators
            .render(f0, &self.amplitudes, out, aux);
    }
}
