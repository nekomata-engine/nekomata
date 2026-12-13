//! The two-octave QWERTY piano shared by the tools-window editors. The
//! lower row `Z`–`M` is one octave, with the home row (`S` `D` `G` `H`
//! `J`) as its sharps; the upper row `Q`–`U` is the octave above, with the
//! number keys (`2` `3` `5` `6` `7`) as its sharps. `[` and `]` shift both
//! rows an octave. Keys are raylib's, which name US-layout positions.

use sola_raylib::prelude::KeyboardKey;

/// Every piano key, lowest note first: the lower row C to B, then the
/// upper row C to B.
pub(crate) const KEYS: [KeyboardKey; 24] = {
    use KeyboardKey::*;
    [
        KEY_Z, KEY_S, KEY_X, KEY_D, KEY_C, KEY_V, KEY_G, KEY_B, KEY_H, KEY_N, KEY_J, KEY_M, KEY_Q,
        KEY_TWO, KEY_W, KEY_THREE, KEY_E, KEY_R, KEY_FIVE, KEY_T, KEY_SIX, KEY_Y, KEY_SEVEN, KEY_U,
    ]
};

/// Shift both rows down and up an octave.
pub(crate) const OCTAVE_DOWN: KeyboardKey = KeyboardKey::KEY_LEFT_BRACKET;
pub(crate) const OCTAVE_UP: KeyboardKey = KeyboardKey::KEY_RIGHT_BRACKET;

/// The piano's octave. `note` maps a key to the MIDI note it plays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Piano {
    /// The MIDI note of the lower row's `Z`.
    lower_c: i32,
}

impl Piano {
    /// The lower row starts at middle C (C4, MIDI 60).
    pub(crate) fn new() -> Self {
        Piano { lower_c: 60 }
    }

    /// The lower row's octave number (`Z` is C4 at octave 4).
    pub(crate) fn octave(&self) -> i32 {
        self.lower_c / 12 - 1
    }

    /// Moves both rows `by` octaves, keeping every key between C0 and B8.
    pub(crate) fn shift(&mut self, by: i32) {
        self.lower_c = (self.octave() + by).clamp(0, 7) * 12 + 12;
    }

    /// The MIDI note `key` plays, or `None` when it isn't a piano key.
    pub(crate) fn note(&self, key: KeyboardKey) -> Option<i32> {
        KEYS.iter()
            .position(|&k| k == key)
            .map(|i| self.lower_c + i as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyboardKey::*;

    #[test]
    fn the_lower_row_plays_the_octave_from_middle_c() {
        let piano = Piano::new();
        let keys = [
            KEY_Z, KEY_S, KEY_X, KEY_D, KEY_C, KEY_V, KEY_G, KEY_B, KEY_H, KEY_N, KEY_J, KEY_M,
        ];
        let notes: Vec<Option<i32>> = keys.iter().map(|&k| piano.note(k)).collect();
        let expected: Vec<Option<i32>> = (60..72).map(Some).collect();
        assert_eq!(notes, expected);
    }

    #[test]
    fn the_upper_row_plays_the_octave_above_with_number_key_sharps() {
        let piano = Piano::new();
        let keys = [
            KEY_Q, KEY_TWO, KEY_W, KEY_THREE, KEY_E, KEY_R, KEY_FIVE, KEY_T, KEY_SIX, KEY_Y,
            KEY_SEVEN, KEY_U,
        ];
        let notes: Vec<Option<i32>> = keys.iter().map(|&k| piano.note(k)).collect();
        let expected: Vec<Option<i32>> = (72..84).map(Some).collect();
        assert_eq!(notes, expected);
    }

    #[test]
    fn octave_shift_moves_both_rows() {
        let mut piano = Piano::new();
        piano.shift(1);
        assert_eq!((piano.note(KEY_Z), piano.note(KEY_U)), (Some(72), Some(95)));
        piano.shift(-3);
        assert_eq!((piano.note(KEY_Z), piano.note(KEY_U)), (Some(36), Some(59)));
        assert_eq!(piano.octave(), 2);
    }

    #[test]
    fn octave_shift_stops_between_c0_and_b8() {
        let mut piano = Piano::new();
        piano.shift(-20);
        assert_eq!((piano.note(KEY_Z), piano.octave()), (Some(12), 0));
        piano.shift(20);
        assert_eq!((piano.note(KEY_U), piano.octave()), (Some(119), 7));
    }

    #[test]
    fn other_keys_play_nothing() {
        let piano = Piano::new();
        for key in [KEY_ONE, KEY_FOUR, KEY_A, KEY_I, KEY_SPACE, KEY_TAB, KEY_F1] {
            assert_eq!(piano.note(key), None, "{key:?}");
        }
    }
}
