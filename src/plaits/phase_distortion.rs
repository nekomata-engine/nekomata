//! Phase distortion (`synth.PHASE_DISTORTION`): a sine read through a
//! bent phase, as Casio's CZ synths did. A second waveshape oscillator,
//! tuned by harmonics, bends the phase; timbre sets how far. On the main
//! output the bending oscillator is hard-synced to the note, which gives a
//! resonant-filter sweep; the aux output lets it run free, which gives a
//! clangorous, FM-like tone.
//!
//! Ported from `plaits/dsp/engine2/phase_distortion_engine.{h,cc}`.
//! Copyright 2021 Emilie Gillet. MIT licence; see the notice in
//! [`crate::plaits`].

use super::dsp::{interpolate, min, note_to_frequency, semitones_to_ratio};
use super::oscillator::VariableShapeOscillator;
use super::resources::LUT_FM_FREQUENCY_QUANTIZER;
use super::sine_oscillator::sine;
use super::{BlockParams, MAX_BLOCK_SIZE, ModelDsp, WorkAllocator, WorkBuffer, WorkSlice};

pub(super) struct PhaseDistortion {
    shaper: VariableShapeOscillator,
    modulator: VariableShapeOscillator,
    /// Two blocks at twice the rate: the synced phase, then the free one.
    temp: WorkSlice,
}

impl ModelDsp for PhaseDistortion {
    const OUT_GAIN: f32 = 0.7;
    const AUX_GAIN: f32 = 0.7;

    fn new(work: &mut WorkAllocator) -> Self {
        Self {
            shaper: VariableShapeOscillator::new(),
            modulator: VariableShapeOscillator::new(),
            temp: work.allocate(MAX_BLOCK_SIZE * 4),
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
        let f0 = 0.5 * note_to_frequency(c.note);
        let modulator_f = min(
            0.25,
            f0 * semitones_to_ratio(interpolate(&LUT_FM_FREQUENCY_QUANTIZER, c.harmonics, 128.0)),
        );
        let pw = 0.5 + c.morph * 0.49;
        let amount = 8.0 * c.timbre * c.timbre * (1.0 - modulator_f * 3.8);

        // Twice the output rate.
        let (synced, free_running) = work.get_mut(self.temp)[..4 * size].split_at_mut(2 * size);
        self.shaper
            .render_phase::<true>(f0, modulator_f, pw, 0.0, amount, synced);
        self.modulator
            .render_phase::<false>(f0, modulator_f, pw, 0.0, amount, free_running);

        // Naive downsampling by two.
        for (i, (o, a)) in out.iter_mut().zip(aux.iter_mut()).enumerate() {
            *o = 0.5 * sine(synced[2 * i] + 0.25);
            *o += 0.5 * sine(synced[2 * i + 1] + 0.25);
            *a = 0.5 * sine(free_running[2 * i] + 0.25);
            *a += 0.5 * sine(free_running[2 * i + 1] + 0.25);
        }
    }
}
