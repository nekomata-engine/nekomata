//! Sample parts played through a mixer of the test's own, as a game hears
//! them.

use super::test_support::wav16;
use super::{SampleName, register, wav};
use crate::audio_engine::{AudioEngine, Bus, Event, InstrumentOpts};

/// C4, which plays a sample at its recorded speed.
pub(super) const C4_HZ: f32 = 261.625_58;

/// A mixer of the test's own whose sample `stem` is the WAV file `file`.
pub(super) fn mixer_with(stem: &str, file: Vec<u8>) -> Box<AudioEngine> {
    let mixer = AudioEngine::new_for_test();
    let id = register(wav::read(file).unwrap()).unwrap();
    mixer.set_sample(SampleName::intern(stem).unwrap(), Some(id));
    mixer
}

/// The instrument the Lua table `src` reads as, on voice `id`.
pub(super) fn instrument(src: &str, id: u32) -> crate::audio_engine::Instrument {
    let lua = mlua::Lua::new();
    let table: mlua::Table = lua.load(src).eval().unwrap();
    InstrumentOpts::from_lua_table(&table)
        .unwrap()
        .resolve(id, Bus::Sfx)
}

/// `mixer`'s next `frames` frames, left and right, undoing the mixer's
/// soft clip so they read as the voices summed.
pub(super) fn render(mixer: &AudioEngine, frames: usize) -> Vec<(f32, f32)> {
    mixer
        .render_for_test(frames)
        .chunks(2)
        .map(|f| (f[0].atanh(), f[1].atanh()))
        .collect()
}

/// A mono ramp of `frames` frames: frame `i` is `i * 8 / 32768`.
pub(super) fn ramp(rate: u32, frames: usize) -> Vec<u8> {
    let values: Vec<i16> = (0..frames).map(|i| (i * 8) as i16).collect();
    wav16(rate, 1, &values)
}

/// How many frames the voice plays before it ends, at most `limit`.
pub(super) fn frames_until_done(mixer: &AudioEngine, limit: usize) -> usize {
    for n in 0..limit {
        mixer.render_for_test(1);
        if mixer.sounding_for_test() == 0 {
            return n;
        }
    }
    limit
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 2e-4
}

#[test]
fn c4_plays_a_sample_at_its_recorded_speed_and_an_octave_up_twice_as_fast() {
    let at = |freq: f32, rate: u32| {
        let mixer = mixer_with("ramp", ramp(rate, 1000));
        mixer.post(Event::NoteOn(instrument(
            &format!("return {{ sample = 'ramp', freq = {freq} }}"),
            1,
        )));
        let out = render(&mixer, 101);
        (
            out[100].0 * 32768.0 / 8.0,
            frames_until_done(&mixer, 2000) + 101,
        )
    };
    let (c4, c4_len) = at(C4_HZ, 48_000);
    assert!(
        (c4 - 100.0).abs() < 0.1,
        "C4 reads frame 100 on sample 100: {c4}"
    );
    assert!(
        (999..=1002).contains(&c4_len),
        "and plays all 1000 frames: {c4_len}"
    );

    let (c5, c5_len) = at(2.0 * C4_HZ, 48_000);
    assert!((c5 - 200.0).abs() < 0.2, "C5 reads frame 200: {c5}");
    assert!((499..=502).contains(&c5_len), "in half the time: {c5_len}");

    let (slow, _) = at(C4_HZ, 24_000);
    assert!(
        (slow - 50.0).abs() < 0.1,
        "a 24 kHz file at C4 keeps its speed: {slow}"
    );
}

#[test]
fn transpose_detune_and_a_pin_move_the_speed() {
    let at = |src: &str| {
        let mixer = mixer_with("ramp", ramp(48_000, 1000));
        mixer.post(Event::NoteOn(instrument(src, 1)));
        render(&mixer, 101)[100].0 * 32768.0 / 8.0
    };
    let c4 = format!("freq = {C4_HZ}");
    let up = at(&format!(
        "return {{ sample = 'ramp', {c4}, transpose = 12 }}"
    ));
    assert!((up - 200.0).abs() < 0.2, "an octave's transpose: {up}");
    let detuned = at(&format!(
        "return {{ sample = 'ramp', {c4}, transpose = 11, detune = 100 }}"
    ));
    assert!(
        (detuned - 200.0).abs() < 0.2,
        "eleven semitones and 100 cents: {detuned}"
    );
    let pinned = at(&format!(
        "return {{ sample = 'ramp', freq = 999, pin = {} }}",
        2.0 * C4_HZ
    ));
    assert!(
        (pinned - 200.0).abs() < 0.2,
        "a pin an octave up, whatever the note: {pinned}"
    );
}

#[test]
fn a_stereo_sample_stays_stereo_and_pan_balances_it() {
    let file = || wav16(48_000, 2, &[6554, 3277].repeat(64));
    let frame = |pan: f32| {
        let mixer = mixer_with("pair", file());
        mixer.post(Event::NoteOn(instrument(
            &format!("return {{ sample = 'pair', freq = {C4_HZ}, pan = {pan} }}"),
            1,
        )));
        render(&mixer, 10)[9]
    };
    let (l, r) = frame(0.0);
    assert!(
        close(l, 0.2) && close(r, 0.1),
        "centred, each side its own: {l} {r}"
    );
    let (l, r) = frame(-1.0);
    assert!(
        close(l, 0.2 * std::f32::consts::SQRT_2) && close(r, 0.0),
        "hard left keeps the left side: {l} {r}"
    );
    let (l, r) = frame(1.0);
    assert!(
        close(l, 0.0) && close(r, 0.1 * std::f32::consts::SQRT_2),
        "hard right keeps the right side: {l} {r}"
    );
}

#[test]
fn a_stereo_sample_part_is_balanced_by_its_own_pan() {
    let mixer = mixer_with("pair", wav16(48_000, 2, &[6554, 3277].repeat(64)));
    let part = |pan: f32| format!("{{ sample = 'pair', pan = {pan} }}");
    mixer.post(Event::NoteOn(instrument(
        &format!(
            "return {{ freq = {C4_HZ}, parts = {{ {}, {} }} }}",
            part(-1.0),
            part(0.0)
        ),
        1,
    )));
    let (l, r) = render(&mixer, 10)[9];
    let left = 0.2 * std::f32::consts::SQRT_2 + 0.2;
    assert!(
        close(l, left) && close(r, 0.1),
        "the first part's left side alone, over both of the second's: {l} {r}"
    );
}

#[test]
fn the_filter_runs_on_each_side_of_a_stereo_sample() {
    // A high-pass takes a steady level away, on both sides.
    let mixer = mixer_with("steady", wav16(48_000, 2, &[8000, -8000].repeat(4800)));
    mixer.post(Event::NoteOn(instrument(
        &format!("return {{ sample = 'steady', freq = {C4_HZ}, filter = 1, cutoff = 0.5 }}"),
        1,
    )));
    let out = render(&mixer, 4000);
    let (l, r) = out[3999];
    assert!(
        l.abs() < 0.01 && r.abs() < 0.01,
        "both sides filtered: {l} {r}"
    );
    assert!(
        out[0].0 > 0.1 && out[0].1 < -0.1,
        "and they start apart: {:?}",
        out[0]
    );
}

#[test]
fn a_sample_part_ends_when_its_sample_runs_out_though_its_envelope_holds() {
    let mixer = mixer_with("short", ramp(48_000, 300));
    mixer.post(Event::NoteOn(instrument(
        &format!("return {{ sample = 'short', freq = {C4_HZ}, shape = 1, sustain = 1 }}"),
        1,
    )));
    let n = frames_until_done(&mixer, 48_000);
    assert!((299..=302).contains(&n), "ends with its sample: {n}");
}

#[test]
fn the_voice_ends_when_every_part_has() {
    let mixer = mixer_with("short", ramp(48_000, 300));
    mixer.post(Event::NoteOn(instrument(
        &format!(
            "return {{ freq = {C4_HZ}, parts = {{
                 {{ sample = 'short' }},
                 {{ sample = 'short', delay = 10 }},
             }} }}"
        ),
        1,
    )));
    let n = frames_until_done(&mixer, 48_000);
    assert!(
        (779..=782).contains(&n),
        "the later part ends 10 ms on: {n}"
    );
}

#[test]
fn a_part_whose_sample_the_mixer_lacks_plays_nothing() {
    let mixer = AudioEngine::new_for_test();
    mixer.post(Event::NoteOn(instrument(
        "return { sample = 'nowhere' }",
        1,
    )));
    let out = render(&mixer, 100);
    assert!(out.iter().all(|&(l, r)| l == 0.0 && r == 0.0));
    assert!(mixer.active_owners().is_empty());
}

#[test]
fn a_sample_part_feeds_the_sends() {
    let tail = |reverb: f32| {
        let mixer = mixer_with("hit", ramp(48_000, 2000));
        mixer.post(Event::NoteOn(instrument(
            &format!("return {{ sample = 'hit', freq = {C4_HZ}, reverb = {reverb} }}"),
            1,
        )));
        // Long after the sample: only the reverb rings.
        render(&mixer, 12_000)[6000..]
            .iter()
            .fold(0.0f32, |m, &(l, r)| m.max(l.abs()).max(r.abs()))
    };
    assert_eq!(tail(0.0), 0.0, "dry, silence after the sample");
    assert!(
        tail(1.0) > 1e-3,
        "through the reverb, a tail: {}",
        tail(1.0)
    );
}

#[test]
fn a_new_sample_reaches_voices_started_after_it() {
    let mixer = mixer_with("swap", wav16(48_000, 1, &[8192; 4800]));
    let play = |id: u32| {
        mixer.post(Event::NoteOn(instrument(
            &format!("return {{ sample = 'swap', freq = {C4_HZ}, pan = -1 }}"),
            id,
        )));
    };
    play(1);
    let before = render(&mixer, 10)[9].0;
    let louder = register(wav::read(wav16(48_000, 1, &[16384; 4800])).unwrap()).unwrap();
    mixer.set_sample(SampleName::intern("swap").unwrap(), Some(louder));
    let still = render(&mixer, 10)[9].0;
    assert!(
        close(before, still),
        "a playing voice keeps its sample: {before} {still}"
    );
    mixer.post(Event::StopAll);
    mixer.post(Event::Kill { id: 1 });
    render(&mixer, 48_000);
    play(2);
    let after = render(&mixer, 10)[9].0;
    assert!(
        close(after, 2.0 * before),
        "a new voice plays the new one: {before} {after}"
    );
}

#[test]
fn a_song_phrase_plays_a_sample_part_on_its_step() {
    use crate::song::{PhraseSpec, SongSpec};
    let mixer = mixer_with("tick", wav16(48_000, 1, &[8192; 100]));
    let opts = {
        let lua = mlua::Lua::new();
        let table: mlua::Table = lua.load("return { sample = 'tick' }").eval().unwrap();
        InstrumentOpts::from_lua_table(&table).unwrap()
    };
    // 120 bpm, four steps a beat: the C4 on the second step starts on
    // sample 6000.
    let spec = SongSpec {
        bpm: 120.0,
        markers: Vec::new(),
        instruments: [("kit".to_string(), opts)].into(),
        phrases: [(
            "p".to_string(),
            PhraseSpec {
                steps: crate::pattern::parse_step_string("-, C4, -").unwrap(),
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
    let out = render(&mixer, 7000);
    let first = out.iter().position(|&(l, _)| l != 0.0);
    assert_eq!(first, Some(6000), "starts on its step's sample");
    assert!(
        close(out[6000].0, 0.25),
        "at its recorded level: {}",
        out[6000].0
    );
    assert!(
        out[6100..].iter().all(|&(l, _)| l == 0.0),
        "and ends with it"
    );
}

/// The ramp's frame numbers (`ramp`'s values back as frames) of `mixer`'s
/// next `frames` frames, rounded.
fn ramp_frames(mixer: &AudioEngine, frames: usize) -> Vec<i32> {
    render(mixer, frames)
        .iter()
        .map(|&(l, _)| (l * 32768.0 / 8.0).round() as i32)
        .collect()
}

#[test]
fn an_instrument_names_its_play_mode_and_stretch() {
    let mixer = mixer_with("ramp", ramp(48_000, 100));
    mixer.post(Event::NoteOn(instrument(
        &format!(
            "return {{ sample = 'ramp', freq = {C4_HZ}, play_mode = 3,
                start = 0.1, loop_start = 0.3, length = 0.4 }}"
        ),
        1,
    )));
    let got = ramp_frames(&mixer, 25);
    let want: Vec<i32> = (30..50).rev().chain((45..50).rev()).collect();
    assert_eq!(
        got, want,
        "reverse loop: back from the end at 50% to the loop at 30%"
    );
}

#[test]
fn a_looping_mode_loops_until_the_level_modulator_releases_it() {
    let mixer = mixer_with("short", ramp(48_000, 300));
    mixer.post(Event::NoteOn(instrument(
        &format!(
            "return {{ sample = 'short', freq = {C4_HZ}, play_mode = 2,
                shape = 1, sustain = 1, release = 10 }}"
        ),
        1,
    )));
    render(&mixer, 48_000);
    assert_eq!(mixer.sounding_for_test(), 1, "a second on, still looping");
    mixer.post(Event::Stop { id: 1 });
    let n = frames_until_done(&mixer, 48_000);
    assert!(n < 1000, "and ends with its release: {n}");
}

#[test]
fn a_modulator_aimed_at_the_loop_start_moves_the_loop() {
    // A forward loop (2) whose loop start (dest 10) an envelope moves, up
    // to `amount` 1 ms in, long before the first pass ends.
    let loops_from = |amount: f32| {
        let mixer = mixer_with("ramp", ramp(48_000, 100));
        mixer.post(Event::NoteOn(instrument(
            &format!(
                "return {{ sample = 'ramp', freq = {C4_HZ}, play_mode = 2,
                    mods = {{
                      {{ shape = 1, dest = 0, attack = 0, sustain = 1 }},
                      {{ shape = 1, dest = 10, amount = {amount}, attack = 1, sustain = 1 }},
                    }} }}"
            ),
            1,
        )));
        ramp_frames(&mixer, 101)[100]
    };
    assert_eq!(loops_from(0.0), 0, "unmoved, the loop starts at 0");
    assert_eq!(loops_from(0.5), 50, "moved by half, at 50%");
}

#[test]
fn a_play_mode_or_position_out_of_range_fails_the_instrument() {
    let lua = mlua::Lua::new();
    let error = |src: &str| {
        let table: mlua::Table = lua.load(src).eval().unwrap();
        InstrumentOpts::from_lua_table(&table)
            .unwrap_err()
            .to_string()
    };
    let mode = error("return { sample = 'x', play_mode = 6 }");
    assert!(mode.contains("unknown play mode 6"), "{mode}");
    for key in ["start", "loop_start", "length"] {
        for bad in ["1.5", "-0.1", "0/0"] {
            let e = error(&format!("return {{ sample = 'x', {key} = {bad} }}"));
            assert!(
                e.contains(&format!(
                    "{key} must be a fraction of the sample from 0 to 1"
                )),
                "{key} = {bad}: {e}"
            );
        }
    }
    let ends: mlua::Table = lua
        .load("return { sample = 'x', play_mode = 5, start = 0, loop_start = 1, length = 1 }")
        .eval()
        .unwrap();
    assert!(
        InstrumentOpts::from_lua_table(&ends).is_ok(),
        "0 and 1 are in range"
    );
}

#[test]
fn degrade_holds_each_frame_for_longer_without_interpolating() {
    // Half degrade holds each frame for 8 mixer samples: the ramp plays in
    // steps of 8 frames.
    let mixer = mixer_with("ramp", ramp(48_000, 1000));
    mixer.post(Event::NoteOn(instrument(
        &format!("return {{ sample = 'ramp', freq = {C4_HZ}, degrade = 0.5 }}"),
        1,
    )));
    let out = ramp_frames(&mixer, 32);
    let steps: Vec<i32> = (0..32).map(|i| i / 8 * 8).collect();
    assert_eq!(out, steps, "held steps of 8");

    // Full degrade holds for 64.
    let mixer = mixer_with("ramp", ramp(48_000, 1000));
    mixer.post(Event::NoteOn(instrument(
        &format!("return {{ sample = 'ramp', freq = {C4_HZ}, degrade = 1 }}"),
        1,
    )));
    let out = ramp_frames(&mixer, 130);
    assert!(out[..64].iter().all(|&f| f == 0), "{out:?}");
    assert!(out[64..128].iter().all(|&f| f == 64), "{out:?}");
    assert_eq!(out[128], 128);
}

#[test]
fn any_degrade_turns_interpolation_off() {
    // At half speed (a 24 kHz file at C4) interpolation reads half frames;
    // the slightest degrade reads whole frames, each held about twice.
    let play = |degrade: &str| {
        let mixer = mixer_with("ramp", ramp(24_000, 1000));
        mixer.post(Event::NoteOn(instrument(
            &format!("return {{ sample = 'ramp', freq = {C4_HZ}{degrade} }}"),
            1,
        )));
        render(&mixer, 8)
            .iter()
            .map(|&(l, _)| l * 32768.0 / 8.0)
            .collect::<Vec<f32>>()
    };
    let smooth = play("");
    assert!(close(smooth[1], 0.5), "between frames: {smooth:?}");
    let crunchy = play(", degrade = 0.001");
    assert!(
        crunchy.iter().all(|f| close(*f, f.round())),
        "whole frames: {crunchy:?}"
    );
}

#[test]
fn a_modulator_aimed_at_degrade_moves_it() {
    // A held envelope of amount 0.5 lifts degrade from 0 to 0.5.
    let mixer = mixer_with("ramp", ramp(48_000, 1000));
    mixer.post(Event::NoteOn(instrument(
        &format!(
            "return {{ sample = 'ramp', freq = {C4_HZ}, mods = {{
                 {{ shape = 1, attack = 0, decay = 0, sustain = 1 }},
                 {{ shape = 1, attack = 0, decay = 0, sustain = 1, dest = 8, amount = 0.5 }},
             }} }}"
        ),
        1,
    )));
    let out = ramp_frames(&mixer, 32);
    let steps: Vec<i32> = (0..32).map(|i| i / 8 * 8).collect();
    assert_eq!(out, steps, "held steps of 8");
}
