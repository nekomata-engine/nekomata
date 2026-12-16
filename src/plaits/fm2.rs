//! Two-operator FM (`synth.FM2`): a sine carrier phase-modulated by a sine
//! modulator. Harmonics sets the modulator's frequency ratio (it lingers on
//! musical ratios), timbre the modulation depth, morph the feedback (below
//! the middle on the modulator's phase, above on its own output). The aux
//! output is a sub-octave sine modulated by the carrier.
//!
//! Ported from `plaits/dsp/engine/fm_engine.{h,cc}` and
//! `plaits/dsp/downsampler/4x_downsampler.h`. Copyright 2016 Emilie Gillet.
//! MIT licence; see the notice in [`crate::plaits`].

use super::dsp::{A0, ParameterInterpolator, constrain, interpolate, note_to_frequency, one_pole};
use super::resources::{LUT_4X_DOWNSAMPLER_FIR, LUT_FM_FREQUENCY_QUANTIZER};
use super::sine_oscillator::sine_pm;
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer};

/// The operators run at four times the sample rate.
const OVERSAMPLING: usize = 4;

/// Decimates four oversampled samples into one with a short FIR, carrying
/// the filter's overlap between samples. Plaits' `Downsampler`.
struct Downsampler {
    head: f32,
    tail: f32,
}

impl Downsampler {
    fn new(state: f32) -> Self {
        Self {
            head: state,
            tail: 0.0,
        }
    }

    #[inline]
    fn accumulate(&mut self, i: usize, sample: f32) {
        self.head += sample * LUT_4X_DOWNSAMPLER_FIR[3 - (i & 3)];
        self.tail += sample * LUT_4X_DOWNSAMPLER_FIR[i & 3];
    }

    #[inline]
    fn read(&mut self) -> f32 {
        let value = self.head;
        self.head = self.tail;
        self.tail = 0.0;
        value
    }

    /// The overlap to carry into the next block.
    fn state(&self) -> f32 {
        self.head
    }
}

pub(super) struct Fm2 {
    carrier_phase: u32,
    modulator_phase: u32,
    sub_phase: u32,

    previous_carrier_frequency: f32,
    previous_modulator_frequency: f32,
    previous_amount: f32,
    previous_feedback: f32,
    previous_sample: f32,

    sub_fir: f32,
    carrier_fir: f32,
}

impl ModelDsp for Fm2 {
    const OUT_GAIN: f32 = 0.6;
    const AUX_GAIN: f32 = 0.6;

    fn new(_work: &mut WorkAllocator) -> Self {
        Self {
            carrier_phase: 0,
            modulator_phase: 0,
            sub_phase: 0,
            previous_carrier_frequency: A0,
            previous_modulator_frequency: A0,
            previous_amount: 0.0,
            previous_feedback: 0.0,
            previous_sample: 0.0,
            sub_fir: 0.0,
            carrier_fir: 0.0,
        }
    }

    fn render(
        &mut self,
        params: &BlockParams,
        out: &mut [f32],
        aux: &mut [f32],
        _work: &mut WorkBuffer,
    ) {
        const MAX_UINT32: f32 = 4_294_967_296.0;
        let c = &params.controls;
        let size = out.len();

        // 4x oversampling.
        let note = c.note - 24.0;
        let ratio = interpolate(&LUT_FM_FREQUENCY_QUANTIZER, c.harmonics, 128.0);

        let modulator_note = note + ratio;
        let target_modulator_frequency = constrain(note_to_frequency(modulator_note), 0.0, 0.5);

        // Lower the maximum FM index for high notes, against aliasing.
        let mut hf_taming = constrain(1.0 - (modulator_note - 72.0) * 0.025, 0.0, 1.0);
        hf_taming *= hf_taming;

        let mut carrier_frequency = ParameterInterpolator::new(
            self.previous_carrier_frequency,
            note_to_frequency(note),
            size,
        );
        let mut modulator_frequency = ParameterInterpolator::new(
            self.previous_modulator_frequency,
            target_modulator_frequency,
            size,
        );
        let mut amount_modulation = ParameterInterpolator::new(
            self.previous_amount,
            2.0 * c.timbre * c.timbre * hf_taming,
            size,
        );
        let mut feedback_modulation =
            ParameterInterpolator::new(self.previous_feedback, 2.0 * c.morph - 1.0, size);

        let mut carrier_downsampler = Downsampler::new(self.carrier_fir);
        let mut sub_downsampler = Downsampler::new(self.sub_fir);

        for (o, a) in out.iter_mut().zip(aux.iter_mut()) {
            let amount = amount_modulation.next();
            let feedback = feedback_modulation.next();
            let phase_feedback = if feedback < 0.0 {
                0.5 * feedback * feedback
            } else {
                0.0
            };
            let carrier_increment = (MAX_UINT32 * carrier_frequency.next()) as u32;
            let modulator_frequency = modulator_frequency.next();

            for j in 0..OVERSAMPLING {
                self.modulator_phase = self.modulator_phase.wrapping_add(
                    (MAX_UINT32
                        * modulator_frequency
                        * (1.0 + self.previous_sample * phase_feedback)) as u32,
                );
                self.carrier_phase = self.carrier_phase.wrapping_add(carrier_increment);
                self.sub_phase = self.sub_phase.wrapping_add(carrier_increment >> 1);
                let modulator_fb = if feedback > 0.0 {
                    0.25 * feedback * feedback
                } else {
                    0.0
                };
                let modulator = sine_pm(self.modulator_phase, modulator_fb * self.previous_sample);
                let carrier = sine_pm(self.carrier_phase, amount * modulator);
                let sub = sine_pm(self.sub_phase, amount * carrier * 0.25);
                one_pole(&mut self.previous_sample, carrier, 0.05);
                carrier_downsampler.accumulate(j, carrier);
                sub_downsampler.accumulate(j, sub);
            }

            *o = carrier_downsampler.read();
            *a = sub_downsampler.read();
        }
        self.previous_carrier_frequency = carrier_frequency.value();
        self.previous_modulator_frequency = modulator_frequency.value();
        self.previous_amount = amount_modulation.value();
        self.previous_feedback = feedback_modulation.value();
        self.carrier_fir = carrier_downsampler.state();
        self.sub_fir = sub_downsampler.state();
    }
}
