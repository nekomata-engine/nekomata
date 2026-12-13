//! Pitch helpers shared by the tools-window editors: Hz to MIDI note
//! numbers and back, and note names (`A4`, `C#3`) both ways. A4 is MIDI 69
//! at 440 Hz, as in the pattern step strings.

/// MIDI note number (fractional) for a frequency.
pub(crate) fn hz_to_midi(hz: f32) -> f32 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// Frequency of a (fractional) MIDI note number.
pub(crate) fn midi_to_hz(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}

/// The nearest note's name, sharps only: 440 Hz is `A4`.
pub(crate) fn note_name(hz: f32) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let midi = hz_to_midi(hz).round() as i32;
    let octave = midi.div_euclid(12) - 1;
    format!("{}{octave}", NAMES[midi.rem_euclid(12) as usize])
}

/// A note name (`C#4`, `Db3`, `a4`) as its frequency, or `None` when the
/// text isn't a note.
pub(crate) fn parse_note(text: &str) -> Option<f32> {
    match crate::pattern::parse_note_token(text) {
        Ok(crate::pattern::Step::Pitch(hz, _)) => Some(hz),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_nearest_note_with_sharps() {
        assert_eq!(note_name(440.0), "A4");
        assert_eq!(note_name(261.63), "C4");
        assert_eq!(note_name(277.0), "C#4");
        assert_eq!(note_name(32.70), "C1");
        assert_eq!(note_name(123.47), "B2");
    }

    #[test]
    fn parses_note_names_as_frequencies() {
        assert_eq!(parse_note("A4"), Some(440.0));
        assert_eq!(parse_note(" a5 "), Some(880.0));
        assert!((parse_note("C#4").unwrap() - 277.18).abs() < 0.01);
        assert_eq!(parse_note("Db4"), parse_note("C#4"));
        assert_eq!(parse_note("440"), None);
        assert_eq!(parse_note("-"), None);
        assert_eq!(parse_note("H2"), None);
    }

    #[test]
    fn midi_and_hz_convert_both_ways() {
        assert_eq!(hz_to_midi(440.0), 69.0);
        assert_eq!(midi_to_hz(81.0), 880.0);
    }
}
