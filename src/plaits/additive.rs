//! Additive (`synth.ADDITIVE`): a sum of 24 harmonics whose levels form a
//! peak. Timbre moves the peak up the harmonic series, morph narrows it
//! (from a flat spread to a single harmonic), harmonics adds ripples to it.
//! The aux output does the same with the eight harmonics of an organ's
//! drawbars.
//!
//! Ported from `plaits/dsp/engine/additive_engine.{h,cc}` and
//! `plaits/dsp/oscillator/harmonic_oscillator.h`. Copyright 2016 Emilie
//! Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::dsp::{
    ParameterInterpolator, flush_denormal, integral_fractional, note_to_frequency, one_pole,
};
use super::resources::LUT_SINE;
use super::{BlockParams, MAX_BLOCK_SIZE, ModelDsp, WorkAllocator, WorkBuffer};

/// Harmonics in one bank: one of Plaits' `HarmonicOscillator<12>`s.
const HARMONIC_BATCH_SIZE: usize = 12;

/// Harmonics 1 to 24, for the main output.
const MAIN_HARMONICS: usize = 2 * HARMONIC_BATCH_SIZE;

/// A drawbar organ's harmonics (from 0, the fundamental), for the aux output.
const ORGAN_HARMONICS: [usize; 8] = [0, 1, 2, 3, 5, 7, 9, 11];

/// For each of harmonics 1 to 12, its place in [`ORGAN_HARMONICS`], if the
/// organ has it.
const ORGAN_SLOTS: [Option<usize>; HARMONIC_BATCH_SIZE] = {
    let mut slots = [None; HARMONIC_BATCH_SIZE];
    let mut k = 0;
    while k < ORGAN_HARMONICS.len() {
        slots[ORGAN_HARMONICS[k]] = Some(k);
        k += 1;
    }
    slots
};

/// How many steps of a level ramp each sample of a block is: 1, 2, 3...
const RAMP_STEPS: [f32; MAX_BLOCK_SIZE] = {
    let mut steps = [0.0; MAX_BLOCK_SIZE];
    let mut s = 0;
    while s < MAX_BLOCK_SIZE {
        steps[s] = (s + 1) as f32;
        s += 1;
    }
    steps
};

/// `sin(2 pi phase)` from [`LUT_SINE`] for `phase` in `0.0..1.0`, as
/// [`super::sine_oscillator::sine_no_wrap`] reads it. The index is masked
/// into the table's first cycle, which `phase` keeps it in anyway, so the
/// lookup needs no bounds check.
#[inline]
fn table_sine(phase: f32) -> f32 {
    let (integral, fractional) = integral_fractional(phase * 512.0);
    let i = integral as usize & 511;
    let a = LUT_SINE[i];
    let b = LUT_SINE[i + 1];
    a + (b - a) * fractional
}

/// `phase` wrapped into `0.0..1.0`, as stmlib's `InterpolateWrap` does.
/// Safe for `phase >= 0`.
#[inline]
fn wrap(phase: f32) -> f32 {
    phase - (phase as i32) as f32
}

/// One harmonic's level ramp across a block: sample `s` plays
/// `start + increment * RAMP_STEPS[s]`.
#[derive(Clone, Copy)]
struct Ramp {
    start: f32,
    increment: f32,
}

impl Ramp {
    /// Moves `state` toward `target` across `size` samples (`inv_size` is
    /// `1 / size`), leaving it where the ramp ends.
    #[inline]
    fn toward(state: &mut f32, target: f32, size: usize, inv_size: f32) -> Self {
        let ramp = Self {
            start: *state,
            increment: (target - *state) * inv_size,
        };
        *state = ramp.start + ramp.increment * size as f32;
        ramp
    }
}

/// Plaits' three `HarmonicOscillator<12>`s, rendered together. They are
/// fed the same frequency from the same starting state, so they share one
/// phase, and the main output's first bank and the aux bank share their
/// Chebyshev recurrence (harmonics 1 to 12 of that phase): only the levels
/// differ. The recurrences run a harmonic at a time across the block, so
/// each step is independent from sample to sample rather than a chain of
/// twelve within each sample, and the loops vectorise. Each harmonic's
/// level ramps linearly across the block, computed per sample from the
/// ramp's start rather than stepped, so it never needs a buffer.
struct HarmonicOscillators {
    phase: f32,
    frequency: f32,
    /// The main output's per-harmonic level ramps, where they got to.
    main_level: [f32; MAIN_HARMONICS],
    /// The organ's, one per [`ORGAN_HARMONICS`].
    organ_level: [f32; ORGAN_HARMONICS.len()],
}

impl HarmonicOscillators {
    fn new() -> Self {
        Self {
            phase: 0.0,
            frequency: 0.0,
            main_level: [0.0; MAIN_HARMONICS],
            organ_level: [0.0; ORGAN_HARMONICS.len()],
        }
    }

    /// Renders harmonics 1 to 24 at `main` into `out` and the organ's
    /// harmonics at `organ` into `aux`.
    fn render(
        &mut self,
        frequency: f32,
        main: &[f32; MAIN_HARMONICS],
        organ: &[f32; ORGAN_HARMONICS.len()],
        out: &mut [f32],
        aux: &mut [f32],
    ) {
        let frequency = if frequency >= 0.5 { 0.5 } else { frequency };
        let size = out.len();
        debug_assert!(size <= MAX_BLOCK_SIZE && aux.len() == size);
        let inv_size = 1.0 / size as f32;

        // Plaits fades each harmonic out as it nears Nyquist.
        let nyquist_fade = |harmonic: usize| {
            let f = (frequency * harmonic as f32).min(0.5);
            1.0 - f * 2.0
        };
        let main_ramps: [Ramp; MAIN_HARMONICS] = std::array::from_fn(|i| {
            Ramp::toward(
                &mut self.main_level[i],
                main[i] * nyquist_fade(i + 1),
                size,
                inv_size,
            )
        });
        let organ_ramps: [Ramp; ORGAN_HARMONICS.len()] = std::array::from_fn(|k| {
            Ramp::toward(
                &mut self.organ_level[k],
                organ[k] * nyquist_fade(ORGAN_HARMONICS[k] + 1),
                size,
                inv_size,
            )
        });

        // The phase, then the first two Chebyshev terms of harmonics 1 to
        // 12 (`low_`) and 13 to 24 (`high_`).
        let mut fm = ParameterInterpolator::new(self.frequency, frequency, size);
        let mut phases = [0.0; MAX_BLOCK_SIZE];
        for phase in &mut phases[..size] {
            self.phase += fm.next();
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            *phase = self.phase;
        }
        self.frequency = fm.value();

        let mut two_x = [0.0; MAX_BLOCK_SIZE];
        let mut low_previous = [1.0; MAX_BLOCK_SIZE];
        let mut low_current = [0.0; MAX_BLOCK_SIZE];
        let mut high_previous = [0.0; MAX_BLOCK_SIZE];
        let mut high_current = [0.0; MAX_BLOCK_SIZE];
        for s in 0..size {
            let phase = phases[s];
            two_x[s] = 2.0 * table_sine(phase);
            low_current[s] = two_x[s] * 0.5;
            high_previous[s] = table_sine(wrap(phase * 12.0 + 0.25));
            high_current[s] = table_sine(wrap(phase * 13.0));
        }

        let two_x = &two_x[..size];
        let steps = &RAMP_STEPS[..size];
        let mut low_sum = [0.0; MAX_BLOCK_SIZE];
        let mut aux_sum = [0.0; MAX_BLOCK_SIZE];
        let mut high_sum = [0.0; MAX_BLOCK_SIZE];
        for (i, slot) in ORGAN_SLOTS.iter().enumerate() {
            let main = main_ramps[i];
            if let Some(k) = *slot {
                let organ = organ_ramps[k];
                for s in 0..size {
                    let current = low_current[s];
                    low_sum[s] += (main.start + main.increment * steps[s]) * current;
                    aux_sum[s] += (organ.start + organ.increment * steps[s]) * current;
                    low_current[s] = two_x[s] * current - low_previous[s];
                    low_previous[s] = current;
                }
            } else {
                for s in 0..size {
                    let current = low_current[s];
                    low_sum[s] += (main.start + main.increment * steps[s]) * current;
                    low_current[s] = two_x[s] * current - low_previous[s];
                    low_previous[s] = current;
                }
            }
            let high = main_ramps[HARMONIC_BATCH_SIZE + i];
            for s in 0..size {
                let current = high_current[s];
                high_sum[s] += (high.start + high.increment * steps[s]) * current;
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
    /// Smoothed levels of harmonics 1 to 24, for the main output.
    main_amplitudes: [f32; MAIN_HARMONICS],
    /// Smoothed levels of the organ's harmonics, for the aux.
    organ_amplitudes: [f32; ORGAN_HARMONICS.len()],
}

/// Moves the `N` levels in `amplitudes` toward a peak at `centroid` of
/// width `1 / slope` with `bumps` ripples, normalised. Each stage runs
/// across all the harmonics before the next, so the harmonics' arithmetic
/// is independent and vectorises; only the sine table reads stay scalar.
fn update_amplitudes<const N: usize>(
    centroid: f32,
    slope: f32,
    bumps: f32,
    amplitudes: &mut [f32; N],
) {
    let n = N as f32 - 1.0;
    let margin = (1.0 / slope - 1.0) / (1.0 + bumps);
    let center = centroid * (n + margin) - 0.5 * margin;

    let mut peak = [0.0; N];
    let mut bump_phase = [0.0; N];
    for i in 0..N {
        let order = (i as f32 - center).abs() * slope;
        let mut gain = 1.0 - order;
        gain += gain.abs();
        peak[i] = gain * gain;
        bump_phase[i] = wrap(0.25 + order * bumps);
    }
    let bump: [f32; N] = std::array::from_fn(|i| table_sine(bump_phase[i]));
    for i in 0..N {
        let mut gain = peak[i] * (1.0 + bump[i]);
        gain *= gain;
        gain *= gain;
        // Not a proper low-pass because of the normalisation, but Plaits
        // finds it the least annoying option.
        one_pole(&mut amplitudes[i], gain, 0.001);
        // A level falling toward zero would otherwise sink into subnormals.
        amplitudes[i] = flush_denormal(amplitudes[i]);
    }

    let mut sum = 0.001;
    for amplitude in amplitudes.iter() {
        sum += amplitude;
    }
    let sum = 1.0 / sum;
    for amplitude in amplitudes.iter_mut() {
        *amplitude *= sum;
    }
}

impl ModelDsp for Additive {
    const OUT_GAIN: f32 = 0.8;
    const AUX_GAIN: f32 = 0.8;

    fn new(_work: &mut WorkAllocator) -> Self {
        Self {
            harmonic_oscillators: HarmonicOscillators::new(),
            main_amplitudes: [0.0; MAIN_HARMONICS],
            organ_amplitudes: [0.0; ORGAN_HARMONICS.len()],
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

        update_amplitudes(centroid, slope, bumps, &mut self.main_amplitudes);
        update_amplitudes(centroid, slope, bumps, &mut self.organ_amplitudes);
        self.harmonic_oscillators.render(
            f0,
            &self.main_amplitudes,
            &self.organ_amplitudes,
            out,
            aux,
        );
    }
}
