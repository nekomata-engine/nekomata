//! Slices (`slices = N`): the note picks one of a sample's equal pieces,
//! which plays at the sample's own speed.

use super::mixer_tests::{frames_until_done, instrument, mixer_with, ramp, render};
use crate::audio_engine::{Event, InstrumentOpts};
use crate::pattern::midi_to_freq;

/// C0, the lowest note, which picks the first slice.
const C0: i32 = 12;

/// The frame a sliced ramp of 1000 frames reads on mixer sample 10, and
/// how many frames it plays, for the part `fields` at MIDI note `midi`.
fn play(fields: &str, midi: i32) -> (f32, usize) {
    let mixer = mixer_with("ramp", ramp(48_000, 1000));
    mixer.post(Event::NoteOn(instrument(
        &format!(
            "return {{ sample = 'ramp', freq = {}, {fields} }}",
            midi_to_freq(midi)
        ),
        1,
    )));
    let out = render(&mixer, 11);
    let frame = out[10].0 * 32768.0 / 8.0;
    (frame, frames_until_done(&mixer, 2000) + 11)
}

#[test]
fn notes_from_the_lowest_up_pick_slices_at_the_samples_own_speed() {
    for (slice, start) in [(0, 0.0), (1, 250.0), (3, 750.0)] {
        let (frame, len) = play("slices = 4", C0 + slice);
        assert!(
            (frame - (start + 10.0)).abs() < 0.1,
            "slice {} reads its own frames at the recorded speed: {frame}",
            slice + 1
        );
        assert!(
            (249..=252).contains(&len),
            "and plays to its own end: {len}"
        );
    }
}

#[test]
fn a_note_above_the_last_slice_plays_nothing() {
    let mixer = mixer_with("ramp", ramp(48_000, 1000));
    mixer.post(Event::NoteOn(instrument(
        &format!(
            "return {{ sample = 'ramp', freq = {}, slices = 4 }}",
            midi_to_freq(C0 + 4)
        ),
        1,
    )));
    let out = render(&mixer, 100);
    assert!(out.iter().all(|&(l, r)| l == 0.0 && r == 0.0));
    assert_eq!(mixer.sounding_for_test(), 0, "and holds no voice");
}

#[test]
fn transpose_and_detune_still_shift_a_slices_pitch() {
    let (frame, len) = play("slices = 4, transpose = 11, detune = 100", C0 + 1);
    assert!(
        (frame - 270.0).abs() < 0.2,
        "an octave up, the second slice twice as fast: {frame}"
    );
    assert!((124..=127).contains(&len), "in half the time: {len}");
}

#[test]
fn one_slice_is_off_and_the_note_sets_the_pitch() {
    let (frame, len) = play("slices = 1", 72);
    assert!(
        (frame - 20.0).abs() < 0.2,
        "C5 plays twice as fast: {frame}"
    );
    assert!((499..=502).contains(&len), "the whole sample: {len}");
}

#[test]
fn slices_is_a_whole_number_from_1_to_128() {
    let read = |slices: &str| {
        let lua = mlua::Lua::new();
        let table: mlua::Table = lua
            .load(format!("return {{ sample = 'ramp', slices = {slices} }}"))
            .eval()
            .unwrap();
        InstrumentOpts::from_lua_table(&table).map(|_| ())
    };
    assert!(read("1").is_ok());
    assert!(read("128").is_ok());
    for bad in ["0", "129", "2.5", "-3", "0/0"] {
        let err = read(bad).expect_err(bad).to_string();
        assert!(
            err.contains("`slices` must be a whole number from 1 to 128"),
            "{bad}: {err}"
        );
    }
}
