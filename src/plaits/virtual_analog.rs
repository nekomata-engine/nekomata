//! Virtual analog (`synth.VA`): two classic oscillators. The main output
//! mixes a variable square (pulse width and sync on timbre) with a notched
//! saw that turns into a triangle (morph), the saw detuned by harmonics
//! through unison, fifths and octaves. The aux output is two hard-synced
//! variable waveshapes.
//!
//! Ported from `plaits/dsp/engine/virtual_analog_engine.{h,cc}`
//! (`VA_VARIANT == 2`, what the firmware builds). Copyright 2016 Emilie
//! Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::dsp::{
    ParameterInterpolator, constrain, integral_fractional, max, min, note_to_frequency,
};
use super::oscillator::{VariableSawOscillator, VariableShapeOscillator};
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer, WorkSlice};

/// Detune intervals harmonics sweeps through, in semitones.
const INTERVALS: [f32; 5] = [0.0, 7.01, 12.01, 19.01, 24.01];

pub(super) struct VirtualAnalog {
    primary: VariableShapeOscillator,
    auxiliary: VariableShapeOscillator,
    sync: VariableShapeOscillator,
    variable_saw: VariableSawOscillator,
    /// The square's gain, ramped across each block.
    square_gain: f32,
    /// The saw's gain, ramped across each block.
    saw_gain: f32,
    /// One block of the square, mixed into the main output.
    temp: WorkSlice,
}

/// Plaits' `Squash`: a smoothstep.
#[inline]
fn squash(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

/// The saw's detune in semitones for a harmonics setting: glides between
/// the [`INTERVALS`], up from the middle of the range and down from it.
fn compute_detuning(detune: f32) -> f32 {
    let detune = constrain(2.05 * detune - 1.025, -1.0, 1.0);
    let sign = if detune < 0.0 { -1.0 } else { 1.0 };
    let detune = detune * sign * 3.9999;
    let (integral, fractional) = integral_fractional(detune);
    let a = INTERVALS[integral as usize];
    let b = INTERVALS[integral as usize + 1];
    (a + (b - a) * squash(squash(fractional))) * sign
}

impl ModelDsp for VirtualAnalog {
    const OUT_GAIN: f32 = 0.8;
    const AUX_GAIN: f32 = 0.8;

    fn new(work: &mut WorkAllocator) -> Self {
        let mut auxiliary = VariableShapeOscillator::new();
        auxiliary.set_master_phase(0.25);
        Self {
            primary: VariableShapeOscillator::new(),
            auxiliary,
            sync: VariableShapeOscillator::new(),
            variable_saw: VariableSawOscillator::new(),
            square_gain: 0.0,
            saw_gain: 0.0,
            temp: work.allocate(super::MAX_BLOCK_SIZE),
        }
    }

    fn render(
        &mut self,
        params: &BlockParams,
        out: &mut [f32],
        aux: &mut [f32],
        work: &mut WorkBuffer,
    ) {
        let c = &params.controls;
        let size = out.len();
        let temp = &mut work.get_mut(self.temp)[..size];

        let sync_amount = c.timbre * c.timbre;
        let auxiliary_detune = compute_detuning(c.harmonics);
        let primary_f = note_to_frequency(c.note);
        let auxiliary_f = note_to_frequency(c.note + auxiliary_detune);
        let primary_sync_f = note_to_frequency(c.note + sync_amount * 48.0);
        let auxiliary_sync_f = note_to_frequency(c.note + auxiliary_detune + sync_amount * 48.0);

        let shape = constrain(c.morph * 1.5, 0.0, 1.0);
        let pw = constrain(0.5 + (c.morph - 0.66) * 1.46, 0.5, 0.995);

        // Monster sync on aux.
        self.primary
            .render_synced(primary_f, primary_sync_f, pw, shape, out);
        self.auxiliary
            .render_synced(auxiliary_f, auxiliary_sync_f, pw, shape, aux);
        for (a, o) in aux.iter_mut().zip(out.iter()) {
            *a = (*a - *o) * 0.5;
        }

        // Square plus saw on out.
        let square_pw = constrain(1.3 * c.timbre - 0.15, 0.005, 0.5);
        let square_sync_ratio = if c.timbre < 0.5 {
            0.0
        } else {
            (c.timbre - 0.5) * (c.timbre - 0.5) * 4.0 * 48.0
        };
        let square_gain = min(c.timbre * 8.0, 1.0);

        let mut saw_pw = if c.morph < 0.5 {
            c.morph + 0.5
        } else {
            1.0 - (c.morph - 0.5) * 2.0
        };
        saw_pw *= 1.1;
        let saw_pw = constrain(saw_pw, 0.005, 1.0);
        let saw_shape = constrain(10.0 - 21.0 * c.morph, 0.0, 1.0);
        let saw_gain = constrain(8.0 * (1.0 - c.morph), 0.02, 1.0);

        let square_sync_f = note_to_frequency(c.note + square_sync_ratio);

        self.sync
            .render_synced(primary_f, square_sync_f, square_pw, 1.0, temp);
        self.variable_saw
            .render(auxiliary_f, saw_pw, saw_shape, out);

        let norm = 1.0 / max(square_gain, saw_gain);

        let mut square_gain_modulation =
            ParameterInterpolator::new(self.square_gain, square_gain * 0.3 * norm, size);
        let mut saw_gain_modulation =
            ParameterInterpolator::new(self.saw_gain, saw_gain * 0.5 * norm, size);
        for (o, t) in out.iter_mut().zip(temp.iter()) {
            *o = *o * saw_gain_modulation.next() + square_gain_modulation.next() * *t;
        }
        self.square_gain = square_gain_modulation.value();
        self.saw_gain = saw_gain_modulation.value();
    }
}
