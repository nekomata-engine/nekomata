//! The sample step commands (`STA`, `LOP`, `LEN`, `DEG`, `SLI`, `PLY`,
//! ADR 0033) as a song plays them on a sample part, and the model
//! commands doing nothing there; the sample commands do nothing on a
//! model part.

use super::mixer_tests::{mixer_with, ramp, render};
use crate::audio_engine::{AudioEngine, Event, InstrumentOpts};

/// Samples a step lasts at 120 bpm, four steps a beat.
const STEP: usize = 6000;

/// What `mixer` plays over `frames` frames of a one-track song: the
/// instrument `instrument` (a Lua table) plays the steps `steps` (a Lua
/// step table) at 120 bpm, four steps a beat.
fn play(mixer: &AudioEngine, instrument: &str, steps: &str, frames: usize) -> Frames {
    use crate::song::{PhraseSpec, SongSpec};
    let lua = mlua::Lua::new();
    let table: mlua::Table = lua.load(instrument).eval().unwrap();
    let opts = InstrumentOpts::from_lua_table(&table).unwrap();
    let steps: mlua::Table = lua.load(format!("return {steps}")).eval().unwrap();
    let spec = SongSpec {
        bpm: 120.0,
        markers: Vec::new(),
        instruments: [("kit".to_string(), opts)].into(),
        phrases: [(
            "p".to_string(),
            PhraseSpec {
                steps: crate::api::engine::parse_steps(&steps, "phrase 'p'").unwrap(),
                steps_per_beat: 4.0,
                instrument: Some("kit".to_string()),
                step_instruments: Vec::new(),
            },
        )]
        .into(),
        chains: [("c".to_string(), vec!["p".into()])].into(),
        rows: vec![vec![Some("c".to_string())]],
    };
    // The test leaks the song and its player: the registry is what frees
    // them.
    let song = Box::into_raw(Box::new(crate::song::compile(spec).unwrap()));
    let player = Box::into_raw(Box::new(crate::song_player::SongPlayer::new(1, unsafe {
        &*song
    })));
    mixer.post(Event::SongStart {
        slot: 0,
        player,
        song,
    });
    render(mixer, frames)
}

/// The ramp frames a sample part playing `steps` reads, `frames` of them:
/// a 1000-frame ramp, at its recorded speed for a C4, `fields` added to
/// the part.
fn ramp_frames(fields: &str, steps: &str, frames: usize) -> Vec<i32> {
    let mixer = mixer_with("ramp", ramp(48_000, 1000));
    let instrument = format!("return {{ sample = 'ramp', {fields} }}");
    play(&mixer, &instrument, steps, frames)
        .iter()
        .map(|&(l, _)| (l * 32768.0 / 8.0).round() as i32)
        .collect()
}

/// How many frames from the first are not silent.
fn sounding(frames: &[i32]) -> usize {
    frames.iter().rposition(|&f| f != 0).map_or(0, |i| i + 1)
}

#[test]
fn sta_starts_the_sample_part_at_xx_over_ff() {
    let plain = ramp_frames("", r#"{ "C4" }"#, 3);
    assert_eq!(plain, [0, 1, 2]);
    let half = ramp_frames("", r#"{ { note = "C4", cmd = "STA80" } }"#, 3);
    assert_eq!(half, [502, 503, 504], "0x80 / 0xFF of 1000 frames in");
}

#[test]
fn len_shortens_the_stretch() {
    let quarter = ramp_frames("", r#"{ { note = "C4", cmd = "LEN40" } }"#, 2000);
    assert!(
        (250..=253).contains(&sounding(&quarter)),
        "0x40 / 0xFF of the sample: {}",
        sounding(&quarter)
    );
}

#[test]
fn lop_moves_the_loop_start() {
    // A forward loop, once through its 1000 frames, comes round to the
    // loop start.
    let frames = ramp_frames(
        "play_mode = 2",
        r#"{ { note = "C4", cmd = "LOP80" } }"#,
        1001,
    );
    assert_eq!(frames[999], 999);
    assert_eq!(frames[1000], 502, "the loop starts at 0x80 / 0xFF");
    let unmoved = ramp_frames("play_mode = 2", r#"{ "C4" }"#, 1001);
    assert_eq!(unmoved[1000], 0);
}

#[test]
fn deg_holds_each_frame_for_longer() {
    // DEGFF is full degrade: each frame read held for 64 mixer samples.
    let frames = ramp_frames("", r#"{ { note = "C4", cmd = "DEGFF" } }"#, 65);
    assert!(frames[..64].iter().all(|&f| f == 0), "{frames:?}");
    assert_eq!(frames[64], 64);
}

#[test]
fn sli_cues_slice_xx_whatever_the_note() {
    // Four slices of 250 frames: C0 picks the first, SLI02 the third.
    let frames = ramp_frames("slices = 4", r#"{ { note = "C0", cmd = "SLI02" } }"#, 300);
    assert_eq!(&frames[..2], [500, 501]);
    assert_eq!(sounding(&frames), 250, "to the slice's end");
    let past = ramp_frames("slices = 4", r#"{ { note = "C0", cmd = "SLI04" } }"#, 2);
    assert_eq!(past, [0, 1], "there is no slice 4: the note's plays");
}

#[test]
fn sli_on_a_tie_cues_the_held_voice() {
    // A looping slice held into the second step, where SLI01 cues the
    // second slice.
    let frames = ramp_frames(
        "slices = 4, play_mode = 2",
        r#"{ "C0", { note = "&", cmd = "SLI01" } }"#,
        STEP + 2,
    );
    assert_eq!(frames[STEP - 1], ((STEP - 1) % 250) as i32, "slice 0 loops");
    assert_eq!(&frames[STEP..], [250, 251]);
}

#[test]
fn ply_sets_the_play_mode() {
    let reversed = ramp_frames("", r#"{ { note = "C4", cmd = "PLY01" } }"#, 3);
    assert_eq!(reversed, [999, 998, 997], "PLY01 is reverse");
    let looped = ramp_frames("", r#"{ { note = "C4", cmd = "PLY02" } }"#, 1001);
    assert_eq!(looped[1000], 0, "PLY02 is forward loop");
}

#[test]
fn the_next_note_plays_the_instruments_own_controls_again() {
    let frames = ramp_frames(
        "",
        r#"{ { note = "C4", cmd = "STA80", cmd2 = "PLY01" }, "-", "C4" }"#,
        2 * STEP + 2,
    );
    assert_eq!(frames[0], 999, "back from the end to 0x80 / 0xFF");
    assert_eq!(&frames[2 * STEP..], [0, 1]);
}

/// Frames as the mixer plays them, left and right.
type Frames = Vec<(f32, f32)>;

/// What the instrument `instrument` plays for a C4 carrying `cmd`, and
/// without it.
fn with_and_without(instrument: &str, cmd: &str) -> (Frames, Frames) {
    let run = |steps: &str| {
        let mixer = mixer_with("ramp", ramp(48_000, 1000));
        play(&mixer, instrument, steps, 2000)
    };
    (
        run(&format!(r#"{{ {{ note = "C4", cmd = "{cmd}" }} }}"#)),
        run(r#"{ "C4" }"#),
    )
}

#[test]
fn the_model_commands_do_nothing_on_a_sample_part() {
    {
        let fields = "";
        let instrument = format!("return {{ sample = 'ramp', freq = 261.63{fields} }}");
        for cmd in ["HAR00", "TBRFF", "MOR80", "AUXFF"] {
            let (with, without) = with_and_without(&instrument, cmd);
            assert!(with.iter().any(|&(l, _)| l != 0.0), "{cmd} plays");
            assert_eq!(with, without, "{cmd} changes nothing");
        }
    }
    // A stereo sample takes the stereo path through the tone.
    let mixer = mixer_with(
        "duo",
        super::test_support::wav16(48_000, 2, &[1000, -1000, 2000, -2000, 3000, -3000]),
    );
    let instrument = "return { sample = 'duo' }";
    let with = play(
        &mixer,
        instrument,
        r#"{ { note = "C4", cmd = "AUXFF" } }"#,
        3,
    );
    let mixer = mixer_with(
        "duo",
        super::test_support::wav16(48_000, 2, &[1000, -1000, 2000, -2000, 3000, -3000]),
    );
    assert_eq!(with, play(&mixer, instrument, r#"{ "C4" }"#, 3));
}

#[test]
fn the_sample_commands_do_nothing_on_a_model_part() {
    let instrument = "return { model = 0, harmonics = 0.3, timbre = 0.6 }";
    for cmd in ["STA80", "LOP40", "LEN10", "SLI01", "PLY01"] {
        let (with, without) = with_and_without(instrument, cmd);
        assert!(with.iter().any(|&(l, _)| l != 0.0), "{cmd} plays");
        assert_eq!(with, without, "{cmd} changes nothing");
    }
}

#[test]
fn deg_degrades_a_model_part_too() {
    let (with, without) = with_and_without("return { model = 0 }", "DEGFF");
    assert_ne!(with, without);
}

#[test]
fn a_sample_command_moves_only_the_sample_part_of_a_layered_voice() {
    // A model part layered with a sample part: STA80 moves the sample,
    // so the voice differs from the plain note by the sample alone.
    let instrument = "return { parts = {
        { model = 0, volume = 0.5 },
        { sample = 'ramp', volume = 0.5 },
    } }";
    let (with, without) = with_and_without(instrument, "STA80");
    assert_ne!(with, without, "the sample part moved");
    let (with, without) = with_and_without(instrument, "HARFF");
    assert_ne!(with, without, "and HAR moves the model part");
}
