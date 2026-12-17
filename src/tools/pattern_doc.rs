//! The Pattern document: one pattern file's contents as the pattern editor
//! sees them. No drawing: [`load`] turns file text into a [`Pattern`] (or
//! the reason the file opens read-only) and [`save`] turns it back into
//! file text.

use std::collections::HashMap;

use super::instrument_doc::format_number;
use super::restricted_loader::{self, Data};
use crate::step_command::{StepCommand, StepKind};

/// The first lines of every file the editor writes.
const HEADER: &str = "\
-- Pattern file written by the nekomata pattern editor.
-- Hand edits that aren't plain data are lost when the editor saves.
";

/// `pattern.compile`'s defaults for options a file leaves out.
pub(crate) const DEFAULT_BPM: f32 = 120.0;
pub(crate) const DEFAULT_STEPS_PER_BEAT: f32 = 4.0;

/// The most tracks a pattern holds: the grid shows them side by side.
pub(crate) const MAX_TRACKS: usize = 8;

/// The notes the editor writes, as MIDI numbers: C0 to B8.
pub(crate) const LOWEST_NOTE: i32 = 12;
pub(crate) const HIGHEST_NOTE: i32 = 119;

/// The most steps a track holds.
pub(crate) const MAX_ROWS: usize = 64;

/// One step of a track. A note's or tie's `slide` is the step slide as
/// the file writes it (ADR 0016): `None` when the file leaves it out. The
/// editor writes only `Some(true)`; a loaded `Some(false)` stays until the
/// step is toggled. Only `Some(true)` slides: on a note a glide from the
/// track's previous note over the patch's `slide_ms`, on a tie a legato
/// glide to the next note over one step. Any step can carry a step
/// command (`cmd`, ADR 0023) its kind allows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Step {
    /// A note: its MIDI number, its step volume if it has one (a note
    /// without one plays at 1, its patch's volume; ADR 0020), and its
    /// step slide.
    Note {
        midi: i32,
        volume: Option<f32>,
        slide: Option<bool>,
        cmd: Option<StepCommand>,
    },
    Rest {
        cmd: Option<StepCommand>,
    },
    /// Holds the note before: its step volume if it has one (the held
    /// note changes to its patch volume × it; ADR 0018, ADR 0020), and its
    /// step slide.
    Tie {
        volume: Option<f32>,
        slide: Option<bool>,
        cmd: Option<StepCommand>,
    },
}

impl Step {
    /// A note at step volume `volume`, without a step slide. At 1 it has
    /// no step volume: a bare note plays at its patch's volume.
    pub(crate) fn note(midi: i32, volume: f32) -> Step {
        Step::Note {
            midi,
            volume: note_volume(volume),
            slide: None,
            cmd: None,
        }
    }

    /// A tie without a step volume, a step slide or a step command.
    pub(crate) const TIE: Step = Step::Tie {
        volume: None,
        slide: None,
        cmd: None,
    };

    /// A rest without a step command.
    pub(crate) const REST: Step = Step::Rest { cmd: None };

    /// The step's command, if it has one.
    pub(crate) fn cmd(&self) -> Option<StepCommand> {
        match *self {
            Step::Note { cmd, .. } | Step::Rest { cmd } | Step::Tie { cmd, .. } => cmd,
        }
    }

    /// Which kind of step it is, for the step commands it allows.
    pub(crate) fn kind(&self) -> StepKind {
        match self {
            Step::Note { .. } => StepKind::Note,
            Step::Tie { .. } => StepKind::Tie,
            Step::Rest { .. } => StepKind::Rest,
        }
    }

    /// The step with step command `new` (`None`: without one), or `None`
    /// when its kind doesn't allow that command.
    pub(crate) fn with_cmd(self, new: Option<StepCommand>) -> Option<Step> {
        if new.is_some_and(|c| !c.kind.allowed_on(self.kind())) {
            return None;
        }
        let mut step = self;
        match &mut step {
            Step::Note { cmd, .. } | Step::Rest { cmd } | Step::Tie { cmd, .. } => *cmd = new,
        }
        Some(step)
    }

    /// Whether the step slides. Rests never do.
    pub(crate) fn slides(&self) -> bool {
        matches!(
            self,
            Step::Note {
                slide: Some(true),
                ..
            } | Step::Tie {
                slide: Some(true),
                ..
            }
        )
    }

    /// The step volume a note or tie plays at on its own: a note's, or 1
    /// (its patch's level) without one; a tie's, `None` without one (it
    /// follows the note it holds) and on a rest (ADR 0020).
    pub(crate) fn plays_volume(&self) -> Option<f32> {
        match *self {
            Step::Note { volume, .. } => Some(volume.unwrap_or(1.0)),
            Step::Tie { volume, .. } => volume,
            Step::Rest { .. } => None,
        }
    }

    /// The step volume of a note or tie, `None` when it has none (and on a
    /// rest).
    pub(crate) fn volume(&self) -> Option<f32> {
        match *self {
            Step::Note { volume, .. } | Step::Tie { volume, .. } => volume,
            Step::Rest { .. } => None,
        }
    }

    /// Whether the step can take a slide: a note or a tie.
    pub(crate) fn can_slide(&self) -> bool {
        !matches!(self, Step::Rest { .. })
    }
}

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
    pub(crate) fn engine_steps(&self) -> Vec<crate::pattern::Step> {
        use crate::pattern::{Step as E, StepParams};
        self.steps
            .iter()
            .map(|step| match *step {
                Step::Note {
                    midi,
                    volume,
                    slide,
                    cmd,
                } => E::Pitch(
                    crate::pattern::midi_to_freq(midi),
                    StepParams { volume, slide, cmd },
                ),
                Step::Rest { cmd } => E::Rest { cmd },
                Step::Tie { volume, slide, cmd } => E::Tie {
                    slide: slide == Some(true),
                    volume,
                    cmd,
                },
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
    let data = restricted_loader::read(text)?;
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

fn kind(data: &Data) -> &'static str {
    match data {
        Data::Bool(_) => "boolean",
        Data::Int(_) | Data::Num(_) => "number",
        Data::Str(_) => "string",
        Data::Table(_) => "table",
        Data::InstrumentLink(_) => "instrument link",
        Data::WordLink(_) => "word link",
    }
}

/// A finite number, or `None` for any other value.
fn number(value: &Data) -> Option<f32> {
    let v = match value {
        Data::Int(i) => *i as f64,
        Data::Num(n) => *n,
        _ => return None,
    };
    v.is_finite().then_some(v as f32)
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
                read_tokens(&name, tokens)?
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

/// A token array's steps, in order.
fn read_tokens(track: &str, entries: Vec<(Data, Data)>) -> Result<Vec<Step>, String> {
    if entries.is_empty() {
        return Err(reason(format!("track `{track}` has no steps")));
    }
    let mut steps = Vec::with_capacity(entries.len());
    for (i, (key, token)) in entries.into_iter().enumerate() {
        match key {
            Data::Int(n) if n == i as i64 + 1 => {}
            Data::Str(key) => {
                return Err(reason(format!(
                    "track `{track}` has a named entry `{key}`; a token array only lists steps"
                )));
            }
            _ => {
                return Err(reason(format!(
                    "track `{track}` has a step out of order; a token array only lists steps"
                )));
            }
        }
        steps.push(read_token(track, steps.len() + 1, token)?);
    }
    Ok(steps)
}

/// One entry of a token array: `"C4"`, `"-"`, `"&"`, or a note table
/// `{ note = "C4", volume = 0.8, cmd = "DEL02" }` (or `{ "C4", ... }`).
fn read_token(track: &str, step_no: usize, token: Data) -> Result<Step, String> {
    let note = |text: &str| {
        crate::pattern::parse_note_token(text)
            .map(from_engine)
            .map_err(|e| reason(format!("track `{track}`: {e}")))
    };
    let fields = match token {
        Data::Str(text) => return note(&text),
        Data::Table(fields) => fields,
        other => {
            return Err(reason(format!(
                "track `{track}` has a {} step; a step is a note string or a note table",
                kind(&other)
            )));
        }
    };
    let mut step = None;
    let mut volume = None;
    let mut slide = None;
    let mut cmd_text = None;
    for (key, value) in fields {
        let key = match key {
            Data::Int(1) => "note".to_string(),
            Data::Str(key) => key,
            other => {
                return Err(reason(format!(
                    "track `{track}` has a step with a {} key",
                    kind(&other)
                )));
            }
        };
        match key.as_str() {
            "note" => {
                let Data::Str(text) = value else {
                    return Err(reason(format!(
                        "track `{track}` has a step note that is a {}, not a string",
                        kind(&value)
                    )));
                };
                step = Some(note(&text)?);
            }
            "volume" => {
                // It scales the patch volume (ADR 0020); worded as
                // `pattern.compile` words it.
                let in_range = number(&value).filter(|v| (0.0..=1.0).contains(v));
                let Some(v) = in_range else {
                    let got = match number(&value) {
                        Some(v) => format_number(v),
                        None => format!("a {}", kind(&value)),
                    };
                    return Err(reason(format!(
                        "track `{track}`: step {step_no}: volume must be a number from 0 to 1, got {got}"
                    )));
                };
                volume = Some(v);
            }
            "cmd" => {
                let Data::Str(text) = value else {
                    return Err(reason(format!(
                        "track `{track}`: step {step_no}: {}",
                        crate::step_command::not_a_string(kind(&value))
                    )));
                };
                cmd_text = Some(text);
            }
            "slide" => {
                let Data::Bool(b) = value else {
                    return Err(reason(format!(
                        "track `{track}` has a step slide that is a {}, not a boolean",
                        kind(&value)
                    )));
                };
                slide = Some(b);
            }
            _ => {
                return Err(reason(format!(
                    "track `{track}` has a step with `{key}`; the editor writes only `note`, `volume`, `cmd` and `slide`"
                )));
            }
        }
    }
    let Some(step) = step else {
        return Err(reason(format!(
            "track `{track}` has a step table without a note"
        )));
    };
    // Checked as pattern.compile checks it, so the editor never opens what
    // the game refuses (ADR 0023).
    let cmd = match cmd_text {
        Some(text) => Some(
            StepCommand::parse(&text, step_kind(step))
                .map_err(|e| reason(format!("track `{track}`: step {step_no}: {e}")))?,
        ),
        None => None,
    };
    match step {
        Step::Note { midi, .. } => Ok(Step::Note {
            midi,
            volume,
            slide,
            cmd,
        }),
        Step::Tie { .. } => Ok(Step::Tie { volume, slide, cmd }),
        Step::Rest { .. } if slide == Some(true) => Err(reason(format!(
            "track `{track}` has a rest that slides, which pattern.compile refuses"
        ))),
        // The engine plays a rest the same with or without a volume, and
        // `slide = false` means no slide.
        Step::Rest { .. } => Ok(Step::Rest { cmd }),
    }
}

/// Which kind of step it is, for the step commands it allows.
fn step_kind(step: Step) -> StepKind {
    match step {
        Step::Note { .. } => StepKind::Note,
        Step::Tie { .. } => StepKind::Tie,
        Step::Rest { .. } => StepKind::Rest,
    }
}

/// An engine step as a document step.
fn from_engine(step: crate::pattern::Step) -> Step {
    match step {
        crate::pattern::Step::Pitch(hz, params) => Step::Note {
            midi: super::pitch::hz_to_midi(hz).round() as i32,
            volume: params.volume,
            slide: params.slide,
            cmd: params.cmd,
        },
        crate::pattern::Step::Rest { cmd } => Step::Rest { cmd },
        crate::pattern::Step::Tie { slide, volume, cmd } => Step::Tie {
            volume,
            slide: slide.then_some(true),
            cmd,
        },
    }
}

/// A note's name in a pattern file, sharps only: MIDI 61 is `C#4`.
pub(crate) fn note_name(midi: i32) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let octave = midi.div_euclid(12) - 1;
    format!("{}{octave}", NAMES[midi.rem_euclid(12) as usize])
}

/// A step as a step-string token.
fn token(step: Step) -> String {
    match step {
        Step::Note { midi, .. } => note_name(midi),
        Step::Rest { .. } => "-".into(),
        Step::Tie { .. } => "&".into(),
    }
}

/// A step as a token-array entry: a step with a step volume, a step
/// command or a slide is a table (`note`, then `volume`, then `cmd`, then
/// `slide`). A note at 1 is bare.
fn token_entry(step: Step) -> String {
    let (volume, slide) = match step {
        Step::Note { volume, slide, .. } => (volume.and_then(note_volume), slide),
        Step::Tie { volume, slide, .. } => (volume, slide),
        Step::Rest { .. } => (None, None),
    };
    let cmd = step.cmd();
    if volume.is_none() && cmd.is_none() && slide.is_none() {
        return format!("\"{}\"", token(step));
    }
    let mut out = format!("{{ note = \"{}\"", token(step));
    if let Some(v) = volume {
        out.push_str(&format!(", volume = {}", format_number(v)));
    }
    if let Some(cmd) = cmd {
        out.push_str(&format!(", cmd = \"{cmd}\""));
    }
    if let Some(b) = slide {
        out.push_str(&format!(", slide = {b}"));
    }
    out.push_str(" }");
    out
}

/// How many token-array entries a line holds.
const TOKENS_PER_LINE: usize = 4;

/// A track name as a table key: bare when it's a Lua name, else
/// `["..."]`.
fn key(name: &str) -> String {
    if restricted_loader::is_lua_name(name) {
        name.to_string()
    } else {
        format!("[{}]", lua_string(name))
    }
}

/// `text` as a double-quoted Lua string literal.
fn lua_string(text: &str) -> String {
    let mut out = String::from("\"");
    for b in text.bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            0x20..=0x7e => out.push(b as char),
            _ => out.push_str(&format!("\\{b:03}")),
        }
    }
    out.push('"');
    out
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
                    let entries: Vec<String> = line.iter().map(|s| token_entry(*s)).collect();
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

/// One edit to a [`Document`]. A gesture is the commands between
/// [`Command::Begin`] and [`Command::End`]; any other command is a gesture
/// on its own. Undo takes back one gesture.
///
/// Edits (notes, insert and delete, step volume, tracks, options) are
/// applied by [`apply`]; [`Command::RewriteInstrumentLink`] follows a patch rename.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Command {
    /// A gesture starts (a key or mouse press).
    Begin,
    /// The gesture ends (the release).
    End,
    /// Takes back the last gesture.
    Undo,
    /// Puts back the last gesture undone, until a new edit.
    Redo,
    /// Writes `step` at `row` of track `track` (a note, a rest or a tie).
    /// A cell outside the tracks changes nothing.
    Set {
        track: usize,
        row: usize,
        step: Step,
    },
    /// Wrapping insert at `row` of track `track`: the steps from `row` on
    /// shift down one and the track's last step wraps into `row`. The
    /// track's length doesn't change.
    Insert { track: usize, row: usize },
    /// Deletes step `row` of track `track`: the steps below move up one
    /// and a rest fills the end. The track's length doesn't change.
    Delete { track: usize, row: usize },
    /// Moves the note at `row` of track `track` by `semitones`, keeping its
    /// step volume. Rests, ties and a note that would leave
    /// [`LOWEST_NOTE`]..=[`HIGHEST_NOTE`] stay as they are.
    Transpose {
        track: usize,
        row: usize,
        semitones: i32,
    },
    /// Makes `row` the last step of track `track` (`Ctrl+E`): shortening
    /// keeps the steps past it in the track's shadow, lengthening brings
    /// them back from it (rests past what it holds). At most [`MAX_ROWS`]
    /// steps.
    SetEnd { track: usize, row: usize },
    /// Writes `step` on every step inside `selection` (`Backspace` over a
    /// selection writes rests). Cells past a track's end stay empty.
    Fill { selection: Selection, step: Step },
    /// Sets the step volume of the note or tie at `row` of track `track`,
    /// held to 0..=1. Rests have no step volume, so they stay as they are.
    /// A step volume is never removed.
    SetVolume {
        track: usize,
        row: usize,
        volume: f32,
    },
    /// Turns the step slide of the note or tie at `row` of track `track`
    /// on (`slide = true`) or off (the key removed; never
    /// `slide = false`). Off leaves a step that doesn't slide as it is, so
    /// a loaded `slide = false` stays. Rests have no slide.
    SetSlide {
        track: usize,
        row: usize,
        slide: bool,
    },
    /// Sets the step command of the step at `row` of track `track`
    /// (`None` clears it). A command the step's kind doesn't allow (`PSL`
    /// on a rest) changes nothing, so the editor never writes what
    /// `pattern.compile` refuses.
    SetCmd {
        track: usize,
        row: usize,
        cmd: Option<StepCommand>,
    },
    /// Sets `opts.bpm`. A value that isn't positive changes nothing.
    SetBpm(f32),
    /// Changes `opts.steps_per_beat` and moves every track onto the new
    /// grid ([`regrid`]): the tempo, each track's length in beats and
    /// where each note falls in its beat stay. Inside a gesture it works
    /// from the pattern the gesture started on, so a knob drag through
    /// several values loses nothing on the way.
    Regrid(f32),
    /// Sets `opts.loop`.
    SetLoop(bool),
    /// Appends a track of [`NEW_TRACK_STEPS`] rests linking `patch`, named
    /// after it (`bass`, then `bass_2`). Nothing past [`MAX_TRACKS`], or for
    /// a name `require` can't link.
    AddTrack { patch: String },
    /// Renames a track (its key in `tracks` and `opts.instruments`); its
    /// shadow goes with it. A name [`track_name_problem`] refuses changes
    /// nothing.
    RenameTrack { track: usize, name: String },
    /// Removes a track and its shadow; the others keep their order.
    RemoveTrack { track: usize },
    /// Links a track to another patch.
    SetPatch { track: usize, patch: String },
    /// Points every link to patch `old` at `new`: the patch file was
    /// renamed (see `patch_rename`). Not an edit: it isn't undone, and it
    /// rewrites the undo history too, so undo never brings back a link to a
    /// patch that's gone. The file keeps its form.
    RewriteInstrumentLink { old: String, new: String },
}

/// How many rests a new track starts with: a bar at four steps a beat.
pub(crate) const NEW_TRACK_STEPS: usize = 16;

/// A new pattern: no tracks, and `pattern.compile`'s default options.
pub(crate) fn new_pattern() -> Pattern {
    Pattern {
        tracks: Vec::new(),
        bpm: DEFAULT_BPM,
        steps_per_beat: DEFAULT_STEPS_PER_BEAT,
        looping: true,
        form: Form::Tokens,
    }
}

/// Pattern files, as [`editor_file`](super::editor_file) handles them.
pub(crate) struct PatternKind;

impl super::editor_file::Kind for PatternKind {
    type Data = Pattern;
    type Doc = Document;
    type Command = Command;
    type Moved = ();

    fn noun(&self) -> &'static str {
        "pattern"
    }
    fn load(&self, text: &str) -> Result<Pattern, String> {
        load(text)
    }
    fn save(&self, pattern: &Pattern) -> String {
        save(pattern)
    }
    fn new_text(&self) -> String {
        save(&new_pattern())
    }
    fn stem(&self) -> &str {
        "pattern"
    }
    fn open(&self, pattern: Pattern) -> Document {
        Document::new(pattern)
    }
    fn reopen(&self, earlier: &Document, pattern: Pattern) -> Document {
        Document::reread(earlier, pattern)
    }
    fn data<'a>(&self, doc: &'a Document) -> &'a Pattern {
        doc.pattern()
    }
    fn apply(&self, doc: &mut Document, command: Command) -> Result<(), String> {
        *doc = apply(doc.clone(), command);
        Ok(())
    }
    fn in_gesture(&self, doc: &Document) -> bool {
        doc.in_gesture()
    }
    fn move_file(&self, dir: &std::path::Path, old: &str, new: &str) -> Result<(), String> {
        super::editor_file::plain_move(dir, old, new)
    }
}

/// Why `name` can't be the name of track `track`, or `None` when it can.
/// A track name is a lowercase Lua name no other track has.
pub(crate) fn track_name_problem(pattern: &Pattern, track: usize, name: &str) -> Option<String> {
    if !restricted_loader::is_lua_name(name) || name.chars().any(|c| c.is_ascii_uppercase()) {
        return Some(format!(
            "\"{name}\" isn't a track name: use lowercase letters, digits and _"
        ));
    }
    let taken = pattern
        .tracks
        .iter()
        .enumerate()
        .any(|(i, t)| i != track && t.name == name);
    taken.then(|| format!("a track named {name} already exists"))
}

/// The name a new track on `patch` gets: the patch's name made a track
/// name (lowercase, other characters `_`, and a leading `_` before a digit
/// or a keyword: `Bass-2` is `bass_2`), or the first free `<name>_2`,
/// `<name>_3`...
fn new_track_name(pattern: &Pattern, patch: &str) -> String {
    let mut base: String = patch
        .chars()
        .map(|c| match c.to_ascii_lowercase() {
            c @ ('a'..='z' | '0'..='9') => c,
            _ => '_',
        })
        .collect();
    if !restricted_loader::is_lua_name(&base) {
        base.insert(0, '_');
    }
    let taken = |name: &str| pattern.tracks.iter().any(|t| t.name == name);
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}_{n}"))
        .find(|name| !taken(name))
        .expect("a free name")
}

/// Every link to patch `old` in `pattern`, pointed at `new`.
fn rewrite_patch_link(pattern: &mut Pattern, old: &str, new: &str) {
    for track in pattern.tracks.iter_mut().filter(|t| t.patch == old) {
        track.patch = new.to_string();
    }
}

/// Each track's shadow, by track name: the steps [`Command::SetEnd`] cut
/// off, by row, so rows past the track's end are what lengthening brings
/// back. Rows before the end mean nothing.
type Shadows = HashMap<String, Vec<Step>>;

/// What undo puts back: the pattern and its tracks' shadows.
#[derive(Debug, Clone, PartialEq)]
struct Snapshot {
    pattern: Pattern,
    shadows: Shadows,
}

/// A pattern being edited: the [`Pattern`] plus its tracks' shadows and
/// its undo history. The shadows are editor state, never saved: another
/// pattern opening forgets them, the file read again after an outside
/// change keeps them ([`Document::reread`]). Other editor state that
/// isn't saved (edit mode, edit step, default step volume, mute, solo)
/// lives in the tab, not here.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Document {
    now: Snapshot,
    undo: Vec<Snapshot>,
    /// What undo took back, latest last; a new edit clears it.
    redo: Vec<Snapshot>,
    /// The document before the open gesture.
    gesture: Option<Snapshot>,
}

impl Document {
    pub(crate) fn new(pattern: Pattern) -> Self {
        Document {
            now: Snapshot {
                pattern,
                shadows: Shadows::new(),
            },
            undo: Vec::new(),
            redo: Vec::new(),
            gesture: None,
        }
    }

    /// `pattern`, the file read again after an outside change, replacing
    /// `earlier`: no undo history, but the shadows of the tracks it still
    /// has stay.
    pub(crate) fn reread(earlier: &Document, pattern: Pattern) -> Self {
        let mut doc = Document::new(pattern);
        doc.now.shadows = earlier
            .now
            .shadows
            .iter()
            .filter(|(name, _)| doc.now.pattern.tracks.iter().any(|t| &t.name == *name))
            .map(|(name, shadow)| (name.clone(), shadow.clone()))
            .collect();
        doc
    }

    pub(crate) fn pattern(&self) -> &Pattern {
        &self.now.pattern
    }

    /// Whether a gesture is open (between `Begin` and `End`).
    pub(crate) fn in_gesture(&self) -> bool {
        self.gesture.is_some()
    }

    fn end_gesture(&mut self) {
        if let Some(before) = self.gesture.take()
            && before != self.now
        {
            self.undo.push(before);
            // A new edit: what was undone can't be redone over it.
            self.redo.clear();
        }
    }
}

/// The document after `command`.
pub(crate) fn apply(mut doc: Document, command: Command) -> Document {
    match command {
        Command::Begin => {
            doc.end_gesture();
            doc.gesture = Some(doc.now.clone());
        }
        Command::End => doc.end_gesture(),
        Command::Undo => {
            doc.end_gesture();
            if let Some(before) = doc.undo.pop() {
                let undone = std::mem::replace(&mut doc.now, before);
                doc.redo.push(undone);
            }
        }
        Command::Redo => {
            doc.end_gesture();
            if let Some(after) = doc.redo.pop() {
                let before = std::mem::replace(&mut doc.now, after);
                doc.undo.push(before);
            }
        }
        Command::RewriteInstrumentLink { old, new } => {
            if !super::editor_file::is_file_name(&new) {
                return doc;
            }
            let Document {
                now,
                undo,
                redo,
                gesture,
            } = &mut doc;
            for snapshot in std::iter::once(now)
                .chain(undo.iter_mut())
                .chain(redo.iter_mut())
                .chain(gesture.iter_mut())
            {
                rewrite_patch_link(&mut snapshot.pattern, &old, &new);
            }
        }
        Command::Regrid(to) => {
            let own_gesture = doc.gesture.is_none();
            if own_gesture {
                doc = apply(doc, Command::Begin);
            }
            if let Some(start) = &doc.gesture
                && let Some((regridded, _)) = regrid(&start.pattern, to)
            {
                doc.now.pattern = regridded;
            }
            if own_gesture {
                doc.end_gesture();
            }
        }
        edit => {
            let own_gesture = doc.gesture.is_none();
            if own_gesture {
                doc = apply(doc, Command::Begin);
            }
            change(&mut doc.now, edit);
            if own_gesture {
                doc.end_gesture();
            }
        }
    }
    doc
}

/// Applies an edit inside the open gesture.
fn change(now: &mut Snapshot, edit: Command) {
    let Snapshot { pattern, shadows } = now;
    match edit {
        Command::SetBpm(_) | Command::SetLoop(_) => {
            // Options sit in `opts`, so the tracks keep their form.
            return set_option(pattern, edit);
        }
        Command::Set { track, row, step } => {
            let Some(cell) = pattern
                .tracks
                .get_mut(track)
                .and_then(|t| t.steps.get_mut(row))
            else {
                return;
            };
            if *cell == step {
                return;
            }
            *cell = step;
        }
        Command::AddTrack { patch } => {
            if pattern.tracks.len() >= MAX_TRACKS || !super::editor_file::is_file_name(&patch) {
                return;
            }
            pattern.tracks.push(Track {
                name: new_track_name(pattern, &patch),
                patch,
                steps: vec![Step::REST; NEW_TRACK_STEPS],
            });
        }
        Command::RenameTrack { track, name } => {
            if track >= pattern.tracks.len()
                || pattern.tracks[track].name == name
                || track_name_problem(pattern, track, &name).is_some()
            {
                return;
            }
            let old = std::mem::replace(&mut pattern.tracks[track].name, name.clone());
            // The cut steps go with the track, and the name holds no others.
            let shadow = shadows.remove(&old);
            shadows.remove(&name);
            if let Some(shadow) = shadow {
                shadows.insert(name, shadow);
            }
        }
        Command::RemoveTrack { track } => {
            if track >= pattern.tracks.len() {
                return;
            }
            let removed = pattern.tracks.remove(track);
            shadows.remove(&removed.name);
        }
        Command::SetPatch { track, patch } => {
            let Some(t) = pattern.tracks.get_mut(track) else {
                return;
            };
            if t.patch == patch || !super::editor_file::is_file_name(&patch) {
                return;
            }
            t.patch = patch;
        }
        Command::Begin
        | Command::End
        | Command::Undo
        | Command::Redo
        | Command::RewriteInstrumentLink { .. }
        | Command::Regrid(_) => {
            unreachable!("not an edit")
        }
        Command::Insert { track, row } => {
            if !wrap_insert(pattern, track, row) {
                return;
            }
        }
        Command::Delete { track, row } => {
            if !delete_step(pattern, track, row) {
                return;
            }
        }
        Command::Transpose {
            track,
            row,
            semitones,
        } => {
            if !transpose_step(pattern, track, row, semitones) {
                return;
            }
        }
        Command::SetEnd { track, row } => {
            if !set_track_end(pattern, shadows, track, row) {
                return;
            }
        }
        Command::Fill { selection, step } => return fill(pattern, selection, step),
        Command::SetVolume { track, row, volume } => {
            if !set_step_volume(pattern, track, row, volume) {
                return;
            }
        }
        Command::SetSlide { track, row, slide } => {
            if !set_step_slide(pattern, track, row, slide) {
                return;
            }
        }
        Command::SetCmd { track, row, cmd } => {
            if !set_step_command(pattern, track, row, cmd) {
                return;
            }
        }
    }
    // Step strings can't hold step volumes, so an edited pattern is written
    // as token arrays.
    pattern.form = Form::Tokens;
}

/// The steps of track `track` from `row` on, when `row` is one of its
/// steps.
fn steps_from(pattern: &mut Pattern, track: usize, row: usize) -> Option<&mut [Step]> {
    let steps = pattern.tracks.get_mut(track)?.steps.get_mut(row..)?;
    (!steps.is_empty()).then_some(steps)
}

/// [`Command::Insert`]; whether anything changed.
fn wrap_insert(pattern: &mut Pattern, track: usize, row: usize) -> bool {
    let Some(steps) = steps_from(pattern, track, row) else {
        return false;
    };
    let before = steps.to_vec();
    steps.rotate_right(1);
    *steps != before[..]
}

/// [`Command::Transpose`]; whether anything changed.
fn transpose_step(pattern: &mut Pattern, track: usize, row: usize, semitones: i32) -> bool {
    let Some([Step::Note { midi, .. }, ..]) = steps_from(pattern, track, row) else {
        return false;
    };
    let moved = *midi + semitones;
    if moved == *midi || !(LOWEST_NOTE..=HIGHEST_NOTE).contains(&moved) {
        return false;
    }
    *midi = moved;
    true
}

/// [`Command::SetEnd`]; whether anything changed.
fn set_track_end(pattern: &mut Pattern, shadows: &mut Shadows, track: usize, row: usize) -> bool {
    let Some(track) = pattern.tracks.get_mut(track) else {
        return false;
    };
    let len = (row + 1).min(MAX_ROWS);
    if len == track.steps.len() {
        return false;
    }
    let shadow = shadows.entry(track.name.clone()).or_default();
    // The shadow becomes the track as it is now, then what lies past its end.
    let tail = shadow.get(track.steps.len()..).unwrap_or_default();
    *shadow = track.steps.iter().chain(tail).copied().collect();
    track.steps = (0..len)
        .map(|row| shadow.get(row).copied().unwrap_or(Step::REST))
        .collect();
    true
}

/// [`Command::Delete`]; whether anything changed.
fn delete_step(pattern: &mut Pattern, track: usize, row: usize) -> bool {
    let Some(steps) = steps_from(pattern, track, row) else {
        return false;
    };
    let before = steps.to_vec();
    steps.rotate_left(1);
    if let Some(last) = steps.last_mut() {
        *last = Step::REST;
    }
    *steps != before[..]
}

/// [`Command::SetVolume`]; whether anything changed.
fn set_step_volume(pattern: &mut Pattern, track: usize, row: usize, volume: f32) -> bool {
    if !volume.is_finite() {
        return false;
    }
    let volume = volume.clamp(0.0, 1.0);
    let (held, volume) = match steps_from(pattern, track, row) {
        Some([Step::Note { volume: held, .. }, ..]) => (held, note_volume(volume)),
        Some([Step::Tie { volume: held, .. }, ..]) => (held, Some(volume)),
        _ => return false,
    };
    if *held == volume {
        return false;
    }
    *held = volume;
    true
}

/// A note's step volume as stored: none at 1, the level a bare note plays
/// at. A tie keeps its 1, since a bare tie follows the note it holds.
fn note_volume(volume: f32) -> Option<f32> {
    (volume != 1.0).then_some(volume)
}

/// [`Command::SetCmd`]; whether anything changed.
fn set_step_command(
    pattern: &mut Pattern,
    track: usize,
    row: usize,
    cmd: Option<StepCommand>,
) -> bool {
    let Some([step, ..]) = steps_from(pattern, track, row) else {
        return false;
    };
    match step.with_cmd(cmd) {
        Some(new) if new != *step => {
            *step = new;
            true
        }
        _ => false,
    }
}

/// [`Command::SetSlide`]; whether anything changed.
fn set_step_slide(pattern: &mut Pattern, track: usize, row: usize, on: bool) -> bool {
    let Some([step, ..]) = steps_from(pattern, track, row) else {
        return false;
    };
    let (Step::Note { slide, .. } | Step::Tie { slide, .. }) = step else {
        return false;
    };
    let new = match (on, *slide) {
        (true, _) => Some(true),
        (false, Some(true)) => None,
        (false, kept) => kept,
    };
    if *slide == new {
        return false;
    }
    *slide = new;
    true
}

/// The (track, row) of every note and tie inside `selection`, with
/// whether it slides.
fn slide_cells(pattern: &Pattern, selection: Selection) -> Vec<(usize, usize, bool)> {
    pattern
        .tracks
        .iter()
        .enumerate()
        .take(selection.last_track + 1)
        .skip(selection.first_track)
        .flat_map(|(t, track)| {
            track
                .steps
                .iter()
                .enumerate()
                .take(selection.last_row + 1)
                .skip(selection.first_row)
                .filter(|(_, step)| step.can_slide())
                .map(move |(row, step)| (t, row, step.slides()))
        })
        .collect()
}

/// Whether every note and tie inside `selection` slides: what the slide
/// toggle shows. `None` when there's none (rests only, or past the
/// tracks' ends).
pub(crate) fn slide_state(pattern: &Pattern, selection: Selection) -> Option<bool> {
    let cells = slide_cells(pattern, selection);
    (!cells.is_empty()).then(|| cells.iter().all(|&(_, _, slides)| slides))
}

/// The commands that toggle the step slide over `selection` (the
/// slide shortcut, or the Step panel's toggle), as one gesture: when every
/// note and tie in it slides ([`slide_state`]), they all stop; otherwise
/// they all slide. Rests are skipped. Empty when the selection has no note
/// or tie.
pub(crate) fn toggle_slide(pattern: &Pattern, selection: Selection) -> Vec<Command> {
    let Some(all) = slide_state(pattern, selection) else {
        return Vec::new();
    };
    let cells = slide_cells(pattern, selection);
    let slide = !all;
    std::iter::once(Command::Begin)
        .chain(
            cells
                .into_iter()
                .map(|(track, row, _)| Command::SetSlide { track, row, slide }),
        )
        .chain(std::iter::once(Command::End))
        .collect()
}

/// A rectangle of grid cells: tracks `first_track..=last_track`, rows
/// `first_row..=last_row`. Rows past a shorter track's end are in the
/// rectangle but hold no step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Selection {
    pub first_track: usize,
    pub last_track: usize,
    pub first_row: usize,
    pub last_row: usize,
}

impl Selection {
    /// The cells between two corners (track, row), in either order: the
    /// anchor and the cursor of a Shift+arrows or Shift-click selection.
    pub(crate) fn between(a: (usize, usize), b: (usize, usize)) -> Self {
        Selection {
            first_track: a.0.min(b.0),
            last_track: a.0.max(b.0),
            first_row: a.1.min(b.1),
            last_row: a.1.max(b.1),
        }
    }

    /// The one cell (track, row).
    pub(crate) fn cell(cell: (usize, usize)) -> Self {
        Self::between(cell, cell)
    }

    pub(crate) fn contains(&self, (track, row): (usize, usize)) -> bool {
        (self.first_track..=self.last_track).contains(&track)
            && (self.first_row..=self.last_row).contains(&row)
    }
}

/// Copied steps: one column per track, top row first. A column is shorter
/// than the others where its track ended inside the selection.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Clip {
    pub columns: Vec<Vec<Step>>,
}

/// The steps of `pattern` inside `selection` (a step, a block or a whole
/// track). Tracks past the last one are left out.
pub(crate) fn copy(pattern: &Pattern, selection: Selection) -> Clip {
    let columns = pattern
        .tracks
        .iter()
        .take(selection.last_track + 1)
        .skip(selection.first_track)
        .map(|track| {
            track
                .steps
                .iter()
                .take(selection.last_row + 1)
                .skip(selection.first_row)
                .copied()
                .collect()
        })
        .collect();
    Clip { columns }
}

/// [`Command::Fill`]: `step` on every step inside `selection`.
fn fill(pattern: &mut Pattern, selection: Selection, step: Step) {
    let mut changed = false;
    for track in pattern
        .tracks
        .iter_mut()
        .take(selection.last_track + 1)
        .skip(selection.first_track)
    {
        for cell in track
            .steps
            .iter_mut()
            .take(selection.last_row + 1)
            .skip(selection.first_row)
        {
            changed |= *cell != step;
            *cell = step;
        }
    }
    if changed {
        pattern.form = Form::Tokens;
    }
}

/// The commands that paste `clip` with its top-left step at `at` (track,
/// row), as one gesture: each step keeps its place relative to the
/// others, and steps falling past a track's end, or past the last track,
/// are dropped (a paste never lengthens a track or adds one).
pub(crate) fn paste(clip: &Clip, at: (usize, usize)) -> Vec<Command> {
    let sets = clip.columns.iter().enumerate().flat_map(|(t, column)| {
        column
            .iter()
            .enumerate()
            .map(move |(r, &step)| Command::Set {
                track: at.0 + t,
                row: at.1 + r,
                step,
            })
    });
    std::iter::once(Command::Begin)
        .chain(sets)
        .chain(std::iter::once(Command::End))
        .collect()
}

/// The step volume step `row` of `track` plays at: a note's or tie's own;
/// a note without one plays at 1 (its patch's level, ADR 0020), and a tie
/// without one at what the note it holds plays at by then (ADR 0018).
pub(crate) fn plays_at(track: &Track, row: usize) -> f32 {
    for step in track.steps[..=row].iter().rev() {
        if matches!(step, Step::Rest { .. }) {
            break;
        }
        if let Some(v) = step.plays_volume() {
            return v;
        }
    }
    1.0
}

/// The commands that interpolate step volumes over `selection` (`Ctrl+I`),
/// as one gesture: in each track, the notes and ties from the range's
/// first note to its last note or tie get volumes on a straight line
/// between those two steps', rounded to hundredths, so a note and its ties
/// fade. Rests are skipped. An end step without a step volume ramps from
/// what it plays at ([`plays_at`]). Tracks with fewer than two such steps
/// in range are left alone; empty when every track is.
pub(crate) fn interpolate(pattern: &Pattern, selection: Selection) -> Vec<Command> {
    let mut sets = Vec::new();
    for (t, track) in pattern
        .tracks
        .iter()
        .enumerate()
        .take(selection.last_track + 1)
        .skip(selection.first_track)
    {
        // Ties before the first note hold a note outside the range.
        let points: Vec<usize> = track
            .steps
            .iter()
            .enumerate()
            .take(selection.last_row + 1)
            .skip(selection.first_row)
            .skip_while(|(_, step)| !matches!(step, Step::Note { .. }))
            .filter(|(_, step)| !matches!(step, Step::Rest { .. }))
            .map(|(r, _)| r)
            .collect();
        let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
            continue;
        };
        if first == last {
            continue;
        }
        let a = plays_at(track, first);
        let b = plays_at(track, last);
        for &row in &points {
            let at = (row - first) as f32 / (last - first) as f32;
            let volume = ((a + (b - a) * at) * 100.0).round() / 100.0;
            sets.push(Command::SetVolume {
                track: t,
                row,
                volume,
            });
        }
    }
    if sets.is_empty() {
        return sets;
    }
    std::iter::once(Command::Begin)
        .chain(sets)
        .chain(std::iter::once(Command::End))
        .collect()
}

/// The commands that interpolate step command values over `selection`
/// (`Ctrl+I` on a command part), as one gesture: in each track whose
/// steps at the selection's first and last rows carry commands of one
/// type, the steps between get that type with values on a straight line
/// between the two ends', rounded. Steps whose kind doesn't allow the type
/// are skipped. Tracks with no command, different types or no step at
/// either end are left alone; empty when every track is.
pub(crate) fn interpolate_commands(pattern: &Pattern, selection: Selection) -> Vec<Command> {
    let (first, last) = (selection.first_row, selection.last_row);
    let mut sets = Vec::new();
    for (t, track) in pattern
        .tracks
        .iter()
        .enumerate()
        .take(selection.last_track + 1)
        .skip(selection.first_track)
    {
        let end = |row: usize| track.steps.get(row).and_then(Step::cmd);
        let (Some(a), Some(b)) = (end(first), end(last)) else {
            continue;
        };
        if a.kind != b.kind || first == last {
            continue;
        }
        for (row, &step) in track.steps.iter().enumerate().take(last).skip(first + 1) {
            let at = (row - first) as f32 / (last - first) as f32;
            let value = (a.value as f32 + (b.value as f32 - a.value as f32) * at).round() as u8;
            let cmd = Some(StepCommand {
                kind: a.kind,
                value,
            });
            if cmd != step.cmd() && step.with_cmd(cmd).is_some() {
                sets.push(Command::SetCmd { track: t, row, cmd });
            }
        }
    }
    if sets.is_empty() {
        return sets;
    }
    std::iter::once(Command::Begin)
        .chain(sets)
        .chain(std::iter::once(Command::End))
        .collect()
}

/// The (track, row) of every step inside `selection` a step volume change
/// moves, track by track: the notes, and the ties with a step volume. A
/// tie without one is left to follow the note it holds, unless the
/// selection holds nothing else: then its ties are what moves.
pub(crate) fn volume_cells(pattern: &Pattern, selection: Selection) -> Vec<(usize, usize)> {
    let cells = |keep: fn(&Step) -> bool| -> Vec<(usize, usize)> {
        pattern
            .tracks
            .iter()
            .enumerate()
            .take(selection.last_track + 1)
            .skip(selection.first_track)
            .flat_map(|(t, track)| {
                track
                    .steps
                    .iter()
                    .enumerate()
                    .take(selection.last_row + 1)
                    .skip(selection.first_row)
                    .filter(move |(_, step)| keep(step))
                    .map(move |(row, _)| (t, row))
            })
            .collect()
    };
    let cells_with_volume = cells(|step| {
        matches!(
            step,
            Step::Note { .. }
                | Step::Tie {
                    volume: Some(_),
                    ..
                }
        )
    });
    if !cells_with_volume.is_empty() {
        return cells_with_volume;
    }
    cells(|step| matches!(step, Step::Tie { .. }))
}

/// The commands that give every step of [`volume_cells`] inside
/// `selection` the step volume `map` makes of its current one, kept in
/// 0..=1 and rounded to hundredths. A step without a step volume starts
/// from what it plays at ([`plays_at`]). Bare [`Command::SetVolume`]s: the
/// caller brackets them in a gesture.
pub(crate) fn volume_changes(
    pattern: &Pattern,
    selection: Selection,
    map: impl Fn(f32) -> f32,
) -> Vec<Command> {
    volume_cells(pattern, selection)
        .into_iter()
        .map(|(t, row)| {
            let from = plays_at(&pattern.tracks[t], row);
            let volume = (map(from).clamp(0.0, 1.0) * 100.0).round() / 100.0;
            Command::SetVolume {
                track: t,
                row,
                volume,
            }
        })
        .collect()
}

/// The [`Command::SetCmd`]s that give each step inside `selection`
/// the step command `map` returns for it: `None` leaves the step alone,
/// `Some(None)` clears its command. Only real changes, so an empty list
/// means nothing to change. Bare commands: the caller brackets them in a
/// gesture.
pub(crate) fn command_changes(
    pattern: &Pattern,
    selection: Selection,
    map: impl Fn(&Step) -> Option<Option<StepCommand>>,
) -> Vec<Command> {
    let mut sets = Vec::new();
    for (track, t) in pattern
        .tracks
        .iter()
        .enumerate()
        .take(selection.last_track + 1)
        .skip(selection.first_track)
    {
        for (row, step) in t
            .steps
            .iter()
            .enumerate()
            .take(selection.last_row + 1)
            .skip(selection.first_row)
        {
            if let Some(cmd) = map(step)
                && cmd != step.cmd()
                && step.with_cmd(cmd).is_some()
            {
                sets.push(Command::SetCmd { track, row, cmd });
            }
        }
    }
    sets
}

/// `pattern` moved onto a grid of `to` steps a beat, and how many notes
/// the move lost. Each note keeps its place in its beat and how many beats
/// it lasts, rounded to the new grid; see [`regrid_steps`]. `None` when
/// `to` isn't a positive number.
pub(crate) fn regrid(pattern: &Pattern, to: f32) -> Option<(Pattern, usize)> {
    if !(to > 0.0 && to.is_finite()) {
        return None;
    }
    let from = pattern.steps_per_beat;
    let mut lost = 0;
    let mut regridded = pattern.clone();
    regridded.steps_per_beat = to;
    if to != from {
        for track in &mut regridded.tracks {
            let (steps, dropped) = regrid_steps(&track.steps, from, to);
            track.steps = steps;
            lost += dropped;
        }
    }
    Some((regridded, lost))
}

/// One track's steps moved from a grid of `from` steps a beat to one of
/// `to`, and how many notes were lost. A note at row `r` lands at
/// `r × to / from` rounded, and lasts (with ties) until its old end does,
/// at least one row. When two notes land on one row the one whose exact
/// place is nearer stays (the earlier on a tie); a note landing past
/// [`MAX_ROWS`] is lost too. The track's length scales the same way, and
/// ties before the first note (holding the loop's last note) stretch with
/// it.
pub(crate) fn regrid_steps(steps: &[Step], from: f32, to: f32) -> (Vec<Step>, usize) {
    let scale = to / from;
    let at = |row: usize| (row as f32 * scale).round() as usize;
    let len = at(steps.len()).clamp(1, MAX_ROWS);
    let mut out = vec![Step::REST; len];
    // Each note: where it lands, how far that is from its exact place,
    // where it ends, and the note.
    let mut placed: Vec<(usize, f32, usize, Step)> = Vec::new();
    let mut lost = 0;
    for (row, step) in steps.iter().enumerate() {
        let Step::Note { .. } = step else { continue };
        let end = (row + 1..steps.len())
            .find(|&r| !matches!(steps[r], Step::Tie { .. }))
            .unwrap_or(steps.len());
        let exact = row as f32 * scale;
        let start = at(row);
        let new_end = at(end).max(start + 1);
        if start >= len {
            lost += 1;
            continue;
        }
        match placed.last_mut() {
            Some(last) if last.0 == start => {
                lost += 1;
                let distance = (exact - start as f32).abs();
                if distance < last.1 {
                    *last = (start, distance, new_end, *step);
                }
            }
            _ => placed.push((start, (exact - start as f32).abs(), new_end, *step)),
        }
    }
    let leading = steps
        .iter()
        .take_while(|s| matches!(s, Step::Tie { .. }))
        .count();
    if leading > 0 && leading < steps.len() {
        for cell in out.iter_mut().take(at(leading)) {
            *cell = Step::TIE;
        }
    }
    for (i, &(start, _, end, note)) in placed.iter().enumerate() {
        let next = placed.get(i + 1).map_or(len, |p| p.0);
        out[start] = note;
        for cell in out.iter_mut().take(end.min(next)).skip(start + 1) {
            *cell = Step::TIE;
        }
    }
    // A tie keeps its step volume, slide and step command where its row
    // lands, if a tie is still there; a rest its step command, if a rest
    // is. A command's value stays as it was: a `HOP` names the same row.
    for (row, step) in steps.iter().enumerate() {
        let keeps = match step {
            Step::Tie { volume, slide, cmd } => {
                volume.is_some() || slide.is_some() || cmd.is_some()
            }
            Step::Rest { cmd } => cmd.is_some(),
            Step::Note { .. } => false,
        };
        if let Some(cell) = out.get_mut(at(row))
            && keeps
            && std::mem::discriminant(cell) == std::mem::discriminant(step)
        {
            *cell = *step;
        }
    }
    (out, lost)
}

/// Applies an option command. Options never touch the tracks.
fn set_option(pattern: &mut Pattern, option: Command) {
    let positive = |v: f32| v > 0.0 && v.is_finite();
    match option {
        Command::SetBpm(bpm) if positive(bpm) => pattern.bpm = bpm,
        Command::SetLoop(looping) => pattern.looping = looping,
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The band example's pattern files are written as the editor writes
    /// them, so opening one and saving it changes nothing.
    #[test]
    fn the_band_example_patterns_open_for_editing_unchanged() {
        let mut seen = 0;
        for entry in std::fs::read_dir("examples/band/patterns").unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let doc = load(&text).unwrap_or_else(|e| panic!("{}: {e:?}", path.display()));
            assert_eq!(save(&doc), text, "{}", path.display());
            seen += 1;
        }
        assert!(seen > 0, "the band example has pattern files");
    }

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
                    slide: None,
                    cmd: None
                },
                Step::REST,
                Step::Note {
                    midi: 48,
                    volume: None,
                    slide: None,
                    cmd: None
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
            "track `a` has a step with `glide`; the editor writes only `note`, `volume`, `cmd` and `slide`"
        );
        assert_eq!(
            reason(&file(r#"a = { { note = "C4", slide = 1 } }"#, LINK)),
            "track `a` has a step slide that is a number, not a boolean"
        );
        assert_eq!(
            reason(&file(r#"a = { { note = "-", slide = true } }"#, LINK)),
            "track `a` has a rest that slides, which pattern.compile refuses"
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
            .replace("      bass = require", "      [\"end\"] = require");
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

    /// Runs `text` as a pattern file in a real Lua VM with the engine API,
    /// `patches` as stub patch files, and compiles it with the real
    /// `pattern.compile`.
    fn compile_in_engine(text: &str, patches: &[(&str, &str)]) -> crate::pattern::Pattern {
        let _guard = crate::audio_engine::lock_engine_for_test();
        let lua = mlua::Lua::new();
        crate::api::setup_api_lua55(&lua);
        crate::api::engine::register_pattern_api(&lua).unwrap();
        let package: mlua::Table = lua.globals().get("package").unwrap();
        let preload: mlua::Table = package.get("preload").unwrap();
        for (name, source) in patches {
            let chunk = lua.load(*source).into_function().unwrap();
            preload.set(format!("instruments.{name}"), chunk).unwrap();
        }
        let file: mlua::Table = lua.load(text).eval().unwrap();
        let pattern: mlua::Table = lua.globals().get("pattern").unwrap();
        let compile: mlua::Function = pattern.get("compile").unwrap();
        let tracks: mlua::Value = file.get("tracks").unwrap();
        let opts: mlua::Table = file.get("opts").unwrap();
        let id: u64 = compile.call((tracks, opts)).unwrap();
        let handle = crate::pattern::PatternHandle::new(id);
        let compiled = crate::pattern_registry::compiled(handle).expect("compiled pattern");
        crate::pattern_registry::stop(handle);
        compiled
    }

    /// Engine acceptance: the saved text compiles through the real
    /// `pattern.compile` to the pattern the document describes, each
    /// track playing the patch its `require` links.
    #[test]
    fn saved_text_compiles_through_pattern_compile_to_the_document() {
        let stubs = [
            ("lead", "return { model = synth.CHIPTUNE, volume = 0.3 }"),
            ("bass", "return { model = synth.VA, volume = 0.6 }"),
            ("kit", "return { model = synth.HI_HAT, volume = 0.5 }"),
        ];
        for text in [STRINGS_FILE, TOKENS_FILE] {
            let doc = load(text).unwrap();
            let engine = compile_in_engine(&save(&doc), &stubs);
            assert_eq!(engine.bpm, doc.bpm);
            assert_eq!(engine.steps_per_beat, doc.steps_per_beat);
            assert_eq!(engine.looping, doc.looping);
            assert_eq!(engine.tracks.len(), doc.tracks.len());
            for track in &doc.tracks {
                let compiled = engine
                    .tracks
                    .iter()
                    .find(|t| t.name == track.name)
                    .expect("every track compiles");
                assert_eq!(compiled.steps, track.engine_steps(), "{}", track.name);
                let (_, stub) = stubs.iter().find(|(n, _)| *n == track.patch).unwrap();
                let volume: f32 = stub[stub.find("volume = ").unwrap() + 9..stub.len() - 2]
                    .parse()
                    .unwrap();
                assert_eq!(compiled.patch.volume, Some(volume), "{}", track.name);
            }
        }
        // One step checked against known values, not the conversion.
        let engine = compile_in_engine(TOKENS_FILE, &stubs);
        let drums = engine.tracks.iter().find(|t| t.name == "drums").unwrap();
        let crate::pattern::Step::Pitch(hz, params) = drums.steps[0] else {
            panic!("C3 is a note");
        };
        assert!((hz - 130.81).abs() < 0.01);
        assert_eq!(params.volume, Some(0.8));
    }

    /// The saved text after running `commands` on the pattern in `text`.
    fn edit(text: &str, commands: &[Command]) -> String {
        let mut doc = Document::new(load(text).unwrap());
        for c in commands {
            doc = apply(doc, c.clone());
        }
        save(doc.pattern())
    }

    #[test]
    fn undo_with_nothing_to_undo_changes_nothing() {
        assert_eq!(edit(TOKENS_FILE, &[Command::Undo]), TOKENS_FILE);
    }

    fn set(track: usize, row: usize, step: Step) -> Command {
        Command::Set { track, row, step }
    }

    #[test]
    fn setting_a_note_writes_it_with_its_step_volume() {
        let expected = TOKENS_FILE.replace(
            r#""A1", "-", "-""#,
            r#""A1", { note = "C#4", volume = 0.7 }, "-""#,
        );
        assert_eq!(
            edit(TOKENS_FILE, &[set(1, 1, Step::note(61, 0.7))]),
            expected
        );
        // At 1, the patch's level, it is bare.
        let expected = TOKENS_FILE.replace(r#""A1", "-", "-""#, r#""A1", "C#4", "-""#);
        assert_eq!(
            edit(TOKENS_FILE, &[set(1, 1, Step::note(61, 1.0))]),
            expected
        );
    }

    /// `STRINGS_FILE` as token arrays, with `lead`'s and `bass`'s first
    /// line given.
    fn strings_as_tokens(lead: &str, bass: &str) -> String {
        format!(
            r#"-- Pattern file written by the nekomata pattern editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {{
  tracks = {{
    lead = {{
      {lead},
      "G#4", "-", "-", "-",
    }},
    bass = {{
      {bass},
    }},
  }},
  opts = {{
    bpm = 132,
    steps_per_beat = 4,
    loop = true,
    instruments = {{
      lead = require("instruments.lead"),
      bass = require("instruments.bass"),
    }},
  }},
}}
"#
        )
    }

    #[test]
    fn setting_a_rest_writes_every_track_as_a_token_array() {
        assert_eq!(
            edit(STRINGS_FILE, &[set(0, 2, Step::REST)]),
            strings_as_tokens(r#""C4", "-", "-", "&""#, r#""C2", "&", "-", "C2""#)
        );
    }

    #[test]
    fn setting_a_tie_writes_it_as_an_ampersand() {
        assert_eq!(
            edit(STRINGS_FILE, &[set(1, 2, Step::TIE)]),
            strings_as_tokens(r#""C4", "-", "E4", "&""#, r#""C2", "&", "&", "C2""#)
        );
    }

    #[test]
    fn setting_a_step_to_what_it_already_is_or_outside_the_tracks_changes_nothing() {
        assert_eq!(edit(STRINGS_FILE, &[set(0, 1, Step::REST)]), STRINGS_FILE);
        assert_eq!(edit(STRINGS_FILE, &[set(0, 8, Step::REST)]), STRINGS_FILE);
        assert_eq!(edit(STRINGS_FILE, &[set(2, 0, Step::REST)]), STRINGS_FILE);
    }

    #[test]
    fn redo_puts_back_what_undo_took_one_gesture_at_a_time() {
        let c5 = Step::Note {
            midi: 72,
            volume: Some(1.0),
            slide: None,
            cmd: None,
        };
        let edits = [set(1, 1, Step::TIE), set(1, 2, c5)];
        let both = edit(TOKENS_FILE, &edits);
        let mut commands = edits.to_vec();
        commands.extend([Command::Undo, Command::Undo, Command::Redo]);
        assert_eq!(edit(TOKENS_FILE, &commands), edit(TOKENS_FILE, &edits[..1]));
        commands.push(Command::Redo);
        assert_eq!(edit(TOKENS_FILE, &commands), both);
        // Nothing left to redo.
        commands.push(Command::Redo);
        assert_eq!(edit(TOKENS_FILE, &commands), both);
    }

    #[test]
    fn a_new_edit_after_undo_clears_redo() {
        let commands = [
            set(1, 1, Step::TIE),
            Command::Undo,
            set(1, 3, Step::TIE),
            Command::Redo,
        ];
        assert_eq!(
            edit(TOKENS_FILE, &commands),
            edit(TOKENS_FILE, &[set(1, 3, Step::TIE)])
        );
    }

    #[test]
    fn a_patch_rename_reaches_what_redo_puts_back() {
        let doc = Document::new(load(TOKENS_FILE).unwrap());
        let doc = apply(doc, set(1, 1, Step::TIE));
        let doc = apply(doc, Command::Undo);
        let doc = apply(
            doc,
            Command::RewriteInstrumentLink {
                old: "kit".into(),
                new: "drums".into(),
            },
        );
        let doc = apply(doc, Command::Redo);
        assert!(doc.pattern().tracks.iter().all(|t| t.patch == "drums"));
    }

    #[test]
    fn one_undo_takes_back_one_gesture() {
        let c5 = Step::Note {
            midi: 72,
            volume: Some(1.0),
            slide: None,
            cmd: None,
        };
        // Two single-command gestures: one undo leaves the first.
        let once = edit(TOKENS_FILE, &[set(1, 1, Step::TIE)]);
        assert_eq!(
            edit(
                TOKENS_FILE,
                &[set(1, 1, Step::TIE), set(1, 2, c5), Command::Undo]
            ),
            once
        );
        // A gesture of two sets: one undo takes both back.
        assert_eq!(
            edit(
                TOKENS_FILE,
                &[
                    Command::Begin,
                    set(1, 1, Step::TIE),
                    set(1, 2, c5),
                    Command::End,
                    Command::Undo
                ]
            ),
            TOKENS_FILE
        );
        // Undo back to an untouched step-string file writes it as before.
        assert_eq!(
            edit(STRINGS_FILE, &[set(0, 2, Step::REST), Command::Undo]),
            STRINGS_FILE
        );
    }

    #[test]
    fn edited_text_still_compiles_through_pattern_compile() {
        let stubs = [
            ("lead", "return { model = synth.CHIPTUNE, volume = 0.3 }"),
            ("bass", "return { model = synth.VA, volume = 0.6 }"),
        ];
        let mut doc = Document::new(load(STRINGS_FILE).unwrap());
        for c in [
            set(
                0,
                0,
                Step::Note {
                    midi: 64,
                    volume: Some(0.5),
                    slide: None,
                    cmd: None,
                },
            ),
            set(0, 1, Step::TIE),
            set(1, 0, Step::REST),
        ] {
            doc = apply(doc, c);
        }
        let engine = compile_in_engine(&save(doc.pattern()), &stubs);
        for track in &doc.pattern().tracks {
            let compiled = engine.tracks.iter().find(|t| t.name == track.name).unwrap();
            assert_eq!(compiled.steps, track.engine_steps(), "{}", track.name);
        }
        let lead = engine.tracks.iter().find(|t| t.name == "lead").unwrap();
        assert!(matches!(
            lead.steps[..2],
            [crate::pattern::Step::Pitch(_, p), crate::pattern::Step::Tie { .. }] if p.volume == Some(0.5)
        ));
    }

    /// `STRINGS_FILE` after `commands`, as step names (`C4`, `-`, `&`) per
    /// track.
    fn rows(commands: &[Command]) -> Vec<String> {
        let mut doc = Document::new(load(STRINGS_FILE).unwrap());
        for c in commands {
            doc = apply(doc, c.clone());
        }
        doc.pattern()
            .tracks
            .iter()
            .map(|t| {
                t.steps
                    .iter()
                    .map(|s| match *s {
                        Step::Note { midi, .. } => note_name(midi),
                        Step::Rest { .. } => "-".into(),
                        Step::Tie { .. } => "&".into(),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    #[test]
    fn insert_shifts_the_steps_below_down_and_wraps_the_last_into_the_cursor_row() {
        let insert = |row| Command::Insert { track: 0, row };
        assert_eq!(rows(&[insert(1)]), ["C4 - - E4 & G#4 - -", "C2 & - C2"]);
        assert_eq!(rows(&[insert(0)]), ["- C4 - E4 & G#4 - -", "C2 & - C2"]);
        // At the last step the track doesn't change.
        assert_eq!(rows(&[insert(7)]), rows(&[]));
        assert_eq!(edit(STRINGS_FILE, &[insert(7)]), STRINGS_FILE);
        // Past the track's end, nothing.
        assert_eq!(edit(STRINGS_FILE, &[insert(8)]), STRINGS_FILE);
    }

    #[test]
    fn delete_pulls_the_steps_below_up_and_fills_the_end_with_a_rest() {
        let delete = |row| Command::Delete { track: 0, row };
        assert_eq!(rows(&[delete(0)]), ["- E4 & G#4 - - - -", "C2 & - C2"]);
        assert_eq!(rows(&[delete(4)]), ["C4 - E4 & - - - -", "C2 & - C2"]);
        // The last step becomes a rest.
        assert_eq!(
            rows(&[Command::Delete { track: 1, row: 3 }]),
            ["C4 - E4 & G#4 - - -", "C2 & - -"]
        );
        // A rest at the end already: nothing changes.
        assert_eq!(edit(STRINGS_FILE, &[delete(7)]), STRINGS_FILE);
        assert_eq!(edit(STRINGS_FILE, &[delete(8)]), STRINGS_FILE);
    }

    fn transpose(track: usize, row: usize, semitones: i32) -> Command {
        Command::Transpose {
            track,
            row,
            semitones,
        }
    }

    #[test]
    fn transpose_moves_a_note_by_a_semitone_or_an_octave() {
        assert_eq!(
            rows(&[transpose(0, 0, 1), transpose(0, 2, -1)]),
            ["C#4 - D#4 & G#4 - - -", "C2 & - C2"]
        );
        assert_eq!(
            rows(&[transpose(0, 4, 12), transpose(1, 3, -12)]),
            ["C4 - E4 & G#5 - - -", "C2 & - C1"]
        );
    }

    #[test]
    fn transpose_keeps_the_step_volume() {
        let file = edit(TOKENS_FILE, &[transpose(0, 0, 2)]);
        assert!(file.contains(r#"{ note = "D3", volume = 0.8 }"#), "{file}");
    }

    #[test]
    fn transpose_leaves_rests_ties_and_notes_at_the_range_s_ends_alone() {
        for row in [1, 3] {
            assert_eq!(edit(STRINGS_FILE, &[transpose(0, row, 1)]), STRINGS_FILE);
        }
        assert_eq!(edit(STRINGS_FILE, &[transpose(0, 9, 1)]), STRINGS_FILE);
        // The range is C0 to B8: a note that would leave it stays put.
        let low = edit(STRINGS_FILE, &[transpose(1, 0, -24)]);
        assert_eq!(edit(&low, &[transpose(1, 0, -1)]), low);
        let high = STRINGS_FILE.replace("G#4", "B8");
        assert_eq!(edit(&high, &[transpose(0, 4, 1)]), high);
    }

    fn set_end(track: usize, row: usize) -> Command {
        Command::SetEnd { track, row }
    }

    #[test]
    fn setting_the_end_past_a_track_lengthens_it_with_rests() {
        assert_eq!(
            rows(&[set_end(1, 5)]),
            ["C4 - E4 & G#4 - - -", "C2 & - C2 - -"]
        );
        // Not past the longest step count.
        assert_eq!(rows(&[set_end(1, 100)])[1].split(' ').count(), MAX_ROWS);
    }

    #[test]
    fn setting_the_end_inside_a_track_shortens_it_and_undo_restores_the_steps() {
        assert_eq!(rows(&[set_end(0, 2)]), ["C4 - E4", "C2 & - C2"]);
        assert_eq!(
            edit(STRINGS_FILE, &[set_end(0, 2), Command::Undo]),
            STRINGS_FILE
        );
        // At the track's last step: nothing changes.
        assert_eq!(edit(STRINGS_FILE, &[set_end(1, 3)]), STRINGS_FILE);
        assert_eq!(edit(STRINGS_FILE, &[set_end(2, 3)]), STRINGS_FILE);
    }

    #[test]
    fn undo_and_redo_keep_the_cut_steps_with_their_track() {
        let lead = "C4 - E4 & G#4 - - -";
        let remove = Command::RemoveTrack { track: 0 };
        let removed = [set_end(0, 0), remove, Command::Undo, Command::Redo];
        let mut commands = removed.to_vec();
        commands.extend([Command::Undo, set_end(0, 7)]);
        assert_eq!(rows(&commands)[0], lead, "the removal undone");
        let renamed = [set_end(0, 0), rename_track(0, "melody")];
        let mut commands = renamed.to_vec();
        commands.extend([Command::Undo, Command::Redo, set_end(0, 7)]);
        assert_eq!(rows(&commands)[0], lead, "the rename redone");
        commands.extend([Command::Undo, Command::Undo, set_end(0, 7)]);
        assert_eq!(rows(&commands)[0], lead, "the rename undone");
    }

    #[test]
    fn tracks_of_different_lengths_compile_and_loop_on_their_own() {
        let stubs = [
            ("lead", "return { model = synth.CHIPTUNE }"),
            ("bass", "return { model = synth.VA }"),
        ];
        let mut doc = Document::new(load(STRINGS_FILE).unwrap());
        for c in [set_end(0, 5), set_end(1, 11)] {
            doc = apply(doc, c);
        }
        let engine = compile_in_engine(&save(doc.pattern()), &stubs);
        let len = |name| {
            let track = engine.tracks.iter().find(|t| t.name == name).unwrap();
            track.steps.len()
        };
        assert_eq!((len("lead"), len("bass")), (6, 12));
    }

    #[test]
    fn setting_the_options_writes_them_and_keeps_step_strings() {
        let expected = STRINGS_FILE
            .replace("bpm = 132", "bpm = 90.5")
            .replace("loop = true", "loop = false");
        let commands = [Command::SetBpm(90.5), Command::SetLoop(false)];
        assert_eq!(edit(STRINGS_FILE, &commands), expected);
    }

    #[test]
    fn options_that_are_not_positive_or_unchanged_change_nothing() {
        for c in [
            Command::SetBpm(0.0),
            Command::SetBpm(-3.0),
            Command::SetBpm(f32::NAN),
            Command::Regrid(0.0),
            Command::Regrid(4.0),
            Command::SetBpm(132.0),
            Command::SetLoop(true),
        ] {
            let doc = apply(Document::new(load(STRINGS_FILE).unwrap()), c.clone());
            assert_eq!(save(doc.pattern()), STRINGS_FILE, "{c:?}");
            // Nothing changed, so nothing to undo.
            assert_eq!(apply(doc.clone(), Command::Undo), doc);
        }
    }

    #[test]
    fn a_turn_of_the_bpm_encoder_is_one_undo() {
        let commands = [
            Command::Begin,
            Command::SetBpm(133.0),
            Command::SetBpm(140.0),
            Command::End,
        ];
        let turned = edit(TOKENS_FILE, &commands);
        assert!(turned.contains("bpm = 140,"));
        let mut undone = commands.to_vec();
        undone.push(Command::Undo);
        assert_eq!(edit(TOKENS_FILE, &undone), TOKENS_FILE);
    }

    /// Engine acceptance: the options the editor sets are the ones the real
    /// `pattern.compile` plays.
    #[test]
    fn set_options_compile_through_pattern_compile() {
        let stubs = [
            ("lead", "return { model = synth.CHIPTUNE, volume = 0.3 }"),
            ("bass", "return { model = synth.VA, volume = 0.6 }"),
        ];
        let text = edit(
            STRINGS_FILE,
            &[
                Command::SetBpm(97.25),
                Command::Regrid(3.0),
                Command::SetLoop(false),
            ],
        );
        let engine = compile_in_engine(&text, &stubs);
        assert_eq!(engine.bpm, 97.25);
        assert_eq!(engine.steps_per_beat, 3.0);
        assert!(!engine.looping);
    }

    /// A pattern file with the given tracks section lines and links, as
    /// the editor writes it (four token entries a line).
    fn tokens_file(tracks: &str, links: &str) -> String {
        format!(
            "-- Pattern file written by the nekomata pattern editor.\n\
             -- Hand edits that aren't plain data are lost when the editor saves.\n\
             return {{\n  tracks = {{\n{tracks}  }},\n  opts = {{\n    bpm = 132,\n    \
             steps_per_beat = 4,\n    loop = true,\n    instruments = {{\n{links}    }},\n  }},\n}}\n"
        )
    }

    const LEAD_TOKENS: &str = "    lead = {\n      \"C4\", \"-\", \"E4\", \"&\",\n      \"G#4\", \"-\", \"-\", \"-\",\n    },\n";
    const BASS_TOKENS: &str = "    bass = {\n      \"C2\", \"&\", \"-\", \"C2\",\n    },\n";
    const LEAD_LINK: &str = "      lead = require(\"instruments.lead\"),\n";
    const BASS_LINK: &str = "      bass = require(\"instruments.bass\"),\n";
    const RESTS_16: &str = "      \"-\", \"-\", \"-\", \"-\",\n      \"-\", \"-\", \"-\", \"-\",\n      \"-\", \"-\", \"-\", \"-\",\n      \"-\", \"-\", \"-\", \"-\",\n";

    fn add_track(patch: &str) -> Command {
        Command::AddTrack {
            patch: patch.into(),
        }
    }

    #[test]
    fn adding_a_track_appends_a_bar_of_rests_named_after_its_patch() {
        assert_eq!(
            edit(STRINGS_FILE, &[add_track("pad")]),
            tokens_file(
                &format!("{LEAD_TOKENS}{BASS_TOKENS}    pad = {{\n{RESTS_16}    }},\n"),
                &format!("{LEAD_LINK}{BASS_LINK}      pad = require(\"instruments.pad\"),\n"),
            )
        );
    }

    #[test]
    fn a_second_track_on_a_patch_gets_a_numbered_name() {
        let names = |text: &str| -> Vec<String> {
            load(text)
                .unwrap()
                .tracks
                .iter()
                .map(|t| t.name.clone())
                .collect()
        };
        let text = edit(STRINGS_FILE, &[add_track("bass"), add_track("bass")]);
        assert_eq!(names(&text), ["lead", "bass", "bass_2", "bass_3"]);
        let pattern = load(&text).unwrap();
        assert!(pattern.tracks[1..].iter().all(|t| t.patch == "bass"));
    }

    #[test]
    fn a_new_tracks_name_is_a_valid_track_name_even_when_its_patch_name_isnt() {
        let names = |commands: &[Command]| -> Vec<String> {
            let text = edit(STRINGS_FILE, commands);
            let pattern = load(&text).unwrap();
            for (i, t) in pattern.tracks.iter().enumerate() {
                assert_eq!(track_name_problem(&pattern, i, &t.name), None, "{}", t.name);
            }
            pattern.tracks[2..].iter().map(|t| t.name.clone()).collect()
        };
        assert_eq!(
            names(&[
                add_track("bass-2"),
                add_track("bass-2"),
                add_track("bass-2")
            ]),
            ["bass_2", "bass_2_2", "bass_2_3"]
        );
        assert_eq!(
            names(&[add_track("Pad"), add_track("2nd"), add_track("end")]),
            ["pad", "_2nd", "_end"]
        );
    }

    #[test]
    fn a_pattern_holds_eight_tracks_at_most() {
        let eight: Vec<Command> = (0..6).map(|_| add_track("pad")).collect();
        let full = edit(STRINGS_FILE, &eight);
        assert_eq!(load(&full).unwrap().tracks.len(), MAX_TRACKS);
        assert_eq!(edit(&full, &[add_track("pad")]), full);
    }

    #[test]
    fn a_track_needs_a_patch_name_require_can_link() {
        assert_eq!(edit(STRINGS_FILE, &[add_track("low pad")]), STRINGS_FILE);
        assert_eq!(edit(STRINGS_FILE, &[add_track("")]), STRINGS_FILE);
    }

    fn rename_track(track: usize, name: &str) -> Command {
        Command::RenameTrack {
            track,
            name: name.into(),
        }
    }

    #[test]
    fn renaming_a_track_renames_its_key_and_its_link_in_place() {
        assert_eq!(
            edit(STRINGS_FILE, &[rename_track(0, "melody")]),
            tokens_file(
                &format!("{}{BASS_TOKENS}", LEAD_TOKENS.replace("lead", "melody")),
                &format!("      melody = require(\"instruments.lead\"),\n{BASS_LINK}"),
            )
        );
    }

    #[test]
    fn a_track_name_that_is_taken_or_not_a_lua_name_is_refused() {
        let pattern = load(STRINGS_FILE).unwrap();
        assert_eq!(track_name_problem(&pattern, 0, "lead_2"), None);
        assert_eq!(track_name_problem(&pattern, 0, "lead"), None);
        assert_eq!(
            track_name_problem(&pattern, 0, "bass").as_deref(),
            Some("a track named bass already exists")
        );
        for bad in ["", "2nd", "Lead", "lead-1", "end"] {
            assert_eq!(
                track_name_problem(&pattern, 0, bad),
                Some(format!(
                    "\"{bad}\" isn't a track name: use lowercase letters, digits and _"
                ))
            );
            assert_eq!(edit(STRINGS_FILE, &[rename_track(0, bad)]), STRINGS_FILE);
        }
        assert_eq!(edit(STRINGS_FILE, &[rename_track(0, "bass")]), STRINGS_FILE);
    }

    #[test]
    fn removing_a_track_keeps_the_others_in_order() {
        let three = edit(STRINGS_FILE, &[add_track("pad")]);
        assert_eq!(
            edit(&three, &[Command::RemoveTrack { track: 1 }]),
            tokens_file(
                &format!("{LEAD_TOKENS}    pad = {{\n{RESTS_16}    }},\n"),
                &format!("{LEAD_LINK}      pad = require(\"instruments.pad\"),\n"),
            )
        );
        assert_eq!(
            edit(STRINGS_FILE, &[Command::RemoveTrack { track: 2 }]),
            STRINGS_FILE
        );
    }

    #[test]
    fn removing_every_track_leaves_an_empty_pattern() {
        let none = edit(
            STRINGS_FILE,
            &[
                Command::RemoveTrack { track: 0 },
                Command::RemoveTrack { track: 0 },
            ],
        );
        assert!(load(&none).unwrap().tracks.is_empty());
    }

    fn set_patch(track: usize, patch: &str) -> Command {
        Command::SetPatch {
            track,
            patch: patch.into(),
        }
    }

    #[test]
    fn setting_a_patch_relinks_one_track_and_two_tracks_may_share_a_patch() {
        assert_eq!(
            edit(STRINGS_FILE, &[set_patch(0, "bass")]),
            tokens_file(
                &format!("{LEAD_TOKENS}{BASS_TOKENS}"),
                &format!("      lead = require(\"instruments.bass\"),\n{BASS_LINK}"),
            )
        );
        assert_eq!(edit(STRINGS_FILE, &[set_patch(0, "lead")]), STRINGS_FILE);
        assert_eq!(edit(STRINGS_FILE, &[set_patch(0, "a.b")]), STRINGS_FILE);
    }

    #[test]
    fn track_edits_undo_one_at_a_time() {
        let added = edit(STRINGS_FILE, &[add_track("pad")]);
        assert_eq!(
            edit(
                STRINGS_FILE,
                &[add_track("pad"), rename_track(2, "keys"), Command::Undo]
            ),
            added
        );
        assert_eq!(
            edit(
                STRINGS_FILE,
                &[
                    Command::RemoveTrack { track: 0 },
                    set_patch(0, "lead"),
                    Command::Undo,
                    Command::Undo
                ]
            ),
            STRINGS_FILE
        );
    }

    fn rewrite(old: &str, new: &str) -> Command {
        Command::RewriteInstrumentLink {
            old: old.into(),
            new: new.into(),
        }
    }

    #[test]
    fn rewriting_a_patch_link_updates_every_track_on_it_as_the_file_rewrite_does() {
        // Both `drums` and `bass` link `kit`.
        let rewritten = edit(TOKENS_FILE, &[rewrite("kit", "drum_kit")]);
        assert_eq!(
            rewritten,
            TOKENS_FILE.replace("instruments.kit", "instruments.drum_kit")
        );
        assert_eq!(
            Some(rewritten),
            super::super::patch_rename::rewrite_links(TOKENS_FILE, "kit", "drum_kit")
        );
        // Only exact names: `lead` is not `lead_2`, and a step-string file
        // keeps its form.
        assert_eq!(
            edit(STRINGS_FILE, &[rewrite("lea", "x"), rewrite("bass", "sub")]),
            STRINGS_FILE.replace("instruments.bass", "instruments.sub")
        );
    }

    #[test]
    fn a_rewritten_patch_link_is_not_undone_and_holds_through_undo() {
        // The patch file was renamed on disk; undo must never bring back a
        // link to the old name.
        let text = edit(
            TOKENS_FILE,
            &[
                set(1, 1, Step::TIE),
                rewrite("kit", "drum_kit"),
                Command::Undo,
                Command::Undo,
            ],
        );
        assert_eq!(
            text,
            TOKENS_FILE.replace("instruments.kit", "instruments.drum_kit")
        );
    }

    #[test]
    fn a_new_pattern_has_no_tracks_and_the_engine_runs_its_file() {
        let text = save(&new_pattern());
        let pattern = load(&text).unwrap();
        assert!(pattern.tracks.is_empty());
        assert_eq!(pattern, new_pattern());
        // Once it has a track it compiles through the real pattern.compile.
        let mut doc = Document::new(pattern);
        doc = apply(doc, add_track("lead"));
        let engine = compile_in_engine(
            &save(doc.pattern()),
            &[("lead", "return { model = synth.CHIPTUNE }")],
        );
        assert_eq!(engine.bpm, 120.0);
        assert_eq!(engine.steps_per_beat, 4.0);
        assert!(engine.looping);
        assert_eq!(
            engine.tracks[0].steps,
            doc.pattern().tracks[0].engine_steps()
        );
    }

    #[test]
    fn a_gesture_is_open_between_begin_and_end() {
        let doc = apply(Document::new(load(TOKENS_FILE).unwrap()), Command::Begin);
        assert!(doc.in_gesture());
        let doc = apply(doc, Command::End);
        assert!(!doc.in_gesture());
        assert_eq!(save(doc.pattern()), TOKENS_FILE);
    }

    #[test]
    fn a_selection_spans_its_two_corners_whichever_way_it_was_drawn() {
        let down_right = Selection::between((0, 1), (2, 5));
        assert_eq!(Selection::between((2, 5), (0, 1)), down_right);
        assert_eq!(Selection::between((2, 1), (0, 5)), down_right);
        assert_eq!(
            down_right,
            Selection {
                first_track: 0,
                last_track: 2,
                first_row: 1,
                last_row: 5
            }
        );
        assert!(down_right.contains((1, 3)));
        assert!(down_right.contains((2, 5)));
        assert!(!down_right.contains((3, 3)));
        assert!(!down_right.contains((1, 0)));
        assert_eq!(Selection::cell((1, 4)), Selection::between((1, 4), (1, 4)));
    }

    /// The saved text after copying `selection` and pasting it at `at`.
    fn copy_paste(selection: Selection, at: (usize, usize)) -> String {
        let clip = copy(&load(TOKENS_FILE).unwrap(), selection);
        edit(TOKENS_FILE, &paste(&clip, at))
    }

    #[test]
    fn a_pasted_block_keeps_its_shape_and_clips_at_each_tracks_end() {
        // Rows 0-1 of both tracks, pasted at row 3: drums takes both rows,
        // bass (4 steps) only the first.
        let pasted = copy_paste(Selection::between((0, 0), (1, 1)), (0, 3));
        assert_eq!(
            pasted,
            TOKENS_FILE
                .replace(
                    r#""C3", "&",
      { note = "D#3", volume = 0.25 }, "-","#,
                    r#""C3", { note = "C3", volume = 0.8 },
      "-", "-","#
                )
                .replace(r#""A1", "-", "-", "-","#, r#""A1", "-", "-", "A1","#)
        );
    }

    #[test]
    fn columns_pasted_past_the_last_track_are_dropped() {
        // Both tracks' first row, pasted on bass: drums's step lands on bass,
        // bass's would be a third track.
        let pasted = copy_paste(Selection::between((0, 0), (1, 0)), (1, 2));
        assert_eq!(
            pasted,
            TOKENS_FILE.replace(
                r#""A1", "-", "-", "-","#,
                r#""A1", "-", { note = "C3", volume = 0.8 }, "-","#
            )
        );
    }

    #[test]
    fn a_whole_track_copies_onto_another() {
        let pasted = copy_paste(Selection::between((1, 0), (1, 3)), (0, 0));
        assert_eq!(
            pasted,
            TOKENS_FILE.replace(
                r#"{ note = "C3", volume = 0.8 }, "-", "C3", "&","#,
                r#""A1", "-", "-", "-","#
            )
        );
    }

    #[test]
    fn a_paste_is_one_gesture_for_undo() {
        let clip = copy(
            &load(TOKENS_FILE).unwrap(),
            Selection::between((0, 0), (1, 1)),
        );
        let mut commands = paste(&clip, (0, 2));
        commands.push(Command::Undo);
        assert_eq!(edit(TOKENS_FILE, &commands), TOKENS_FILE);
    }

    #[test]
    fn filling_a_selection_with_rests_clears_it_in_one_gesture() {
        let fill = Command::Fill {
            selection: Selection::between((0, 2), (1, 5)),
            step: Step::REST,
        };
        // bass's rows 2-3 are rests already, and it has no rows 4-5.
        assert_eq!(
            edit(TOKENS_FILE, std::slice::from_ref(&fill)),
            TOKENS_FILE.replace(
                r#""C3", "&",
      { note = "D#3", volume = 0.25 }, "-","#,
                r#""-", "-",
      "-", "-","#
            )
        );
        assert_eq!(edit(TOKENS_FILE, &[fill, Command::Undo]), TOKENS_FILE);
    }

    fn set_volume(track: usize, row: usize, volume: f32) -> Command {
        Command::SetVolume { track, row, volume }
    }

    #[test]
    fn setting_a_step_volume_gives_a_note_one_or_replaces_it() {
        // drums row 2 has no step volume; row 4 has 0.25.
        assert_eq!(
            edit(TOKENS_FILE, &[set_volume(0, 2, 0.5), set_volume(0, 4, 0.9)]),
            TOKENS_FILE.replace(
                r#""C3", "&",
      { note = "D#3", volume = 0.25 },"#,
                r#"{ note = "C3", volume = 0.5 }, "&",
      { note = "D#3", volume = 0.9 },"#
            )
        );
    }

    #[test]
    fn rests_have_no_step_volume_to_set() {
        assert_eq!(edit(TOKENS_FILE, &[set_volume(0, 1, 0.5)]), TOKENS_FILE);
    }

    #[test]
    fn a_tie_with_a_step_volume_loads_and_saves_to_identical_text() {
        let text = TOKENS_FILE.replace(
            r#""C3", "&","#,
            r#""C3", { note = "&", volume = 0.4, slide = true },"#,
        );
        let pattern = load(&text).unwrap();
        assert_eq!(
            pattern.tracks[0].steps[3],
            Step::Tie {
                volume: Some(0.4),
                slide: Some(true),
                cmd: None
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
                    slide: None,
                    cmd: cmd(CommandType::Del, 2)
                },
                Step::Rest {
                    cmd: cmd(CommandType::Kil, 3)
                },
                Step::Note {
                    midi: 48,
                    volume: None,
                    slide: None,
                    cmd: cmd(CommandType::Off, 1)
                },
                Step::Tie {
                    volume: Some(0.5),
                    slide: None,
                    cmd: cmd(CommandType::Arp, 0x37)
                },
            ]
        );
        assert_eq!(save(&pattern), text);
    }

    fn set_cmd(track: usize, row: usize, text: Option<&str>) -> Command {
        use crate::step_command::StepCommand;
        // Parsed as on a note: the edit itself checks the step's kind.
        let cmd = text.map(|t| StepCommand::parse(t, crate::step_command::StepKind::Note).unwrap());
        Command::SetCmd { track, row, cmd }
    }

    #[test]
    fn setting_a_step_command_writes_it_after_the_volume() {
        assert_eq!(
            edit(
                TOKENS_FILE,
                &[set_cmd(0, 0, Some("DEL02")), set_cmd(0, 1, Some("KIL03"))]
            ),
            TOKENS_FILE.replace(
                r#"{ note = "C3", volume = 0.8 }, "-","#,
                r#"{ note = "C3", volume = 0.8, cmd = "DEL02" }, { note = "-", cmd = "KIL03" },"#,
            )
        );
    }

    #[test]
    fn a_step_command_the_step_does_not_allow_changes_nothing() {
        // PSL glides into a note: a rest or a tie can't take it.
        assert_eq!(
            edit(
                TOKENS_FILE,
                &[set_cmd(0, 1, Some("PSL03")), set_cmd(0, 3, Some("RET83"))]
            ),
            TOKENS_FILE
        );
        assert_eq!(
            edit(TOKENS_FILE, &[set_cmd(0, 99, Some("KIL03"))]),
            TOKENS_FILE
        );
    }

    #[test]
    fn clearing_step_commands_keeps_the_rest_of_each_step() {
        let cleared = edit(
            &commands_file(),
            &[0, 1, 2, 3].map(|row| set_cmd(0, row, None)),
        );
        assert_eq!(
            cleared,
            TOKENS_FILE.replace(r#""C3", "&","#, r#""C3", { note = "&", volume = 0.5 },"#)
        );
    }

    #[test]
    fn a_step_command_edit_undoes_and_redoes() {
        let set = set_cmd(0, 1, Some("KIL03"));
        assert_eq!(
            edit(TOKENS_FILE, &[set.clone(), Command::Undo]),
            TOKENS_FILE
        );
        assert_eq!(
            edit(TOKENS_FILE, &[set.clone(), Command::Undo, Command::Redo]),
            edit(TOKENS_FILE, &[set])
        );
    }

    #[test]
    fn step_commands_compile_through_pattern_compile_to_the_document() {
        let text = commands_file();
        let engine = compile_in_engine(&text, &[("kit", "return { volume = 0.5 }")]);
        let drums = engine.tracks.iter().find(|t| t.name == "drums").unwrap();
        assert_eq!(drums.steps, load(&text).unwrap().tracks[0].engine_steps());
    }

    #[test]
    fn a_step_command_pattern_compile_refuses_opens_read_only_with_its_reason() {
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
    fn a_ties_step_volume_compiles_through_pattern_compile() {
        let text = edit(TOKENS_FILE, &[set_volume(0, 3, 0.3)]);
        let engine = compile_in_engine(&text, &[("kit", "return { volume = 0.5 }")]);
        let drums = engine.tracks.iter().find(|t| t.name == "drums").unwrap();
        assert_eq!(
            drums.steps[3],
            crate::pattern::Step::Tie {
                slide: false,
                volume: Some(0.3),
                cmd: None
            }
        );
    }

    #[test]
    fn setting_a_ties_step_volume_writes_a_tie_table() {
        // drums row 3 is a bare tie.
        assert_eq!(
            edit(TOKENS_FILE, &[set_volume(0, 3, 0.8)]),
            TOKENS_FILE.replace(r#""C3", "&","#, r#""C3", { note = "&", volume = 0.8 },"#)
        );
    }

    #[test]
    fn a_note_at_1_is_saved_bare_and_a_tie_at_1_keeps_its_volume() {
        // 1 is the patch's level, which a bare note plays at; a bare tie
        // would follow the note it holds instead.
        assert_eq!(
            edit(TOKENS_FILE, &[set_volume(0, 0, 1.0), set_volume(0, 3, 1.0)]),
            TOKENS_FILE.replace(
                r#"{ note = "C3", volume = 0.8 }, "-", "C3", "&","#,
                r#""C3", "-", "C3", { note = "&", volume = 1 },"#
            )
        );
        let loaded = TOKENS_FILE.replace("volume = 0.8", "volume = 1");
        assert_eq!(
            save(&load(&loaded).unwrap()),
            TOKENS_FILE.replace(r#"{ note = "C3", volume = 0.8 }"#, r#""C3""#)
        );
    }

    #[test]
    fn a_step_volume_outside_0_to_1_is_refused() {
        for (bad, got) in [("1.5", "1.5"), ("-0.1", "-0.1"), (r#""loud""#, "a string")] {
            let text = TOKENS_FILE.replace("volume = 0.8", &format!("volume = {bad}"));
            assert_eq!(
                reason(&text),
                format!("track `drums`: step 1: volume must be a number from 0 to 1, got {got}")
            );
        }
    }

    #[test]
    fn a_step_volume_stays_between_0_and_1() {
        assert_eq!(
            edit(
                TOKENS_FILE,
                &[set_volume(0, 0, 1.5), set_volume(0, 2, -1.0)]
            ),
            TOKENS_FILE
                .replace(r#"{ note = "C3", volume = 0.8 }"#, r#""C3""#)
                .replace(r#""C3", "&""#, r#"{ note = "C3", volume = 0 }, "&""#)
        );
    }

    #[test]
    fn setting_a_step_volume_on_a_step_string_file_writes_token_arrays() {
        let edited = edit(STRINGS_FILE, &[set_volume(0, 0, 0.5)]);
        assert!(edited.contains(r#"{ note = "C4", volume = 0.5 }, "-", "E4", "&","#));
    }

    #[test]
    fn an_unchanged_step_volume_leaves_a_step_string_file_alone() {
        // A rest has no step volume, so the step strings stay; likewise a
        // note set to the volume it already has.
        let doc = apply(
            Document::new(load(STRINGS_FILE).unwrap()),
            set_volume(0, 1, 0.5),
        );
        assert_eq!(save(doc.pattern()), STRINGS_FILE);
        assert_eq!(edit(TOKENS_FILE, &[set_volume(0, 0, 0.8)]), TOKENS_FILE);
    }

    /// The saved text after setting drums's row 4 to 0.4, then
    /// interpolating `selection`.
    fn interpolated(selection: Selection) -> String {
        let mut doc = Document::new(load(TOKENS_FILE).unwrap());
        doc = apply(doc, set_volume(0, 4, 0.4));
        for c in interpolate(doc.pattern(), selection) {
            doc = apply(doc, c);
        }
        save(doc.pattern())
    }

    #[test]
    fn interpolating_ramps_the_steps_between_the_first_and_last_note() {
        // drums: C3 0.8, rest, C3 (none), tie, D#3 0.4, rest. The rests
        // are skipped; the middle note sits halfway and the tie a step
        // further, so the held C3 fades on.
        assert_eq!(
            interpolated(Selection::between((0, 0), (0, 5))),
            TOKENS_FILE.replace(
                r#""C3", "&",
      { note = "D#3", volume = 0.25 },"#,
                r#"{ note = "C3", volume = 0.6 }, { note = "&", volume = 0.5 },
      { note = "D#3", volume = 0.4 },"#
            )
        );
    }

    #[test]
    fn interpolating_a_note_and_its_ties_fades_the_held_note() {
        // bass: A1 (none: 1, the patch's level) held by three ties, the
        // last set to 0.2: the two between step down to it, and A1 stays
        // bare.
        let text = TOKENS_FILE.replace(
            r#""A1", "-", "-", "-","#,
            r#""A1", "&", "&", { note = "&", volume = 0.2 },"#,
        );
        let pattern = load(&text).unwrap();
        let mut doc = Document::new(pattern.clone());
        for c in interpolate(&pattern, Selection::between((1, 0), (1, 3))) {
            doc = apply(doc, c);
        }
        assert!(
            save(doc.pattern()).contains(
                r#""A1", { note = "&", volume = 0.73 }, { note = "&", volume = 0.47 }, { note = "&", volume = 0.2 },"#
            ),
            "{}",
            save(doc.pattern())
        );
    }

    #[test]
    fn an_end_tie_without_a_step_volume_ramps_from_what_it_holds() {
        // Rows 0-3: C3 0.8 to the tie holding C3 (none: 1). The tie keeps
        // its 1: a bare tie would follow the note it holds.
        let pattern = load(TOKENS_FILE).unwrap();
        let mut doc = Document::new(pattern.clone());
        for c in interpolate(&pattern, Selection::between((0, 0), (0, 3))) {
            doc = apply(doc, c);
        }
        let volumes: Vec<Option<f32>> = doc.pattern().tracks[0].steps[..4]
            .iter()
            .map(Step::volume)
            .collect();
        assert_eq!(volumes, [Some(0.8), None, Some(0.93), Some(1.0)]);
    }

    #[test]
    fn an_end_note_without_a_step_volume_ramps_from_1() {
        // Rows 2-4: C3 (none: 1, the patch's level) to D#3 0.4.
        assert_eq!(
            interpolated(Selection::between((0, 2), (0, 4))),
            TOKENS_FILE.replace(
                r#""C3", "&",
      { note = "D#3", volume = 0.25 },"#,
                r#""C3", { note = "&", volume = 0.7 },
      { note = "D#3", volume = 0.4 },"#
            )
        );
    }

    #[test]
    fn a_track_with_fewer_than_two_steps_in_range_is_left_alone() {
        // bass has one note; drums's rows 1-2 hold one, and in rows 3-5 the
        // tie holds a note before the range.
        let pattern = load(TOKENS_FILE).unwrap();
        let selection = Selection::between((0, 1), (1, 2));
        assert!(interpolate(&pattern, selection).is_empty());
        let selection = Selection::between((0, 3), (0, 5));
        assert!(interpolate(&pattern, selection).is_empty());
    }

    #[test]
    fn interpolating_writes_hundredths_in_one_gesture() {
        // 0.8 to 0.25 over rows 0-4: the middle note's 0.525 is rounded.
        let pattern = load(TOKENS_FILE).unwrap();
        let selection = Selection::between((0, 0), (0, 4));
        let mut doc = Document::new(pattern.clone());
        for c in interpolate(&pattern, selection) {
            doc = apply(doc, c);
        }
        let Step::Note {
            volume: Some(v), ..
        } = doc.pattern().tracks[0].steps[2]
        else {
            panic!("row 2 is a note with a step volume");
        };
        assert!(v == 0.52 || v == 0.53, "{v}");
        assert_eq!(save(apply(doc, Command::Undo).pattern()), TOKENS_FILE);
    }

    /// The drums' step commands (as text, rows 0-5) after setting `ends`
    /// (row, command) and interpolating commands over `selection`, and
    /// whether that changed anything.
    fn swept(ends: &[(usize, &str)], selection: Selection) -> (Vec<Option<String>>, bool) {
        let sets: Vec<Command> = ends
            .iter()
            .map(|&(row, text)| set_cmd(0, row, Some(text)))
            .collect();
        let mut doc = Document::new(load(&edit(TOKENS_FILE, &sets)).unwrap());
        let commands = interpolate_commands(doc.pattern(), selection);
        let changed = !commands.is_empty();
        for c in commands {
            doc = apply(doc, c);
        }
        let cmds = doc.pattern().tracks[0]
            .steps
            .iter()
            .map(|s| s.cmd().map(|c| c.to_string()))
            .collect();
        (cmds, changed)
    }

    #[test]
    fn interpolating_commands_sweeps_the_values_between_two_ends_of_one_type() {
        // drums: note, rest, note, tie, note, rest. CUT goes on any step.
        let (cmds, _) = swept(
            &[(0, "CUT00"), (4, "CUT40")],
            Selection::between((0, 0), (0, 4)),
        );
        let want = ["CUT00", "CUT10", "CUT20", "CUT30", "CUT40"].map(|c| Some(c.to_string()));
        assert_eq!(cmds[..5], want);
        assert_eq!(cmds[5], None);
    }

    #[test]
    fn interpolated_command_values_round_to_the_nearest_and_can_fall() {
        let (cmds, _) = swept(
            &[(1, "AUXFF"), (4, "AUX00")],
            Selection::between((0, 1), (0, 4)),
        );
        let want = ["AUXFF", "AUXAA", "AUX55", "AUX00"].map(|c| Some(c.to_string()));
        assert_eq!(cmds[1..5], want);
    }

    #[test]
    fn interpolating_commands_skips_steps_that_dont_allow_the_type() {
        // PSL only goes on a note: the rest (row 1) and the tie (row 3)
        // are skipped, and the note between gets its place on the line.
        let (cmds, _) = swept(
            &[(0, "PSL00"), (4, "PSL40")],
            Selection::between((0, 0), (0, 4)),
        );
        let want = [Some("PSL00"), None, Some("PSL20"), None, Some("PSL40")]
            .map(|c| c.map(str::to_string));
        assert_eq!(cmds[..5], want);
    }

    #[test]
    fn interpolating_commands_overwrites_a_command_between_the_ends() {
        let (cmds, _) = swept(
            &[(0, "CUT00"), (2, "KIL03"), (4, "CUT40")],
            Selection::between((0, 0), (0, 4)),
        );
        assert_eq!(cmds[2].as_deref(), Some("CUT20"));
    }

    #[test]
    fn interpolating_commands_needs_one_type_at_both_ends() {
        let all = Selection::between((0, 0), (0, 4));
        let (_, changed) = swept(&[(0, "CUT00"), (4, "RES40")], all);
        assert!(!changed, "different types");
        let (_, changed) = swept(&[(0, "CUT00")], all);
        assert!(!changed, "no command at the last row");
        let (_, changed) = swept(&[(4, "CUT40")], all);
        assert!(!changed, "no command at the first row");
        // The bass track ends at row 3: rows 0-5 have no last step there.
        let text = edit(TOKENS_FILE, &[set_cmd(1, 0, Some("CUT00"))]);
        let pattern = load(&text).unwrap();
        assert!(interpolate_commands(&pattern, Selection::between((1, 0), (1, 5))).is_empty());
    }

    #[test]
    fn interpolating_commands_is_one_undo() {
        let ends = edit(
            TOKENS_FILE,
            &[set_cmd(0, 0, Some("CUT00")), set_cmd(0, 4, Some("CUT40"))],
        );
        let mut doc = Document::new(load(&ends).unwrap());
        for c in interpolate_commands(doc.pattern(), Selection::between((0, 0), (0, 4))) {
            doc = apply(doc, c);
        }
        assert_eq!(save(apply(doc, Command::Undo).pattern()), ends);
    }

    /// The saved text after changing the step volumes of `selection` with
    /// `to`, as one gesture.
    fn changed(selection: Selection, to: impl Fn(f32) -> f32) -> String {
        let pattern = load(TOKENS_FILE).unwrap();
        let mut commands = vec![Command::Begin];
        commands.extend(volume_changes(&pattern, selection, to));
        commands.push(Command::End);
        edit(TOKENS_FILE, &commands)
    }

    #[test]
    fn adding_to_a_selections_volumes_stops_each_note_at_1_on_its_own() {
        // drums: C3 0.8, rest, C3 (none: 1), tie, D#3 0.25. +0.3 takes
        // them to 1 (not 1.1, and saved bare), 1 and 0.55; the rest and
        // the tie have no step volume and are skipped.
        assert_eq!(
            changed(Selection::between((0, 0), (0, 5)), |v| v + 0.3),
            TOKENS_FILE.replace(
                r#"{ note = "C3", volume = 0.8 }, "-", "C3", "&",
      { note = "D#3", volume = 0.25 },"#,
                r#""C3", "-", "C3", "&",
      { note = "D#3", volume = 0.55 },"#
            )
        );
    }

    #[test]
    fn a_selections_volume_change_moves_ties_with_a_step_volume_only() {
        // A tie without one follows the note it holds; one with a step
        // volume moves with the notes.
        let text = TOKENS_FILE.replace(
            r#""A1", "-", "-", "-","#,
            r#""A1", "&", { note = "&", volume = 0.2 }, "-","#,
        );
        let pattern = load(&text).unwrap();
        let mut commands = vec![Command::Begin];
        commands.extend(volume_changes(
            &pattern,
            Selection::between((1, 0), (1, 3)),
            |v| v - 0.1,
        ));
        commands.push(Command::End);
        assert!(
            edit(&text, &commands).contains(
                r#"{ note = "A1", volume = 0.9 }, "&", { note = "&", volume = 0.1 }, "-","#
            ),
            "{}",
            edit(&text, &commands)
        );
    }

    #[test]
    fn a_selection_of_bare_ties_moves_the_ties() {
        // Nothing else to follow: the ties start from what they hold.
        let text = TOKENS_FILE.replace(
            r#""A1", "-", "-", "-","#,
            r#"{ note = "A1", volume = 0.6 }, "&", "&", "-","#,
        );
        let pattern = load(&text).unwrap();
        let ties = Selection::between((1, 1), (1, 3));
        assert_eq!(volume_cells(&pattern, ties), [(1, 1), (1, 2)]);
        let mut commands = vec![Command::Begin];
        commands.extend(volume_changes(&pattern, ties, |v| v - 0.1));
        commands.push(Command::End);
        assert!(edit(&text, &commands).contains(
            r#"{ note = "A1", volume = 0.6 }, { note = "&", volume = 0.5 }, { note = "&", volume = 0.5 }, "-","#
        ));
    }

    #[test]
    fn lowering_a_selections_volumes_stops_each_note_at_0_on_its_own() {
        assert_eq!(
            changed(Selection::between((0, 0), (0, 4)), |v| v - 0.5),
            TOKENS_FILE.replace(
                r#"{ note = "C3", volume = 0.8 }, "-", "C3", "&",
      { note = "D#3", volume = 0.25 },"#,
                r#"{ note = "C3", volume = 0.3 }, "-", { note = "C3", volume = 0.5 }, "&",
      { note = "D#3", volume = 0 },"#
            )
        );
    }

    #[test]
    fn turning_back_within_one_gesture_restores_the_shape_and_undoes_as_one() {
        // A drag works from the volumes it started on: +0.5 flattens drums
        // at 1, and turning back to +0.1 within the same gesture brings the
        // shape back.
        let start = load(TOKENS_FILE).unwrap();
        let all = Selection::between((0, 0), (1, 5));
        let mut commands = vec![Command::Begin];
        commands.extend(volume_changes(&start, all, |v| v + 0.5));
        commands.extend(volume_changes(&start, all, |v| v + 0.1));
        commands.push(Command::End);
        assert_eq!(edit(TOKENS_FILE, &commands), changed(all, |v| v + 0.1));
        commands.push(Command::Undo);
        assert_eq!(edit(TOKENS_FILE, &commands), TOKENS_FILE);
    }

    #[test]
    fn changed_selection_volumes_compile_through_pattern_compile() {
        let text = changed(Selection::between((0, 0), (1, 5)), |v| v - 0.2);
        let engine = compile_in_engine(
            &text,
            &[("kit", "return { model = synth.CHIPTUNE, volume = 0.5 }")],
        );
        let drums = engine.tracks.iter().find(|t| t.name == "drums").unwrap();
        let volumes: Vec<Option<f32>> = drums
            .steps
            .iter()
            .filter_map(|s| match s {
                crate::pattern::Step::Pitch(_, p) => Some(p.volume),
                _ => None,
            })
            .collect();
        // The bare C3 (1) drops to 0.8.
        assert_eq!(volumes, [Some(0.6), Some(0.8), Some(0.05)]);
    }

    /// One track's steps from a step string, for regrid tests.
    fn track_steps(text: &str) -> Vec<Step> {
        text.split(',')
            .map(|t| {
                // A trailing `/` slides the step.
                let t = t.trim();
                let (t, slide) = match t.strip_suffix('/') {
                    Some(t) => (t, Some(true)),
                    None => (t, None),
                };
                match t {
                    "-" => Step::REST,
                    "&" => Step::Tie {
                        volume: None,
                        slide,
                        cmd: None,
                    },
                    n => Step::Note {
                        midi: crate::tools::pitch::hz_to_midi(
                            crate::tools::pitch::parse_note(n).expect("a note"),
                        )
                        .round() as i32,
                        volume: None,
                        slide,
                        cmd: None,
                    },
                }
            })
            .collect()
    }

    fn regridded(text: &str, from: f32, to: f32) -> (Vec<Step>, usize) {
        regrid_steps(&track_steps(text), from, to)
    }

    #[test]
    fn a_beat_on_every_beat_stays_on_the_beat_in_triplets() {
        // Four beats of 16ths, a kick on each beat: in triplets the kicks
        // fall every 3 rows and the track is still four beats long.
        let (steps, lost) = regridded(
            "C2, -, -, -, C2, -, -, -, C2, -, -, -, C2, -, -, -",
            4.0,
            3.0,
        );
        assert_eq!(steps, track_steps("C2, -, -, C2, -, -, C2, -, -, C2, -, -"));
        assert_eq!(lost, 0);
    }

    #[test]
    fn two_notes_landing_on_one_row_keep_the_nearer_and_count_the_other() {
        // 16ths 0-3 of a beat land at 0, 0.75, 1.5 and 2.25 triplets: the
        // last two both round to row 2, and 2.25 is the nearer.
        let (steps, lost) = regridded("C4, D4, E4, F4", 4.0, 3.0);
        assert_eq!(steps, track_steps("C4, D4, F4"));
        assert_eq!(lost, 1);
    }

    #[test]
    fn going_finer_keeps_every_note_and_how_long_it_lasts() {
        // Triplets at 0, 1, 2 land at 0, 1.33 and 2.67 16ths: D4 lasted a
        // triplet, so it holds over row 2 until E4.
        let (steps, lost) = regridded("C4, D4, E4", 3.0, 4.0);
        assert_eq!(steps, track_steps("C4, D4, &, E4"));
        assert_eq!(lost, 0);
    }

    #[test]
    fn a_held_note_holds_for_as_many_beats() {
        // Held for a whole beat of 16ths: in 8ths, a beat is two rows, the
        // note and one tie.
        let (steps, _) = regridded("C4, &, &, &, D4, -, -, -", 4.0, 2.0);
        assert_eq!(steps, track_steps("C4, &, D4, -"));
    }

    #[test]
    fn ties_before_the_first_note_still_hold_the_loops_last_note() {
        // C4 lasted an 8th, so in 16ths it holds one row more.
        let (steps, _) = regridded("&, &, C4, -", 2.0, 4.0);
        assert_eq!(steps, track_steps("&, &, &, &, C4, &, -, -"));
    }

    #[test]
    fn notes_pushed_past_the_last_row_are_counted_lost() {
        let mut text = vec!["-"; MAX_ROWS];
        text[MAX_ROWS - 1] = "C4";
        let (steps, lost) = regridded(&text.join(", "), 4.0, 8.0);
        assert_eq!(steps.len(), MAX_ROWS);
        assert_eq!(lost, 1);
    }

    #[test]
    fn regridding_keeps_step_volumes_and_sets_steps_per_beat() {
        let doc = apply(
            Document::new(load(TOKENS_FILE).unwrap()),
            Command::Regrid(4.0),
        );
        let p = doc.pattern();
        assert_eq!(p.steps_per_beat, 4.0);
        // drums was 6 rows at 2 a beat: 12 rows at 4, notes on even rows.
        assert_eq!(p.tracks[0].steps.len(), 12);
        assert_eq!(
            p.tracks[0].steps[0],
            Step::Note {
                midi: 48,
                volume: Some(0.8),
                slide: None,
                cmd: None
            }
        );
        assert_eq!(
            p.tracks[0].steps[8],
            Step::Note {
                midi: 51,
                volume: Some(0.25),
                slide: None,
                cmd: None
            }
        );
    }

    #[test]
    fn regridding_moves_each_step_command_with_its_step() {
        let doc = apply(
            Document::new(load(&commands_file()).unwrap()),
            Command::Regrid(4.0),
        );
        let cmds: Vec<String> = doc.pattern().tracks[0]
            .steps
            .iter()
            .map(|s| s.cmd().map_or(String::new(), |c| c.to_string()))
            .collect();
        // Rows 0 to 3 land on 0, 2, 4 and 6.
        assert_eq!(cmds[..7], ["DEL02", "", "KIL03", "", "OFF01", "", "ARP37"]);
    }

    #[test]
    fn a_drag_regrids_from_where_it_started_as_one_undo() {
        // 2 -> 3 -> 4 in one drag is 2 -> 4, with nothing lost on the way.
        let drag = [
            Command::Begin,
            Command::Regrid(3.0),
            Command::Regrid(4.0),
            Command::End,
        ];
        assert_eq!(
            edit(TOKENS_FILE, &drag),
            edit(TOKENS_FILE, &[Command::Regrid(4.0)])
        );
        let mut undone = drag.to_vec();
        undone.push(Command::Undo);
        assert_eq!(edit(TOKENS_FILE, &undone), TOKENS_FILE);
    }

    #[test]
    fn regridded_text_compiles_through_pattern_compile() {
        let text = edit(TOKENS_FILE, &[Command::Regrid(3.0)]);
        let engine = compile_in_engine(&text, &[("kit", "return { volume = 0.5 }")]);
        assert_eq!(engine.steps_per_beat, 3.0);
        let doc = load(&text).unwrap();
        for track in &doc.tracks {
            let compiled = engine.tracks.iter().find(|t| t.name == track.name).unwrap();
            assert_eq!(compiled.steps, track.engine_steps(), "{}", track.name);
        }
    }

    /// A pattern with step slides: a sliding note, a sliding tie, and a
    /// loaded `slide = false` on a note with a step volume.
    const SLIDES_FILE: &str = r#"-- Pattern file written by the nekomata pattern editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  tracks = {
    lead = {
      "C4", { note = "E4", slide = true }, { note = "&", slide = true }, "G4",
      { note = "A4", volume = 0.5, slide = false }, "-", { note = "&", slide = false }, "-",
    },
  },
  opts = {
    bpm = 120,
    steps_per_beat = 4,
    loop = true,
    instruments = {
      lead = require("instruments.lead"),
    },
  },
}
"#;

    fn slide(track: usize, row: usize, slide: bool) -> Command {
        Command::SetSlide { track, row, slide }
    }

    #[test]
    fn step_slides_load_and_save_to_identical_text() {
        let pattern = load(SLIDES_FILE).unwrap();
        let lead = &pattern.tracks[0].steps;
        assert_eq!(
            lead[1],
            Step::Note {
                midi: 64,
                volume: None,
                slide: Some(true),
                cmd: None
            }
        );
        assert_eq!(
            lead[2],
            Step::Tie {
                volume: None,
                slide: Some(true),
                cmd: None
            }
        );
        assert_eq!(
            lead[6],
            Step::Tie {
                volume: None,
                slide: Some(false),
                cmd: None
            }
        );
        assert_eq!(save(&pattern), SLIDES_FILE);
    }

    #[test]
    fn a_rest_with_slide_false_loads_as_a_plain_rest() {
        let pattern = load(&file(r#"a = { { note = "-", slide = false } }"#, LINK)).unwrap();
        assert_eq!(pattern.tracks[0].steps, [Step::REST]);
    }

    #[test]
    fn sliding_a_note_writes_slide_true_and_unsliding_removes_the_key() {
        let on = edit(TOKENS_FILE, &[slide(1, 0, true)]);
        assert_eq!(
            on,
            TOKENS_FILE.replace(r#""A1", "-""#, r#"{ note = "A1", slide = true }, "-""#)
        );
        // Off removes the key: the file is as it was, not `slide = false`.
        assert_eq!(
            edit(TOKENS_FILE, &[slide(1, 0, true), slide(1, 0, false)]),
            TOKENS_FILE
        );
        // A note with a step volume keeps it.
        assert_eq!(
            edit(TOKENS_FILE, &[slide(0, 0, true)]),
            TOKENS_FILE.replace(
                r#"{ note = "C3", volume = 0.8 }"#,
                r#"{ note = "C3", volume = 0.8, slide = true }"#
            )
        );
    }

    #[test]
    fn sliding_a_tie_writes_a_tie_table() {
        assert_eq!(
            edit(TOKENS_FILE, &[slide(0, 3, true)]),
            TOKENS_FILE.replace(r#""C3", "&","#, r#""C3", { note = "&", slide = true },"#)
        );
    }

    #[test]
    fn rests_and_steps_past_the_end_never_slide() {
        assert_eq!(edit(TOKENS_FILE, &[slide(0, 1, true)]), TOKENS_FILE);
        assert_eq!(edit(TOKENS_FILE, &[slide(0, 6, true)]), TOKENS_FILE);
        assert_eq!(edit(TOKENS_FILE, &[slide(2, 0, true)]), TOKENS_FILE);
    }

    #[test]
    fn a_loaded_slide_false_stays_until_it_is_turned_on() {
        // Turning off a step that doesn't slide changes nothing.
        assert_eq!(edit(SLIDES_FILE, &[slide(0, 4, false)]), SLIDES_FILE);
        let on = SLIDES_FILE.replace(
            r#"{ note = "A4", volume = 0.5, slide = false }"#,
            r#"{ note = "A4", volume = 0.5, slide = true }"#,
        );
        assert_eq!(edit(SLIDES_FILE, &[slide(0, 4, true)]), on);
        // Off after on removes the key.
        assert_eq!(
            edit(SLIDES_FILE, &[slide(0, 4, true), slide(0, 4, false)]),
            SLIDES_FILE.replace(
                r#"{ note = "A4", volume = 0.5, slide = false }"#,
                r#"{ note = "A4", volume = 0.5 }"#
            )
        );
    }

    #[test]
    fn sliding_a_step_string_file_writes_token_arrays() {
        assert_eq!(
            edit(STRINGS_FILE, &[slide(1, 1, true)]),
            strings_as_tokens(
                r#""C4", "-", "E4", "&""#,
                r#""C2", { note = "&", slide = true }, "-", "C2""#
            )
        );
    }

    /// `SLIDES_FILE`'s pattern after the commands `toggle_slide` makes
    /// over `selection`, and how many undos take it back to the start.
    fn toggled(text: &str, selection: Selection) -> (Pattern, usize) {
        let start = load(text).unwrap();
        let mut doc = Document::new(start.clone());
        for c in toggle_slide(&start, selection) {
            doc = apply(doc, c);
        }
        let after = doc.pattern().clone();
        let mut undos = 0;
        while doc.pattern() != &start {
            doc = apply(doc, Command::Undo);
            undos += 1;
            assert!(undos < 10, "undo never got back");
        }
        (after, undos)
    }

    fn slides(pattern: &Pattern, track: usize) -> Vec<bool> {
        pattern.tracks[track]
            .steps
            .iter()
            .map(Step::slides)
            .collect()
    }

    #[test]
    fn toggling_slide_on_a_selection_slides_every_note_and_tie_as_one_undo() {
        // `C3 - C3 & D#3 -`: none slide, so all the notes and the tie do.
        let all = Selection::between((0, 0), (0, 5));
        let (after, undos) = toggled(TOKENS_FILE, all);
        assert_eq!(slides(&after, 0), [true, false, true, true, true, false]);
        assert_eq!(after.tracks[0].steps[1], Step::REST);
        assert_eq!(after.tracks[0].steps[5], Step::REST);
        assert_eq!(undos, 1);
    }

    #[test]
    fn toggling_slide_where_every_step_slides_turns_them_all_off() {
        // Rows 1-2 of SLIDES_FILE slide; turning them off removes the keys.
        let (after, undos) = toggled(SLIDES_FILE, Selection::between((0, 1), (0, 3)));
        // Row 3 (G4) didn't slide, so the toggle turns all three on.
        assert_eq!(slides(&after, 0)[1..4], [true, true, true]);
        assert_eq!(undos, 1);
        let (after, _) = toggled(SLIDES_FILE, Selection::between((0, 1), (0, 2)));
        assert_eq!(
            after.tracks[0].steps[1..3],
            [
                Step::Note {
                    midi: 64,
                    volume: None,
                    slide: None,
                    cmd: None
                },
                Step::TIE
            ]
        );
    }

    #[test]
    fn toggling_slide_over_only_rests_or_outside_the_tracks_does_nothing() {
        let pattern = load(TOKENS_FILE).unwrap();
        assert!(toggle_slide(&pattern, Selection::cell((0, 1))).is_empty());
        assert!(toggle_slide(&pattern, Selection::cell((5, 0))).is_empty());
    }

    #[test]
    fn toggling_slide_spans_tracks() {
        let all = Selection::between((0, 0), (1, 3));
        let (after, undos) = toggled(TOKENS_FILE, all);
        assert_eq!(slides(&after, 1), [true, false, false, false]);
        assert_eq!(undos, 1);
    }

    /// Engine acceptance: slides compile through the real `pattern.compile`
    /// to what the document plays, `slide = Some(true)` on a sliding note
    /// and a sliding tie.
    #[test]
    fn slid_text_compiles_through_pattern_compile() {
        let stubs = [("lead", "return { model = synth.CHIPTUNE, volume = 0.3 }")];
        let text = edit(
            SLIDES_FILE,
            &[slide(0, 3, true), slide(0, 6, true), slide(0, 1, false)],
        );
        let doc = load(&text).unwrap();
        let engine = compile_in_engine(&text, &stubs);
        let lead = &engine.tracks[0];
        assert_eq!(lead.steps, doc.tracks[0].engine_steps());
        let crate::pattern::Step::Pitch(_, g4) = lead.steps[3] else {
            panic!("G4 is a note");
        };
        assert_eq!(g4.slide, Some(true));
        let crate::pattern::Step::Pitch(_, e4) = lead.steps[1] else {
            panic!("E4 is a note");
        };
        assert_eq!(e4.slide, None);
        assert_eq!(
            lead.steps[2],
            crate::pattern::Step::Tie {
                slide: true,
                volume: None,
                cmd: None
            }
        );
        assert_eq!(
            lead.steps[6],
            crate::pattern::Step::Tie {
                slide: true,
                volume: None,
                cmd: None
            }
        );
        // A loaded `slide = false` compiles too.
        let engine = compile_in_engine(SLIDES_FILE, &stubs);
        assert_eq!(
            engine.tracks[0].steps,
            load(SLIDES_FILE).unwrap().tracks[0].engine_steps()
        );
    }

    #[test]
    fn regridding_keeps_note_and_tie_slides() {
        // Going finer, the sliding tie at row 1 lands on row 2, still a tie.
        let (steps, _) = regridded("C4/, &/, &, D4", 2.0, 4.0);
        assert_eq!(steps, track_steps("C4/, &, &/, &, &, &, D4, &"));
    }

    #[test]
    fn regridding_keeps_a_ties_step_volume() {
        let mut from = track_steps("C4, &, &, D4");
        from[1] = Step::Tie {
            volume: Some(0.3),
            slide: None,
            cmd: None,
        };
        let (steps, _) = regrid_steps(&from, 2.0, 4.0);
        let mut want = track_steps("C4, &, &, &, &, &, D4, &");
        want[2] = from[1];
        assert_eq!(steps, want);
    }
}
