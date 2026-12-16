//! Chords (`synth.CHORDS`): a four-note chord on five voices. Harmonics
//! picks the chord (octaves, fifths, sus4, minor, minor 7th, 9th and 11th,
//! 6/9, major 9th and 7th, major), timbre its inversion and voicing, morph
//! the sound: divide-down organ and string-machine registrations, then
//! wavetables. The aux output plays the chord's root alone.
//!
//! Ported from `plaits/dsp/engine/chord_engine.{h,cc}` and
//! `plaits/dsp/chords/chord_bank.{h,cc}`. Copyright 2016-2021 Emilie
//! Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::dsp::{
    constrain, integral_fractional, max, note_to_frequency, one_pole, semitones_to_ratio,
};
use super::hysteresis_quantizer::HysteresisQuantizer;
use super::string_synth_oscillator::StringSynthOscillator;
use super::wavetable_oscillator::{WavetableOscillator, wave};
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer};

const NUM_NOTES: usize = 4;
const NUM_VOICES: usize = NUM_NOTES + 1;
const NUM_CHORDS: usize = 11;
const NUM_HARMONICS: usize = 3;

/// Each chord's notes in semitones above the root.
const CHORDS: [[f32; NUM_NOTES]; NUM_CHORDS] = [
    [0.00, 0.01, 11.99, 12.00], // Octave
    [0.00, 7.00, 7.01, 12.00],  // Fifth
    [0.00, 5.00, 7.00, 12.00],  // sus4
    [0.00, 3.00, 7.00, 12.00],  // Minor
    [0.00, 3.00, 7.00, 10.00],  // Minor 7th
    [0.00, 3.00, 10.00, 14.00], // Minor 9th
    [0.00, 3.00, 10.00, 17.00], // Minor 11th
    [0.00, 2.00, 9.00, 16.00],  // 6/9
    [0.00, 4.00, 11.00, 14.00], // Major 9th
    [0.00, 4.00, 7.00, 11.00],  // Major 7th
    [0.00, 4.00, 7.00, 12.00],  // Major
];

/// Where along morph each voice crosses from organ to wavetable.
const FADE_POINT: [f32; NUM_VOICES] = [0.55, 0.47, 0.49, 0.51, 0.53];

const REGISTRATION_TABLE_SIZE: usize = 8;

/// Organ registrations morph sweeps through, as levels of the
/// [`StringSynthOscillator`]'s seven waves (the last is always off).
const REGISTRATIONS: [[f32; NUM_HARMONICS * 2]; REGISTRATION_TABLE_SIZE] = [
    [0.0, 1.0, 0.0, 0.0, 0.0, 0.0],    // Square
    [1.0, 0.0, 0.0, 0.0, 0.0, 0.0],    // Saw
    [0.5, 0.0, 0.5, 0.0, 0.0, 0.0],    // Saw + saw
    [0.33, 0.0, 0.33, 0.0, 0.33, 0.0], // Full saw
    [0.33, 0.0, 0.0, 0.33, 0.0, 0.33], // Full saw + square hybrid
    [0.5, 0.0, 0.0, 0.0, 0.0, 0.5],    // Saw + high square harmonic
    [0.0, 0.5, 0.0, 0.0, 0.0, 0.5],    // Square + high square harmonic
    [0.0, 0.1, 0.1, 0.0, 0.2, 0.6],    // Saw + square + high harmonic
];

/// The waves the wavetable voices morph through: (bank, row, column) of
/// Plaits' wavetable.
const WAVETABLE: [(usize, usize, usize); 15] = [
    (2, 6, 1),
    (2, 6, 6),
    (2, 6, 4),
    (0, 6, 0),
    (0, 6, 1),
    (0, 6, 2),
    (0, 6, 7),
    (2, 4, 7),
    (2, 4, 6),
    (2, 4, 5),
    (2, 4, 4),
    (2, 4, 3),
    (2, 4, 2),
    (2, 4, 1),
    (2, 4, 0),
];

/// The chord table and the chord harmonics selects. Plaits' `ChordBank`
/// (the parts the chords model uses).
struct ChordBank {
    chord_index_quantizer: HysteresisQuantizer,
    ratios: [[f32; NUM_NOTES]; NUM_CHORDS],
}

impl ChordBank {
    fn new() -> Self {
        Self {
            chord_index_quantizer: HysteresisQuantizer::new(NUM_CHORDS as i32, 0.075, false),
            ratios: CHORDS.map(|chord| chord.map(semitones_to_ratio)),
        }
    }

    fn set_chord(&mut self, parameter: f32) {
        self.chord_index_quantizer.process(parameter * 1.02);
    }

    fn ratios(&self) -> &[f32; NUM_NOTES] {
        &self.ratios[self.chord_index_quantizer.quantized_value() as usize]
    }

    /// Spreads the chord over the voices for an `inversion` in `0.0..1.0`:
    /// writes each voice's frequency ratio and level, and returns a mask of
    /// the voices that play the root.
    fn compute_chord_inversion(
        &self,
        inversion: f32,
        ratios: &mut [f32; NUM_VOICES],
        amplitudes: &mut [f32; NUM_VOICES],
    ) -> i32 {
        const BASE_GAIN: f32 = 0.25;
        let base_ratio = self.ratios();
        let (inversion_integral, inversion_fractional) =
            integral_fractional(inversion * (NUM_NOTES * NUM_VOICES) as f32);

        let num_notes = NUM_NOTES as i32;
        let num_voices = NUM_VOICES as i32;
        let num_rotations = inversion_integral / num_notes;
        let rotated_note = inversion_integral % num_notes;

        let mut mask = 0;
        for i in 0..num_notes {
            let transposition =
                0.25 * (1 << ((num_notes - 1 + inversion_integral - i) / num_notes)) as f32;
            let target_voice = ((i - num_rotations + num_voices) % num_voices) as usize;
            let previous_voice = ((target_voice as i32 - 1 + num_voices) % num_voices) as usize;
            let base = base_ratio[i as usize];

            if i == rotated_note {
                ratios[target_voice] = base * transposition;
                ratios[previous_voice] = ratios[target_voice] * 2.0;
                amplitudes[previous_voice] = BASE_GAIN * inversion_fractional;
                amplitudes[target_voice] = BASE_GAIN * (1.0 - inversion_fractional);
            } else if i < rotated_note {
                ratios[previous_voice] = base * transposition;
                amplitudes[previous_voice] = BASE_GAIN;
            } else {
                ratios[target_voice] = base * transposition;
                amplitudes[target_voice] = BASE_GAIN;
            }

            if i == 0 {
                if i >= rotated_note {
                    mask |= 1 << target_voice;
                }
                if i <= rotated_note {
                    mask |= 1 << previous_voice;
                }
            }
        }
        mask
    }
}

pub(super) struct Chords {
    divide_down_voice: [StringSynthOscillator; NUM_VOICES],
    wavetable_voice: [WavetableOscillator; NUM_VOICES],
    chords: ChordBank,
    morph_lp: f32,
    timbre_lp: f32,
}

/// The organ registration at `registration` (`0.0..=1.0`), blended between
/// neighbouring entries of [`REGISTRATIONS`].
fn compute_registration(registration: f32, amplitudes: &mut [f32]) {
    let (integral, fractional) =
        integral_fractional(registration * (REGISTRATION_TABLE_SIZE as f32 - 1.001));
    let integral = integral as usize;
    for (i, amplitude) in amplitudes.iter_mut().enumerate().take(NUM_HARMONICS * 2) {
        let a = REGISTRATIONS[integral][i];
        let b = REGISTRATIONS[integral + 1][i];
        *amplitude = a + (b - a) * fractional;
    }
}

impl ModelDsp for Chords {
    const OUT_GAIN: f32 = 0.8;
    const AUX_GAIN: f32 = 0.8;

    fn new(_work: &mut WorkAllocator) -> Self {
        Self {
            divide_down_voice: std::array::from_fn(|_| StringSynthOscillator::new()),
            wavetable_voice: std::array::from_fn(|_| WavetableOscillator::new()),
            chords: ChordBank::new(),
            morph_lp: 0.0,
            timbre_lp: 0.0,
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
        one_pole(&mut self.morph_lp, c.morph, 0.1);
        one_pole(&mut self.timbre_lp, c.timbre, 0.1);

        self.chords.set_chord(c.harmonics);

        let mut harmonics = [0.0; NUM_HARMONICS * 2 + 2];
        let mut note_amplitudes = [0.0; NUM_VOICES];
        let registration = max(1.0 - self.morph_lp * 2.15, 0.0);
        compute_registration(registration, &mut harmonics);

        let mut ratios = [0.0; NUM_VOICES];
        let aux_note_mask =
            self.chords
                .compute_chord_inversion(self.timbre_lp, &mut ratios, &mut note_amplitudes);

        out.fill(0.0);
        aux.fill(0.0);

        let f0 = note_to_frequency(c.note) * 0.998;
        let waveform = max((self.morph_lp - 0.535) * 2.15, 0.0);
        let wavetable = WAVETABLE.map(|(bank, row, column)| wave(bank * 64 + row * 8 + column));

        for note in 0..NUM_VOICES {
            let wavetable_amount = constrain(50.0 * (self.morph_lp - FADE_POINT[note]), 0.0, 1.0);
            let mut divide_down_amount = 1.0 - wavetable_amount;
            let destination: &mut [f32] = if (1 << note) & aux_note_mask != 0 {
                &mut *aux
            } else {
                &mut *out
            };

            let note_f0 = f0 * ratios[note];
            let divide_down_gain = constrain(4.0 - note_f0 * 32.0, 0.0, 1.0);
            divide_down_amount *= divide_down_gain;

            if wavetable_amount != 0.0 {
                self.wavetable_voice[note].render(
                    note_f0 * 1.004,
                    note_amplitudes[note] * wavetable_amount,
                    waveform,
                    &wavetable,
                    destination,
                );
            }

            if divide_down_amount != 0.0 {
                self.divide_down_voice[note].render(
                    note_f0,
                    &harmonics,
                    note_amplitudes[note] * divide_down_amount,
                    destination,
                );
            }
        }

        for (o, a) in out.iter_mut().zip(aux.iter_mut()) {
            *o += *a;
            *a *= 3.0;
        }
    }
}
