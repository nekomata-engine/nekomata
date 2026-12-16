//! 6-op FM (`synth.SIX_OP`): a DX7 voice, six sine operators phase
//! modulating each other through one of the DX7's 32 algorithms, each with
//! its own four-stage envelope. The instrument picks the [`dx7::Dx7Voice`];
//! harmonics sets the note's velocity, which the voice's velocity
//! sensitivity turns into operator levels; timbre brightens or darkens
//! (offsets every modulating operator's level); morph stretches (below
//! `0.5`) or shortens the envelopes. The voice shapes its own decay. The
//! aux output is the main one.
//!
//! Ported from `plaits/dsp/engine2/six_op_engine.{h,cc}` and
//! `plaits/dsp/fm/`. Plaits picks one of 32 voices of a bank with
//! harmonics and reads velocity from its level input; nekomata plays the
//! one voice the instrument carries, at the velocity harmonics sets (ADR
//! 0021). Copyright 2021 Emilie Gillet. MIT licence; see the notice in
//! [`crate::plaits`].

pub(crate) mod dx7;
mod envelope;
mod lfo;
mod operator;
mod units;
mod voice;

use super::dsp::soft_clip;
use super::{BlockParams, MAX_BLOCK_SIZE, ModelDsp, WorkAllocator, WorkBuffer, WorkSlice, trigger};
use crate::synth::SAMPLE_RATE;
use lfo::Lfo;
use units::Patch;
use voice::{Parameters, Voice};

/// Voices the model alternates between, so a new note doesn't cut the last
/// one's release.
const NUM_VOICES: usize = 2;

/// stmlib's `Random`: a linear congruential generator, one per model so
/// parts don't share a sequence.
#[derive(Debug, Clone, Copy)]
pub(super) struct Random {
    state: u32,
}

impl Random {
    fn new() -> Self {
        Self { state: 0x21 }
    }

    pub(super) fn get_float(&mut self) -> f32 {
        self.state = self.state.wrapping_mul(1664525).wrapping_add(1013904223);
        self.state as f32 / 4294967296.0
    }
}

/// One of the model's voices: Plaits' `FMVoice`.
struct FmVoice {
    /// Whether the voice has been given the patch yet.
    loaded: bool,
    lfo: Lfo,
    voice: Voice,
    parameters: Parameters,
}

impl FmVoice {
    fn new() -> Self {
        let sample_rate = SAMPLE_RATE as f32;
        Self {
            loaded: false,
            lfo: Lfo::new(sample_rate),
            voice: Voice::new(sample_rate),
            parameters: Parameters {
                gate: false,
                note: 48.0,
                velocity: 0.5,
                brightness: 0.5,
                envelope_control: 0.5,
                pitch_mod: 0.0,
                amp_mod: 0.0,
            },
        }
    }

    fn load_patch(&mut self, patch: &Patch) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        self.voice.set_patch();
        self.lfo.set(&patch.modulations);
    }

    fn set_modulations(&mut self, lfo: &Lfo) {
        self.parameters.pitch_mod = lfo.pitch_mod();
        self.parameters.amp_mod = lfo.amp_mod();
    }

    fn render(&mut self, patch: &Patch, buffers: &mut [f32], size: usize) {
        if self.loaded {
            self.voice.render(patch, &self.parameters, buffers, size);
        }
    }
}

pub(super) struct SixOp {
    patch: Patch,
    voices: [FmVoice; NUM_VOICES],
    random: Random,
    active_voice: usize,
    rendered_voice: usize,
    /// The voices' buffers for one staggered render.
    temp: WorkSlice,
    /// The second half of the last staggered render, still to play.
    acc: WorkSlice,
}

impl SixOp {
    /// Plays `voice` from the next note on.
    pub(super) fn set_voice(&mut self, voice: &dx7::Dx7Voice) {
        self.patch = Patch::from(voice);
    }
}

impl ModelDsp for SixOp {
    const OUT_GAIN: f32 = 1.0;
    const AUX_GAIN: f32 = 1.0;
    const ALREADY_ENVELOPED: bool = true;

    fn new(work: &mut WorkAllocator) -> Self {
        Self {
            patch: Patch::from(&dx7::SHIPPED[0].1),
            voices: [FmVoice::new(), FmVoice::new()],
            random: Random::new(),
            active_voice: NUM_VOICES - 1,
            rendered_voice: 0,
            temp: work.allocate(MAX_BLOCK_SIZE * 4),
            acc: work.allocate(MAX_BLOCK_SIZE * NUM_VOICES),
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

        if params.trigger & trigger::RISING_EDGE != 0 {
            self.active_voice = (self.active_voice + 1) % NUM_VOICES;
            let v = &mut self.voices[self.active_voice];
            v.load_patch(&self.patch);
            v.lfo.reset();
        }
        let active = self.active_voice;
        {
            let p = &mut self.voices[active].parameters;
            p.note = c.note;
            // nekomata's one departure: harmonics is the velocity.
            p.velocity = c.harmonics;
            p.envelope_control = c.morph;
        }
        self.voices[active].lfo.step(size as f32, &mut self.random);

        let active_loaded = self.voices[active].loaded;
        let active_lfo = self.voices[active].lfo;
        for (i, v) in self.voices.iter_mut().enumerate() {
            v.parameters.brightness = c.timbre;
            v.parameters.gate = params.trigger & trigger::HIGH != 0 && i == active;
            if v.loaded != active_loaded {
                v.lfo.step(size as f32, &mut self.random);
                let lfo = v.lfo;
                v.set_modulations(&lfo);
            } else {
                v.set_modulations(&active_lfo);
            }
        }

        // Staggered rendering: each block one voice renders two blocks'
        // worth, mixed with what the other left for this one.
        let (temp_slice, acc_slice) = (self.temp, self.acc);
        let mut acc = [0.0f32; MAX_BLOCK_SIZE * NUM_VOICES];
        let acc_len = (NUM_VOICES - 1) * size;
        acc[..acc_len].copy_from_slice(&work.get_mut(acc_slice)[..acc_len]);
        let temp = work.get_mut(temp_slice);
        temp[..acc_len].copy_from_slice(&acc[..acc_len]);
        temp[acc_len..NUM_VOICES * size].fill(0.0);
        self.rendered_voice = (self.rendered_voice + 1) % NUM_VOICES;
        self.voices[self.rendered_voice].render(&self.patch, temp, size * NUM_VOICES);

        for i in 0..size {
            let s = soft_clip(temp[i] * 0.25);
            out[i] = s;
            aux[i] = s;
        }
        acc[..acc_len].copy_from_slice(&temp[size..NUM_VOICES * size]);
        work.get_mut(acc_slice)[..acc_len].copy_from_slice(&acc[..acc_len]);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Controls, Model, ModelSettings, PartRenderer};
    use super::dx7::{self, Dx7Voice};

    /// 200 ms of `voice` held at C4 with `harmonics`.
    fn play(voice: Dx7Voice, harmonics: f32) -> Vec<f32> {
        let mut part = Box::new(PartRenderer::new());
        let settings = ModelSettings {
            model: Model::SixOp,
            harmonics,
            timbre: 0.5,
            morph: 0.5,
            dx7: dx7::register(voice).unwrap(),
            words: None,
        };
        part.start_note(&settings);
        let controls = Controls {
            note: 60.0,
            harmonics,
            timbre: 0.5,
            morph: 0.5,
            accent: 0.8,
        };
        (0..9600)
            .map(|_| part.next_sample(true, || controls).0)
            .collect()
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn harmonics_is_the_velocity_a_velocity_sensitive_voice_plays_at() {
        let e_piano = dx7::SHIPPED[0].1;
        let soft = play(e_piano, 0.1);
        let hard = play(e_piano, 1.0);
        assert!(
            rms(&hard) > rms(&soft) * 1.5,
            "hard {} vs soft {}",
            rms(&hard),
            rms(&soft)
        );
    }

    #[test]
    fn a_voice_without_velocity_sensitivity_plays_alike_at_any_harmonics() {
        let mut bytes = *dx7::SHIPPED[0].1.vced();
        for op in 0..6 {
            bytes[op * 21 + 15] = 0;
        }
        let deaf = Dx7Voice::from_vced(&bytes);
        assert_eq!(play(deaf, 0.1), play(deaf, 1.0));
    }

    #[test]
    fn the_instrument_picks_the_dx7_voice_that_plays() {
        let a = play(dx7::SHIPPED[1].1, 0.7);
        let b = play(dx7::SHIPPED[2].1, 0.7);
        assert!(rms(&a) > 0.01 && rms(&b) > 0.01);
        assert_ne!(a, b);
    }
}
