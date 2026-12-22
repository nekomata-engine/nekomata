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
#[cfg(test)]
use super::sine_oscillator::sine;
use super::sine_oscillator::sine_no_wrap;
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer};

/// Plaits' two `GrainletOscillator`s, a phase-distorted single sine cycle
/// times a free-running sine, synced to a carrier. The engine runs them on
/// the same carrier frequency, shape and bleed, so their carriers move bit
/// for bit together: this keeps one carrier and computes its window once a
/// sample for both, with a formant each.
struct GrainletPair {
    carrier_phase: f32,
    formant_phase: [f32; 2],
    next_sample: [f32; 2],

    carrier_frequency: f32,
    formant_frequency: [f32; 2],
    carrier_shape: f32,
    carrier_bleed: f32,
}

impl GrainletPair {
    fn new() -> Self {
        Self {
            carrier_phase: 0.0,
            formant_phase: [0.0; 2],
            next_sample: [0.0; 2],
            carrier_frequency: 0.0,
            formant_frequency: [0.0; 2],
            carrier_shape: 0.0,
            carrier_bleed: 0.0,
        }
    }

    /// Renders the first grainlet into `out` and the second, at
    /// `formant_frequency[1]`, into `aux`.
    fn render(
        &mut self,
        carrier_frequency: f32,
        formant_frequency: [f32; 2],
        carrier_shape: f32,
        carrier_bleed: f32,
        out: &mut [f32],
        aux: &mut [f32],
    ) {
        let carrier_frequency = carrier_frequency.min(MAX_FREQUENCY * 0.5);
        let formant_frequency = formant_frequency.map(|f| f.min(MAX_FREQUENCY));
        let size = out.len();
        let mut carrier_frequency_modulation =
            ParameterInterpolator::new(self.carrier_frequency, carrier_frequency, size);
        let mut formant_frequency_modulation = [0, 1].map(|k| {
            ParameterInterpolator::new(self.formant_frequency[k], formant_frequency[k], size)
        });
        let mut carrier_shape_modulation =
            ParameterInterpolator::new(self.carrier_shape, carrier_shape, size);
        let mut carrier_bleed_modulation =
            ParameterInterpolator::new(self.carrier_bleed, carrier_bleed, size);
        // Both grainlets scale by `1 / (1 + bleed)`: once a sample for the
        // pair, and once a block while the bleed holds, in place of a
        // divide per grainlet per sample (within a rounding of it).
        let held_gain = (self.carrier_bleed == carrier_bleed).then(|| 1.0 / (1.0 + carrier_bleed));

        let mut carrier_phase = self.carrier_phase;
        let mut formant_phase = self.formant_phase;
        let mut next_sample = self.next_sample;
        for (o, a) in out.iter_mut().zip(aux.iter_mut()) {
            let mut this_sample = next_sample;
            next_sample = [0.0; 2];

            let f0 = carrier_frequency_modulation.next();
            let f1 = [
                formant_frequency_modulation[0].next(),
                formant_frequency_modulation[1].next(),
            ];

            carrier_phase += f0;
            if carrier_phase >= 1.0 {
                carrier_phase -= 1.0;
                let reset_time = carrier_phase / f0;
                let shape_before = carrier_shape_modulation.subsample(1.0 - reset_time);
                let bleed_before = carrier_bleed_modulation.subsample(1.0 - reset_time);
                let carrier_before = carrier(1.0, shape_before);
                let shape_after = carrier_shape_modulation.subsample(1.0);
                let bleed_after = carrier_bleed_modulation.subsample(1.0);
                let after = grainlet(carrier(0.0, shape_after), 0.0, bleed_after);
                for k in 0..2 {
                    let before = grainlet(
                        carrier_before,
                        formant_phase[k] + (1.0 - reset_time) * f1[k],
                        bleed_before,
                    );
                    let discontinuity = after - before;
                    this_sample[k] += discontinuity * this_blep_sample(reset_time);
                    next_sample[k] += discontinuity * next_blep_sample(reset_time);
                    formant_phase[k] = reset_time * f1[k];
                }
            } else {
                for k in 0..2 {
                    formant_phase[k] += f1[k];
                    if formant_phase[k] >= 1.0 {
                        formant_phase[k] -= 1.0;
                    }
                }
            }

            let window = carrier(carrier_phase, carrier_shape_modulation.next());
            let bleed = carrier_bleed_modulation.next();
            let gain = held_gain.unwrap_or_else(|| 1.0 / (1.0 + bleed));
            for k in 0..2 {
                next_sample[k] += window * (sine_below_two(formant_phase[k]) + bleed) * gain;
            }
            *o = this_sample[0];
            *a = this_sample[1];
        }
        self.carrier_phase = carrier_phase;
        self.formant_phase = formant_phase;
        self.next_sample = next_sample;
        self.carrier_frequency = carrier_frequency_modulation.value();
        self.formant_frequency = [
            formant_frequency_modulation[0].value(),
            formant_frequency_modulation[1].value(),
        ];
        self.carrier_shape = carrier_shape_modulation.value();
        self.carrier_bleed = carrier_bleed_modulation.value();
    }
}

/// The sine table read for `phase` in `0.0..2.0`, bit for bit what the
/// wrapping lookup reads: one compare and subtract in place of its
/// float-to-int round trip. Every phase this model reads a sine at is below
/// two.
#[inline]
fn sine_below_two(phase: f32) -> f32 {
    sine_no_wrap(if phase >= 1.0 { phase - 1.0 } else { phase })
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
    (sine_below_two(phase) + 1.0) * 0.25
}

/// A grainlet's sample from its carrier's `window` ([`carrier`]).
#[inline]
fn grainlet(window: f32, formant_phase: f32, bleed: f32) -> f32 {
    let formant = sine_below_two(formant_phase);
    window * (formant + bleed) / (1.0 + bleed)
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
        // A mode held from the last block ramps by exactly zero: its
        // offset and phase shift (one of them a sine) are the block's.
        let held_mode = (self.mode == mode).then(|| ZMode::new(mode));
        let mode_at = |m: &ParameterInterpolator, t: f32| {
            held_mode.unwrap_or_else(|| ZMode::new(m.subsample(t)))
        };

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
                    mode_at(&mode_modulation, 1.0 - reset_time),
                );
                let after = z(
                    carrier_phase_after,
                    0.0,
                    0.0,
                    carrier_shape_modulation.subsample(1.0),
                    mode_at(&mode_modulation, 1.0),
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

            let shape = carrier_shape_modulation.next();
            let mode = match held_mode {
                Some(held) => held,
                None => ZMode::new(mode_modulation.next()),
            };
            next_sample += z(
                self.carrier_phase,
                self.discontinuity_phase,
                self.formant_phase,
                shape,
                mode,
            );
            *o = this_sample;
        }
        self.next_sample = next_sample;
        self.carrier_frequency = carrier_frequency_modulation.value();
        self.formant_frequency = formant_frequency_modulation.value();
        self.carrier_shape = carrier_shape_modulation.value();
        if held_mode.is_none() {
            self.mode = mode_modulation.value();
        }
    }
}

/// What [`z`] takes from its mode: the formant sine's offset and phase
/// shift.
#[derive(Clone, Copy)]
struct ZMode {
    offset: f32,
    phase_shift: f32,
}

impl ZMode {
    #[inline]
    fn new(mode: f32) -> Self {
        if mode < 0.333 {
            Self {
                offset: 1.0,
                phase_shift: 0.25 + mode * 1.50,
            }
        } else if mode < 0.666 {
            let phase_shift = 0.7495 - (mode - 0.33) * 0.75;
            Self {
                offset: -sine_below_two(phase_shift),
                phase_shift,
            }
        } else {
            Self {
                offset: 0.001,
                phase_shift: 0.7495 - (mode - 0.33) * 0.75,
            }
        }
    }
}

#[inline]
fn z(c: f32, d: f32, f: f32, shape: f32, mode: ZMode) -> f32 {
    let ZMode {
        offset,
        phase_shift,
    } = mode;
    let mut ramp_down = 0.5 * (1.0 + sine_below_two(0.5 * d + 0.25));

    let discontinuity = sine_below_two(f + phase_shift);
    let contour = if shape < 0.5 {
        let shape = shape * 2.0;
        if c >= 0.5 {
            ramp_down *= shape;
        }
        1.0 + (sine_below_two(c + 0.25) - 1.0) * shape
    } else {
        sine_below_two(c + shape * 0.5)
    };
    (ramp_down * (offset + discontinuity) - offset) * contour
}

pub(super) struct Formant {
    grainlets: GrainletPair,
    z_oscillator: ZOscillator,
    dc_blocker: [OnePole; 2],
}

impl ModelDsp for Formant {
    const OUT_GAIN: f32 = 0.7;
    const AUX_GAIN: f32 = 0.6;

    fn new(_work: &mut WorkAllocator) -> Self {
        Self {
            grainlets: GrainletPair::new(),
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

        self.grainlets.render(
            f0,
            [f1, f1 * ratio],
            carrier_shape,
            carrier_bleed_fixed,
            out,
            aux,
        );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phase_below_two_reads_the_same_sine_as_the_wrapping_lookup() {
        let steps = 1 << 16;
        for i in 0..steps {
            let phase = 2.0 * i as f32 / steps as f32;
            let next = f32::from_bits(phase.to_bits() + 1).min(1.999_999_9);
            for p in [phase, next] {
                assert_eq!(sine_below_two(p).to_bits(), sine(p).to_bits(), "phase {p}");
            }
        }
    }
}
