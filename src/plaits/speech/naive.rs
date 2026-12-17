//! Vowels from synthesizer parts: a pulse wave through five band-pass
//! filters set to a vowel's formants.
//!
//! Ported from `plaits/dsp/speech/naive_speech_synth.{h,cc}`. Copyright 2016
//! Emilie Gillet. MIT licence; see the notice in [`crate::plaits`].

use crate::plaits::dsp::{A0, integral_fractional, semitones_to_ratio};
use crate::plaits::filter::{Approximation, Svf};
use crate::plaits::oscillator::{Oscillator, OscillatorShape};

const NUM_FORMANTS: usize = 5;
const NUM_PHONEMES: usize = 5;
const NUM_REGISTERS: usize = 5;

/// A formant: its frequency (a note number, 33 = A0) and level (`/256`).
type Formant = (u8, u8);

/// Each vowel's five formants in five vocal registers.
#[rustfmt::skip]
const PHONEMES: [[[Formant; NUM_FORMANTS]; NUM_REGISTERS]; NUM_PHONEMES] = [
    [
        [(74, 255), (83, 114), (97, 90), (98, 90), (100, 25)],
        [(75, 255), (84, 128), (100, 114), (101, 101), (103, 20)],
        [(76, 255), (85, 128), (100, 18), (102, 16), (104, 3)],
        [(79, 255), (85, 161), (101, 25), (104, 4), (110, 0)],
        [(79, 255), (85, 128), (101, 6), (106, 25), (110, 0)],
    ],
    [
        [(67, 255), (91, 64), (98, 90), (101, 64), (102, 32)],
        [(67, 255), (92, 51), (99, 64), (103, 51), (105, 25)],
        [(69, 255), (93, 51), (100, 32), (102, 25), (103, 25)],
        [(67, 255), (91, 16), (100, 8), (103, 4), (110, 0)],
        [(65, 255), (95, 25), (101, 45), (105, 2), (110, 0)],
    ],
    [
        [(59, 255), (92, 8), (99, 40), (102, 20), (104, 10)],
        [(61, 255), (94, 45), (101, 32), (103, 25), (105, 8)],
        [(60, 255), (93, 16), (101, 16), (104, 4), (105, 4)],
        [(65, 255), (92, 25), (100, 8), (105, 4), (110, 0)],
        [(60, 255), (96, 64), (101, 12), (106, 12), (110, 1)],
    ],
    [
        [(67, 255), (78, 72), (98, 22), (99, 25), (101, 2)],
        [(67, 255), (79, 80), (99, 64), (101, 64), (102, 12)],
        [(68, 255), (79, 80), (100, 12), (102, 20), (103, 5)],
        [(69, 255), (79, 90), (101, 40), (104, 10), (110, 0)],
        [(69, 255), (79, 72), (101, 20), (106, 20), (110, 0)],
    ],
    [
        [(65, 255), (74, 25), (98, 6), (100, 10), (101, 4)],
        [(65, 255), (74, 25), (100, 36), (101, 51), (103, 12)],
        [(66, 255), (75, 25), (100, 18), (102, 8), (104, 5)],
        [(63, 255), (77, 64), (99, 8), (104, 2), (110, 0)],
        [(63, 255), (77, 40), (100, 4), (106, 2), (110, 0)],
    ],
];

/// Plaits' `NaiveSpeechSynth`.
pub(super) struct NaiveSpeechSynth {
    pulse: Oscillator,
    click_duration: usize,
    filter: [Svf; NUM_FORMANTS],
    pulse_coloration: Svf,
}

impl NaiveSpeechSynth {
    pub(super) fn new() -> Self {
        let mut pulse_coloration = Svf::new();
        pulse_coloration.set_f_q(
            Approximation::Dirty,
            800.0 / crate::synth::SAMPLE_RATE as f32,
            0.5,
        );
        Self {
            pulse: Oscillator::new(),
            click_duration: 0,
            filter: std::array::from_fn(|_| Svf::new()),
            pulse_coloration,
        }
    }

    /// Renders a vowel (`phoneme`, `0.0..=1.0` across five) in a vocal
    /// `register` into `output`, and its glottal excitation into
    /// `excitation`. `click` starts a 50 ms click an octave down.
    pub(super) fn render(
        &mut self,
        click: bool,
        frequency: f32,
        phoneme: f32,
        vocal_register: f32,
        excitation: &mut [f32],
        output: &mut [f32],
    ) {
        let size = output.len();
        if click {
            self.click_duration = (crate::synth::SAMPLE_RATE as f32 * 0.05) as usize;
        }
        self.click_duration -= self.click_duration.min(size);

        let frequency = if self.click_duration != 0 {
            frequency * 0.5
        } else {
            frequency
        };

        // The excitation: a glottal pulse.
        self.pulse
            .render(OscillatorShape::ImpulseTrain, frequency, 0.5, excitation);
        for e in excitation.iter_mut() {
            *e = self.pulse_coloration.process(*e).bp;
        }
        for e in excitation.iter_mut() {
            *e *= 4.0;
        }

        let (p_integral, p_fractional) =
            integral_fractional(phoneme * (NUM_PHONEMES as f32 - 1.001));
        let (r_integral, r_fractional) =
            integral_fractional(vocal_register * (NUM_REGISTERS as f32 - 1.001));
        let (p, r) = (p_integral as usize, r_integral as usize);

        output.fill(0.0);
        for (i, filter) in self.filter.iter_mut().enumerate() {
            let p0r0 = PHONEMES[p][r][i];
            let p0r1 = PHONEMES[p][r + 1][i];
            let p1r0 = PHONEMES[p + 1][r][i];
            let p1r1 = PHONEMES[p + 1][r + 1][i];

            let p0r_f =
                f32::from(p0r0.0) + (i32::from(p0r1.0) - i32::from(p0r0.0)) as f32 * r_fractional;
            let p1r_f =
                f32::from(p1r0.0) + (i32::from(p1r1.0) - i32::from(p1r0.0)) as f32 * r_fractional;
            let mut f = p0r_f + (p1r_f - p0r_f) * p_fractional;

            let p0r_a =
                f32::from(p0r0.1) + (i32::from(p0r1.1) - i32::from(p0r0.1)) as f32 * r_fractional;
            let p1r_a =
                f32::from(p1r0.1) + (i32::from(p1r1.1) - i32::from(p1r0.1)) as f32 * r_fractional;
            let a = (p0r_a + (p1r_a - p0r_a) * p_fractional) / 256.0;

            if f >= 160.0 {
                f = 160.0;
            }
            f = A0 * semitones_to_ratio(f - 33.0);
            if self.click_duration != 0 && i == 0 {
                f *= 0.5;
            }
            filter.set_f_q(Approximation::Dirty, f, 20.0);
            for (o, e) in output.iter_mut().zip(excitation.iter()) {
                *o += a * filter.process(*e).bp;
            }
        }
    }
}
