//! Speech (`synth.SPEECH`): vowels from three generations of speech
//! synthesis. Harmonics crossfades from formant filters on a pulse wave,
//! through SAM's 8-bit sines, to LPC-10's lattice filter; morph picks the
//! vowel, timbre shifts the formants (a smaller or larger throat). An LPC
//! note starts on a short consonant. The aux output is the excitation the
//! vowel is shaped from.
//!
//! Plaits gives harmonics' upper two thirds to LPC word banks, whose data
//! comes from Texas Instruments ROMs; nekomata spreads the three vowel
//! synths over the whole range instead and ships no words (see
//! [`lpc_words`]).
//!
//! Ported from `plaits/dsp/engine/speech_engine.{h,cc}`. Copyright 2016
//! Emilie Gillet. MIT licence; see the notice in [`crate::plaits`].

mod lpc;
mod lpc_words;
mod naive;
mod sam;

use super::dsp::note_to_frequency;
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer, WorkSlice, trigger};
use lpc::LpcSpeechSynthController;
use naive::NaiveSpeechSynth;
use sam::SamSpeechSynth;

pub(super) struct Speech {
    naive_speech_synth: NaiveSpeechSynth,
    sam_speech_synth: SamSpeechSynth,
    lpc_speech_synth_controller: LpcSpeechSynthController,
    /// SAM's excitation and output, one block each, for blending.
    temp_buffer: WorkSlice,
}

impl ModelDsp for Speech {
    /// Plaits limits the main output (a negative gain) rather than scaling
    /// it.
    const OUT_GAIN: f32 = -0.7;
    const AUX_GAIN: f32 = 0.8;

    fn new(work: &mut WorkAllocator) -> Self {
        Self {
            naive_speech_synth: NaiveSpeechSynth::new(),
            sam_speech_synth: SamSpeechSynth::new(),
            lpc_speech_synth_controller: LpcSpeechSynthController::new(),
            temp_buffer: work.allocate(2 * super::MAX_BLOCK_SIZE),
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
        let f0 = note_to_frequency(c.note);
        // Plaits' click and consonant on a free-running note only: a
        // triggered note's first block also carries the high bit.
        let click = params.trigger == trigger::RISING_EDGE;

        // 0 naive, 1 SAM, 2 LPC.
        let group = c.harmonics * 2.0;
        let mut blend = group;
        if group <= 1.0 {
            self.naive_speech_synth
                .render(click, f0, c.morph, c.timbre, aux, out);
        } else {
            self.lpc_speech_synth_controller.render(
                params.trigger & trigger::RISING_EDGE != 0,
                f0,
                c.morph,
                c.timbre,
                aux,
                out,
            );
            blend = 2.0 - blend;
        }

        let (temp_0, temp_1) = work
            .get_mut(self.temp_buffer)
            .split_at_mut(super::MAX_BLOCK_SIZE);
        let (temp_0, temp_1) = (&mut temp_0[..size], &mut temp_1[..size]);
        self.sam_speech_synth
            .render(click, f0, c.morph, c.timbre, temp_0, temp_1);

        // Smoothstep, twice (C++ `blend *= blend * (3 - 2 blend)`).
        for _ in 0..2 {
            let step = blend * (3.0 - 2.0 * blend);
            blend *= step;
        }
        for i in 0..size {
            aux[i] += (temp_0[i] - aux[i]) * blend;
            out[i] += (temp_1[i] - out[i]) * blend;
        }
    }
}
