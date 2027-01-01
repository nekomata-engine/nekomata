//! `nekomata migrate`: brings a project's files up to date. It moves a
//! project from patch files to instrument files (ADR 0021), then from the
//! step slide to `PSL` (ADR 0025), then from patterns to songs (ADR 0028),
//! then from a song's `loop` to row markers (ADR 0036), then from the short
//! form of an envelope and a slide to listed modulators (ADR 0048). Each `patches/<name>.lua` becomes
//! `instruments/<name>.lua`, every `require("patches.<name>")` in the
//! project's Lua files links `instruments.<name>` instead, and pattern
//! files name their tracks' sounds `instruments` instead of `patches`.
//! Running it again changes nothing.
//!
//! A patch file's waveform parts become model parts. Each waveform maps
//! to the model and settings whose sound is nearest, measured against the
//! old oscillator (see the tests):
//!
//! | waveform | model | harmonics, timbre, morph | also | level |
//! |---|---|---|---|---|
//! | `SINE` | `FM2` | 0.5, 0, 0.5 (no modulation: a sine) | | × 1.67 |
//! | `SAW` | `VA` | 0.5, 0, 0.48 (the saw alone) | | × 3 |
//! | `SQUARE` | `VA` | 0.5, from the pulse width, 1 (the pulse alone) | | × 4.1 |
//! | `TRIANGLE` | `VA` | 0.5, 0, 0 | `aux = 1` (its triangle) | × 1.76 |
//! | `NOISE` | `PARTICLE` | 0, 1, 0.5 (dense, unfiltered clicks) | `pin` from the softness | × 1.2 to 3 |
//!
//! The models play quieter than the bare waveforms did, so each part's
//! `amp` makes up its level factor (`amp` may go above 1, unlike the
//! volume, which the instrument keeps). A square's
//! `param` (pulse width) sets the timbre the same pulse width needs; a
//! noise's `param` (softness) sets the pitch it is pinned at, as noise
//! never followed the note. The sine, saw and triangle `param` (a phase
//! offset) is dropped, and so is a noise's slide, which never moved it.
//! The envelope becomes a modulator aimed at the level and the slide a
//! modulator aimed at the pitch, as they always played.
//!
//! Then the step slide retires. In pattern files a sliding note becomes a
//! note with `PSL` over its instrument's step-slide time (the `slide_ms`
//! beside its `parts`, else its first part's) in ticks at the file's
//! tempo, and a sliding tie becomes `PSL06` on the track's next note.
//! Pattern files are written as the pattern editor writes them. In
//! instrument files the `slide_ms` beside `parts` goes, and nothing else
//! changes; a flat instrument's `slide_ms` is its part's bend window, and
//! stays.
//!
//! Then songs replace patterns (ADR 0028): each pattern file gets a
//! one-row song file that plays it sample for sample ([`song_text`]). The
//! pattern files stay (migrate deletes nothing of the project's), and the
//! Lua files still calling `pattern.*`, which fails now, are listed for
//! the user to move to `song`.
//!
//! It also lists the song files whose phrases use `HOP`, which ends the
//! phrase now (ADR 0035) and so can't write the jump within a phrase
//! those files were written for; they are left as they are.
//!
//! Then song files lose the `loop` field (ADR 0036): `loop = true` becomes
//! `loop_back = true` on the last row, and `loop = false` just goes. Every
//! song file is then checked, and none changed: rows line up in time now,
//! so a row whose chains differ in length plays differently (the shorter
//! ones repeat and are cut off at the longest's end), and those rows are
//! listed by song, row (from 0) and track; a song file with no `loop` and
//! no row marker, which used to loop and now stops, is named; and one that
//! doesn't read or compile is named with why. These are warnings, given
//! every run.
//!
//! Last, every part of every instrument file lists its modulators, its
//! level envelope first ([`level_envelope`](super::level_envelope)). A file
//! with no free slot for one stays as it is and is named, and so is one
//! that isn't plain instrument data.

use super::instrument_doc::{self, InstrumentDoc};
use super::restricted_loader::{self, Data};
use crate::audio_engine::InstrumentOpts;
use crate::modulator::{EnvSpec, ModDest, ModShape, ModSlots, ModSpec};
use crate::pattern::TICKS_PER_STEP;
use crate::plaits::Model;
use crate::step_command::StepKind;
use std::path::{Path, PathBuf};

mod pattern_file;
mod sfx;

/// Where a waveform's sound lands: a model, its controls and output, a
/// pin (noise), and how much louder the instrument plays to match.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Mapped {
    model: Model,
    harmonics: f32,
    timbre: f32,
    morph: f32,
    aux: f32,
    pin: Option<f32>,
    level: f32,
}

/// The model and settings nearest waveform `wave` with shape parameter
/// `param` (see the module doc). An unknown waveform played as a sine.
fn map_waveform(wave: i32, param: f32) -> Mapped {
    let va = |timbre, morph, aux, level| Mapped {
        model: Model::Va,
        harmonics: 0.5,
        timbre,
        morph,
        aux,
        pin: None,
        level,
    };
    match wave {
        // SAW: with timbre 0 the square is silent, and at this morph the
        // saw has no notch.
        1 => va(0.0, 0.48, 0.0, 3.0),
        // SQUARE: at morph 1 the saw is silent; timbre sets the pulse
        // width as `1.3 * timbre - 0.15`, and a duty of d sounds as 1 - d.
        2 => {
            let duty = param.clamp(0.01, 0.99);
            let width = duty.min(1.0 - duty);
            va(round3((width + 0.15) / 1.3), 1.0, 0.0, 4.1)
        }
        // NOISE: white noise low-passed by one pole whose coefficient
        // is `1 - param`. The pin places Particle's filter where the
        // softness put the brightness; the level follows the filter's.
        3 => {
            let c = (1.0 - param).clamp(0.05, 1.0);
            let old_rms = (1.0f32 / 3.0).sqrt() * (c / (2.0 - c)).sqrt();
            Mapped {
                model: Model::Particle,
                harmonics: 0.0,
                timbre: 1.0,
                morph: 0.5,
                aux: 0.0,
                pin: Some((20_000.0 * 2f32.powf(-2.4 * param.clamp(0.0, 1.0))).round()),
                level: old_rms / 0.195,
            }
        }
        // TRIANGLE: VA's aux output, unsynced and unshaped, is a triangle.
        4 => va(0.0, 0.0, 1.0, 1.76),
        // SINE: two-operator FM with no modulation index nor feedback.
        _ => Mapped {
            model: Model::Fm2,
            harmonics: 0.5,
            timbre: 0.0,
            morph: 0.5,
            aux: 0.0,
            pin: None,
            level: 1.67,
        },
    }
}

fn round3(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

/// A patch file's text as an instrument file's, or `None` when it already
/// is one (no part plays a waveform), or why it can't be migrated.
pub(crate) fn instrument_text(patch_text: &str) -> Result<Option<String>, String> {
    let data = restricted_loader::read_patch_file(patch_text)?;
    let lua = mlua::Lua::new();
    let lua_err = |e: mlua::Error| e.to_string();
    let mlua::Value::Table(table) = to_lua(&lua, &data)? else {
        return Err("it doesn't return a table".into());
    };
    let parts: Vec<mlua::Table> = match table.raw_get::<Option<mlua::Table>>("parts") {
        Ok(Some(list)) => list
            .sequence_values::<mlua::Table>()
            .collect::<mlua::Result<_>>()
            .map_err(|_| "`parts` must be a list of tables".to_string())?,
        Ok(None) => vec![table.clone()],
        Err(_) => return Err("`parts` must be a list of tables".into()),
    };
    // Each waveform part (one without a model played a sine): its
    // mapping and the envelope and slide it played.
    let mut migrated = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        if part.contains_key("model").map_err(lua_err)? {
            continue;
        }
        let num = |key: &str| part.raw_get::<Option<f32>>(key).map_err(lua_err);
        let wave = part.raw_get::<Option<i32>>("wave").map_err(lua_err)?;
        let mapped = map_waveform(wave.unwrap_or(0), num("param")?.unwrap_or(0.5));
        let env = EnvSpec::read(num)?;
        let shape = ModShape::from_i32(
            part.raw_get::<Option<i32>>("shape")
                .map_err(lua_err)?
                .unwrap_or(0),
        );
        let slide = if mapped.pin.is_some() {
            0.0
        } else {
            num("slide")?.unwrap_or(0.0)
        };
        let slide_ms = num("slide_ms")?.unwrap_or(env.decay_ms);
        for key in [
            "wave", "param", "shape", "attack", "hold", "decay", "sustain", "release", "slide",
            "slide_ms",
        ] {
            part.raw_set(key, mlua::Value::Nil).map_err(lua_err)?;
        }
        part.raw_set("model", mapped.model as i32)
            .map_err(lua_err)?;
        part.raw_set("harmonics", mapped.harmonics)
            .map_err(lua_err)?;
        part.raw_set("timbre", mapped.timbre).map_err(lua_err)?;
        part.raw_set("morph", mapped.morph).map_err(lua_err)?;
        part.raw_set("aux", mapped.aux).map_err(lua_err)?;
        if let Some(hz) = mapped.pin {
            part.raw_set("pin", hz).map_err(lua_err)?;
        }
        migrated.push((
            i,
            mapped,
            ModSlots::short_form(
                ModSpec::envelope(shape, env, ModDest::Level, 1.0),
                slide,
                slide_ms,
            ),
            slide_ms,
        ));
    }
    if migrated.is_empty() {
        return Ok(None);
    }
    // Each part makes up its model's level with its amp, which (unlike
    // the volume) may go above 1, so the instrument keeps its volume.
    for (i, mapped, ..) in &migrated {
        parts[*i]
            .raw_set("amp", round3(mapped.level))
            .map_err(lua_err)?;
    }
    let mut opts = InstrumentOpts::from_lua_table(&table).map_err(instrument_doc::reader_error)?;
    for (i, _, mods, slide_ms) in migrated {
        let part = opts.parts[i].as_mut().expect("a part the table lists");
        part.mods = Some(mods);
        part.slide_ms = Some(slide_ms);
    }
    Ok(Some(instrument_doc::save(&InstrumentDoc::from_opts(opts))))
}

/// Each track's name cut to fit a song's phrase and chain names
/// ([`crate::song::is_valid_name`]), in the order given: uppercase
/// lowercased, any other character not a-z, 0-9 or `_` replaced with `_`,
/// then cut to 8. Where a cut name clashes with an earlier one it takes
/// the clone-name form, the first characters, `_` and the lowest number no
/// other name has (`abcdefgh` -> `abcde_01`).
fn fitted_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    use crate::song::MAX_NAME_LEN;
    let cut: Vec<String> = names
        .into_iter()
        .map(|name| {
            let fitted: String = name
                .chars()
                .map(|c| match c.to_ascii_lowercase() {
                    c @ ('a'..='z' | '0'..='9' | '_') => c,
                    _ => '_',
                })
                .take(MAX_NAME_LEN)
                .collect();
            if fitted.is_empty() {
                "_".into()
            } else {
                fitted
            }
        })
        .collect();
    let mut out: Vec<String> = Vec::with_capacity(cut.len());
    for name in &cut {
        if !out.contains(name) {
            out.push(name.clone());
            continue;
        }
        let stem: String = name.chars().take(MAX_NAME_LEN - 3).collect();
        let clone = (1..100)
            .map(|n| format!("{stem}_{n:02}"))
            .find(|c| !out.contains(c) && !cut.contains(c))
            .expect("a song has at most 8 tracks");
        out.push(clone);
    }
    out
}

/// A pattern file's text as a song file's (ADR 0028), or why it can't be
/// read: one row, and per track a phrase of the track's name (cut to fit
/// by [`fitted_names`]), playing its
/// steps at the pattern's `steps_per_beat` and starting on its instrument,
/// in a chain of the same name holding just that phrase. The song takes
/// the pattern's `bpm`, a looping pattern's row a loop back (ADR 0036),
/// and its columns keep the pattern's
/// track order. A one-shot pattern's shorter tracks are padded with rests
/// to its longest track's length: a song's shorter chain repeats to fill
/// its row, where the pattern's track fell silent. Each instrument the pattern links is linked once, under
/// its file's name.
pub(crate) fn song_text(pattern_text: &str) -> Result<String, String> {
    use super::step_doc::{TOKENS_PER_LINE, file_token, key, lua_string};
    let mut pattern = pattern_file::load(pattern_text)?;
    let passes = pattern.tracks.iter().map(|t| t.steps.len()).max();
    for track in &mut pattern.tracks {
        let written = if pattern.looping {
            passes_until_back(&track.steps, passes.unwrap_or(0))
        } else {
            one_shot_steps(&track.steps)
        };
        match written {
            Passes::WrittenOut(steps) => track.steps = steps,
            // A `HOP` it keeps goes nowhere in the pattern, but would end
            // the phrase.
            Passes::OwnSteps => {
                track.steps = (0..track.steps.len())
                    .map(|row| without_hop(&track.steps, row))
                    .collect();
            }
            Passes::NeverBack if pattern.looping => {
                return Err(format!(
                    "track `{}` HOPs from its last step into steps no phrase can loop; \
                     write its song by hand",
                    track.name
                ));
            }
            Passes::NeverBack => {
                return Err(format!(
                    "track `{}` HOPs back into steps it plays for ever, which a one-shot \
                     song can't; write its song by hand",
                    track.name
                ));
            }
        }
    }
    // A one-shot pattern's track falls silent once it runs out, where a
    // song's shorter chain repeats to fill its row (ADR 0036): rests to
    // the longest track's end keep it silent, as running out releases its
    // note on the step after its last.
    if !pattern.looping {
        let longest = pattern.tracks.iter().map(|t| t.steps.len()).max();
        for track in &mut pattern.tracks {
            track
                .steps
                .resize(longest.unwrap_or(0), super::step_doc::Step::REST);
        }
    }
    let number = super::instrument_doc::format_number;
    let mut out =
        String::from("-- Song file written by nekomata migrate from a pattern file.\nreturn {\n");
    out.push_str(&format!("  bpm = {},\n", number(pattern.bpm)));
    out.push_str("  instruments = {\n");
    let mut linked: Vec<&str> = Vec::new();
    for track in &pattern.tracks {
        if !linked.contains(&track.patch.as_str()) {
            linked.push(&track.patch);
            out.push_str(&format!(
                "    {} = require(\"instruments.{}\"),\n",
                key(&track.patch),
                track.patch
            ));
        }
    }
    let names = fitted_names(pattern.tracks.iter().map(|t| t.name.as_str()));
    out.push_str("  },\n  phrases = {\n");
    for (track, name) in pattern.tracks.iter().zip(&names) {
        out.push_str(&format!("    {} = {{\n", key(name)));
        out.push_str(&format!(
            "      steps_per_beat = {},\n",
            number(pattern.steps_per_beat)
        ));
        out.push_str(&format!(
            "      instrument = {},\n",
            lua_string(&track.patch)
        ));
        out.push_str("      steps = {\n");
        for line in track.steps.chunks(TOKENS_PER_LINE) {
            let entries: Vec<String> = line.iter().map(|s| file_token(*s)).collect();
            out.push_str(&format!("        {},\n", entries.join(", ")));
        }
        out.push_str("      },\n    },\n");
    }
    out.push_str("  },\n  chains = {\n");
    for name in &names {
        out.push_str(&format!(
            "    {} = {{ {} }},\n",
            key(name),
            lua_string(name)
        ));
    }
    let mut cells: Vec<String> = names.iter().map(|name| lua_string(name)).collect();
    // A looping pattern loops its one row, unless that row plays nothing.
    if pattern.looping && !cells.is_empty() {
        cells.push("loop_back = true".into());
    }
    let row = if cells.is_empty() {
        "{}".to_string()
    } else {
        format!("{{ {} }}", cells.join(", "))
    };
    out.push_str(&format!("  }},\n  rows = {{\n    {row},\n  }},\n}}\n"));
    Ok(out)
}

/// How a pattern's track is written out as a phrase: see
/// [`passes_until_back`] and [`one_shot_steps`]. A phrase's `HOP` ends
/// the phrase (ADR 0035), unlike a pattern's, so no written-out phrase
/// keeps one.
#[derive(Debug)]
enum Passes {
    /// Its own steps already are the phrase.
    OwnSteps,
    /// The steps it plays, in turn: in a looping pattern every pass until
    /// it is back where it started.
    WrittenOut(Vec<super::step_doc::Step>),
    /// A `HOP` leads into a cycle that never comes back to the first
    /// pass, or keeps a one-shot playing for ever: no phrase plays it.
    NeverBack,
}

/// Where the `HOP` on `steps[row]` sends a pattern's track: nowhere past
/// its end.
fn hop_target(steps: &[super::step_doc::Step], row: usize) -> Option<usize> {
    steps[row]
        .cmds()
        .get(crate::step_command::CommandType::Hop)
        .map(|c| usize::from(c.value))
        .filter(|to| *to < steps.len())
}

/// `steps[row]` without its `HOP`.
fn without_hop(steps: &[super::step_doc::Step], row: usize) -> super::step_doc::Step {
    use crate::step_command::{CommandType, StepCommands};
    let cmds = steps[row]
        .cmds()
        .0
        .map(|c| c.filter(|c| c.kind != CommandType::Hop));
    steps[row].with_cmds(StepCommands(cmds))
}

/// The steps a one-shot pattern's track plays, written out as a phrase.
/// From a `HOP`'s target the track plays on from there, and it ends once
/// it runs past its last step; a `HOP` back into steps it has played keeps
/// it playing for ever. A track with no `HOP` keeps its own steps.
fn one_shot_steps(steps: &[super::step_doc::Step]) -> Passes {
    let len = steps.len();
    if !(0..len).any(|row| {
        steps[row]
            .cmds()
            .get(crate::step_command::CommandType::Hop)
            .is_some()
    }) {
        return Passes::OwnSteps;
    }
    let mut played = vec![false; len];
    let mut rows = Vec::new();
    let mut row = 0;
    while row < len {
        if played[row] {
            return Passes::NeverBack;
        }
        played[row] = true;
        rows.push(row);
        row = hop_target(steps, row).unwrap_or(row + 1);
    }
    Passes::WrittenOut(
        rows.into_iter()
            .map(|row| without_hop(steps, row))
            .collect(),
    )
}

/// The steps a looping pattern's track plays, written out as a phrase. A
/// looping pattern starts every track over each `pass` steps (its longest
/// track's length), which a phrase, wrapping on its own length, doesn't;
/// and a pattern's `HOP` holds only until the pattern starts over, where
/// a phrase's ends the phrase (ADR 0035). So the phrase plays out each
/// pass in turn until the track is back where it started, its `HOP` steps
/// losing their command.
/// A track with no `HOP` that fits `pass` a whole number of times keeps
/// its own steps.
fn passes_until_back(steps: &[super::step_doc::Step], pass: usize) -> Passes {
    let len = steps.len();
    let hop_to = |row: usize| hop_target(steps, row);
    let hops = (0..len).any(|row| hop_to(row).is_some());
    if len == 0 || (!hops && pass.is_multiple_of(len)) {
        return Passes::OwnSteps;
    }
    // As `pattern_player`'s `Hop::step_at` plays them: a pass starts on
    // the track's first step unless a `HOP` on the last step of the pass
    // before sends it elsewhere.
    let mut rows = Vec::new();
    let mut starts = vec![None];
    let mut to = None;
    loop {
        let mut own: Option<usize> = None;
        for step in 0..pass {
            own = match to.take() {
                Some(to) => Some(to),
                None if step == 0 => None,
                None => own.map(|at| (at + 1) % len),
            };
            let row = own.unwrap_or(step % len);
            rows.push(row);
            to = hop_to(row);
        }
        if to.is_none() {
            break;
        }
        if starts.contains(&to) {
            return Passes::NeverBack;
        }
        starts.push(to);
    }
    Passes::WrittenOut(
        rows.into_iter()
            .map(|row| without_hop(steps, row))
            .collect(),
    )
}

/// `data` as a Lua value in `lua`.
fn to_lua(lua: &mlua::Lua, data: &Data) -> Result<mlua::Value, String> {
    let lua_err = |e: mlua::Error| e.to_string();
    Ok(match data {
        Data::Bool(b) => mlua::Value::Boolean(*b),
        Data::Int(i) => mlua::Value::Integer(*i),
        Data::Num(n) => mlua::Value::Number(*n),
        Data::Str(s) => mlua::Value::String(lua.create_string(s).map_err(lua_err)?),
        Data::Table(entries) => {
            let t = lua.create_table().map_err(lua_err)?;
            for (k, v) in entries {
                t.raw_set(to_lua(lua, k)?, to_lua(lua, v)?)
                    .map_err(lua_err)?;
            }
            mlua::Value::Table(t)
        }
        Data::InstrumentLink(_) => return Err("it links another instrument".into()),
        Data::WordLink(_) => {
            return Err("it links word files; move it to instruments/ by hand".into());
        }
    })
}

/// A song's row whose chains differ in length in beats: since ADR 0036
/// its shorter chains repeat and are cut off at its longest's end, where
/// each track used to wrap on its own length.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UnevenRow {
    /// The row, from 0 as the song grid and `song.play` count it.
    pub row: usize,
    /// Its tracks whose chains are shorter than the row's longest, from 1
    /// as the song grid's `T1` to `T8`.
    pub tracks: Vec<usize>,
}

/// What [`migrate_project`] did.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Report {
    /// Instrument files rewritten as instrument files, by name.
    pub migrated: Vec<String>,
    /// Files already instrument files, moved as they were.
    pub moved: Vec<String>,
    /// Instrument files left where they are, and why.
    pub skipped: Vec<(String, String)>,
    /// Lua files whose links (or pattern files whose `patches` key) were
    /// rewritten, relative to the project.
    pub relinked: Vec<PathBuf>,
    /// Pattern files whose step slides became `PSL` commands, then
    /// instrument files that lost their step-slide time, relative to the
    /// project.
    pub glided: Vec<PathBuf>,
    /// Pattern and instrument files the step-slide move left alone, or
    /// rewrote dropping a glide, and why.
    pub slide_problems: Vec<(PathBuf, String)>,
    /// Pattern files written as song files (ADR 0028), by name.
    pub songs: Vec<String>,
    /// Pattern files left without a song, and why.
    pub song_problems: Vec<(PathBuf, String)>,
    /// Lua files still calling `pattern.*`, relative to the project, with
    /// the lines that do.
    pub pattern_callers: Vec<(PathBuf, Vec<usize>)>,
    /// Song files whose phrases use `HOP`, which now ends the phrase
    /// (ADR 0035), relative to the project, with those phrases' names.
    /// Migrate can't rewrite them: the user checks them by ear.
    pub hop_songs: Vec<(PathBuf, Vec<String>)>,
    /// The move from file sound effects to sample instruments (ADR 0033).
    pub sfx: sfx::SfxReport,
    /// Instrument files whose parts got a `mods` list with the level
    /// envelope first (ADR 0048), relative to the project.
    pub listed: Vec<PathBuf>,
    /// Instrument files with no free slot for a level envelope, left as
    /// they are, and why.
    pub list_problems: Vec<(PathBuf, String)>,
    /// Instrument files that don't read as plain instrument data, left as
    /// they are, and why. A warning, given every run.
    pub unread_instruments: Vec<(PathBuf, String)>,
    /// Song files whose retired `loop` field went (ADR 0036): `true`
    /// became a loop back on the last row. Relative to the project.
    pub looped_songs: Vec<PathBuf>,
    /// Song files whose `loop` stays, and why.
    pub loop_problems: Vec<(PathBuf, String)>,
    /// Every song file's rows whose chains differ in length in beats,
    /// which play differently now (ADR 0036), per song file. A warning,
    /// given every run: migrate leaves the notes as they are.
    pub uneven_rows: Vec<(PathBuf, Vec<UnevenRow>)>,
    /// Song files that had no `loop` and have no row marker: a song file
    /// with no `loop` looped before ADR 0036, and stops after its last row
    /// now. A warning, given every run: migrate can't tell one written to
    /// loop from one written to stop, so leaves them as they are.
    pub stopping_songs: Vec<PathBuf>,
    /// Song files whose rows couldn't be checked, as they don't read or
    /// don't compile, and why: the song editor opens them read-only.
    pub unchecked_songs: Vec<(PathBuf, String)>,
}

/// Migrates the project at `dir` (see the module doc).
pub(crate) fn migrate_project(dir: &Path) -> Result<Report, String> {
    let io = |what: &Path, e: std::io::Error| format!("{}: {e}", what.display());
    let mut report = Report::default();
    let patches = dir.join("patches");
    let instruments = dir.join("instruments");
    if patches.is_dir() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(&patches)
            .map_err(|e| io(&patches, e))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "lua"))
            .collect();
        files.sort();
        for from in files {
            let name = from
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let to = instruments.join(format!("{name}.lua"));
            if to.exists() {
                let reason = format!("instruments/{name}.lua already exists");
                report.skipped.push((name, reason));
                continue;
            }
            let text = std::fs::read_to_string(&from).map_err(|e| io(&from, e))?;
            let new_text = match instrument_text(&text) {
                Ok(t) => t,
                Err(reason) => {
                    report.skipped.push((name, reason));
                    continue;
                }
            };
            std::fs::create_dir_all(&instruments).map_err(|e| io(&instruments, e))?;
            match new_text {
                Some(t) => {
                    std::fs::write(&to, t).map_err(|e| io(&to, e))?;
                    std::fs::remove_file(&from).map_err(|e| io(&from, e))?;
                    report.migrated.push(name);
                }
                None => {
                    std::fs::rename(&from, &to).map_err(|e| io(&from, e))?;
                    report.moved.push(name);
                }
            }
        }
        // Only an emptied folder goes.
        let _ = std::fs::remove_dir(&patches);
    }
    let mut lua_files = Vec::new();
    collect_lua_files(dir, &mut lua_files);
    lua_files.sort();
    for path in lua_files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let rel = path.strip_prefix(dir).unwrap_or(&path).to_path_buf();
        let mut new = relink(&text);
        if rel.starts_with("patterns") {
            new = rename_patches_key(&new);
        }
        if new != text {
            std::fs::write(&path, new).map_err(|e| io(&path, e))?;
            report.relinked.push(rel);
        }
    }
    move_step_slides(dir, &mut report)?;
    write_songs(dir, &mut report)?;
    retire_song_loops(dir, &mut report)?;
    check_songs(dir, &mut report);
    report.hop_songs = hop_songs(dir);
    let mut lua_files = Vec::new();
    collect_lua_files(dir, &mut lua_files);
    lua_files.sort();
    report.sfx = sfx::migrate(dir, &lua_files)?;
    list_modulators(dir, &mut report)?;
    Ok(report)
}

/// The short form's retirement from instrument files (ADR 0048): each file
/// under `dir`'s `instruments/` gets a `mods` list in every part, its
/// level envelope first ([`InstrumentDoc::list_modulators`]), and is then
/// written as the instrument editor writes it. Runs after the step slides'
/// move, which reads the times the short form holds.
fn list_modulators(dir: &Path, report: &mut Report) -> Result<(), String> {
    let mut files = Vec::new();
    collect_lua_files(&dir.join("instruments"), &mut files);
    files.sort();
    for path in files {
        let rel = path.strip_prefix(dir).unwrap_or(&path).to_path_buf();
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let mut doc = match instrument_doc::load_in(&text, Some(dir)) {
            Ok(doc) => doc,
            Err(why) => {
                // A `slide_ms` to delete by hand is named already.
                if !report.slide_problems.iter().any(|(p, _)| *p == rel) {
                    report.unread_instruments.push((rel, why));
                }
                continue;
            }
        };
        match doc.list_modulators() {
            Ok(false) => {}
            Ok(true) => {
                std::fs::write(&path, instrument_doc::save(&doc))
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                report.listed.push(rel);
            }
            Err(why) => report.list_problems.push((rel, why)),
        }
    }
    Ok(())
}

/// The `loop` field's retirement (ADR 0036): each song file under `dir`'s
/// `songs/` that still has one loses it ([`song_without_loop`]).
fn retire_song_loops(dir: &Path, report: &mut Report) -> Result<(), String> {
    let mut files = Vec::new();
    collect_lua_files(&dir.join("songs"), &mut files);
    files.sort();
    for path in files {
        let rel = path.strip_prefix(dir).unwrap_or(&path).to_path_buf();
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        match song_without_loop(&text) {
            Ok(None) => {}
            Ok(Some(new)) => {
                std::fs::write(&path, new).map_err(|e| format!("{}: {e}", path.display()))?;
                report.looped_songs.push(rel);
            }
            Err(why) => report.loop_problems.push((rel, why)),
        }
    }
    Ok(())
}

/// Checks every song file under `dir`'s `songs/` but those whose `loop`
/// stays, changing none: reports its rows that play differently since
/// ADR 0036 ([`Report::uneven_rows`]), names it if it now stops where it
/// used to loop ([`Report::stopping_songs`]), and says why when it can't
/// be checked ([`Report::unchecked_songs`]).
fn check_songs(dir: &Path, report: &mut Report) {
    let mut files = Vec::new();
    collect_lua_files(&dir.join("songs"), &mut files);
    files.sort();
    for path in files {
        let rel = path.strip_prefix(dir).unwrap_or(&path).to_path_buf();
        if report.loop_problems.iter().any(|(p, _)| *p == rel) {
            continue;
        }
        let checked = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| super::song_doc::read(&text))
            .and_then(|song| Ok((super::song_doc::compiled(&song)?, song)));
        let (compiled, song) = match checked {
            Ok(checked) => checked,
            Err(why) => {
                report.unchecked_songs.push((rel, why));
                continue;
            }
        };
        let uneven = uneven_rows(&compiled);
        if !uneven.is_empty() {
            report.uneven_rows.push((rel.clone(), uneven));
        }
        let unmarked = song
            .markers
            .iter()
            .all(|m| *m == crate::song::RowMarkers::default());
        if unmarked && !report.looped_songs.contains(&rel) {
            report.stopping_songs.push(rel);
        }
    }
}

/// Song file `text` without its `loop` field, or `None` when it has none,
/// or why it can't lose it. `loop = true` becomes `loop_back = true` on
/// the last row, unless the loop it closes plays no chain (a new song's
/// one empty row), and the file is written as the song editor writes it;
/// `loop = false` just goes, as a song stops after its last row anyway.
fn song_without_loop(text: &str) -> Result<Option<String>, String> {
    use super::song_doc;
    let Ok(Data::Table(entries)) = restricted_loader::read(text) else {
        // Not plain data: the song editor says what's wrong.
        return Ok(None);
    };
    let Some((_, looping)) = entries.iter().find(|(k, _)| k.is_key("loop")) else {
        return Ok(None);
    };
    let Data::Bool(looping) = *looping else {
        return Err(
            "its `loop` isn't true or false; delete it by hand, and give the row \
             to loop back from `loop_back = true`"
                .into(),
        );
    };
    let by_hand = "its `loop` couldn't be taken out; delete it by hand, and give its last row \
         `loop_back = true` if it was true";
    let without = remove_top_level_key(text, "loop").ok_or(by_hand)?;
    let mut song = song_doc::read(&without).map_err(|why| format!("{why}; {by_hand}"))?;
    let mut new = without;
    let plays = |r: usize| song.rows[r].iter().any(Option::is_some);
    if looping
        && let Some(last) = song.rows.len().checked_sub(1)
        && !crate::song::loop_is_empty(&song.markers, last, plays)
    {
        song.markers
            .resize(song.rows.len(), crate::song::RowMarkers::default());
        song.markers[last].loop_back = true;
        new = song_doc::save(&song);
    }
    Ok(Some(new))
}

/// The rows of `song` whose chains differ in length in beats: see
/// [`UnevenRow`].
fn uneven_rows(song: &crate::song::Song) -> Vec<UnevenRow> {
    (0..song.rows.len())
        .filter_map(|row| {
            let beats = song.row_beats(row);
            let tracks: Vec<usize> = (0..crate::song::MAX_TRACKS)
                .filter(|t| song.chain_at(*t, row).is_some_and(|c| c.beats < beats))
                .map(|t| t + 1)
                .collect();
            (!tracks.is_empty()).then_some(UnevenRow { row, tracks })
        })
        .collect()
}

/// The song files under `dir`'s `songs/` whose phrases use `HOP`, with
/// those phrases' names: a song file written before ADR 0035 played its
/// `HOP`s as a jump within the phrase, which the new `HOP` can't write.
/// A file that doesn't read is left to the song editor to report.
fn hop_songs(dir: &Path) -> Vec<(PathBuf, Vec<String>)> {
    use crate::step_command::CommandType;
    let mut files = Vec::new();
    collect_lua_files(&dir.join("songs"), &mut files);
    files.sort();
    files
        .into_iter()
        .filter_map(|path| {
            let song = super::song_doc::read(&std::fs::read_to_string(&path).ok()?).ok()?;
            let phrases: Vec<String> = song
                .phrases
                .iter()
                .filter(|phrase| {
                    phrase.steps.iter().any(|s| {
                        s.step
                            .cmds()
                            .0
                            .iter()
                            .flatten()
                            .any(|c| c.kind == CommandType::Hop)
                    })
                })
                .map(|phrase| phrase.name.clone())
                .collect();
            let rel = path.strip_prefix(dir).unwrap_or(&path).to_path_buf();
            (!phrases.is_empty()).then_some((rel, phrases))
        })
        .collect()
}

/// The move from patterns to songs (ADR 0028): each pattern file gets a
/// song file of the same name ([`song_text`]), unless it has one. Pattern
/// files stay, since the game code migrate can't rewrite still loads them;
/// the Lua files calling `pattern.*` are listed instead.
fn write_songs(dir: &Path, report: &mut Report) -> Result<(), String> {
    let io = |what: &Path, e: std::io::Error| format!("{}: {e}", what.display());
    let mut patterns = Vec::new();
    collect_lua_files(&dir.join("patterns"), &mut patterns);
    patterns.sort();
    let songs = dir.join("songs");
    for path in patterns {
        let rel = path.strip_prefix(dir).unwrap_or(&path).to_path_buf();
        let name = rel
            .strip_prefix("patterns")
            .unwrap_or(&rel)
            .with_extension("")
            .to_string_lossy()
            .into_owned();
        let to = songs.join(format!("{name}.lua"));
        if to.exists() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        match song_text(&text) {
            Ok(song) => {
                let folder = to.parent().unwrap_or(&songs);
                std::fs::create_dir_all(folder).map_err(|e| io(folder, e))?;
                std::fs::write(&to, song).map_err(|e| io(&to, e))?;
                report.songs.push(name);
            }
            Err(why) => report.song_problems.push((rel, why)),
        }
    }
    let mut lua_files = Vec::new();
    collect_lua_files(dir, &mut lua_files);
    lua_files.sort();
    for path in lua_files {
        let rel = path.strip_prefix(dir).unwrap_or(&path).to_path_buf();
        if rel == Path::new("meta").join("nekomata.lua") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let lines = pattern_call_lines(&text);
        if !lines.is_empty() {
            report.pattern_callers.push((rel, lines));
        }
    }
    Ok(())
}

/// The lines of Lua source `text` (from 1) that use the `pattern`
/// namespace (`pattern.<name>`), outside strings and comments.
fn pattern_call_lines(text: &str) -> Vec<usize> {
    crate::preprocess::namespace_lines(text.as_bytes(), "pattern")
}

/// The step slide's move to `PSL` (ADR 0025): each pattern file's slides
/// become step commands, timed by its instruments' step-slide times as
/// they were, then each instrument file loses its own step-slide time.
fn move_step_slides(dir: &Path, report: &mut Report) -> Result<(), String> {
    let io = |what: &Path, e: std::io::Error| format!("{}: {e}", what.display());
    let lua_files = |folder: &str| {
        let mut files = Vec::new();
        collect_lua_files(&dir.join(folder), &mut files);
        files.sort();
        files
    };
    let mut slide_ms = |name: &str| instrument_slide_ms(dir, name);
    for path in lua_files("patterns") {
        let rel = path.strip_prefix(dir).unwrap_or(&path).to_path_buf();
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        match pattern_without_slides(&text, &mut slide_ms) {
            Ok(None) => {}
            Ok(Some((new, dropped))) => {
                std::fs::write(&path, new).map_err(|e| io(&path, e))?;
                report.glided.push(rel.clone());
                report
                    .slide_problems
                    .extend(dropped.into_iter().map(|why| (rel.clone(), why)));
            }
            Err(why) => report.slide_problems.push((rel, why)),
        }
    }
    for path in lua_files("instruments") {
        let rel = path.strip_prefix(dir).unwrap_or(&path).to_path_buf();
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        match without_step_slide_ms(&text) {
            Ok(None) => {}
            Ok(Some(new)) => {
                std::fs::write(&path, new).map_err(|e| io(&path, e))?;
                report.glided.push(rel);
            }
            Err(why) => report.slide_problems.push((rel, why)),
        }
    }
    Ok(())
}

/// How long instrument `name`'s step slide glided, in ms: its own
/// `slide_ms` beside `parts`, else its first part's (that part's
/// `slide_ms`, or the decay it defaults to).
fn instrument_slide_ms(dir: &Path, name: &str) -> Result<f32, String> {
    let file = format!("instruments/{name}.lua");
    let text = std::fs::read_to_string(dir.join(&file))
        .map_err(|e| format!("its instrument {file} doesn't load: {e}"))?;
    let unreadable = |why: String| format!("its instrument {file} doesn't load: {why}");
    let data = restricted_loader::read(&text).map_err(unreadable)?;
    if let Data::Table(entries) = &data
        && entries.iter().any(|(k, _)| k.is_key("parts"))
        && let Some(ms) = entries
            .iter()
            .find(|(k, _)| k.is_key("slide_ms"))
            .and_then(|(_, v)| number(v))
    {
        return Ok(ms.max(0.0));
    }
    let doc = instrument_doc::load_in(&text, Some(dir)).map_err(unreadable)?;
    Ok(doc.to_opts().parts[0]
        .unwrap_or_default()
        .resolve()
        .slide_ms)
}

/// A number that is finite as an `f32`, or `None` for any other value.
fn number(value: &Data) -> Option<f32> {
    value.float().map(|v| v as f32).filter(|n| n.is_finite())
}

/// A pattern file's text with its step slides as `PSL` commands, in the
/// editor's form, and the glides it had to drop; `None` when no step has
/// a `slide`. Each track's glides are [`plan_glides`]'s; a sliding note
/// glides over its instrument's step-slide time (`slide_ms`, by
/// instrument name) in ticks at the file's tempo, rounded and held to
/// 01–FF. A note that already has a command keeps it, and loses the
/// glide.
fn pattern_without_slides(
    text: &str,
    slide_ms: &mut impl FnMut(&str) -> Result<f32, String>,
) -> Result<Option<(String, Vec<String>)>, String> {
    if !text.contains("slide") {
        return Ok(None);
    }
    let mut data = restricted_loader::read(text)?;
    let Data::Table(entries) = &mut data else {
        return Ok(None);
    };
    let opts = PatternOpts::read(entries);
    let tick_ms = opts.tick_ms();
    let Some((_, Data::Table(tracks))) = entries.iter_mut().find(|(k, _)| k.is_key("tracks"))
    else {
        return Ok(None);
    };
    let mut found = false;
    let mut dropped = Vec::new();
    for (name, steps) in tracks.iter_mut() {
        let (Data::Str(name), Data::Table(steps)) = (name, steps) else {
            continue;
        };
        let (kinds, slides) = take_slides(steps);
        found |= slides.iter().any(Option::is_some);
        let slides: Vec<bool> = slides
            .iter()
            .map(|s| *s == Some(Data::Bool(true)))
            .collect();
        let instrument = opts.instrument(name);
        let note_ticks = || -> Result<u8, String> {
            let instrument = instrument
                .ok_or_else(|| format!("track `{name}` slides but links no instrument"))?;
            let ms =
                slide_ms(instrument).map_err(|why| format!("track `{name}` slides, but {why}"))?;
            Ok((ms / tick_ms).round().clamp(1.0, 255.0) as u8)
        };
        let glides = plan_glides(&kinds, &slides, opts.looping, note_ticks)?;
        write_glides(name, steps, &glides, &mut dropped);
    }
    if !found {
        return Ok(None);
    }
    let pattern = pattern_file::load_data(data)?;
    Ok(Some((pattern_file::save(&pattern), dropped)))
}

/// What [`pattern_without_slides`] needs of a pattern file's `opts`.
struct PatternOpts {
    bpm: f32,
    steps_per_beat: f32,
    looping: bool,
    /// Each track's linked instrument: (track, instrument).
    links: Vec<(String, String)>,
}

impl PatternOpts {
    /// The `opts` of a pattern file's top-level `entries`, with the
    /// editor's defaults for what it leaves out.
    fn read(entries: &[(Data, Data)]) -> Self {
        let mut opts = Self {
            bpm: pattern_file::DEFAULT_BPM,
            steps_per_beat: pattern_file::DEFAULT_STEPS_PER_BEAT,
            looping: true,
            links: Vec::new(),
        };
        let Some((_, Data::Table(fields))) = entries.iter().find(|(k, _)| k.is_key("opts")) else {
            return opts;
        };
        for (key, value) in fields {
            match (key, value) {
                (Data::Str(k), v) if k == "bpm" => opts.bpm = number(v).unwrap_or(opts.bpm),
                (Data::Str(k), v) if k == "steps_per_beat" => {
                    opts.steps_per_beat = number(v).unwrap_or(opts.steps_per_beat);
                }
                (Data::Str(k), Data::Bool(b)) if k == "loop" => opts.looping = *b,
                (Data::Str(k), Data::Table(list)) if k == "instruments" => {
                    for (track, link) in list {
                        if let (Data::Str(track), Data::InstrumentLink(name)) = (track, link) {
                            opts.links.push((track.clone(), name.clone()));
                        }
                    }
                }
                _ => {}
            }
        }
        opts
    }

    /// A tick's length in ms at the file's tempo.
    fn tick_ms(&self) -> f32 {
        60_000.0 / (self.bpm * self.steps_per_beat) / TICKS_PER_STEP as f32
    }

    /// The instrument `track` links.
    fn instrument(&self, track: &str) -> Option<&str> {
        self.links
            .iter()
            .find(|(t, _)| t == track)
            .map(|(_, i)| i.as_str())
    }
}

/// Takes the `slide` off each of a track's steps: each step's kind, and
/// the `slide` value taken off it.
fn take_slides(steps: &mut [(Data, Data)]) -> (Vec<Option<StepKind>>, Vec<Option<Data>>) {
    steps
        .iter_mut()
        .map(|(_, step)| {
            let kind = step_kind(step);
            let slide = match step {
                Data::Table(fields) => {
                    let at = fields.iter().position(|(k, _)| k.is_key("slide"));
                    at.map(|at| fields.remove(at).1)
                }
                _ => None,
            };
            (kind, slide)
        })
        .unzip()
}

/// The glide in ticks each step of a track takes in place of its step
/// slides (`slides`, by step): a sliding note its own, `note_ticks()`; the
/// note after a sliding tie (wrapping in loop mode, none past a rest)
/// `PSL06`, the one step the tie glided over (ADR 0016), even when that
/// note slides itself.
fn plan_glides(
    kinds: &[Option<StepKind>],
    slides: &[bool],
    looping: bool,
    mut note_ticks: impl FnMut() -> Result<u8, String>,
) -> Result<Vec<Option<u8>>, String> {
    let mut glides = vec![None; kinds.len()];
    let sliding = |kind| (0..kinds.len()).filter(move |&i| slides[i] && kinds[i] == Some(kind));
    for i in sliding(StepKind::Note) {
        glides[i] = Some(note_ticks()?);
    }
    for i in sliding(StepKind::Tie) {
        if let Some(j) = next_note(kinds, i, looping) {
            glides[j] = Some(TICKS_PER_STEP as u8);
        }
    }
    Ok(glides)
}

/// Writes each glide in `glides` as a `PSL` command on its step of track
/// `name`; a step that already has a command keeps it, and the glide goes
/// in `dropped`.
fn write_glides(
    name: &str,
    steps: &mut [(Data, Data)],
    glides: &[Option<u8>],
    dropped: &mut Vec<String>,
) {
    for (i, glide) in glides.iter().enumerate() {
        let Some(ticks) = glide else {
            continue;
        };
        let step = &mut steps[i].1;
        if let Data::Str(note) = step {
            *step = Data::Table(vec![(Data::Str("note".into()), Data::Str(note.clone()))]);
        }
        let Data::Table(fields) = step else {
            continue;
        };
        if fields.iter().any(|(k, _)| k.is_key("cmd")) {
            dropped.push(format!(
                "track `{name}`: step {} keeps its `cmd`, so its glide (PSL{ticks:02X}) was dropped",
                i + 1
            ));
            continue;
        }
        fields.push((
            Data::Str("cmd".into()),
            Data::Str(format!("PSL{ticks:02X}")),
        ));
    }
}

/// A token's kind, `None` when it isn't a note string or a note table.
fn step_kind(token: &Data) -> Option<StepKind> {
    let note = match token {
        Data::Str(note) => note,
        Data::Table(fields) => match fields
            .iter()
            .find(|(k, _)| matches!(k, Data::Int(1)) || k.is_key("note"))
        {
            Some((_, Data::Str(note))) => note,
            _ => return None,
        },
        _ => return None,
    };
    crate::pattern::parse_note_token(note)
        .ok()
        .map(|s| s.kind())
}

/// The track's next note after step `i`, past ties, wrapping when the
/// pattern loops; `None` if a rest (or the end) comes first.
fn next_note(kinds: &[Option<StepKind>], i: usize, looping: bool) -> Option<usize> {
    let len = kinds.len();
    for k in 1..len {
        let j = if looping { (i + k) % len } else { i + k };
        match kinds.get(j)? {
            Some(StepKind::Note) => return Some(j),
            Some(StepKind::Tie) => continue,
            _ => return None,
        }
    }
    None
}

/// An instrument file's text without its own step-slide time (`slide_ms`
/// beside `parts`), all else as it was written; `None` when it has none.
/// A flat instrument's `slide_ms` is its part's bend window, so it stays.
fn without_step_slide_ms(text: &str) -> Result<Option<String>, String> {
    let Ok(Data::Table(mut entries)) = restricted_loader::read(text) else {
        // Not plain data: the game reads it, and says what's wrong.
        return Ok(None);
    };
    let Some(at) = entries.iter().position(|(k, _)| k.is_key("slide_ms")) else {
        return Ok(None);
    };
    if !entries.iter().any(|(k, _)| k.is_key("parts")) {
        return Ok(None);
    }
    entries.remove(at);
    let by_hand = "its `slide_ms` beside `parts` timed the retired step slide; delete it by hand";
    let new = remove_top_level_key(text, "slide_ms").ok_or(by_hand)?;
    if restricted_loader::read(&new).ok() != Some(Data::Table(entries)) {
        return Err(by_hand.into());
    }
    Ok(Some(new))
}

/// `text` without the `key = value` entry of the table it returns (and its
/// line, when the entry had one to itself), or `None` if it isn't there.
/// Strings and comments are skipped.
fn remove_top_level_key(text: &str, key: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut depth = 0;
    let mut i = 0;
    let mut start = None;
    while i < bytes.len() {
        match bytes[i] {
            b'-' if bytes.get(i + 1) == Some(&b'-') => {
                i += text[i..].find('\n').unwrap_or(text.len() - i);
                continue;
            }
            q @ (b'"' | b'\'') => {
                i += 1;
                while i < bytes.len() && bytes[i] != q {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ if depth == 1
                && text[i..].starts_with(key)
                && !text[..i].ends_with(is_ident_char)
                && !text[i + key.len()..].starts_with(is_ident_char) =>
            {
                let after = text[i + key.len()..].trim_start();
                if after.starts_with('=') && !after.starts_with("==") {
                    start = Some(i);
                    break;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let start = start?;
    // The value runs to the entry's separator, or the table's end.
    let rest = &text[start..];
    let value_end = rest.find([',', ';', '}', '\n'])?;
    let mut end = start + value_end;
    if matches!(bytes[end], b',' | b';') {
        end += 1;
    }
    end += text[end..].len() - text[end..].trim_start_matches([' ', '\t']).len();
    let line_start = text[..start].rfind('\n').map_or(0, |n| n + 1);
    if text[line_start..start].trim().is_empty() && text[end..].starts_with('\n') {
        return Some(format!("{}{}", &text[..line_start], &text[end + 1..]));
    }
    Some(format!("{}{}", &text[..start], &text[end..]))
}

/// The `.lua` files under `dir`, skipping hidden folders and the folders a
/// project's build writes.
fn collect_lua_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let name = name.unwrap_or_default();
        if path.is_dir() {
            if !name.starts_with('.') && name != "export" && name != "target" {
                collect_lua_files(&path, out);
            }
        } else if name.ends_with(".lua") {
            out.push(path);
        }
    }
}

/// `text` with every `require("patches.<name>")` (any quotes, with or
/// without parentheses) linking `instruments.<name>`.
fn relink(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("require") {
        let starts_word = !rest[..at].chars().next_back().is_some_and(is_ident_char);
        let after_at = at + "require".len();
        out.push_str(&rest[..after_at]);
        rest = &rest[after_at..];
        if !starts_word {
            continue;
        }
        let mut i = rest.len() - rest.trim_start().len();
        if rest[i..].starts_with('(') {
            i += 1;
            i += rest[i..].len() - rest[i..].trim_start().len();
        }
        let arg = &rest[i..];
        if let Some(q) = arg.chars().next().filter(|c| *c == '"' || *c == '\'')
            && arg[1..].starts_with("patches.")
        {
            out.push_str(&rest[..i]);
            out.push(q);
            out.push_str("instruments.");
            rest = &arg[1 + "patches.".len()..];
        }
    }
    out.push_str(rest);
    out
}

/// `text` with a `patches = ` key named `instruments` instead.
fn rename_patches_key(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("patches") {
        let before_ok = !rest[..at]
            .chars()
            .next_back()
            .is_some_and(|c| is_ident_char(c) || c == '.' || c == '"' || c == '\'');
        let after = &rest[at + "patches".len()..];
        let trimmed = after.trim_start();
        let is_key = before_ok
            && !after.starts_with(is_ident_char)
            && trimmed.starts_with('=')
            && !trimmed.starts_with("==");
        out.push_str(&rest[..at]);
        out.push_str(if is_key { "instruments" } else { "patches" });
        rest = after;
    }
    out.push_str(rest);
    out
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The `nekomata migrate` command: migrates the project at `path` and says
/// what it did.
pub(crate) fn run(path: &str) -> crate::error::Result<()> {
    let dir = Path::new(path);
    let dir = if dir.is_file() {
        dir.parent().unwrap_or(Path::new("."))
    } else {
        dir
    };
    let report = migrate_project(dir).map_err(crate::error::Error::Cli)?;
    for name in &report.migrated {
        println!("patches/{name}.lua -> instruments/{name}.lua");
    }
    for name in &report.moved {
        println!("patches/{name}.lua -> instruments/{name}.lua (already an instrument)");
    }
    for path in &report.relinked {
        println!("relinked {}", path.display());
    }
    for path in &report.glided {
        println!("step slide -> PSL: {}", path.display());
    }
    for name in &report.songs {
        println!("patterns/{name}.lua -> songs/{name}.lua");
    }
    for path in &report.looped_songs {
        println!("loop -> loop_back: {}", path.display());
    }
    for path in &report.listed {
        println!("listed modulators: {}", path.display());
    }
    for (name, reason) in &report.skipped {
        eprintln!("skipped patches/{name}.lua: {reason}");
    }
    for (path, reason) in report
        .slide_problems
        .iter()
        .chain(&report.song_problems)
        .chain(&report.loop_problems)
        .chain(&report.list_problems)
    {
        eprintln!("{}: {reason}", path.display());
    }
    for (path, lines) in &report.pattern_callers {
        let lines: Vec<String> = lines.iter().map(usize::to_string).collect();
        let noun = if lines.len() == 1 { "line" } else { "lines" };
        eprintln!(
            "{}: still calls pattern.* ({noun} {})",
            path.display(),
            lines.join(", ")
        );
    }
    if !report.pattern_callers.is_empty() {
        eprintln!(
            "Play the songs instead: `song.play(song.compile(require(\"songs.<name>\")))`, \
             and `song.position(s, track)` for `pattern.step` (see manual/migrating.md, \
             \"Migrating from patterns\"). The pattern files stay until your game plays \
             songs; delete patterns/ then."
        );
    }
    for (path, phrases) in &report.hop_songs {
        let (noun, verb) = if phrases.len() == 1 {
            ("phrase", "uses")
        } else {
            ("phrases", "use")
        };
        eprintln!(
            "{}: {noun} {} {verb} HOP, which now ends the phrase; check how it plays",
            path.display(),
            phrases.join(", ")
        );
    }
    if !report.hop_songs.is_empty() {
        eprintln!(
            "A HOP no longer jumps within its phrase: HOPxx plays the next phrase from its \
             step xx, and HOPFF silences the track until its row ends (see manual/migrating.md, \
             \"Migrating from the in-phrase HOP\")."
        );
    }
    for stem in &report.sfx.instruments {
        println!("sfx/{stem}.wav -> instruments/{stem}.lua");
    }
    for path in &report.sfx.rewritten {
        println!("sfx.play -> synth.sfx: {}", path.display());
    }
    for (path, why) in &report.sfx.wavs_left {
        eprintln!("{}: {why}", path.display());
    }
    for (path, line, why) in &report.sfx.left {
        eprintln!("{}:{line}: {why}", path.display());
    }
    if !report.sfx.left.is_empty() {
        eprintln!(
            "Play each sound effect as its instrument: `synth.sfx(require(\"instruments.<name>\"))` \
             returns an id for `synth.stop(id)` and `synth.is_playing(id)` (see \
             manual/migrating.md, \"Migrating from file sound effects\")."
        );
    }
    for (path, rows) in &report.uneven_rows {
        for UnevenRow { row, tracks } in rows {
            let tracks: Vec<String> = tracks.iter().map(usize::to_string).collect();
            let noun = if tracks.len() == 1 { "track" } else { "tracks" };
            eprintln!(
                "{}: row {row}: {noun} {} play a shorter chain than the row's longest; \
                 check how it plays",
                path.display(),
                tracks.join(", ")
            );
        }
    }
    if !report.uneven_rows.is_empty() {
        eprintln!(
            "Rows line up in time now: a row lasts as long as its longest chain, and a \
             shorter chain repeats and is cut off at the row's end, where each track used \
             to wrap on its own length (see manual/migrating.md, \"Migrating from `loop`\")."
        );
    }
    for path in &report.stopping_songs {
        eprintln!(
            "{}: has no `loop` and no `loop_back`, so it stops after its last row; \
             check whether it should loop",
            path.display()
        );
    }
    if !report.stopping_songs.is_empty() {
        eprintln!(
            "A song file with no `loop` used to loop, and stops after its last row now. \
             Migrate leaves these as they are: give the row to loop back from \
             `loop_back = true` where one should loop (see manual/migrating.md, \
             \"Migrating from `loop`\")."
        );
    }
    for (path, why) in &report.unchecked_songs {
        eprintln!("{}: rows not checked: {why}", path.display());
    }
    for (path, why) in &report.unread_instruments {
        eprintln!("{}: left as it is: {why}", path.display());
    }
    // Warnings, not changes.
    let changed = Report {
        pattern_callers: Vec::new(),
        hop_songs: Vec::new(),
        uneven_rows: Vec::new(),
        stopping_songs: Vec::new(),
        unchecked_songs: Vec::new(),
        unread_instruments: Vec::new(),
        sfx: sfx::SfxReport {
            left: Vec::new(),
            wavs_left: Vec::new(),
            ..report.sfx.clone()
        },
        ..report.clone()
    };
    if changed == Report::default() {
        println!("nothing to migrate in {}", dir.display());
    }
    println!(
        "Sounds, patterns and songs written in game code (synth.sfx, pattern.compile and \
         song.compile tables) aren't migrated: give each part a `model`, glide with a \
         `PSL` step command instead of `slide`, write each pattern as a song, and give a \
         song's last row `loop_back = true` instead of its `loop = true` (see \
         manual/migrating.md, \"Migrating from patches\", \"Migrating from the step \
         slide\", \"Migrating from patterns\" and \"Migrating from `loop`\")."
    );
    let problems = report.skipped.len()
        + report.slide_problems.len()
        + report.song_problems.len()
        + report.loop_problems.len()
        + report.list_problems.len();
    if problems == 0 {
        Ok(())
    } else {
        Err(crate::error::Error::Cli(format!(
            "{problems} file(s) not fully migrated"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_engine::{AudioEngine, Bus};
    use crate::synth::SAMPLE_RATE;

    const WINDOW_MS: usize = 20;
    const WINDOWS: usize = 15;

    /// `opts` played held for 300 ms: each 20 ms window's RMS level and
    /// pitch.
    fn profile(opts: InstrumentOpts) -> Vec<(f32, f32)> {
        let n = SAMPLE_RATE as usize * WINDOW_MS / 1000;
        let mono = AudioEngine::render_alone_for_test(opts.resolve(1, Bus::Sfx), n * WINDOWS);
        (0..WINDOWS)
            .map(|i| {
                let w = &mono[i * n..(i + 1) * n];
                let rms = (w.iter().map(|s| s * s).sum::<f32>() / w.len() as f32).sqrt();
                // Pitch over the window and its neighbours, so a low,
                // falling note still shows two cycles.
                let around = &mono[i.saturating_sub(1) * n..((i + 2) * n).min(mono.len())];
                (rms, pitch_hz(around))
            })
            .collect()
    }

    /// The pitch of `w` in Hz from its rising zero crossings, placed
    /// between samples; 0 with fewer than two.
    fn pitch_hz(w: &[f32]) -> f32 {
        let rising: Vec<f32> = w
            .windows(2)
            .enumerate()
            .filter(|(_, p)| p[0] < 0.0 && p[1] >= 0.0)
            .map(|(i, p)| i as f32 + p[0] / (p[0] - p[1]))
            .collect();
        match (rising.first(), rising.last()) {
            (Some(a), Some(b)) if b > a => (rising.len() - 1) as f32 * SAMPLE_RATE as f32 / (b - a),
            _ => 0.0,
        }
    }

    const HEADER: &str = "-- Instrument file written by the nekomata instrument editor.\n\
        -- Hand edits that aren't plain data are lost when the editor saves.\n";

    /// The band example's patch files as they were, each with the level
    /// and pitch of its 20 ms windows held for 300 ms, recorded from the
    /// waveform oscillator before it was retired. Noise had no pitch.
    /// A patch file's name, its text, and its windows' level and pitch.
    type Recorded = (&'static str, &'static str, &'static [(f32, f32)]);

    const BAND: [Recorded; 6] = [
        (
            "bass",
            "return {\n  wave = synth.SQUARE,\n  param = 0.25,\n  freq = 110,\n  volume = 0.22,\n  shape = synth.AHD,\n  attack = 2,\n  hold = 60,\n  decay = 90,\n}\n",
            &[
                (0.2092, 110.0),
                (0.2165, 110.0),
                (0.2165, 110.0),
                (0.1980, 110.0),
                (0.1510, 110.0),
                (0.1033, 110.0),
                (0.0556, 117.0),
                (0.0131, 121.0),
            ],
        ),
        (
            "coin",
            "return {\n  wave = synth.SQUARE,\n  param = 0.5,\n  freq = 988,\n  volume = 0.25,\n  shape = synth.AHD,\n  attack = 1,\n  hold = 40,\n  decay = 120,\n  slide = 12,\n  slide_ms = 40,\n}\n",
            &[
                (0.2408, 1429.0),
                (0.2449, 1618.0),
                (0.2274, 1876.0),
                (0.1877, 1976.0),
                (0.1473, 1976.0),
                (0.1065, 1976.0),
                (0.0656, 1976.0),
                (0.0259, 1976.0),
            ],
        ),
        (
            "hat",
            "return {\n  wave = synth.NOISE,\n  param = 0.2,\n  freq = 4000,\n  volume = 0.12,\n  shape = synth.DRUM,\n  attack = 1,\n  hold = 0,\n  decay = 35,\n}\n",
            &[(0.0347, 0.0), (0.0048, 0.0)],
        ),
        (
            "kick",
            "return {\n  wave = synth.SINE,\n  param = 0,\n  freq = 110,\n  volume = 0.6,\n  shape = synth.DRUM,\n  attack = 1,\n  hold = 0,\n  decay = 140,\n  slide = -24,\n  slide_ms = 60,\n}\n",
            &[
                (0.3487, 75.0),
                (0.2660, 61.0),
                (0.1598, 38.0),
                (0.1152, 31.0),
                (0.0642, 28.0),
                (0.0263, 0.0),
                (0.0054, 34.0),
            ],
        ),
        (
            "lead",
            "return {\n  wave = synth.TRIANGLE,\n  param = 0,\n  freq = 440,\n  volume = 0.6,\n  shape = synth.ADSR,\n  attack = 6,\n  decay = 120,\n  sustain = 0.6,\n  release = 80,\n}\n",
            &[
                (0.2846, 440.0),
                (0.3032, 440.0),
                (0.2783, 440.0),
                (0.2634, 440.0),
                (0.2398, 440.0),
                (0.2194, 440.0),
                (0.2052, 440.0),
                (0.2005, 440.0),
                (0.2043, 440.0),
                (0.2020, 440.0),
                (0.2023, 440.0),
                (0.2042, 440.0),
                (0.2005, 440.0),
                (0.2043, 440.0),
                (0.2020, 440.0),
            ],
        ),
        (
            "pad",
            "return {\n  wave = synth.SAW,\n  param = 0,\n  freq = 220,\n  volume = 0.1,\n  shape = synth.ADSR,\n  attack = 120,\n  decay = 200,\n  sustain = 0.8,\n  release = 300,\n}\n",
            &[
                (0.0057, 220.0),
                (0.0141, 220.0),
                (0.0253, 220.0),
                (0.0327, 220.0),
                (0.0437, 220.0),
                (0.0536, 220.0),
                (0.0551, 220.0),
                (0.0583, 220.0),
                (0.0529, 220.0),
                (0.0542, 220.0),
                (0.0531, 220.0),
                (0.0496, 220.0),
                (0.0523, 220.0),
                (0.0474, 220.0),
                (0.0484, 220.0),
            ],
        ),
    ];

    fn old_patch(text: &str) -> String {
        format!("{HEADER}{text}")
    }

    #[test]
    fn each_band_patch_file_migrates_to_an_instrument_that_keeps_its_pitch_and_level() {
        for (name, text, old) in BAND {
            let migrated = instrument_text(&old_patch(text))
                .unwrap()
                .expect("a patch file to migrate");
            let doc = instrument_doc::load(&migrated)
                .unwrap_or_else(|e| panic!("{name}: the instrument file opens: {e}\n{migrated}"));
            let new = profile(doc.to_opts());
            let peak = old.iter().map(|(rms, _)| *rms).fold(0.0, f32::max);
            for (i, ((old_rms, old_hz), (rms, hz))) in old.iter().zip(&new).enumerate() {
                if *old_rms < peak * 0.15 {
                    continue;
                }
                let what = format!("{name}, {} ms\n{migrated}", i * WINDOW_MS);
                assert!(
                    (rms / old_rms - 1.0).abs() < 0.25,
                    "{what}: level {rms}, was {old_rms}"
                );
                if *old_hz > 0.0 {
                    assert!(
                        (hz / old_hz - 1.0).abs() < 0.06,
                        "{what}: pitch {hz} Hz, was {old_hz} Hz"
                    );
                }
            }
        }
    }

    /// A patch file's name, its text, and the retired waveform's level as
    /// a function of its phase `0..1`.
    type Loud = (&'static str, &'static str, fn(f32) -> f32);

    /// Loud patch files, beyond the band's quiet ones.
    const LOUD: [Loud; 5] = [
        (
            "square at full volume",
            "return { wave = synth.SQUARE, freq = 220, volume = 1, shape = synth.ADSR, attack = 1, decay = 1, sustain = 1 }",
            |ph| if ph < 0.5 { 1.0 } else { -1.0 },
        ),
        (
            "saw at 0.8",
            "return { wave = synth.SAW, freq = 220, volume = 0.8, shape = synth.ADSR, attack = 1, decay = 1, sustain = 1 }",
            |ph| 2.0 * ph - 1.0,
        ),
        (
            "jumper's jump",
            "return { wave = synth.SQUARE, freq = 220, slide = 18, slide_ms = 90, volume = 0.35, decay = 110 }",
            |ph| if ph < 0.5 { 1.0 } else { -1.0 },
        ),
        (
            "jumper's coin",
            "return { wave = synth.SQUARE, freq = 880, slide = 0, volume = 0.3, decay = 70 }",
            |ph| if ph < 0.5 { 1.0 } else { -1.0 },
        ),
        (
            "jumper's coin, second blip",
            "return { wave = synth.SQUARE, freq = 1320, slide = 7, slide_ms = 60, volume = 0.3, attack = 60, decay = 90 }",
            |ph| if ph < 0.5 { 1.0 } else { -1.0 },
        ),
    ];

    /// Each 20 ms window's RMS level of a retired waveform patch as the
    /// mixer played it: `wave` at the patch's volume under its envelope
    /// (the engine's own [`Envelope`](crate::modulator::Envelope)),
    /// soft-clipped. The level of a square or a saw doesn't depend on its
    /// pitch, so the slide is left out.
    fn old_levels(text: &str, wave: fn(f32) -> f32) -> Vec<f32> {
        let lua = mlua::Lua::new();
        let data = restricted_loader::read_patch_file(text).unwrap();
        let mlua::Value::Table(t) = to_lua(&lua, &data).unwrap() else {
            panic!("a patch file returns a table");
        };
        let num = |k: &str, d: f32| t.get::<Option<f32>>(k).unwrap().unwrap_or(d);
        let d = EnvSpec::default_ahd();
        let mut env = crate::modulator::Envelope::new(
            ModShape::from_i32(t.get::<Option<i32>>("shape").unwrap().unwrap_or(0)),
            num("attack", d.attack_ms),
            num("hold", d.hold_ms),
            num("decay", d.decay_ms),
            num("sustain", d.sustain),
            num("release", d.release_ms),
        );
        let (freq, volume) = (num("freq", 440.0), num("volume", 1.0));
        let n = SAMPLE_RATE as usize * WINDOW_MS / 1000;
        let mono: Vec<f32> = (0..n * WINDOWS)
            .map(|i| {
                let ph = (i as f32 * freq / SAMPLE_RATE as f32).fract();
                (volume * wave(ph) * env.tick(true)).tanh()
            })
            .collect();
        mono.chunks(n)
            .map(|w| (w.iter().map(|s| s * s).sum::<f32>() / w.len() as f32).sqrt())
            .collect()
    }

    #[test]
    fn a_loud_patch_file_migrates_to_an_instrument_as_loud_as_it_was() {
        for (name, text, wave) in LOUD {
            let old = old_levels(text, wave);
            let migrated = instrument_text(text).unwrap().unwrap();
            let new = profile(instrument_doc::load(&migrated).unwrap().to_opts());
            let peak = old.iter().copied().fold(0.0, f32::max);
            for (i, (old, (rms, _))) in old.iter().zip(&new).enumerate() {
                if *old < peak * 0.15 {
                    continue;
                }
                assert!(
                    (rms / old - 1.0).abs() < 0.25,
                    "{name}, {} ms: level {rms}, was {old}\n{migrated}",
                    i * WINDOW_MS
                );
            }
        }
    }

    /// The held tone a one-line patch file migrates to, 200 ms of it at
    /// 220 Hz after its attack.
    fn migrated_tone(fields: &str) -> Vec<f32> {
        let text = format!(
            "return {{ {fields}, freq = 220, volume = 0.2, shape = synth.ADSR, \
             attack = 1, decay = 1, sustain = 1 }}"
        );
        let migrated = instrument_text(&text).unwrap().unwrap();
        let opts = instrument_doc::load(&migrated).unwrap().to_opts();
        let n = SAMPLE_RATE as usize / 1000;
        AudioEngine::render_alone_for_test(opts.resolve(1, Bus::Sfx), 300 * n)[100 * n..].to_vec()
    }

    /// The power of `mono` at `hz` (Goertzel).
    fn power_at(mono: &[f32], hz: f32) -> f32 {
        let w = std::f32::consts::TAU * hz / SAMPLE_RATE as f32;
        let coeff = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for &x in mono {
            let s0 = x + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        s1 * s1 + s2 * s2 - coeff * s1 * s2
    }

    #[test]
    fn each_waveform_migrates_to_a_model_with_the_waveforms_harmonics() {
        // Each waveform's harmonics 2 to 7 in dB against its fundamental,
        // from its Fourier series; `None` where it has none.
        let db = |amp: f32| 20.0 * amp.log10();
        let odd = move |n: usize, amp: f32| (n % 2 == 1).then(|| db(amp));
        let quarter_pulse = move |n: usize| {
            let a = (n as f32 * std::f32::consts::FRAC_PI_4).sin().abs() / n as f32;
            (a > 1e-3).then(|| db(a / std::f32::consts::FRAC_1_SQRT_2))
        };
        type Series<'a> = (&'a str, &'a dyn Fn(usize) -> Option<f32>);
        let series: [Series; 5] = [
            ("wave = synth.SINE", &|_| None),
            ("wave = synth.SAW", &|n| Some(db(1.0 / n as f32))),
            ("wave = synth.SQUARE, param = 0.5", &|n| {
                odd(n, 1.0 / n as f32)
            }),
            ("wave = synth.SQUARE, param = 0.25", &quarter_pulse),
            ("wave = synth.TRIANGLE", &|n| odd(n, 1.0 / (n * n) as f32)),
        ];
        for (fields, want) in series {
            let tone = migrated_tone(fields);
            let fundamental = power_at(&tone, 220.0);
            for n in 2..=7 {
                let got = 10.0 * (power_at(&tone, 220.0 * n as f32) / fundamental).log10();
                match want(n) {
                    Some(want) => assert!(
                        (got - want).abs() < 1.5,
                        "{fields}: harmonic {n} at {got:.1} dB, want {want:.1} dB"
                    ),
                    None => assert!(
                        got < -30.0,
                        "{fields}: harmonic {n} at {got:.1} dB, want none"
                    ),
                }
            }
        }
    }

    #[test]
    fn noise_migrates_to_pinned_noise_as_bright_as_its_softness_left_it() {
        // The old noise's brightness (RMS of the sample-to-sample step over
        // RMS) at each softness, recorded from its oscillator: white noise
        // is √2.
        let rms = |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
        for (param, old) in [(0.0, 1.410), (0.2, 1.249), (0.5, 1.010), (0.8, 0.651)] {
            let tone = migrated_tone(&format!("wave = synth.NOISE, param = {param}"));
            let steps: Vec<f32> = tone.windows(2).map(|w| w[1] - w[0]).collect();
            let bright = rms(&steps) / rms(&tone);
            assert!(
                (bright / old - 1.0).abs() < 0.15,
                "softness {param}: brightness {bright}, was {old}"
            );
        }
        let text = "return { wave = synth.NOISE, slide = 12 }";
        let doc = instrument_doc::load(&instrument_text(text).unwrap().unwrap()).unwrap();
        let part = doc.to_opts().resolve(1, Bus::Sfx).parts[0].unwrap();
        assert!(part.pin_hz.is_some(), "noise never followed the note");
        assert_eq!(part.mods.count(), 1, "nor slid: only the level modulator");
    }

    #[test]
    fn a_migrated_slide_holds_forever() {
        let text = "return { wave = synth.SQUARE, slide = 12, slide_ms = 40 }";
        let migrated = instrument_text(text).unwrap().unwrap();
        assert!(migrated.contains("hold = synth.FOREVER"), "{migrated}");
    }

    #[test]
    fn a_patch_file_with_no_waveform_part_is_already_an_instrument_file() {
        let text = "return { model = synth.VA, freq = 220 }\n";
        assert_eq!(instrument_text(text), Ok(None));
    }

    #[test]
    fn a_patch_file_that_is_not_plain_data_is_left_with_the_reason() {
        let reason = instrument_text("return { wave = math.pi }").unwrap_err();
        assert!(reason.contains("math"), "{reason}");
    }

    #[test]
    fn a_two_part_patch_file_migrates_each_waveform_part_and_balances_their_levels() {
        let text = "return { volume = 0.2, parts = { { wave = synth.SQUARE }, \
                    { wave = synth.SINE, transpose = 12, delay = 30 } } }";
        let doc = instrument_doc::load(&instrument_text(text).unwrap().unwrap()).unwrap();
        let p = doc.to_opts().resolve(1, Bus::Sfx);
        let [a, b] = p.parts.map(Option::unwrap);
        assert_eq!(p.volume, 0.2, "the instrument keeps its volume");
        assert_eq!(a.tone.amp, 4.1, "the square's level factor");
        assert_eq!(b.tone.amp, 1.67, "the sine's own factor");
        assert_eq!((b.transpose, b.delay_ms), (12.0, 30.0), "placement kept");
    }

    /// A project folder holding `files` (path, text).
    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir
    }

    fn read(dir: &tempfile::TempDir, path: &str) -> Option<String> {
        std::fs::read_to_string(dir.path().join(path)).ok()
    }

    /// An instrument file whose modulators are listed already.
    const LISTED: &str = "-- Mine.\nreturn { model = synth.VA, mods = { { decay = 90 } } }\n";

    #[test]
    fn migrating_a_project_moves_its_patch_files_and_relinks_its_lua_files_once() {
        let pattern = "return {\n  tracks = { bass = { \"A2\" } },\n  opts = {\n    \
                       patches = {\n      bass = require(\"patches.bass\"),\n    },\n  },\n}\n";
        let main = "local coin = require('patches.coin')\nlocal patches = 3\n\
                    local x = require (\"patterns.verse\")\n";
        let bass = old_patch(BAND[0].1);
        let dir = project(&[
            ("patches/bass.lua", &bass),
            ("patches/coin.lua", LISTED),
            ("patches/odd.lua", "return { wave = 1 + 1 }\n"),
            ("patterns/verse.lua", pattern),
            ("main.lua", main),
        ]);
        let report = migrate_project(dir.path()).unwrap();
        assert_eq!(report.migrated, ["bass"]);
        assert_eq!(report.moved, ["coin"]);
        assert_eq!(report.skipped.len(), 1, "{:?}", report.skipped);
        assert_eq!(report.skipped[0].0, "odd");
        assert_eq!(
            report.relinked,
            [
                PathBuf::from("main.lua"),
                PathBuf::from("patterns/verse.lua")
            ]
        );

        assert_eq!(read(&dir, "patches/bass.lua"), None);
        assert!(
            read(&dir, "instruments/bass.lua")
                .unwrap()
                .contains("synth.VA")
        );
        assert_eq!(
            read(&dir, "instruments/coin.lua").as_deref(),
            Some(LISTED),
            "an instrument file moves unchanged"
        );
        assert!(read(&dir, "patches/odd.lua").is_some(), "left in place");
        assert_eq!(
            read(&dir, "patterns/verse.lua").unwrap(),
            pattern
                .replace("patches = {", "instruments = {")
                .replace("patches.bass", "instruments.bass")
        );
        assert_eq!(
            read(&dir, "main.lua").unwrap(),
            main.replace("'patches.coin'", "'instruments.coin'"),
            "game code keeps its own `patches` names"
        );

        let again = migrate_project(dir.path()).unwrap();
        assert!(again.migrated.is_empty() && again.moved.is_empty());
        assert!(again.relinked.is_empty(), "nothing left to relink");
        assert_eq!(again.skipped.len(), 1, "the file it can't read stays");
    }

    /// A pattern file as the editor writes it, with `lead` and `bass`
    /// tracks at 112 bpm, four steps a beat: a tick is 22.32 ms.
    fn slide_pattern(lead: &str, bass: &str) -> String {
        format!(
            "-- Pattern file written by the nekomata pattern editor.\n\
             -- Hand edits that aren't plain data are lost when the editor saves.\n\
             return {{\n  tracks = {{\n    lead = {{\n      {lead}\n    }},\n    \
             bass = {{\n      {bass}\n    }},\n  }},\n  opts = {{\n    bpm = 112,\n    \
             steps_per_beat = 4,\n    loop = true,\n    instruments = {{\n      \
             lead = require(\"instruments.lead\"),\n      \
             bass = require(\"instruments.bass\"),\n    }},\n  }},\n}}\n"
        )
    }

    /// A [`slide_pattern`] as the editor saves it now, with `opts.order`.
    fn in_order(pattern: String) -> String {
        pattern.replace(
            "    instruments = {",
            "    order = { \"lead\", \"bass\" },\n    instruments = {",
        )
    }

    /// An instrument file as the editor wrote it before the step slide
    /// retired, with its own step-slide time beside `parts`.
    const ACID: &str = "-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 110,
  volume = 0.74,
  slide_ms = 60,
  parts = {
    {
      model = synth.VA_VCF,
      harmonics = 0.15,
      mods = { { decay = 90 } },
    },
  },
}
";

    #[test]
    fn a_sliding_ties_one_step_glide_wins_over_the_next_notes_own_slide() {
        use StepKind::{Note, Rest, Tie};
        let kinds = [Some(Note), Some(Tie), Some(Note), Some(Rest), Some(Note)];
        let slides = [true, true, true, false, false];
        assert_eq!(
            plan_glides(&kinds, &slides, true, || Ok(3)),
            Ok(vec![Some(3), None, Some(6), None, None])
        );
    }

    #[test]
    fn migrating_turns_step_slides_into_psl_and_drops_the_instruments_slide_time_once() {
        let pattern = slide_pattern(
            r#""C4", { note = "E4", slide = true }, { note = "&", slide = true }, "G4",
      { note = "&", slide = true }, { note = "A4", volume = 0.5, slide = true }, { note = "&", slide = true }, "-",
      { note = "C5", volume = 0.5, slide = false }, "-", "-", "-","#,
            r#"{ note = "C2", volume = 0.5 }, { note = "D2", slide = true }, "&", { note = "&", slide = true },"#,
        );
        // `lead`'s own 60 ms is 2.69 ticks; `bass` is flat, so its part's
        // bend window, 90 ms, is 4.03.
        let lead =
            "return { volume = 0.5, slide_ms = 60, parts = { { mods = { { decay = 9 } } } } }\n";
        let bass = "return { model = synth.VA, slide = 3, slide_ms = 90 }\n";
        let dir = project(&[
            ("patterns/song.lua", &pattern),
            ("instruments/lead.lua", lead),
            ("instruments/bass.lua", bass),
            ("instruments/acid.lua", ACID),
        ]);
        let report = migrate_project(dir.path()).unwrap();
        assert_eq!(report.slide_problems, []);
        assert_eq!(
            report.glided,
            [
                PathBuf::from("patterns/song.lua"),
                PathBuf::from("instruments/acid.lua"),
                PathBuf::from("instruments/lead.lua"),
            ]
        );
        // A sliding note glides over its instrument's time; a sliding tie
        // becomes `PSL06` on the next note (wrapping round the loop), even
        // when that note slides itself; `slide = false` just goes. The
        // editor's save adds the column order, `opts.order`.
        assert_eq!(
            read(&dir, "patterns/song.lua").unwrap(),
            in_order(slide_pattern(
                r#""C4", { note = "E4", cmd = "PSL03" }, "&", { note = "G4", cmd = "PSL06" },
      "&", { note = "A4", volume = 0.5, cmd = "PSL06" }, "&", "-",
      { note = "C5", volume = 0.5 }, "-", "-", "-","#,
                r#"{ note = "C2", volume = 0.5, cmd = "PSL06" }, { note = "D2", cmd = "PSL04" }, "&", "&","#,
            ))
        );
        assert_eq!(
            read(&dir, "instruments/lead.lua").unwrap(),
            "return { volume = 0.5, parts = { { mods = { { decay = 9 } } } } }\n"
        );
        assert_eq!(
            read(&dir, "instruments/acid.lua").unwrap(),
            ACID.replace("  slide_ms = 60,\n", "")
        );
        let bass = read(&dir, "instruments/bass.lua").unwrap();
        assert!(
            bass.contains("dest = synth.PITCH, amount = 3, attack = 90"),
            "a flat instrument's slide_ms is its part's bend window: {bass}"
        );
        assert!(pattern_file::load(&read(&dir, "patterns/song.lua").unwrap()).is_ok());
        assert!(instrument_doc::load(&read(&dir, "instruments/acid.lua").unwrap()).is_ok());

        let again = migrate_project(dir.path()).unwrap();
        // The song's shorter track repeats in its row, which the warning
        // names every run.
        let warnings = Report {
            uneven_rows: again.uneven_rows.clone(),
            ..Report::default()
        };
        assert_eq!(again, warnings, "nothing left to migrate");
    }

    #[test]
    fn a_slide_whose_note_already_has_a_command_keeps_the_command_and_says_so() {
        let pattern = slide_pattern(
            r#""C4", { note = "&", slide = true }, { note = "E4", cmd = "RET03" }, "-","#,
            r#""C2","#,
        );
        let dir = project(&[
            ("patterns/song.lua", &pattern),
            ("instruments/lead.lua", "return { model = synth.VA }\n"),
            ("instruments/bass.lua", "return { model = synth.VA }\n"),
        ]);
        let report = migrate_project(dir.path()).unwrap();
        assert_eq!(report.glided, [PathBuf::from("patterns/song.lua")]);
        let [(path, why)] = &report.slide_problems[..] else {
            panic!("one problem: {:?}", report.slide_problems);
        };
        assert_eq!(path, &PathBuf::from("patterns/song.lua"));
        assert!(
            why.contains("track `lead`") && why.contains("step 3"),
            "{why}"
        );
        assert!(
            read(&dir, "patterns/song.lua")
                .unwrap()
                .contains(r#""C4", "&", { note = "E4", cmd = "RET03" }, "-","#)
        );
    }

    #[test]
    fn a_pattern_whose_sliding_notes_instrument_does_not_load_is_left_alone() {
        let pattern = slide_pattern(r#""C4", { note = "E4", slide = true },"#, r#""C2","#);
        let dir = project(&[
            ("patterns/song.lua", &pattern),
            ("instruments/bass.lua", "return { model = synth.VA }\n"),
        ]);
        let report = migrate_project(dir.path()).unwrap();
        assert!(report.glided.is_empty());
        let [(path, why)] = &report.slide_problems[..] else {
            panic!("one problem: {:?}", report.slide_problems);
        };
        assert_eq!(path, &PathBuf::from("patterns/song.lua"));
        assert!(why.contains("instruments/lead.lua"), "{why}");
        assert_eq!(read(&dir, "patterns/song.lua").unwrap(), pattern);
    }

    /// A pattern file as the editor writes it: `lead` and `bass` both on
    /// the `keys` instrument, one-shot at 112 bpm, three steps a beat.
    const DUET: &str = r#"-- Pattern file written by the nekomata pattern editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  tracks = {
    lead = {
      "C4", { note = "E4", volume = 0.5, cmd = "PSL03" }, "&", "-",
      "G4",
    },
    bass = {
      "C2", "-",
    },
  },
  opts = {
    bpm = 112,
    steps_per_beat = 3,
    loop = false,
    order = { "lead", "bass" },
    instruments = {
      lead = require("instruments.keys"),
      bass = require("instruments.keys"),
    },
  },
}
"#;

    #[test]
    fn a_pattern_file_becomes_a_one_row_song_of_a_phrase_and_chain_per_track() {
        // A one-shot pattern's shorter track rests to its longest's end,
        // as it fell silent there.
        assert_eq!(
            song_text(DUET).unwrap(),
            r#"-- Song file written by nekomata migrate from a pattern file.
return {
  bpm = 112,
  instruments = {
    keys = require("instruments.keys"),
  },
  phrases = {
    lead = {
      steps_per_beat = 3,
      instrument = "keys",
      steps = {
        "C4", { note = "E4", volume = 0.5, cmd = "PSL03" }, "&", "-",
        "G4",
      },
    },
    bass = {
      steps_per_beat = 3,
      instrument = "keys",
      steps = {
        "C2", "-", "-", "-",
        "-",
      },
    },
  },
  chains = {
    lead = { "lead" },
    bass = { "bass" },
  },
  rows = {
    { "lead", "bass" },
  },
}
"#
        );
    }

    #[test]
    fn long_track_names_are_cut_to_fit_and_a_clash_takes_the_clone_name_form() {
        let pattern = r#"return {
  tracks = {
    Strings_High = { "C4" },
    strings_low = { "C3" },
    ["drum-kit"] = { "C2" },
    strin_01 = { "C5" },
  },
  opts = {
    order = { "Strings_High", "strings_low", "drum-kit", "strin_01" },
    instruments = {
      Strings_High = require("instruments.keys"),
      strings_low = require("instruments.keys"),
      ["drum-kit"] = require("instruments.keys"),
      strin_01 = require("instruments.keys"),
    },
  },
}"#;
        let song = song_text(pattern).unwrap();
        assert!(
            song.contains(
                "  chains = {\n    strings_ = { \"strings_\" },\n    \
                 strin_02 = { \"strin_02\" },\n    drum_kit = { \"drum_kit\" },\n    \
                 strin_01 = { \"strin_01\" },\n  },\n  rows = {\n    \
                 { \"strings_\", \"strin_02\", \"drum_kit\", \"strin_01\", loop_back = true },\n"
            ),
            "{song}"
        );
        assert!(
            song.contains("    strin_02 = {\n      steps_per_beat"),
            "{song}"
        );
    }

    /// A looping pattern file on the band example's instruments whose
    /// tracks differ in length, so each wraps on its own: ties across the
    /// wrap, step volumes and step commands, `TPO` among them.
    const QUARTET: &str = r#"return {
  tracks = {
    bass = {
      "A2", "-", "A2", { note = "&", volume = 0.5 },
      "G2", "-", { note = "F2", cmd = "PSL04" }, "&",
    },
    lead = {
      "&", { note = "E5", volume = 0.5, cmd = "ARP37" }, { note = "&", cmd = "TPO8C" }, { note = "C5", cmd = "RET03" },
      { note = "A4", volume = 0.8 },
    },
    kick = { "C2", { note = "-", cmd = "TPO64" }, { note = "C2", cmd = "DEL02" } },
    hat = {
      "-", "C6", { note = "C6", volume = 0.4 }, "-",
      "C6", { note = "C6", cmd = "HOP02" }, "C6",
    },
  },
  opts = {
    bpm = 112,
    steps_per_beat = 4,
    loop = true,
    order = { "bass", "lead", "kick", "hat" },
    instruments = {
      bass = require("instruments.bass"),
      lead = require("instruments.lead"),
      kick = require("instruments.kick"),
      hat = require("instruments.hat"),
    },
  },
}
"#;

    /// `frames` stereo frames of the pattern file `pattern` and of the
    /// song migrate makes of it, on the band example's instruments, each
    /// played from the start on a mixer of its own: the pattern as the
    /// pattern engine played it (its tracks in column order on the
    /// instruments they link), the song as the game's own `song.compile`
    /// compiles it.
    fn pattern_and_song(pattern: &str, frames: usize) -> (Vec<f32>, Vec<f32>) {
        use crate::audio_engine::{AudioEngine, Bus, Event, InstrumentOpts};
        use crate::game::{EngineLink, Game};
        let _guard = crate::audio_engine::lock_engine_for_test();
        let mut bundle = crate::bundle::Bundle::new();
        bundle.insert("main.lua", Vec::new());
        bundle.insert("songs/tune.lua", song_text(pattern).unwrap().into_bytes());
        // Dry: the band sends some instruments to the reverb and the delay,
        // whose tails would ring past a one-shot pattern's end.
        for name in ["bass", "lead", "kick", "hat"] {
            let path = format!("instruments/{name}.lua");
            let text = std::fs::read_to_string(format!("examples/band/{path}")).unwrap();
            let dry: String = text
                .lines()
                .filter(|l| {
                    !l.trim_start().starts_with("reverb =")
                        && !l.trim_start().starts_with("delay_send =")
                })
                .map(|l| format!("{l}\n"))
                .collect();
            bundle.insert(&path, dry.into_bytes());
        }
        let vfs: std::rc::Rc<dyn crate::vfs::VirtualFs> =
            std::rc::Rc::new(crate::vfs::BundleBacked::new(bundle));
        let mut game = Game::build(&vfs, false, crate::config::declared_lua_vm(&vfs), |_| {
            Ok(EngineLink::headless(crate::game_id::GameId::resolve(
                Some("com.nekomata.test"),
                None,
                None,
            )))
        })
        .unwrap();
        assert_eq!(game.last_error(), None, "the main script runs");
        let lua = &game.frame().lua;
        let s: u64 = lua
            .load("return song.compile(require('songs.tune'))")
            .eval()
            .unwrap();
        let compiled_song =
            crate::song_registry::compiled(crate::song::SongHandle::new(s)).unwrap();
        crate::song_registry::stop_all();
        let file = pattern_file::load(pattern).unwrap();
        let tracks = file
            .tracks
            .iter()
            .map(|t| {
                let table: mlua::Table = lua
                    .load(format!("return require('instruments.{}')", t.patch))
                    .eval()
                    .unwrap();
                crate::pattern::Track {
                    name: t.name.clone(),
                    steps: t.engine_steps(),
                    patch: InstrumentOpts::from_lua_table(&table).unwrap(),
                    instrument_changes: Vec::new(),
                }
            })
            .collect();
        let compiled_pattern = crate::pattern::Pattern {
            tracks,
            bpm: file.bpm,
            steps_per_beat: file.steps_per_beat,
            looping: file.looping,
            bus: Bus::Music,
        };

        let from_pattern =
            AudioEngine::new_for_test().render_pattern_for_test(&compiled_pattern, frames);
        // The test leaks what it hands the mixer: the registry frees it.
        let e = AudioEngine::new_for_test();
        let song = Box::into_raw(Box::new(compiled_song));
        let player = Box::new(crate::song_player::SongPlayer::new(1, unsafe { &*song }));
        e.post(Event::SongStart {
            slot: 0,
            player: Box::into_raw(player),
            song,
        });
        (from_pattern, e.render_for_test(frames))
    }

    /// Where two renders first differ, if they do.
    fn first_difference(a: &[f32], b: &[f32]) -> Option<usize> {
        a.iter()
            .zip(b)
            .position(|(x, y)| x.to_bits() != y.to_bits())
    }

    #[test]
    fn a_migrated_looping_pattern_plays_sample_for_sample_as_the_pattern_did() {
        // Four seconds: every track wraps several times.
        let (pattern, song) = pattern_and_song(QUARTET, 4 * SAMPLE_RATE as usize);
        assert!(pattern.iter().any(|s| s.abs() > 0.01), "the pattern sounds");
        assert_eq!(pattern.len(), song.len());
        assert_eq!(first_difference(&pattern, &song), None);
    }

    #[test]
    fn a_migrated_one_shot_pattern_plays_sample_for_sample_as_the_pattern_did() {
        // The hat's `HOP` skips a step forward, where QUARTET's loops it
        // for ever, which no one-shot song plays.
        let one_shot = QUARTET.replace("loop = true", "loop = false").replace(
            r#"{ note = "C6", volume = 0.4 }, "-","#,
            r#"{ note = "C6", volume = 0.4, cmd = "HOP04" }, "-","#,
        );
        let one_shot = one_shot.replace(r#"{ note = "C6", cmd = "HOP02" }"#, r#""C6""#);
        // Past the longest track's end, and the release after it.
        let (pattern, song) = pattern_and_song(&one_shot, 3 * SAMPLE_RATE as usize);
        assert!(pattern.iter().any(|s| s.abs() > 0.01), "the pattern sounds");
        let tail = &pattern[pattern.len() - 1000..];
        assert!(tail.iter().all(|s| *s == 0.0), "and ends");
        assert_eq!(first_difference(&pattern, &song), None);
    }

    #[test]
    fn migrating_writes_a_song_for_each_pattern_file_once_and_keeps_the_pattern() {
        let main = "-- pattern.play(Song) once played it\n\
                    local p = require(\"patterns.duet\")\n\
                    Song = pattern.compile(p.tracks, p.opts)\n\
                    function _update()\n  if not Song then pattern.play(Song) end\nend\n\
                    local s = \"pattern.stop\"\nlocal opts = { pattern = 1 }\nlocal x = opts.pattern.y\n";
        let dir = project(&[
            ("patterns/duet.lua", DUET),
            ("patterns/odd.lua", "return { tracks = 3 }\n"),
            ("instruments/keys.lua", "return { model = synth.VA }\n"),
            ("main.lua", main),
            ("scenes/title.lua", "song.play(Title)\n"),
            (
                "meta/nekomata.lua",
                "pattern = {}\nfunction pattern.play(p) end\n",
            ),
        ]);
        let report = migrate_project(dir.path()).unwrap();
        assert_eq!(report.songs, ["duet"]);
        let [(path, why)] = &report.song_problems[..] else {
            panic!("one problem: {:?}", report.song_problems);
        };
        assert_eq!(path, &PathBuf::from("patterns/odd.lua"));
        assert!(why.contains("tracks"), "{why}");
        assert_eq!(read(&dir, "songs/duet.lua"), Some(song_text(DUET).unwrap()));
        assert_eq!(read(&dir, "songs/odd.lua"), None);
        assert_eq!(
            read(&dir, "patterns/duet.lua").as_deref(),
            Some(DUET),
            "kept"
        );
        assert_eq!(
            report.pattern_callers,
            [(PathBuf::from("main.lua"), vec![3, 5])],
            "game code still calling `pattern.*`, by line"
        );

        let again = migrate_project(dir.path()).unwrap();
        assert!(again.songs.is_empty(), "a song once written stays");
        assert_eq!(read(&dir, "songs/duet.lua"), Some(song_text(DUET).unwrap()));
        assert_eq!(again.pattern_callers, report.pattern_callers);
    }

    #[test]
    fn pattern_calls_inside_long_strings_and_long_comments_are_not_listed() {
        let text = "local help = [[\n  pattern.play(Song)\n]]\n\
                    --[==[\n  pattern.stop(Song)\n]] still a comment\n]==]\n\
                    local s = [=[ pattern.x ]=] pattern.play(Song)\n\
                    local t = { pattern = 1 } local u = t.pattern.v\n\
                    pattern.stop(Song)\n";
        assert_eq!(pattern_call_lines(text), [8, 10]);
    }

    #[test]
    fn a_pattern_whose_hops_never_come_back_to_its_start_is_left_with_the_reason() {
        let text = r#"return {
  tracks = { lead = { "C4", { note = "D4", cmd = "HOP01" } } },
  opts = { loop = true, instruments = { lead = require("instruments.keys") } },
}"#;
        let why = song_text(text).unwrap_err();
        assert!(why.contains("track `lead`"), "{why}");
        // A one-shot it keeps playing for ever.
        let why = song_text(&text.replace("loop = true", "loop = false")).unwrap_err();
        assert!(
            why.contains("track `lead`") && why.contains("for ever"),
            "{why}"
        );
    }

    #[test]
    fn a_one_shot_tracks_hops_are_written_out_and_dropped() {
        let text = r#"return {
  tracks = {
    lead = { { note = "C4", cmd = "HOP02" }, "D4", { note = "E4", cmd = "HOPFF" }, "F4" },
  },
  opts = { loop = false, instruments = { lead = require("instruments.keys") } },
}"#;
        let song = song_text(text).unwrap();
        // C4 skips to E4, whose `HOPFF` went past the end: nowhere.
        assert!(song.contains(r#""C4", "E4", "F4""#), "{song}");
        assert!(!song.contains("HOP"), "{song}");
    }

    #[test]
    fn song_files_whose_phrases_hop_are_listed_and_left_as_they_are() {
        let hopping = r#"return {
  bpm = 120,
  instruments = { keys = require("instruments.keys") },
  phrases = {
    a = { steps_per_beat = 4, instrument = "keys", steps = { "C4", { note = "-", cmd2 = "HOP00" } } },
    b = { steps_per_beat = 4, instrument = "keys", steps = { "C4" } },
  },
  chains = { ab = { "a", "b" } },
  rows = { { "ab" } },
}
"#;
        let plain = hopping.replace(r#"cmd2 = "HOP00""#, r#"cmd = "DEL01""#);
        let dir = project(&[("songs/hops.lua", hopping), ("songs/plain.lua", &plain)]);
        let report = migrate_project(dir.path()).unwrap();
        assert_eq!(
            report.hop_songs,
            [(PathBuf::from("songs/hops.lua"), vec!["a".to_string()])]
        );
        assert_eq!(read(&dir, "songs/hops.lua").as_deref(), Some(hopping));
    }

    #[test]
    fn a_patch_file_whose_instrument_file_exists_is_left_alone() {
        let bass = old_patch(BAND[0].1);
        let dir = project(&[
            ("patches/bass.lua", &bass),
            ("instruments/bass.lua", LISTED),
        ]);
        let report = migrate_project(dir.path()).unwrap();
        assert_eq!(report.skipped[0].0, "bass");
        assert_eq!(read(&dir, "instruments/bass.lua").as_deref(), Some(LISTED));
    }

    /// A two-row song file as the song editor writes it, with `loop`
    /// written after its tempo (`""` writes none). Each row's chains play
    /// one beat (four steps at four a beat) unless `long` gives row 2's
    /// second chain two.
    fn looping_song(looping: &str, long: bool) -> String {
        let second = if long {
            "\"C3\", \"-\", \"-\", \"-\",\n        \"-\", \"-\", \"-\", \"-\""
        } else {
            "\"C3\", \"-\", \"-\", \"-\""
        };
        let loop_line = if looping.is_empty() {
            String::new()
        } else {
            format!("  loop = {looping},\n")
        };
        format!(
            "\
-- Song file written by the nekomata song editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {{
  bpm = 120,
{loop_line}  instruments = {{
    keys = require(\"instruments.keys\"),
  }},
  phrases = {{
    a = {{
      steps_per_beat = 4,
      instrument = \"keys\",
      steps = {{
        \"C4\", \"-\", \"E4\", \"-\",
      }},
    }},
    b = {{
      steps_per_beat = 4,
      instrument = \"keys\",
      steps = {{
        {second},
      }},
    }},
  }},
  chains = {{
    a = {{ \"a\" }},
    b = {{ \"b\" }},
  }},
  rows = {{
    {{ \"a\", \"a\" }},
    {{ \"a\", \"b\" }},
  }},
}}
"
        )
    }

    #[test]
    fn a_songs_loop_becomes_a_loop_back_on_its_last_row_once() {
        let dir = project(&[
            ("songs/on.lua", &looping_song("true", false)),
            ("songs/off.lua", &looping_song("false", false)),
            ("songs/new.lua", &looping_song("", false)),
        ]);
        let report = migrate_project(dir.path()).unwrap();
        assert_eq!(
            report.looped_songs,
            [
                PathBuf::from("songs/off.lua"),
                PathBuf::from("songs/on.lua")
            ]
        );
        let on = looping_song("", false).replace(
            "    { \"a\", \"b\" },\n",
            "    { \"a\", \"b\", loop_back = true },\n",
        );
        assert_eq!(read(&dir, "songs/on.lua"), Some(on.clone()));
        assert_eq!(read(&dir, "songs/off.lua"), Some(looping_song("", false)));
        assert_eq!(read(&dir, "songs/new.lua"), Some(looping_song("", false)));
        assert!(super::super::song_doc::load(&on).is_ok());

        let again = migrate_project(dir.path()).unwrap();
        assert!(again.looped_songs.is_empty(), "nothing left to migrate");
        assert_eq!(read(&dir, "songs/on.lua"), Some(on));
        assert_eq!(read(&dir, "songs/new.lua"), Some(looping_song("", false)));
    }

    #[test]
    fn a_song_with_no_loop_and_no_loop_back_is_named_as_now_stopping_and_kept() {
        let looping = looping_song("", false).replace(
            "    { \"a\", \"b\" },\n",
            "    { \"a\", \"b\", loop_back = true },\n",
        );
        let dir = project(&[
            ("songs/new.lua", &looping_song("", false)),
            ("songs/looping.lua", &looping),
        ]);
        for _ in 0..2 {
            let report = migrate_project(dir.path()).unwrap();
            assert_eq!(report.stopping_songs, [PathBuf::from("songs/new.lua")]);
            assert_eq!(read(&dir, "songs/new.lua"), Some(looping_song("", false)));
            assert_eq!(read(&dir, "songs/looping.lua"), Some(looping.clone()));
        }
    }

    #[test]
    fn a_song_that_does_not_compile_is_reported_unchecked() {
        let broken = looping_song("", false).replace("{ \"a\", \"b\" }", "{ \"a\", \"nope\" }");
        let dir = project(&[("songs/broken.lua", &broken)]);
        let report = migrate_project(dir.path()).unwrap();
        assert_eq!(report.unchecked_songs.len(), 1, "{report:?}");
        let (path, why) = &report.unchecked_songs[0];
        assert_eq!(path, &PathBuf::from("songs/broken.lua"));
        assert!(why.contains("nope"), "{why}");
        assert_eq!(read(&dir, "songs/broken.lua"), Some(broken));
    }

    #[test]
    fn a_loop_over_rows_that_play_nothing_is_dropped() {
        let empty = "return {\n  bpm = 120,\n  loop = true,\n  rows = { {} },\n}\n";
        let dir = project(&[("songs/empty.lua", empty)]);
        migrate_project(dir.path()).unwrap();
        let text = read(&dir, "songs/empty.lua").unwrap();
        assert!(!text.contains("loop"), "{text}");
        assert!(super::super::song_doc::load(&text).is_ok(), "{text}");
    }

    #[test]
    fn rows_whose_chains_differ_in_length_are_reported_every_run_and_keep_their_notes() {
        let dir = project(&[
            ("songs/uneven.lua", &looping_song("true", true)),
            ("songs/no_loop.lua", &looping_song("", true)),
            ("songs/even.lua", &looping_song("false", false)),
        ]);
        // Row 1 (from 0): track 1 plays one beat under track 2's two.
        let uneven = || {
            vec![UnevenRow {
                row: 1,
                tracks: vec![1],
            }]
        };
        let expected = [
            (PathBuf::from("songs/no_loop.lua"), uneven()),
            (PathBuf::from("songs/uneven.lua"), uneven()),
        ];
        let report = migrate_project(dir.path()).unwrap();
        assert_eq!(report.uneven_rows, expected);
        let text = read(&dir, "songs/uneven.lua").unwrap();
        let notes = |text: &str| {
            let song = super::super::song_doc::read(text).unwrap();
            (song.phrases, song.chains, song.rows)
        };
        assert_eq!(notes(&text), notes(&looping_song("", true)));
        assert_eq!(
            migrate_project(dir.path()).unwrap().uneven_rows,
            expected,
            "reported again"
        );
        assert_eq!(
            read(&dir, "songs/uneven.lua"),
            Some(text),
            "and left as it is"
        );
        assert_eq!(
            read(&dir, "songs/no_loop.lua"),
            Some(looping_song("", true))
        );
    }

    #[test]
    fn migrating_lists_each_instrument_files_modulators_once() {
        let vibrato = "{ lfo = synth.LFO_SINE, dest = synth.PITCH, amount = 0.3 }";
        let full = format!(
            "return {{ model = synth.VA, mods = {{ {} }} }}\n",
            [vibrato; 4].join(", ")
        );
        let code = "local t = {}\nt.model = synth.VA\nreturn t\n";
        let dir = project(&[
            (
                "instruments/blip.lua",
                "return { model = synth.VA, decay = 90 }\n",
            ),
            (
                "instruments/drums/duo.lua",
                "return { parts = { { model = synth.SNARE }, { model = synth.VA, slide = 5 } } }\n",
            ),
            ("instruments/full.lua", &full),
            ("instruments/listed.lua", LISTED),
            ("instruments/code.lua", code),
        ]);
        let report = migrate_project(dir.path()).unwrap();
        assert_eq!(
            report.listed,
            [
                PathBuf::from("instruments/blip.lua"),
                PathBuf::from("instruments/drums/duo.lua")
            ]
        );
        let blip = read(&dir, "instruments/blip.lua").unwrap();
        assert!(blip.contains("dest = synth.LEVEL"), "{blip}");
        assert!(!blip.contains("\n  decay"), "{blip}");
        let duo = read(&dir, "instruments/drums/duo.lua").unwrap();
        assert_eq!(duo.matches("mods = {").count(), 2, "{duo}");
        // No room for a level envelope: left alone, and named.
        assert_eq!(read(&dir, "instruments/full.lua").unwrap(), full);
        let [(path, why)] = &report.list_problems[..] else {
            panic!("one file left: {:?}", report.list_problems);
        };
        assert_eq!(path, Path::new("instruments/full.lua"));
        assert!(why.contains("level envelope"), "{why}");
        assert_eq!(read(&dir, "instruments/listed.lua").unwrap(), LISTED);
        // Not plain data: left alone, with the reason.
        assert_eq!(read(&dir, "instruments/code.lua").unwrap(), code);
        assert_eq!(report.unread_instruments.len(), 1, "{report:?}");
        assert_eq!(
            report.unread_instruments[0].0,
            Path::new("instruments/code.lua")
        );

        let again = migrate_project(dir.path()).unwrap();
        assert_eq!(again.listed, Vec::<PathBuf>::new());
        assert_eq!(read(&dir, "instruments/blip.lua").unwrap(), blip);
        assert_eq!(read(&dir, "instruments/drums/duo.lua").unwrap(), duo);
        assert_eq!(again.list_problems, report.list_problems);
    }

    #[test]
    fn a_pattern_s_slides_are_timed_before_their_instrument_loses_its_short_form() {
        // A flat instrument's own decay times its step slide: 500 ms is 24
        // ticks at 120 bpm and 4 steps a beat.
        let dir = project(&[
            (
                "instruments/lead.lua",
                "return { model = synth.VA, decay = 500 }\n",
            ),
            (
                "patterns/tune.lua",
                "return { tracks = { lead = { \"C4\", { note = \"E4\", slide = true } } }, \
                 opts = { bpm = 120, steps_per_beat = 4, instruments = { lead = \
                 require(\"instruments.lead\") } } }\n",
            ),
        ]);
        let report = migrate_project(dir.path()).unwrap();
        let tune = read(&dir, "patterns/tune.lua").unwrap();
        assert!(tune.contains("PSL18"), "{tune}");
        assert_eq!(report.listed, [PathBuf::from("instruments/lead.lua")]);
    }

    #[test]
    fn a_sample_instrument_migrate_writes_already_lists_its_modulators() {
        let mut doc = instrument_doc::load(&sfx::instrument_text("jump")).unwrap();
        assert_eq!(doc.list_modulators(), Ok(false));
        let mut plain =
            instrument_doc::load("return { sample = \"jump\", freq = 261.63 }").unwrap();
        plain.list_modulators().unwrap();
        assert_eq!(doc, plain, "the sample as recorded");
    }
}
