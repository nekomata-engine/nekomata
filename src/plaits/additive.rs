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
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer};

/// Harmonics one [`HarmonicOscillator`] renders.
const HARMONIC_BATCH_SIZE: usize = 12;
const NUM_HARMONICS: usize = 36;

/// Harmonics 1 to 24, for the main output.
const INTEGER_HARMONICS: [usize; 24] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
];

/// A drawbar organ's harmonics, for the aux output.
const ORGAN_HARMONICS: [usize; 8] = [0, 1, 2, 3, 5, 7, 9, 11];

/// Twelve consecutive harmonics from Chebyshev recurrences on one phase.
/// Plaits' `HarmonicOscillator<12>`.
struct HarmonicOscillator {
    phase: f32,
    frequency: f32,
    amplitude: [f32; HARMONIC_BATCH_SIZE],
}

impl HarmonicOscillator {
    fn new() -> Self {
        Self {
            phase: 0.0,
            frequency: 0.0,
            amplitude: [0.0; HARMONIC_BATCH_SIZE],
        }
    }

    /// Renders harmonics `first_harmonic_index..` at `amplitudes` into
    /// `out`, writing it when the first is the fundamental and adding to it
    /// otherwise.
    fn render(
        &mut self,
        first_harmonic_index: usize,
        frequency: f32,
        amplitudes: &[f32],
        out: &mut [f32],
    ) {
        let frequency = if frequency >= 0.5 { 0.5 } else { frequency };
        let size = out.len();

        let mut am: [ParameterInterpolator; HARMONIC_BATCH_SIZE] = std::array::from_fn(|i| {
            let f = (frequency * (first_harmonic_index + i) as f32).min(0.5);
            ParameterInterpolator::new(self.amplitude[i], amplitudes[i] * (1.0 - f * 2.0), size)
        });
        let mut fm = ParameterInterpolator::new(self.frequency, frequency, size);

        for o in out.iter_mut() {
            self.phase += fm.next();
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            let two_x = 2.0 * sine_no_wrap(self.phase);
            let (mut previous, mut current) = if first_harmonic_index == 1 {
                (1.0, two_x * 0.5)
            } else {
                let k = first_harmonic_index as f32;
                (sine(self.phase * (k - 1.0) + 0.25), sine(self.phase * k))
            };

            let mut sum = 0.0;
            for a in am.iter_mut() {
                sum += a.next() * current;
                let temp = current;
                current = two_x * current - previous;
                previous = temp;
            }
            if first_harmonic_index == 1 {
                *o = sum;
            } else {
                *o += sum;
            }
        }
        for (state, a) in self.amplitude.iter_mut().zip(&am) {
            *state = a.value();
        }
        self.frequency = fm.value();
    }
}

pub(super) struct Additive {
    harmonic_oscillator: [HarmonicOscillator; NUM_HARMONICS / HARMONIC_BATCH_SIZE],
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
            harmonic_oscillator: std::array::from_fn(|_| HarmonicOscillator::new()),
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
        self.harmonic_oscillator[0].render(1, f0, &self.amplitudes[0..], out);
        self.harmonic_oscillator[1].render(13, f0, &self.amplitudes[12..], out);

        update_amplitudes(
            centroid,
            slope,
            bumps,
            &mut self.amplitudes[24..],
            &ORGAN_HARMONICS,
        );
        self.harmonic_oscillator[2].render(1, f0, &self.amplitudes[24..], aux);
    }
}
