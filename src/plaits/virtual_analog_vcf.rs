//! Virtual analog with filter (`synth.VA_VCF`): one oscillator and a
//! sub-oscillator an octave down, through a resonant low-pass filter. The
//! main output is the low-pass, the aux output the high-pass.
//!
//! Ported from `plaits/dsp/engine2/virtual_analog_vcf_engine.{h,cc}`.
//! Copyright 2021 Emilie Gillet. MIT licence; see the notice in
//! [`crate::plaits`].

use super::dsp::{
    ParameterInterpolator, constrain, max, min, note_to_frequency, semitones_to_ratio, soft_clip,
};
use super::filter::{Approximation, Svf};
use super::oscillator::VariableShapeOscillator;
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer};

pub(super) struct VirtualAnalogVcf {
    svf: [Svf; 2],
    oscillator: VariableShapeOscillator,
    sub_oscillator: VariableShapeOscillator,

    previous_cutoff: f32,
    previous_stage2_gain: f32,
    previous_q: f32,
    previous_gain: f32,
    previous_sub_gain: f32,
}

impl ModelDsp for VirtualAnalogVcf {
    const OUT_GAIN: f32 = 1.0;
    const AUX_GAIN: f32 = 1.0;

    fn new(_work: &mut WorkAllocator) -> Self {
        Self {
            svf: [Svf::new(), Svf::new()],
            oscillator: VariableShapeOscillator::new(),
            sub_oscillator: VariableShapeOscillator::new(),
            previous_cutoff: 0.0,
            previous_stage2_gain: 0.0,
            previous_q: 0.0,
            previous_gain: 0.0,
            previous_sub_gain: 0.0,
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

        let shape = constrain((c.morph - 0.25) * 2.0 + 0.5, 0.5, 1.0);

        let mut pw = (c.morph - 0.5) * 2.0 + 0.5;
        if c.morph > 0.75 {
            pw = 2.5 - c.morph * 2.0;
        }
        let pw = constrain(pw, 0.5, 0.98);

        let sub_gain = max((c.morph - 0.5).abs() - 0.3, 0.0) * 5.0;

        self.oscillator.render(f0, pw, shape, out);
        self.sub_oscillator.render(f0 * 0.501, 0.5, 1.0, aux);

        let cutoff = f0 * semitones_to_ratio((c.timbre - 0.2) * 120.0);

        let stage2_gain = constrain(1.0 - (c.harmonics - 0.4) * 4.0, 0.0, 1.0);

        let resonance = 2.667 * max((c.harmonics - 0.5).abs() - 0.125, 0.0);
        let resonance_sqr = resonance * resonance;
        let q = resonance_sqr * resonance_sqr * 48.0;
        let gain = constrain((c.harmonics - 0.7) + 0.85, 0.7 - resonance_sqr * 0.3, 1.0);

        let mut sub_gain_modulation =
            ParameterInterpolator::new(self.previous_sub_gain, sub_gain, size);
        let mut cutoff_modulation = ParameterInterpolator::new(self.previous_cutoff, cutoff, size);
        let mut stage2_gain_modulation =
            ParameterInterpolator::new(self.previous_stage2_gain, stage2_gain, size);
        let mut q_modulation = ParameterInterpolator::new(self.previous_q, q, size);
        let mut gain_modulation = ParameterInterpolator::new(self.previous_gain, gain, size);

        for (o, a) in out.iter_mut().zip(aux.iter_mut()) {
            let cutoff = min(cutoff_modulation.next(), 0.25);
            let q = q_modulation.next();
            let stage2_gain = stage2_gain_modulation.next();

            self.svf[0].set_f_q(Approximation::Fast, cutoff, 0.5 + q);
            self.svf[1].set_f_q(Approximation::Fast, cutoff, 0.5 + 0.025 * q);

            let gain = gain_modulation.next();
            let input = soft_clip((*o + *a * sub_gain_modulation.next()) * gain);

            let stage1 = self.svf[0].process(input);
            let mut lp = soft_clip(stage1.lp * gain);
            lp += stage2_gain * (soft_clip(self.svf[1].process(lp).lp) - lp);

            *o = lp;
            *a = soft_clip(stage1.hp * gain);
        }

        self.previous_sub_gain = sub_gain_modulation.value();
        self.previous_cutoff = cutoff_modulation.value();
        self.previous_stage2_gain = stage2_gain_modulation.value();
        self.previous_q = q_modulation.value();
        self.previous_gain = gain_modulation.value();
    }
}
