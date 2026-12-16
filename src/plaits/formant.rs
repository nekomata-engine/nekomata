//! Formant (`synth.FORMANT`): short bursts of a sine at a formant
//! frequency, restarted on every cycle of the note, which sound like a
//! vowel or a resonant filter. Timbre sets the formant frequency, harmonics
//! the ratio of a second formant (and, low, lets the carrier bleed through),
//! morph the shape of each burst's window. The aux output is a different
//! synced-sine design, its formant swept by timbre and its tone by morph
//! and harmonics.
//!
//! Ported from `plaits/dsp/engine/grain_engine.{h,cc}` and
//! `plaits/dsp/oscillator/{grainlet,z}_oscillator.h`. Copyright 2016 Emilie
//! Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::dsp::{
    ParameterInterpolator, integral_fractional, max, next_blep_sample, note_to_frequency,
    semitones_to_ratio, this_blep_sample,
};
use super::filter::{Approximation, OnePole};
use super::oscillator::MAX_FREQUENCY;
use super::sine_oscillator::sine;
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer};

/// A phase-distorted single sine cycle times a free-running sine, synced to
/// a carrier. Plaits' `GrainletOscillator`.
struct GrainletOscillator {
    carrier_phase: f32,
    formant_phase: f32,
    next_sample: f32,

    carrier_frequency: f32,
    formant_frequency: f32,
    carrier_shape: f32,
    carrier_bleed: f32,
}

impl GrainletOscillator {
    fn new() -> Self {
        Self {
            carrier_phase: 0.0,
            formant_phase: 0.0,
            next_sample: 0.0,
            carrier_frequency: 0.0,
            formant_frequency: 0.0,
            carrier_shape: 0.0,
            carrier_bleed: 0.0,
        }
    }

    fn render(
        &mut self,
        carrier_frequency: f32,
        formant_frequency: f32,
        carrier_shape: f32,
        carrier_bleed: f32,
        out: &mut [f32],
    ) {
        let carrier_frequency = carrier_frequency.min(MAX_FREQUENCY * 0.5);
        let formant_frequency = formant_frequency.min(MAX_FREQUENCY);
        let size = out.len();
        let mut carrier_frequency_modulation =
            ParameterInterpolator::new(self.carrier_frequency, carrier_frequency, size);
        let mut formant_frequency_modulation =
            ParameterInterpolator::new(self.formant_frequency, formant_frequency, size);
        let mut carrier_shape_modulation =
            ParameterInterpolator::new(self.carrier_shape, carrier_shape, size);
        let mut carrier_bleed_modulation =
            ParameterInterpolator::new(self.carrier_bleed, carrier_bleed, size);

        let mut next_sample = self.next_sample;
        for o in out.iter_mut() {
            let mut this_sample = next_sample;
            next_sample = 0.0;

            let f0 = carrier_frequency_modulation.next();
            let f1 = formant_frequency_modulation.next();

            self.carrier_phase += f0;
            if self.carrier_phase >= 1.0 {
                self.carrier_phase -= 1.0;
                let reset_time = self.carrier_phase / f0;
                let before = grainlet(
                    1.0,
                    self.formant_phase + (1.0 - reset_time) * f1,
                    carrier_shape_modulation.subsample(1.0 - reset_time),
                    carrier_bleed_modulation.subsample(1.0 - reset_time),
                );
                let after = grainlet(
                    0.0,
                    0.0,
                    carrier_shape_modulation.subsample(1.0),
                    carrier_bleed_modulation.subsample(1.0),
                );
                let discontinuity = after - before;
                this_sample += discontinuity * this_blep_sample(reset_time);
                next_sample += discontinuity * next_blep_sample(reset_time);
                self.formant_phase = reset_time * f1;
            } else {
                self.formant_phase += f1;
                if self.formant_phase >= 1.0 {
                    self.formant_phase -= 1.0;
                }
            }

            next_sample += grainlet(
                self.carrier_phase,
                self.formant_phase,
                carrier_shape_modulation.next(),
                carrier_bleed_modulation.next(),
            );
            *o = this_sample;
        }
        self.next_sample = next_sample;
        self.carrier_frequency = carrier_frequency_modulation.value();
        self.formant_frequency = formant_frequency_modulation.value();
        self.carrier_shape = carrier_shape_modulation.value();
        self.carrier_bleed = carrier_bleed_modulation.value();
    }
}

/// The grain's window: one sine cycle bent by `shape`.
#[inline]
fn carrier(phase: f32, shape: f32) -> f32 {
    let (shape_integral, shape_fractional) = integral_fractional(shape * 3.0);
    let mut t = 1.0 - shape_fractional;
    let mut phase = phase;

    if shape_integral == 0 {
        phase *= 1.0 + t * t * t * 15.0;
        if phase >= 1.0 {
            phase = 1.0;
        }
        phase += 0.75;
    } else if shape_integral == 1 {
        let breakpoint = 0.001 + 0.499 * t * t * t;
        if phase < breakpoint {
            phase *= 0.5 / breakpoint;
        } else {
            phase = 0.5 + (phase - breakpoint) * 0.5 / (1.0 - breakpoint);
        }
        phase += 0.75;
    } else {
        t = 1.0 - t;
        phase = 0.25 + phase * (0.5 + t * t * t * 14.5);
        if phase >= 0.75 {
            phase = 0.75;
        }
    }
    (sine(phase) + 1.0) * 0.25
}

#[inline]
fn grainlet(carrier_phase: f32, formant_phase: f32, shape: f32, bleed: f32) -> f32 {
    let carrier = carrier(carrier_phase, shape);
    let formant = sine(formant_phase);
    carrier * (formant + bleed) / (1.0 + bleed)
}

/// A sine multiplied by and synced to a carrier. Plaits' `ZOscillator`.
struct ZOscillator {
    carrier_phase: f32,
    discontinuity_phase: f32,
    formant_phase: f32,
    next_sample: f32,

    carrier_frequency: f32,
    formant_frequency: f32,
    carrier_shape: f32,
    mode: f32,
}

impl ZOscillator {
    fn new() -> Self {
        Self {
            carrier_phase: 0.0,
            discontinuity_phase: 0.0,
            formant_phase: 0.0,
            next_sample: 0.0,
            carrier_frequency: 0.0,
            formant_frequency: 0.0,
            carrier_shape: 0.0,
            mode: 0.0,
        }
    }

    fn render(
        &mut self,
        carrier_frequency: f32,
        formant_frequency: f32,
        carrier_shape: f32,
        mode: f32,
        out: &mut [f32],
    ) {
        let carrier_frequency = carrier_frequency.min(MAX_FREQUENCY * 0.5);
        let formant_frequency = formant_frequency.min(MAX_FREQUENCY);
        let size = out.len();
        let mut carrier_frequency_modulation =
            ParameterInterpolator::new(self.carrier_frequency, carrier_frequency, size);
        let mut formant_frequency_modulation =
            ParameterInterpolator::new(self.formant_frequency, formant_frequency, size);
        let mut carrier_shape_modulation =
            ParameterInterpolator::new(self.carrier_shape, carrier_shape, size);
        let mut mode_modulation = ParameterInterpolator::new(self.mode, mode, size);

        let mut next_sample = self.next_sample;
        for o in out.iter_mut() {
            let mut this_sample = next_sample;
            next_sample = 0.0;

            let f0 = carrier_frequency_modulation.next();
            let f1 = formant_frequency_modulation.next();

            self.discontinuity_phase += 2.0 * f0;
            self.carrier_phase += f0;
            if self.discontinuity_phase >= 1.0 {
                self.discontinuity_phase -= 1.0;
                let reset_time = self.discontinuity_phase / (2.0 * f0);

                let carrier_phase_before = if self.carrier_phase >= 1.0 { 1.0 } else { 0.5 };
                let carrier_phase_after = if self.carrier_phase >= 1.0 { 0.0 } else { 0.5 };
                let before = z(
                    carrier_phase_before,
                    1.0,
                    self.formant_phase + (1.0 - reset_time) * f1,
                    carrier_shape_modulation.subsample(1.0 - reset_time),
                    mode_modulation.subsample(1.0 - reset_time),
                );
                let after = z(
                    carrier_phase_after,
                    0.0,
                    0.0,
                    carrier_shape_modulation.subsample(1.0),
                    mode_modulation.subsample(1.0),
                );
                let discontinuity = after - before;
                this_sample += discontinuity * this_blep_sample(reset_time);
                next_sample += discontinuity * next_blep_sample(reset_time);
                self.formant_phase = reset_time * f1;

                if self.carrier_phase > 1.0 {
                    self.carrier_phase = self.discontinuity_phase * 0.5;
                }
            } else {
                self.formant_phase += f1;
                if self.formant_phase >= 1.0 {
                    self.formant_phase -= 1.0;
                }
            }

            if self.carrier_phase >= 1.0 {
                self.carrier_phase -= 1.0;
            }

            next_sample += z(
                self.carrier_phase,
                self.discontinuity_phase,
                self.formant_phase,
                carrier_shape_modulation.next(),
                mode_modulation.next(),
            );
            *o = this_sample;
        }
        self.next_sample = next_sample;
        self.carrier_frequency = carrier_frequency_modulation.value();
        self.formant_frequency = formant_frequency_modulation.value();
        self.carrier_shape = carrier_shape_modulation.value();
        self.mode = mode_modulation.value();
    }
}

#[inline]
fn z(c: f32, d: f32, f: f32, shape: f32, mode: f32) -> f32 {
    let mut ramp_down = 0.5 * (1.0 + sine(0.5 * d + 0.25));

    let offset;
    let phase_shift;
    if mode < 0.333 {
        offset = 1.0;
        phase_shift = 0.25 + mode * 1.50;
    } else if mode < 0.666 {
        phase_shift = 0.7495 - (mode - 0.33) * 0.75;
        offset = -sine(phase_shift);
    } else {
        phase_shift = 0.7495 - (mode - 0.33) * 0.75;
        offset = 0.001;
    }

    let discontinuity = sine(f + phase_shift);
    let contour = if shape < 0.5 {
        let shape = shape * 2.0;
        if c >= 0.5 {
            ramp_down *= shape;
        }
        1.0 + (sine(c + 0.25) - 1.0) * shape
    } else {
        sine(c + shape * 0.5)
    };
    (ramp_down * (offset + discontinuity) - offset) * contour
}

pub(super) struct Formant {
    grainlet: [GrainletOscillator; 2],
    z_oscillator: ZOscillator,
    dc_blocker: [OnePole; 2],
}

impl ModelDsp for Formant {
    const OUT_GAIN: f32 = 0.7;
    const AUX_GAIN: f32 = 0.6;

    fn new(_work: &mut WorkAllocator) -> Self {
        Self {
            grainlet: [GrainletOscillator::new(), GrainletOscillator::new()],
            z_oscillator: ZOscillator::new(),
            dc_blocker: [OnePole::new(), OnePole::new()],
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
        let root = c.note;
        let f0 = note_to_frequency(root);

        let f1 = note_to_frequency(24.0 + 84.0 * c.timbre);
        let ratio = semitones_to_ratio(-24.0 + 48.0 * c.harmonics);
        let carrier_bleed = if c.harmonics < 0.5 {
            1.0 - 2.0 * c.harmonics
        } else {
            0.0
        };
        let carrier_bleed_fixed = carrier_bleed * (2.0 - carrier_bleed);
        let carrier_shape = 0.33 + (c.morph - 0.33) * max(1.0 - f0 * 24.0, 0.0);

        self.grainlet[0].render(f0, f1, carrier_shape, carrier_bleed_fixed, out);
        self.grainlet[1].render(f0, f1 * ratio, carrier_shape, carrier_bleed_fixed, aux);
        self.dc_blocker[0].set_f(Approximation::Dirty, 0.3 * f0);
        for (o, a) in out.iter_mut().zip(aux.iter()) {
            *o = self.dc_blocker[0].high_pass(*o + *a);
        }

        let cutoff = note_to_frequency(root + 96.0 * c.timbre);
        self.z_oscillator
            .render(f0, cutoff, c.morph, c.harmonics, aux);

        self.dc_blocker[1].set_f(Approximation::Dirty, 0.3 * f0);
        for a in aux.iter_mut() {
            *a = self.dc_blocker[1].high_pass(*a);
        }
    }
}
