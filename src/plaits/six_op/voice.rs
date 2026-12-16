//! One DX7 voice sounding: six operators with their envelopes, the pitch
//! envelope, velocity and keyboard scaling, and the algorithm that wires
//! them.
//!
//! Ported from `plaits/dsp/fm/voice.h` (`Voice<6>`), less the free-running
//! (`sustain`) path, which nekomata never plays. Copyright 2021 Emilie
//! Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::super::dsp::{flush_denormal, min};
use super::envelope::Envelope;
use super::operator::{Operator, RENDER_CALLS, is_modulator, render_call};
use super::units::{
    Patch, amp_mod_sensitivity, frequency_ratio, keyboard_scaling, normalize_velocity,
    operator_level, pow2_fast_1, pow2_fast_2, rate_scaling, semitones_to_ratio_safe,
};

const NUM_OPERATORS: usize = 6;

/// What a voice renders a block from.
#[derive(Debug, Clone, Copy)]
pub(super) struct Parameters {
    pub gate: bool,
    /// MIDI note.
    pub note: f32,
    /// `0.0..=1.0`.
    pub velocity: f32,
    /// Offsets every modulator's level, `0.5` = as the voice sets it.
    pub brightness: f32,
    /// Scales the envelopes' times, `0.5` = as the voice sets them.
    pub envelope_control: f32,
    /// From the LFO.
    pub pitch_mod: f32,
    pub amp_mod: f32,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Voice {
    one_hz: f32,
    a0: f32,
    gate: bool,
    operators: [Operator; NUM_OPERATORS],
    operator_envelopes: [Envelope; NUM_OPERATORS],
    pitch_envelope: Envelope,
    normalized_velocity: f32,
    note: f32,
    ratios: [f32; NUM_OPERATORS],
    level_headroom: [f32; NUM_OPERATORS],
    feedback_state: [f32; 2],
    /// Whether a new patch still has to be set up.
    dirty: bool,
}

impl Voice {
    pub(super) fn new(sample_rate: f32) -> Self {
        let one_hz = 1.0 / sample_rate;
        // The DX7's envelope rates are set for its 44.1 kHz.
        let envelope_scale = 44100.0 * one_hz;
        Self {
            one_hz,
            a0: 55.0 / sample_rate,
            gate: false,
            operators: [Operator::default(); NUM_OPERATORS],
            operator_envelopes: [Envelope::operator(envelope_scale); NUM_OPERATORS],
            pitch_envelope: Envelope::pitch(envelope_scale),
            normalized_velocity: 10.0,
            note: 48.0,
            ratios: [0.0; NUM_OPERATORS],
            level_headroom: [0.0; NUM_OPERATORS],
            feedback_state: [0.0; 2],
            dirty: true,
        }
    }

    /// Marks the patch as new: the next render sets it up.
    pub(super) fn set_patch(&mut self) {
        self.dirty = true;
    }

    /// Precomputes the envelopes and frequency ratios of a new patch;
    /// whether there was one to set up.
    fn setup(&mut self, patch: &Patch) -> bool {
        if !self.dirty {
            return false;
        }
        self.pitch_envelope
            .set_pitch(&patch.pitch_rates, &patch.pitch_levels);
        for i in 0..NUM_OPERATORS {
            let op = &patch.op[i];
            let level = operator_level(op.level);
            self.operator_envelopes[i].set_operator(&op.rates, &op.levels, level);
            // Keyboard and velocity scaling can't push an operator past
            // level 99.
            self.level_headroom[i] = (127 - level) as f32;
            // A fixed frequency is a negative ratio.
            let sign = if op.mode == 0 { 1.0 } else { -1.0 };
            self.ratios[i] = sign * frequency_ratio(op);
        }
        self.dirty = false;
        true
    }

    /// Renders `size` samples of `patch` into `buffers`: its buffers 0
    /// (the output, added into), 1 and 2, back to back.
    pub(super) fn render(
        &mut self,
        patch: &Patch,
        parameters: &Parameters,
        buffers: &mut [f32],
        size: usize,
    ) {
        if self.setup(patch) {
            // Plaits leaves the block of a patch change blank, as the
            // hardware has no time to also render it.
            return;
        }

        let envelope_rate = size as f32;
        let ad_scale = pow2_fast_1((0.5 - parameters.envelope_control) * 8.0);
        let r_scale = pow2_fast_1(-(parameters.envelope_control - 0.3).abs() * 8.0);

        let pitch_envelope =
            self.pitch_envelope
                .render(parameters.gate, envelope_rate, ad_scale, r_scale);
        let pitch_mod = pitch_envelope + parameters.pitch_mod;
        let f0 = self.a0 * 0.25 * semitones_to_ratio_safe(parameters.note - 9.0 + pitch_mod * 12.0);

        // Note and velocity are sampled on the note-on only.
        let note_on = parameters.gate && !self.gate;
        self.gate = parameters.gate;
        if note_on {
            self.normalized_velocity = normalize_velocity(parameters.velocity);
            self.note = parameters.note;
        }

        if note_on && patch.reset_phase != 0 {
            for op in &mut self.operators {
                op.phase = 0;
            }
        }

        let algorithm = patch.algorithm as usize;
        let mut f = [0.0f32; NUM_OPERATORS];
        let mut a = [0.0f32; NUM_OPERATORS];
        for i in 0..NUM_OPERATORS {
            let op = &patch.op[i];
            f[i] = self.ratios[i]
                * if self.ratios[i] < 0.0 {
                    -self.one_hz
                } else {
                    f0
                };

            let rate_scaling = rate_scaling(self.note, op.rate_scaling);
            let mut level = self.operator_envelopes[i].render(
                parameters.gate,
                envelope_rate * rate_scaling,
                ad_scale,
                r_scale,
            );
            let kb_scaling = keyboard_scaling(self.note, op);
            let velocity_scaling = self.normalized_velocity * op.velocity_sensitivity as f32;
            let brightness = if is_modulator(algorithm, i) {
                (parameters.brightness - 0.5) * 32.0
            } else {
                0.0
            };
            level += 0.125
                * min(
                    kb_scaling + velocity_scaling + brightness,
                    self.level_headroom[i],
                );

            let sensitivity = amp_mod_sensitivity(op.amp_mod_sensitivity);
            let log_level_mod = sensitivity * parameters.amp_mod - 1.0;
            let level_mod = 1.0 - pow2_fast_2(6.4 * log_level_mod);
            a[i] = pow2_fast_2(-14.0 + level * level_mod);
        }

        let offsets = [0, size, 2 * size, 2 * size];
        let calls = &RENDER_CALLS[algorithm];
        let mut i = 0;
        while i < NUM_OPERATORS {
            let call = &calls[i];
            render_call(
                call,
                &mut self.operators[i..],
                &f[i..],
                &a[i..],
                &mut self.feedback_state,
                patch.feedback as i32,
                buffers,
                &offsets,
                size,
            );
            i += call.n;
        }
        // The feedback loop rings on its own: keep it out of the
        // subnormals once a note fades.
        self.feedback_state[0] = flush_denormal(self.feedback_state[0]);
        self.feedback_state[1] = flush_denormal(self.feedback_state[1]);
    }
}
