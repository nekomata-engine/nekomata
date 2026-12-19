//! A pattern file (`patterns/<name>.lua`), as `nekomata migrate` reads it
//! to write the song that replaces it (ADR 0028), and rewrites it when the
//! step slide retires (ADR 0025). [`load`] turns file text into a
//! [`Pattern`] (or the reason it can't be read) and [`save`] turns it back
//! into file text, as the pattern editor wrote it.

use crate::tools::instrument_doc::format_number;
use crate::tools::restricted_loader::{self, Data};
use crate::tools::step_doc::{
    Step, TOKENS_PER_LINE, Tokens, file_token, from_engine, key, kind, lua_string, number,
    read_tokens, token,
};

/// The first lines of every file the pattern editor wrote.
const HEADER: &str = "\
-- Pattern file written by the nekomata pattern editor.
-- Hand edits that aren't plain data are lost when the editor saves.
";

/// What `pattern.compile` took for the options a file leaves out.
pub(crate) const DEFAULT_BPM: f32 = 120.0;
pub(crate) const DEFAULT_STEPS_PER_BEAT: f32 = 4.0;

/// The most tracks a pattern held: as many as a song has, so every pattern
/// migrates to one.
const MAX_TRACKS: usize = crate::song::MAX_TRACKS;

/// One track: a column of the grid.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Track {
    /// The track's key in `tracks` and `opts.instruments`.
    pub name: String,
    /// The linked patch, by name (`require("instruments.<patch>")`).
    pub patch: String,
    pub steps: Vec<Step>,
}

impl Track {
    /// The steps as the engine's pattern player plays them.
    #[cfg(test)]
    pub(crate) fn engine_steps(&self) -> Vec<crate::pattern::Step> {
        use crate::pattern::{Step as E, StepParams};
        self.steps
            .iter()
            .map(|step| match *step {
                Step::Note { midi, volume, cmds } => E::Pitch(
                    crate::pattern::midi_to_freq(midi),
                    StepParams { volume, cmds },
                ),
                Step::Rest { cmds } => E::Rest { cmds },
                Step::Tie { volume, cmds } => E::Tie { volume, cmds },
            })
            .collect()
    }
}

/// A pattern file's contents. Tracks are in column order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pattern {
    pub tracks: Vec<Track>,
    pub bpm: f32,
    pub steps_per_beat: f32,
    pub looping: bool,
    /// How the file writes its tracks.
    pub form: Form,
}

/// How a pattern file writes its tracks. `pattern.compile` refuses a
/// pattern that mixes the two, so one form holds for every track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// `"C4, -, E4, &"`: no step volumes.
    StepStrings,
    /// `{ { note = "C4", volume = 0.8 }, "-", "E4", "&" }`.
    Tokens,
}

/// Reads a pattern file's text into a pattern, or the reason it opens
/// read-only.
pub(crate) fn load(text: &str) -> Result<Pattern, String> {
    load_data(restricted_loader::read(text)?)
}

/// Reads a pattern file's data (what [`restricted_loader::read`] makes of
/// its text) into a pattern, or the reason it opens read-only.
pub(crate) fn load_data(data: Data) -> Result<Pattern, String> {
    let Data::Table(entries) = data else {
        return Err("it doesn't return a table".into());
    };
    let mut tracks = None;
    let mut opts = None;
    for (key, value) in entries {
        let Data::Str(key) = key else {
            return Err(reason(format!(
                "it has a {} key; a pattern file has only `tracks` and `opts`",
                kind(&key)
            )));
        };
        match key.as_str() {
            "tracks" => tracks = Some(read_tracks(value)?),
            "opts" => opts = Some(value),
            _ => {
                return Err(reason(format!(
                    "`{key}` isn't part of a pattern file; it has only `tracks` and `opts`"
                )));
            }
        }
    }
    let (tracks, form) = tracks.ok_or_else(|| reason("it has no `tracks`"))?;
    let opts = opts.ok_or_else(|| reason("it has no `opts`"))?;
    let Data::Table(opts) = opts else {
        return Err(reason(format!("`opts` is a {}, not a table", kind(&opts))));
    };
    let mut pattern = Pattern {
        tracks: Vec::new(),
        bpm: DEFAULT_BPM,
        steps_per_beat: DEFAULT_STEPS_PER_BEAT,
        looping: true,
        form,
    };
    let mut links = None;
    let mut order = None;
    for (key, value) in opts {
        let Data::Str(key) = key else {
            return Err(reason(format!(
                "`opts` has a {} key; options are named",
                kind(&key)
            )));
        };
        match key.as_str() {
            "bpm" => pattern.bpm = positive("opts.bpm", &value)?,
            "steps_per_beat" => pattern.steps_per_beat = positive("opts.steps_per_beat", &value)?,
            "loop" => {
                let Data::Bool(looping) = value else {
                    return Err(reason(format!(
                        "`opts.loop` is a {}, not a boolean",
                        kind(&value)
                    )));
                };
                pattern.looping = looping;
            }
            "instruments" => links = Some(read_links(value)?),
            "order" => order = Some(read_order(value)?),
            _ => return Err(reason(format!("`opts.{key}` isn't a pattern option"))),
        }
    }
    if tracks.is_empty() {
        return Ok(pattern);
    }
    let links = links.ok_or_else(|| reason("it has no `opts.instruments`"))?;
    if let Some((track, _)) = links
        .iter()
        .find(|(track, _)| !tracks.iter().any(|(name, _)| name == track))
    {
        return Err(reason(format!(
            "`opts.instruments.{track}` links an instrument for a track the pattern doesn't have"
        )));
    }
    let mut tracks = tracks;
    if let Some(order) = order {
        let names: Vec<&str> = tracks.iter().map(|(name, _)| name.as_str()).collect();
        if let Some(problem) = order_problem(&names, &order) {
            return Err(reason(problem));
        }
        tracks.sort_by_key(|(name, _)| order.iter().position(|n| n == name));
    }
    for (name, steps) in tracks {
        let Some((_, patch)) = links.iter().find(|(track, _)| *track == name) else {
            return Err(reason(format!(
                "track `{name}` has no instrument in `opts.instruments`"
            )));
        };
        pattern.tracks.push(Track {
            patch: patch.clone(),
            name,
            steps,
        });
    }
    Ok(pattern)
}

fn reason(text: impl Into<String>) -> String {
    text.into()
}

/// The positive number at `opts.<name>`, as `pattern.compile` requires.
fn positive(name: &str, value: &Data) -> Result<f32, String> {
    let v = number(value)
        .ok_or_else(|| reason(format!("`{name}` is a {}, not a number", kind(value))))?;
    if v <= 0.0 {
        return Err(reason(format!("`{name}` must be positive")));
    }
    Ok(v)
}

/// `opts.instruments`: each track's patch name, in file order.
fn read_links(value: Data) -> Result<Vec<(String, String)>, String> {
    let Data::Table(entries) = value else {
        return Err(reason(format!(
            "`opts.instruments` is a {}, not a table",
            kind(&value)
        )));
    };
    entries
        .into_iter()
        .map(|(key, value)| match (key, value) {
            (Data::Str(track), Data::InstrumentLink(patch)) => Ok((track, patch)),
            (Data::Str(track), _) => Err(reason(format!(
                "`opts.instruments.{track}` isn't require(\"instruments.<name>\")"
            ))),
            _ => Err(reason("instrument names must be strings")),
        })
        .collect()
}

/// `opts.order`: the track names in column order.
fn read_order(value: Data) -> Result<Vec<String>, String> {
    let not_names = || reason(ORDER_NOT_NAMES);
    let Data::Table(entries) = value else {
        return Err(not_names());
    };
    entries
        .into_iter()
        .enumerate()
        .map(|(i, (key, value))| match (key, value) {
            (Data::Int(n), Data::Str(name)) if n == i as i64 + 1 => Ok(name),
            _ => Err(not_names()),
        })
        .collect()
}

/// A track name and its steps.
type NamedSteps = (String, Vec<Step>);

/// The tracks in file order, each with its steps, and the form they're
/// written in.
fn read_tracks(value: Data) -> Result<(Vec<NamedSteps>, Form), String> {
    let Data::Table(entries) = value else {
        return Err(reason(format!(
            "`tracks` is a {}, not a table",
            kind(&value)
        )));
    };
    let mut tracks = Vec::new();
    let mut forms = Vec::new();
    for (key, value) in entries {
        let Data::Str(name) = key else {
            return Err(reason("track names must be strings"));
        };
        let steps = match value {
            Data::Str(steps) => {
                forms.push(Form::StepStrings);
                crate::pattern::parse_step_string(&steps)
                    .map_err(|e| reason(format!("track `{name}`: {e}")))?
                    .into_iter()
                    .map(from_engine)
                    .collect()
            }
            Data::Table(tokens) => {
                forms.push(Form::Tokens);
                read_tokens(&format!("track `{name}`"), tokens, Tokens::Pattern)?
                    .into_iter()
                    .map(|(step, _)| step)
                    .collect()
            }
            other => {
                return Err(reason(format!(
                    "track `{name}` is a {}, not a step string or token array",
                    kind(&other)
                )));
            }
        };
        tracks.push((name, steps));
    }
    if forms.contains(&Form::StepStrings) && forms.contains(&Form::Tokens) {
        return Err(reason(
            "it mixes step strings and token arrays, which pattern.compile refuses",
        ));
    }
    if tracks.len() > MAX_TRACKS {
        return Err(reason(format!(
            "it has {} tracks; the editor shows up to {MAX_TRACKS}",
            tracks.len()
        )));
    }
    let form = forms.first().copied().unwrap_or(Form::Tokens);
    Ok((tracks, form))
}

/// The error for an `opts.order` that isn't a list of strings.
pub(crate) const ORDER_NOT_NAMES: &str = "`opts.order` must list track names";

/// What's wrong with `order` (`opts.order`) as the column order of
/// `tracks`: it must name every track exactly once.
pub(crate) fn order_problem(tracks: &[&str], order: &[String]) -> Option<String> {
    for (i, name) in order.iter().enumerate() {
        if order[..i].contains(name) {
            return Some(format!("`opts.order` names track '{name}' twice"));
        }
        if !tracks.contains(&name.as_str()) {
            return Some(format!("`opts.order` names '{name}', which isn't a track"));
        }
    }
    let left_out = tracks
        .iter()
        .find(|t| !order.iter().any(|name| name == *t))?;
    Some(format!("`opts.order` leaves out track '{left_out}'"))
}

/// The file text for a pattern.
pub(crate) fn save(pattern: &Pattern) -> String {
    let mut out = String::from(HEADER);
    out.push_str("return {\n  tracks = {\n");
    for track in &pattern.tracks {
        match pattern.form {
            Form::StepStrings => {
                let steps: Vec<String> = track.steps.iter().map(|s| token(*s)).collect();
                out.push_str(&format!(
                    "    {} = \"{}\",\n",
                    key(&track.name),
                    steps.join(", ")
                ));
            }
            Form::Tokens => {
                out.push_str(&format!("    {} = {{\n", key(&track.name)));
                for line in track.steps.chunks(TOKENS_PER_LINE) {
                    let entries: Vec<String> = line.iter().map(|s| file_token(*s)).collect();
                    out.push_str(&format!("      {},\n", entries.join(", ")));
                }
                out.push_str("    },\n");
            }
        }
    }
    out.push_str("  },\n  opts = {\n");
    out.push_str(&format!("    bpm = {},\n", format_number(pattern.bpm)));
    out.push_str(&format!(
        "    steps_per_beat = {},\n",
        format_number(pattern.steps_per_beat)
    ));
    out.push_str(&format!("    loop = {},\n", pattern.looping));
    let order: Vec<String> = pattern.tracks.iter().map(|t| lua_string(&t.name)).collect();
    out.push_str(&format!("    order = {{ {} }},\n", order.join(", ")));
    out.push_str("    instruments = {\n");
    for track in &pattern.tracks {
        out.push_str(&format!(
            "      {} = require(\"instruments.{}\"),\n",
            key(&track.name),
            track.patch
        ));
    }
    out.push_str("    },\n  },\n}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pattern of step strings, as the editor writes it.
    const STRINGS_FILE: &str = r#"-- Pattern file written by the nekomata pattern editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  tracks = {
    lead = "C4, -, E4, &, G#4, -, -, -",
    bass = "C2, &, -, C2",
  },
  opts = {
    bpm = 132,
    steps_per_beat = 4,
    loop = true,
    order = { "lead", "bass" },
    instruments = {
      lead = require("instruments.lead"),
      bass = require("instruments.bass"),
    },
  },
}
"#;

    #[test]
    fn an_unchanged_step_string_file_saves_to_identical_text() {
        let pattern = load(STRINGS_FILE).unwrap();
        assert_eq!(save(&pattern), STRINGS_FILE);
    }

    /// A pattern of token arrays, as the editor writes it: notes with and
    /// without a step volume, four steps a line.
    const TOKENS_FILE: &str = r#"-- Pattern file written by the nekomata pattern editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  tracks = {
    drums = {
      { note = "C3", volume = 0.8 }, "-", "C3", "&",
      { note = "D#3", volume = 0.25 }, "-",
    },
    bass = {
      "A1", "-", "-", "-",
    },
  },
  opts = {
    bpm = 90.5,
    steps_per_beat = 2,
    loop = false,
    order = { "drums", "bass" },
    instruments = {
      drums = require("instruments.kit"),
      bass = require("instruments.kit"),
    },
  },
}
"#;

    #[test]
    fn an_unchanged_token_file_saves_to_identical_text() {
        let pattern = load(TOKENS_FILE).unwrap();
        assert_eq!(save(&pattern), TOKENS_FILE);
    }

    #[test]
    fn a_note_without_a_step_volume_loads_without_one() {
        let pattern = load(TOKENS_FILE).unwrap();
        let drums = &pattern.tracks[0].steps;
        assert_eq!(
            drums[..3],
            [
                Step::Note {
                    midi: 48,
                    volume: Some(0.8),
                    cmds: crate::step_command::StepCommands::NONE
                },
                Step::REST,
                Step::Note {
                    midi: 48,
                    volume: None,
                    cmds: crate::step_command::StepCommands::NONE
                },
            ]
        );
    }

    #[test]
    fn track_order_survives_a_load_and_save() {
        let names =
            |p: &Pattern| -> Vec<String> { p.tracks.iter().map(|t| t.name.clone()).collect() };
        let pattern = load(STRINGS_FILE).unwrap();
        assert_eq!(names(&pattern), ["lead", "bass"]);
        assert_eq!(names(&load(&save(&pattern)).unwrap()), ["lead", "bass"]);
    }

    #[test]
    fn opts_order_gives_the_column_order_over_the_tracks_table() {
        let names =
            |p: &Pattern| -> Vec<String> { p.tracks.iter().map(|t| t.name.clone()).collect() };
        let text = STRINGS_FILE.replace(
            r#"order = { "lead", "bass" }"#,
            r#"order = { "bass", "lead" }"#,
        );
        assert_eq!(names(&load(&text).unwrap()), ["bass", "lead"]);
        // A file from before `order` keeps the tracks table's order.
        let text = STRINGS_FILE.replace("    order = { \"lead\", \"bass\" },\n", "");
        assert_eq!(names(&load(&text).unwrap()), ["lead", "bass"]);
    }

    #[test]
    fn an_order_that_does_not_name_every_track_once_loads_read_only() {
        let order = |list: &str| reason(&STRINGS_FILE.replace(r#"{ "lead", "bass" }"#, list));
        assert_eq!(
            order(r#"{ "lead" }"#),
            "`opts.order` leaves out track 'bass'"
        );
        assert_eq!(
            order(r#"{ "lead", "bass", "lead" }"#),
            "`opts.order` names track 'lead' twice"
        );
        assert_eq!(
            order(r#"{ "lead", "bass", "hat" }"#),
            "`opts.order` names 'hat', which isn't a track"
        );
        assert_eq!(
            order(r#"{ "lead", 2 }"#),
            "`opts.order` must list track names"
        );
        assert_eq!(order(r#""lead""#), "`opts.order` must list track names");
    }

    #[test]
    fn a_positional_note_loads_and_saves_as_a_named_note() {
        let text = TOKENS_FILE.replace(
            r#"{ note = "C3", volume = 0.8 }"#,
            r#"{ "C3", volume = 0.8 }"#,
        );
        assert_eq!(save(&load(&text).unwrap()), TOKENS_FILE);
    }

    fn reason(text: &str) -> String {
        load(text).unwrap_err()
    }

    /// A pattern file around the `tracks` and `opts` fields.
    fn file(tracks: &str, opts: &str) -> String {
        format!("return {{ tracks = {{ {tracks} }}, opts = {{ {opts} }} }}")
    }

    const LINK: &str = r#"instruments = { a = require("instruments.a") }"#;

    #[test]
    fn files_that_are_not_plain_pattern_data_load_read_only_with_a_reason() {
        assert_eq!(
            reason(r#"local n = "C4" return { tracks = { a = n } }"#),
            "`local` on line 1 isn't plain data"
        );
        assert_eq!(reason("return 1"), "it doesn't return a table");
        assert_eq!(
            reason("return { tracks = {}, opts = {}, song = 1 }"),
            "`song` isn't part of a pattern file; it has only `tracks` and `opts`"
        );
        assert_eq!(
            reason("return { 1 }"),
            "it has a number key; a pattern file has only `tracks` and `opts`"
        );
        assert_eq!(reason("return { opts = {} }"), "it has no `tracks`");
        assert_eq!(reason("return { tracks = {} }"), "it has no `opts`");
        assert_eq!(
            reason("return { tracks = 1, opts = {} }"),
            "`tracks` is a number, not a table"
        );
        assert_eq!(reason(&file(r#""C4""#, "")), "track names must be strings");
        assert_eq!(
            reason(&file("a = true", LINK)),
            "track `a` is a boolean, not a step string or token array"
        );
        assert_eq!(
            reason(&file(r#"a = "C4, H4""#, LINK)),
            "track `a`: Invalid note: 'H4' - must start with A-G"
        );
        assert_eq!(
            reason(&file(r#"a = """#, LINK)),
            "track `a`: Empty token at step index 0"
        );
        assert_eq!(reason(&file("a = {}", LINK)), "track `a` has no steps");
        assert_eq!(
            reason(&file(r#"a = { x = "C4" }"#, LINK)),
            "track `a` has a named entry `x`; a token array only lists steps"
        );
        assert_eq!(
            reason(&file("a = { 4 }", LINK)),
            "track `a` has a number step; a step is a note string or a note table"
        );
        assert_eq!(
            reason(&file(r#"a = { { note = "C4", glide = true } }"#, LINK)),
            "track `a` has a step with `glide`; the editor writes only `note`, `volume` and `cmd`"
        );
        assert_eq!(
            reason(&file("a = { { volume = 1 } }", LINK)),
            "track `a` has a step table without a note"
        );
        assert_eq!(
            reason(&file(r#"a = { { note = "C4", volume = "loud" } }"#, LINK)),
            "track `a`: step 1: volume must be a number from 0 to 1, got a string"
        );
        assert_eq!(
            reason(&file(
                r#"a = "C4", b = { "C4" }"#,
                r#"instruments = { a = require("instruments.a"), b = require("instruments.a") }"#
            )),
            "it mixes step strings and token arrays, which pattern.compile refuses"
        );
        let nine: Vec<String> = (1..=9).map(|i| format!(r#"t{i} = "C4""#)).collect();
        let links: Vec<String> = (1..=9)
            .map(|i| format!(r#"t{i} = require("instruments.a")"#))
            .collect();
        assert_eq!(
            reason(&file(
                &nine.join(", "),
                &format!("instruments = {{ {} }}", links.join(", "))
            )),
            "it has 9 tracks; the editor shows up to 8"
        );
    }

    #[test]
    fn options_pattern_compile_does_not_take_load_read_only_with_a_reason() {
        let one = r#"a = "C4""#;
        assert_eq!(
            reason(&file(one, &format!("{LINK}, patch = {{}}"))),
            "`opts.patch` isn't a pattern option"
        );
        assert_eq!(
            reason(&file(one, &format!("{LINK}, bpm = \"fast\""))),
            "`opts.bpm` is a string, not a number"
        );
        assert_eq!(
            reason(&file(one, &format!("{LINK}, bpm = 0"))),
            "`opts.bpm` must be positive"
        );
        assert_eq!(
            reason(&file(one, &format!("{LINK}, steps_per_beat = -1"))),
            "`opts.steps_per_beat` must be positive"
        );
        assert_eq!(
            reason(&file(one, &format!("{LINK}, loop = 1"))),
            "`opts.loop` is a number, not a boolean"
        );
        assert_eq!(reason(&file(one, "")), "it has no `opts.instruments`");
        assert_eq!(
            reason(&file(one, "instruments = { a = {} }")),
            "`opts.instruments.a` isn't require(\"instruments.<name>\")"
        );
        assert_eq!(
            reason(&file(
                one,
                r#"instruments = { a = require("instruments.a"), b = require("instruments.b") }"#
            )),
            "`opts.instruments.b` links an instrument for a track the pattern doesn't have"
        );
        assert_eq!(
            reason(&file(r#"a = "C4", b = "C4""#, LINK)),
            "track `b` has no instrument in `opts.instruments`"
        );
    }

    #[test]
    fn options_left_out_take_pattern_compiles_defaults() {
        let pattern = load(&file(r#"a = "C4""#, LINK)).unwrap();
        assert_eq!(pattern.bpm, 120.0);
        assert_eq!(pattern.steps_per_beat, 4.0);
        assert!(pattern.looping);
    }

    #[test]
    fn a_track_name_that_is_not_a_lua_name_is_written_as_a_string_key() {
        let text = STRINGS_FILE
            .replace("    lead = \"", "    [\"lead \\\"1\\\"\"] = \"")
            .replace(
                "      lead = require",
                "      [\"lead \\\"1\\\"\"] = require",
            )
            .replace("    bass = \"", "    [\"end\"] = \"")
            .replace("      bass = require", "      [\"end\"] = require")
            .replace(r#""lead", "bass""#, r#""lead \"1\"", "end""#);
        let pattern = load(&text).unwrap();
        assert_eq!(pattern.tracks[0].name, "lead \"1\"");
        assert_eq!(pattern.tracks[1].name, "end");
        assert_eq!(save(&pattern), text);
    }

    #[test]
    fn a_pattern_without_tracks_loads_and_saves() {
        let empty = load("return { tracks = {}, opts = {} }").unwrap();
        assert!(empty.tracks.is_empty());
        assert_eq!(load(&save(&empty)).unwrap(), empty);
    }

    #[test]
    fn a_tie_with_a_step_volume_loads_and_saves_to_identical_text() {
        let text = TOKENS_FILE.replace(r#""C3", "&","#, r#""C3", { note = "&", volume = 0.4 },"#);
        let pattern = load(&text).unwrap();
        assert_eq!(
            pattern.tracks[0].steps[3],
            Step::Tie {
                volume: Some(0.4),
                cmds: crate::step_command::StepCommands::NONE
            }
        );
        assert_eq!(save(&pattern), text);
    }

    /// TOKENS_FILE with a step command on each kind of drums step.
    fn commands_file() -> String {
        TOKENS_FILE.replace(
            r#"{ note = "C3", volume = 0.8 }, "-", "C3", "&","#,
            r#"{ note = "C3", volume = 0.8, cmd = "DEL02" }, { note = "-", cmd = "KIL03" }, { note = "C3", cmd = "OFF01" }, { note = "&", volume = 0.5, cmd = "ARP37" },"#,
        )
    }

    #[test]
    fn step_commands_load_and_save_to_identical_text() {
        use crate::step_command::{CommandType, StepCommand};
        let cmd = |kind, value| Some(StepCommand { kind, value });
        let text = commands_file();
        let pattern = load(&text).unwrap();
        assert_eq!(
            pattern.tracks[0].steps[..4],
            [
                Step::Note {
                    midi: 48,
                    volume: Some(0.8),
                    cmds: crate::step_command::StepCommands::one(cmd(CommandType::Del, 2))
                },
                Step::Rest {
                    cmds: crate::step_command::StepCommands::one(cmd(CommandType::Kil, 3))
                },
                Step::Note {
                    midi: 48,
                    volume: None,
                    cmds: crate::step_command::StepCommands::one(cmd(CommandType::Off, 1))
                },
                Step::Tie {
                    volume: Some(0.5),
                    cmds: crate::step_command::StepCommands::one(cmd(CommandType::Arp, 0x37))
                },
            ]
        );
        assert_eq!(save(&pattern), text);
    }

    #[test]
    fn a_step_command_pattern_compile_refused_does_not_load_with_its_reason() {
        let with = |entry: &str| {
            reason(&TOKENS_FILE.replace(r#""-", "C3", "&","#, &format!("{entry}, \"C3\", \"&\",")))
        };
        assert_eq!(
            with(r#"{ note = "-", cmd = "PSL03" }"#),
            "track `drums`: step 2: cmd \"PSL03\": PSL isn't allowed on a rest"
        );
        assert_eq!(
            with(r#"{ note = "C4", cmd = "KIL3" }"#),
            "track `drums`: step 2: cmd \"KIL3\" must be a type and two hex digits, like \"KIL03\""
        );
        assert_eq!(
            with(r#"{ note = "C4", cmd = 3 }"#),
            "track `drums`: step 2: cmd must be a string like \"KIL03\", got a number"
        );
    }

    #[test]
    fn a_step_slide_does_not_load_naming_nekomata_migrate() {
        for step in [
            r#"{ note = "E4", slide = true }"#,
            r#"{ note = "&", slide = false }"#,
            r#"{ note = "-", slide = true }"#,
        ] {
            let text = file(&format!(r#"a = {{ "C4", {step} }}"#), LINK);
            assert_eq!(
                reason(&text),
                format!("track `a`: step 2: {}", crate::pattern::SLIDE_RETIRED),
                "{step}"
            );
        }
    }
}
