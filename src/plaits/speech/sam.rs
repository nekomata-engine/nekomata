//! Vowels the way the 8-bit speech program SAM made them: three sines at a
//! vowel's formants, restarted on every glottal pulse.
//!
//! Ported from `plaits/dsp/speech/sam_speech_synth.{h,cc}`. Copyright 2016
//! Emilie Gillet. MIT licence; see the notice in [`crate::plaits`].

use crate::plaits::dsp::{
    ParameterInterpolator, integral_fractional, min, next_blep_sample, this_blep_sample,
};
use crate::plaits::sine_oscillator::sine_raw;

const NUM_FORMANTS: usize = 3;
const NUM_VOWELS: usize = 9;
const NUM_CONSONANTS: usize = 8;
const NUM_PHONEMES: usize = NUM_VOWELS + NUM_CONSONANTS;

/// A formant: its frequency and an index into [`FORMANT_AMPLITUDE_LUT`].
type Formant = (u8, u8);

/// Vowels then consonants, three formants each, and a guard entry.
#[rustfmt::skip]
const PHONEMES: [[Formant; NUM_FORMANTS]; NUM_PHONEMES + 1] = [
    [(60, 15), (90, 13), (200, 1)],
    [(40, 13), (114, 12), (139, 6)],
    [(33, 14), (155, 12), (209, 7)],
    [(22, 13), (189, 10), (247, 8)],
    [(51, 15), (99, 12), (195, 1)],
    [(29, 13), (65, 8), (180, 0)],
    [(13, 12), (103, 3), (182, 0)],
    [(20, 15), (114, 3), (213, 0)],
    [(13, 7), (164, 3), (222, 14)],
    [(13, 9), (121, 9), (254, 0)],
    [(40, 12), (112, 10), (114, 5)],
    [(24, 13), (54, 8), (157, 0)],
    [(33, 14), (155, 12), (166, 7)],
    [(36, 14), (83, 8), (249, 1)],
    [(40, 14), (114, 12), (139, 6)],
    [(13, 5), (58, 5), (182, 5)],
    [(13, 7), (164, 10), (222, 14)],
    [(13, 7), (164, 10), (222, 14)],
];

#[allow(clippy::excessive_precision)]
const FORMANT_AMPLITUDE_LUT: [f32; 16] = [
    0.03125000, 0.03756299, 0.04515131, 0.05427259, 0.06523652, 0.07841532, 0.09425646, 0.11329776,
    0.13618570, 0.16369736, 0.19676682, 0.23651683, 0.28429697, 0.34172946, 0.41076422, 0.49374509,
];

/// Plaits' `SAMSpeechSynth`.
pub(super) struct SamSpeechSynth {
    phase: f32,
    frequency: f32,
    pulse_next_sample: f32,
    pulse_lp: f32,
    formant_phase: [u32; NUM_FORMANTS],
    consonant_samples: usize,
    consonant_index: f32,
}

impl SamSpeechSynth {
    pub(super) fn new() -> Self {
        Self {
            phase: 0.0,
            frequency: 0.0,
            pulse_next_sample: 0.0,
            pulse_lp: 0.0,
            formant_phase: [0; NUM_FORMANTS],
            consonant_samples: 0,
            consonant_index: 0.0,
        }
    }

    /// The formant increments (32-bit phase per sample) and levels at a
    /// fractional `phoneme`, formants raised by `formant_shift`.
    fn interpolate_phoneme_data(
        phoneme: f32,
        formant_shift: f32,
    ) -> ([u32; NUM_FORMANTS], [f32; NUM_FORMANTS]) {
        let (integral, fractional) = integral_fractional(phoneme);
        let p_1 = &PHONEMES[integral as usize];
        let p_2 = &PHONEMES[integral as usize + 1];

        let formant_shift = 1.0 + formant_shift * 2.5;
        let mut frequency = [0; NUM_FORMANTS];
        let mut amplitude = [0.0; NUM_FORMANTS];
        for i in 0..NUM_FORMANTS {
            let f_1 = f32::from(p_1[i].0);
            let f_2 = f32::from(p_2[i].0);
            let mut f = f_1 + (f_2 - f_1) * fractional;
            f *= 8.0 * formant_shift * 4_294_967_296.0 / crate::synth::SAMPLE_RATE as f32;
            frequency[i] = f as u32;

            let a_1 = FORMANT_AMPLITUDE_LUT[usize::from(p_1[i].1)];
            let a_2 = FORMANT_AMPLITUDE_LUT[usize::from(p_2[i].1)];
            amplitude[i] = a_1 + (a_2 - a_1) * fractional;
        }
        (frequency, amplitude)
    }

    /// Renders a `vowel` (`0.0..=1.0` across nine) into `output`, and its
    /// excitation into `excitation`. `consonant` starts a 50 ms consonant.
    pub(super) fn render(
        &mut self,
        consonant: bool,
        frequency: f32,
        vowel: f32,
        formant_shift: f32,
        excitation: &mut [f32],
        output: &mut [f32],
    ) {
        let size = output.len();
        let frequency = if frequency >= 0.0625 {
            0.0625
        } else {
            frequency
        };

        if consonant {
            self.consonant_samples = (crate::synth::SAMPLE_RATE as f32 * 0.05) as usize;
            let r = ((vowel + 3.0 * frequency + 7.0 * formant_shift) * 8.0) as i32;
            self.consonant_index = (r % NUM_CONSONANTS as i32) as f32;
        }
        self.consonant_samples -= self.consonant_samples.min(size);

        let phoneme = if self.consonant_samples != 0 {
            self.consonant_index + NUM_VOWELS as f32
        } else {
            vowel * (NUM_VOWELS as f32 - 1.0001)
        };

        let (formant_frequency, formant_amplitude) =
            Self::interpolate_phoneme_data(phoneme, formant_shift);

        let mut fm = ParameterInterpolator::new(self.frequency, frequency, size);
        let mut pulse_next_sample = self.pulse_next_sample;

        for (e, o) in excitation.iter_mut().zip(output.iter_mut()) {
            let mut pulse_this_sample = pulse_next_sample;
            pulse_next_sample = 0.0;
            let frequency = fm.next();
            self.phase += frequency;

            if self.phase >= 1.0 {
                self.phase -= 1.0;
                let t = self.phase / frequency;
                for (phase, &increment) in self.formant_phase.iter_mut().zip(&formant_frequency) {
                    *phase = (t * increment as f32) as u32;
                }
                pulse_this_sample -= this_blep_sample(t);
                pulse_next_sample -= next_blep_sample(t);
            } else {
                for (phase, &increment) in self.formant_phase.iter_mut().zip(&formant_frequency) {
                    *phase = phase.wrapping_add(increment);
                }
            }
            pulse_next_sample += self.phase;

            let d = pulse_this_sample - 0.5 - self.pulse_lp;
            self.pulse_lp += min(16.0 * frequency, 1.0) * d;
            *e = d;

            let mut s = 0.0;
            for (&phase, &amplitude) in self.formant_phase.iter().zip(&formant_amplitude) {
                s += sine_raw(phase) * amplitude;
            }
            s *= 1.0 - self.phase;
            *o = s;
        }
        self.pulse_next_sample = pulse_next_sample;
        self.frequency = fm.value();
    }
}
