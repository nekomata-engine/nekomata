//! `nekomata migrate` on projects with file sound effects, then the
//! migrated calls played through a mixer, as a game hears them.

use super::super::migrate_project;
use crate::audio_engine::{AudioEngine, Bus, Event, InstrumentOpts};
use crate::sample::test_support::wav16;
use crate::sample::{SampleName, register, wav};
use std::path::PathBuf;

/// A project folder holding `files` (path, bytes).
fn project(files: &[(&str, Vec<u8>)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, bytes) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    dir
}

fn read(dir: &tempfile::TempDir, path: &str) -> Option<String> {
    std::fs::read_to_string(dir.path().join(path)).ok()
}

/// A mono ramp of 4800 frames at 48 kHz: frame `i` is `i * 4 / 32768`,
/// so a voice's level tells how far into the sample it has read.
fn ramp() -> Vec<u8> {
    let values: Vec<i16> = (0..4800).map(|i| (i * 4) as i16).collect();
    wav16(48_000, 1, &values)
}

const MAIN: &str = r#"function _init()
  sfx.play("jump")
  sfx.play_ex("jump", 0.5, 2.0, -1)
  local p = 1.5
  sfx.play_ex('jump', 1, p, 0)
  sfx.play_ex("jump", 1.0, 1.0, 0.0)
  sfx.play(name)
  sfx.stop("jump")
  sfx.stop_all()
  if sfx.is_playing("jump") then end
  -- sfx.play("jump") in a comment
  sfx.play("missing")
  sfx.play("boom")
end
"#;

#[test]
fn each_wav_becomes_a_sample_instrument_and_literal_plays_play_it_once() {
    let boom = "return { freq = 55, mods = { { decay = 90 } } }\n";
    let dir = project(&[
        ("main.lua", MAIN.into()),
        ("sfx/jump.wav", ramp()),
        ("sfx/boom.wav", ramp()),
        ("instruments/boom.lua", boom.into()),
    ]);
    let report = migrate_project(dir.path()).unwrap();
    assert_eq!(report.sfx.instruments, vec!["jump".to_string()]);
    assert_eq!(
        read(&dir, "instruments/jump.lua").unwrap(),
        "-- Instrument file written by nekomata migrate from sfx/jump.wav: the\n\
         -- sample played once, at the speed it was recorded (C4).\n\
         return {\n  sample = \"jump\",\n  freq = 261.63,\n  mods = {\n    \
         { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, \
         sustain = 1, release = 1000, model_gate = 1000 },\n  },\n}\n"
    );
    assert_eq!(
        read(&dir, "instruments/boom.lua").unwrap(),
        boom,
        "an instrument file that exists stays"
    );
    assert_eq!(
        read(&dir, "main.lua").unwrap(),
        r#"function _init()
  synth.sfx(require("instruments.jump"))
  synth.sfx(setmetatable({ volume = 0.5, transpose = 12, pan = -1 }, { __index = require("instruments.jump") }))
  local p = 1.5
  synth.sfx(setmetatable({ transpose = 12 * math.log(p, 2) }, { __index = require("instruments.jump") }))
  synth.sfx(require("instruments.jump"))
  sfx.play(name)
  sfx.stop("jump")
  sfx.stop_all()
  if sfx.is_playing("jump") then end
  -- sfx.play("jump") in a comment
  sfx.play("missing")
  synth.sfx(require("instruments.boom"))
end
"#
    );
    assert_eq!(report.sfx.rewritten, vec![PathBuf::from("main.lua")]);
    let left = |line, why: &str| (PathBuf::from("main.lua"), line, why.to_string());
    let listed = vec![
        left(7, "sfx.play with a computed name is left as it is"),
        left(8, "sfx.stop is left as it is"),
        left(9, "sfx.stop_all is left as it is"),
        left(10, "sfx.is_playing is left as it is"),
        left(
            12,
            "sfx.play(\"missing\") is left as it is: there is no instruments/missing.lua",
        ),
    ];
    assert_eq!(report.sfx.left, listed);

    let main = read(&dir, "main.lua");
    let again = migrate_project(dir.path()).unwrap();
    assert_eq!(again.sfx.instruments, Vec::<String>::new());
    assert_eq!(again.sfx.rewritten, Vec::<PathBuf>::new());
    assert_eq!(
        read(&dir, "main.lua"),
        main,
        "the second run changes nothing"
    );
    assert_eq!(again.sfx.left, listed, "and lists the same calls");
}

#[test]
fn a_call_spread_over_lines_with_nested_arguments_is_rewritten_whole() {
    let main = "sfx.play_ex(\n  \"jump\",\n  math.min(v, 1),\n  t[2],\n  f(a, b)\n)\n";
    let dir = project(&[("main.lua", main.into()), ("sfx/jump.wav", ramp())]);
    migrate_project(dir.path()).unwrap();
    assert_eq!(
        read(&dir, "main.lua").unwrap(),
        "synth.sfx(setmetatable({ volume = math.min(v, 1), transpose = 12 * math.log(t[2], 2), \
         pan = f(a, b) }, { __index = require(\"instruments.jump\") }))\n"
    );
}

#[test]
fn a_field_named_sfx_is_left_alone_and_not_listed() {
    let main = "game.sfx.play(\"jump\")\nt:sfx()\nlocal t = { sfx = 1 }\nprint(t . sfx)\n";
    let dir = project(&[("main.lua", main.into()), ("sfx/jump.wav", ramp())]);
    let report = migrate_project(dir.path()).unwrap();
    assert_eq!(read(&dir, "main.lua").unwrap(), main);
    assert_eq!(report.sfx.left, Vec::new());
}

#[test]
fn a_wav_whose_stem_no_require_can_name_is_listed_with_its_calls() {
    let main = "sfx.play(\"hit.big\")\nsfx.play_ex('big hit', 1, 1, 0)\n";
    let dir = project(&[
        ("main.lua", main.into()),
        ("sfx/jump.wav", ramp()),
        ("sfx/hit.big.wav", ramp()),
        ("sfx/big hit.wav", ramp()),
        ("sfx/\u{fc}.wav", ramp()),
    ]);
    let report = migrate_project(dir.path()).unwrap();
    assert_eq!(read(&dir, "main.lua").unwrap(), main);
    assert_eq!(report.sfx.instruments, vec!["jump".to_string()]);
    assert!(read(&dir, "instruments/hit.big.lua").is_none());
    let dot = "no instrument file can be named \"hit.big\": `require` reads a `.` as a folder";
    let other = |stem: &str| {
        format!(
            "no instrument file can be named \"{stem}\": a name `require` finds is \
             ASCII letters, digits, `_` and `-`"
        )
    };
    let wav = |stem: &str, why: &str| {
        (
            PathBuf::from("sfx").join(format!("{stem}.wav")),
            format!("{why}; rename the file and run `nekomata migrate` again"),
        )
    };
    assert_eq!(
        report.sfx.wavs_left,
        vec![
            wav("big hit", &other("big hit")),
            wav("hit.big", dot),
            wav("\u{fc}", &other("\u{fc}")),
        ]
    );
    assert_eq!(
        report.sfx.left,
        vec![
            (
                PathBuf::from("main.lua"),
                1,
                format!("sfx.play(\"hit.big\") is left as it is: {dot}")
            ),
            (
                PathBuf::from("main.lua"),
                2,
                format!(
                    "sfx.play_ex('big hit') is left as it is: {}",
                    other("big hit")
                )
            ),
        ]
    );
}

#[test]
fn every_other_use_of_the_sfx_table_is_listed() {
    let main =
        "sfx . play(\"jump\")\nsfx[\"play\"](\"jump\")\nlocal s = sfx\ns.play(\"jump\")\nf(sfx)\n";
    let dir = project(&[("main.lua", main.into()), ("sfx/jump.wav", ramp())]);
    let report = migrate_project(dir.path()).unwrap();
    assert_eq!(
        read(&dir, "main.lua").unwrap(),
        "synth.sfx(require(\"instruments.jump\"))\nsfx[\"play\"](\"jump\")\nlocal s = sfx\n\
         s.play(\"jump\")\nf(sfx)\n",
        "a spaced `sfx . play` call is rewritten as `sfx.play`"
    );
    let why = "sfx is left as it is: migrate rewrites only `sfx.play(...)` and \
               `sfx.play_ex(...)` calls";
    let left = |line| (PathBuf::from("main.lua"), line, why.to_string());
    assert_eq!(report.sfx.left, vec![left(2), left(3), left(5)]);
}

/// The tables `main.lua` of the project at `dir` hands `synth.sfx` from
/// `_init`, read as a game reads them, each `require`ing its instrument
/// file from the project.
fn played(dir: &tempfile::TempDir) -> Vec<InstrumentOpts> {
    let lua = mlua::Lua::new();
    let package: mlua::Table = lua.globals().get("package").unwrap();
    package
        .set("path", format!("{}/?.lua", dir.path().display()))
        .unwrap();
    crate::api::setup_api_lua55(&lua);
    lua.load("played = {}\nfunction synth.sfx(t) played[#played + 1] = t end")
        .exec()
        .unwrap();
    lua.load(read(dir, "main.lua").unwrap()).exec().unwrap();
    lua.load("_init()").exec().unwrap();
    let tables: Vec<mlua::Table> = lua
        .globals()
        .get::<mlua::Table>("played")
        .unwrap()
        .sequence_values()
        .collect::<mlua::Result<_>>()
        .unwrap();
    tables
        .iter()
        .map(|t| InstrumentOpts::from_lua_table(t).unwrap())
        .collect()
}

/// Frame 1000 of `opts` played alone on a mixer whose sample `jump` is
/// [`ramp`], left and right, undoing the mixer's soft clip.
fn frame_1000(opts: InstrumentOpts) -> (f32, f32) {
    let mixer = AudioEngine::new_for_test();
    let id = register(wav::read(ramp()).unwrap()).unwrap();
    mixer.set_sample(SampleName::intern("jump").unwrap(), Some(id));
    mixer.post(Event::NoteOn(opts.resolve(1, Bus::Sfx)));
    let out = mixer.render_for_test(1001);
    (out[2000].atanh(), out[2001].atanh())
}

/// Frame 1000 of the sample part the Lua table `src` reads as.
fn reference(src: &str) -> (f32, f32) {
    let lua = mlua::Lua::new();
    let table: mlua::Table = lua.load(src).eval().unwrap();
    frame_1000(InstrumentOpts::from_lua_table(&table).unwrap())
}

#[test]
fn migrated_calls_play_the_sample_at_the_speed_volume_and_pan_sfx_did() {
    let main = "function _init()\n  sfx.play(\"jump\")\n  sfx.play_ex(\"jump\", 0.5, 2.0, -1)\n  \
                local p = 1.5\n  sfx.play_ex('jump', 1, p, 0)\nend\n";
    let dir = project(&[("main.lua", main.into()), ("sfx/jump.wav", ramp())]);
    migrate_project(dir.path()).unwrap();
    let played = played(&dir);
    assert_eq!(played.len(), 3, "the three rewritten calls");
    // C4 is the sample's recorded speed (ADR 0033).
    let c4 = 261.625_58;

    let (l, r) = frame_1000(played[0]);
    let (want, _) = reference(&format!("return {{ sample = 'jump', freq = {c4} }}"));
    assert!(want > 0.05, "the sample sounds: {want}");
    assert!(
        (l - want).abs() < 1e-4 && (r - want).abs() < 1e-4,
        "sfx.play plays at the recorded speed, centred: {l} {r}, want {want}"
    );

    let (l, r) = frame_1000(played[1]);
    let (want, _) = reference(&format!(
        "return {{ sample = 'jump', freq = {}, volume = 0.5, pan = -1 }}",
        2.0 * c4
    ));
    assert!(r.abs() < 1e-6, "pan -1 is hard left: {r}");
    assert!(
        (l - want).abs() < 1e-4,
        "at half volume, twice as fast: {l}, want {want}"
    );

    let (l, _) = frame_1000(played[2]);
    let (want, _) = reference(&format!(
        "return {{ sample = 'jump', freq = {} }}",
        1.5 * c4
    ));
    assert!(
        (l - want).abs() < 1e-4,
        "a computed pitch of 1.5 plays half as fast again: {l}, want {want}"
    );
}
