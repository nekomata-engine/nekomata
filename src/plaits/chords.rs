//! Chords (`synth.CHORDS`): a four-note chord on five voices. Harmonics
//! picks the chord (octaves, fifths, sus4, minor, minor 7th, 9th and 11th,
//! 6/9, major 9th and 7th, major), timbre its inversion and voicing, morph
//! the sound: divide-down organ and string-machine registrations, then
//! wavetables. The aux output plays the chord's root alone.
//!
//! Ported from `plaits/dsp/engine/chord_engine.{h,cc}` and
//! `plaits/dsp/chords/chord_bank.{h,cc}`. Copyright 2016-2021 Emilie
//! Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::chord_bank::{ChordBank, NUM_VOICES};
use super::dsp::{constrain, integral_fractional, max, note_to_frequency, one_pole};
use super::string_synth_oscillator::{REGISTRATION_SIZE, StringSynthOscillator};
use super::wavetable_oscillator::{WavetableOscillator, wave};
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer};

const NUM_HARMONICS: usize = 3;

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

        let mut harmonics = [0.0; REGISTRATION_SIZE];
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
