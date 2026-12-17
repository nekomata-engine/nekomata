//! The chords Plaits' chord-playing models pick from with harmonics, and
//! their inversions.
//!
//! Ported from `plaits/dsp/chords/chord_bank.{h,cc}` (the default chord
//! table, not `JON_CHORDS`). Copyright 2021 Emilie Gillet. MIT licence; see
//! the notice in [`crate::plaits`].

use super::dsp::{HysteresisQuantizer, integral_fractional, semitones_to_ratio};

/// Notes in a chord.
pub(super) const NUM_NOTES: usize = 4;
/// Voices an inverted chord is spread over: one more than its notes, so a
/// note can fade from one octave to the next.
pub(super) const NUM_VOICES: usize = NUM_NOTES + 1;
pub(super) const NUM_CHORDS: usize = 11;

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

/// Each chord's short name, as the instrument editor shows it.
#[cfg(desktop)]
pub(crate) const CHORD_NAMES: [&str; NUM_CHORDS] = [
    "OCT", "5", "sus4", "m", "m7", "m9", "m11", "69", "M9", "M7", "M",
];

/// Plaits scales harmonics by this before picking a chord, so the last
/// chord gets a whole step's width below 1.0.
const CHORD_PARAMETER_SCALE: f32 = 1.02;

/// The chord a note plays at a harmonics setting, `0.0..=1.0`: a fresh
/// bank's first pick, as a part's model restarts on every note-on.
#[cfg(desktop)]
pub(crate) fn chord_at(harmonics: f32) -> usize {
    let mut bank = ChordBank::new();
    bank.set_chord(harmonics);
    bank.chord_index_quantizer.quantized_value() as usize
}

/// The harmonics setting in the middle of chord `index`'s range: as far
/// from both neighbours as the quantizer's hysteresis lets a value be,
/// whichever way a modulator moves it.
#[cfg(desktop)]
pub(crate) fn chord_centre(index: usize) -> f32 {
    (index as f32 + 0.5) / (NUM_CHORDS as f32 * CHORD_PARAMETER_SCALE)
}

pub(super) struct ChordBank {
    chord_index_quantizer: HysteresisQuantizer,
    /// [`CHORDS`] as frequency ratios.
    ratios: [[f32; NUM_NOTES]; NUM_CHORDS],
}

impl ChordBank {
    /// A bank set to the first chord (Plaits' `Init` then `Reset`).
    pub(super) fn new() -> Self {
        let mut ratios = [[0.0; NUM_NOTES]; NUM_CHORDS];
        for (chord, ratios) in CHORDS.iter().zip(ratios.iter_mut()) {
            for (semitones, ratio) in chord.iter().zip(ratios.iter_mut()) {
                *ratio = semitones_to_ratio(*semitones);
            }
        }
        Self {
            chord_index_quantizer: HysteresisQuantizer::new(NUM_CHORDS as i32, 0.075, false),
            ratios,
        }
    }

    /// Picks the chord for a harmonics setting, `0.0..=1.0`.
    #[inline]
    pub(super) fn set_chord(&mut self, parameter: f32) {
        self.chord_index_quantizer
            .process(parameter * CHORD_PARAMETER_SCALE);
    }

    /// The current chord's notes as frequency ratios to the root.
    #[inline]
    pub(super) fn ratios(&self) -> &[f32; NUM_NOTES] {
        &self.ratios[self.chord_index_quantizer.quantized_value() as usize]
    }

    /// The current chord voiced for an `inversion` of `0.0..=1.0`: each
    /// step raises the lowest note an octave, crossfading it across two
    /// voices. Fills each voice's frequency ratio and amplitude, and
    /// returns a mask of the voices playing the chord's root.
    pub(super) fn compute_chord_inversion(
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

        for (i, &base) in base_ratio.iter().enumerate() {
            let i = i as i32;
            let transposition =
                0.25 * (1i32 << ((num_notes - 1 + inversion_integral - i) / num_notes)) as f32;
            let target_voice = ((i - num_rotations + num_voices) % num_voices) as usize;
            let previous_voice = ((target_voice as i32 - 1 + num_voices) % num_voices) as usize;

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

#[cfg(all(test, desktop))]
mod tests {
    use super::*;

    #[test]
    fn each_chords_centre_picks_that_chord() {
        for i in 0..NUM_CHORDS {
            assert_eq!(chord_at(chord_centre(i)), i, "chord {i}");
        }
    }

    #[test]
    fn the_ends_of_the_range_pick_the_first_and_last_chords() {
        assert_eq!(chord_at(0.0), 0);
        assert_eq!(chord_at(1.0), NUM_CHORDS - 1);
    }

    #[test]
    fn a_value_between_two_centres_picks_one_of_them() {
        // Halfway from minor (3) to minor 7th (4).
        let v = (chord_centre(3) + chord_centre(4)) / 2.0;
        assert!([3, 4].contains(&chord_at(v)));
    }
}
