//! The steps the song editor reads and writes, as the editor sees them
//! (no drawing): a [`Step`] holds a MIDI note, a step volume and a step
//! command (ADR 0020, ADR 0023). [`read_tokens`] reads a token array of
//! steps, checked as `song.compile` checks them, so the editor never opens
//! what the game refuses; [`file_token_with_instrument`] writes one step back.
//! `nekomata migrate` reads and writes a pattern file's steps with them too.

use super::instrument_doc::format_number;
use super::restricted_loader::{self, Data};
use crate::step_command::{StepCommand, StepKind};

/// The notes the editor writes, as MIDI numbers: C0 to B8.
pub(crate) const LOWEST_NOTE: i32 = 12;
pub(crate) const HIGHEST_NOTE: i32 = 119;

/// One step. Any step can carry a step command (`cmd`, ADR
/// 0023) its kind allows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Step {
    /// A note: its MIDI number, its step volume if it has one (a note
    /// without one plays at 1, its instrument's volume; ADR 0020).
    Note {
        midi: i32,
        volume: Option<f32>,
        cmd: Option<StepCommand>,
    },
    Rest {
        cmd: Option<StepCommand>,
    },
    /// Holds the note before: its step volume if it has one (the held
    /// note changes to its instrument's volume × it; ADR 0018, ADR 0020).
    Tie {
        volume: Option<f32>,
        cmd: Option<StepCommand>,
    },
}

impl Step {
    /// A note at step volume `volume`, without a step command. At 1 it has
    /// no step volume: a bare note plays at its instrument's volume.
    pub(crate) fn note(midi: i32, volume: f32) -> Step {
        Step::Note {
            midi,
            volume: note_volume(volume),
            cmd: None,
        }
    }

    /// A tie without a step volume or a step command.
    pub(crate) const TIE: Step = Step::Tie {
        volume: None,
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

    /// The step volume a note or tie plays at on its own: a note's, or 1
    /// (its instrument's level) without one; a tie's, `None` without one (it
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
    #[cfg(test)]
    pub(crate) fn volume(&self) -> Option<f32> {
        match *self {
            Step::Note { volume, .. } | Step::Tie { volume, .. } => volume,
            Step::Rest { .. } => None,
        }
    }
}

fn reason(text: impl Into<String>) -> String {
    text.into()
}

/// What kind of value `data` is, as reasons name it.
pub(crate) fn kind(data: &Data) -> &'static str {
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
pub(crate) fn number(value: &Data) -> Option<f32> {
    value.float().filter(|v| v.is_finite()).map(|v| v as f32)
}

/// Which file a token array is read for: a pattern file's steps take
/// `note`, `volume` and `cmd`; a song file's phrase steps an `instrument`
/// too (ADR 0028).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tokens {
    Pattern,
    Phrase,
}

/// A step and the instrument it names, if any.
pub(crate) type TokenStep = (Step, Option<String>);

/// A token array's steps, in order, each with the instrument it names
/// (never one in a pattern file). `place` names the array in reasons:
/// "track `bass`".
pub(crate) fn read_tokens(
    place: &str,
    entries: Vec<(Data, Data)>,
    tokens: Tokens,
) -> Result<Vec<TokenStep>, String> {
    if entries.is_empty() {
        return Err(reason(format!("{place} has no steps")));
    }
    let mut steps = Vec::with_capacity(entries.len());
    for (i, (key, token)) in entries.into_iter().enumerate() {
        match key {
            Data::Int(n) if n == i as i64 + 1 => {}
            Data::Str(key) => {
                return Err(reason(format!(
                    "{place} has a named entry `{key}`; a token array only lists steps"
                )));
            }
            _ => {
                return Err(reason(format!(
                    "{place} has a step out of order; a token array only lists steps"
                )));
            }
        }
        steps.push(read_token(place, steps.len() + 1, token, tokens)?);
    }
    Ok(steps)
}

/// One entry of a token array: `"C4"`, `"-"`, `"&"`, or a note table
/// `{ note = "C4", volume = 0.8, cmd = "DEL02" }` (or `{ "C4", ... }`).
fn read_token(
    place: &str,
    step_no: usize,
    token: Data,
    tokens: Tokens,
) -> Result<TokenStep, String> {
    let note = |text: &str| {
        crate::pattern::parse_note_token(text)
            .map(from_engine)
            .map_err(|e| reason(format!("{place}: {e}")))
    };
    let fields = match token {
        Data::Str(text) => return Ok((note(&text)?, None)),
        Data::Table(fields) => fields,
        other => {
            return Err(reason(format!(
                "{place} has a {} step; a step is a note string or a note table",
                kind(&other)
            )));
        }
    };
    let mut step = None;
    let mut volume = None;
    let mut cmd_text = None;
    let mut instrument = None;
    for (key, value) in fields {
        let key = match key {
            Data::Int(1) => "note".to_string(),
            Data::Str(key) => key,
            other => {
                return Err(reason(format!(
                    "{place} has a step with a {} key",
                    kind(&other)
                )));
            }
        };
        match key.as_str() {
            "note" => {
                let Data::Str(text) = value else {
                    return Err(reason(format!(
                        "{place} has a step note that is a {}, not a string",
                        kind(&value)
                    )));
                };
                step = Some(note(&text)?);
            }
            "volume" => {
                // It scales the instrument's volume (ADR 0020); worded as
                // `song.compile` words it.
                let in_range = number(&value).filter(|v| (0.0..=1.0).contains(v));
                let Some(v) = in_range else {
                    let got = match number(&value) {
                        Some(v) => format_number(v),
                        None => format!("a {}", kind(&value)),
                    };
                    return Err(reason(format!(
                        "{place}: step {step_no}: volume must be a number from 0 to 1, got {got}"
                    )));
                };
                volume = Some(v);
            }
            "cmd" => {
                let Data::Str(text) = value else {
                    return Err(reason(format!(
                        "{place}: step {step_no}: {}",
                        crate::step_command::non_string_error(kind(&value))
                    )));
                };
                cmd_text = Some(text);
            }
            "slide" => {
                return Err(reason(format!(
                    "{place}: step {step_no}: {}",
                    crate::pattern::SLIDE_RETIRED
                )));
            }
            "instrument" if tokens == Tokens::Phrase => {
                // Empty, as `song.compile` reads it, names none.
                match value {
                    Data::Bool(false) => {}
                    Data::Str(name) if name.is_empty() => {}
                    Data::Str(name) => instrument = Some(name),
                    other => {
                        return Err(reason(format!(
                            "{place}: step {step_no}: `instrument` must be an instrument's name, got a {}",
                            kind(&other)
                        )));
                    }
                }
            }
            _ => {
                let keys = match tokens {
                    Tokens::Pattern => "`note`, `volume` and `cmd`",
                    Tokens::Phrase => "`note`, `volume`, `cmd` and `instrument`",
                };
                return Err(reason(format!(
                    "{place} has a step with `{key}`; the editor writes only {keys}"
                )));
            }
        }
    }
    let Some(step) = step else {
        return Err(reason(format!("{place} has a step table without a note")));
    };
    // Checked as song.compile checks it, so the editor never opens what
    // the game refuses (ADR 0023).
    let cmd = match cmd_text {
        Some(text) => Some(
            StepCommand::parse(&text, step.kind())
                .map_err(|e| reason(format!("{place}: step {step_no}: {e}")))?,
        ),
        None => None,
    };
    let step = match step {
        Step::Note { midi, .. } => Step::Note { midi, volume, cmd },
        Step::Tie { .. } => Step::Tie { volume, cmd },
        // The engine plays a rest the same with or without a volume.
        Step::Rest { .. } => Step::Rest { cmd },
    };
    Ok((step, instrument))
}

/// An engine step as a document step.
pub(crate) fn from_engine(step: crate::pattern::Step) -> Step {
    match step {
        crate::pattern::Step::Pitch(hz, params) => Step::Note {
            midi: super::pitch::hz_to_midi(hz).round() as i32,
            volume: params.volume,
            cmd: params.cmd,
        },
        crate::pattern::Step::Rest { cmd } => Step::Rest { cmd },
        crate::pattern::Step::Tie { volume, cmd } => Step::Tie { volume, cmd },
    }
}

/// A note's name in a step token, sharps only: MIDI 61 is `C#4`.
pub(crate) fn note_name(midi: i32) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let octave = midi.div_euclid(12) - 1;
    format!("{}{octave}", NAMES[midi.rem_euclid(12) as usize])
}

/// A step as a step-string token.
pub(crate) fn token(step: Step) -> String {
    match step {
        Step::Note { midi, .. } => note_name(midi),
        Step::Rest { .. } => "-".into(),
        Step::Tie { .. } => "&".into(),
    }
}

/// A step as its file token in a token array: a step with a step volume
/// or a step command is a table (`note`, then `volume`, then `cmd`). A
/// note at 1 is bare.
pub(crate) fn file_token(step: Step) -> String {
    file_token_with_instrument(step, None)
}

/// [`file_token`] for a phrase step, which can also name the instrument
/// it changes to: then it is a table, `instrument` last.
pub(crate) fn file_token_with_instrument(step: Step, instrument: Option<&str>) -> String {
    let volume = match step {
        Step::Note { volume, .. } => volume.and_then(note_volume),
        Step::Tie { volume, .. } => volume,
        Step::Rest { .. } => None,
    };
    let cmd = step.cmd();
    if volume.is_none() && cmd.is_none() && instrument.is_none() {
        return format!("\"{}\"", token(step));
    }
    let mut out = format!("{{ note = \"{}\"", token(step));
    if let Some(v) = volume {
        out.push_str(&format!(", volume = {}", format_number(v)));
    }
    if let Some(cmd) = cmd {
        out.push_str(&format!(", cmd = \"{cmd}\""));
    }
    if let Some(name) = instrument {
        out.push_str(&format!(", instrument = {}", lua_string(name)));
    }
    out.push_str(" }");
    out
}

/// How many token-array entries a line holds.
pub(crate) const TOKENS_PER_LINE: usize = 4;

/// A name (a track's, an instrument's, a phrase's or a chain's) as a
/// table key: bare when it's a Lua name, else `["..."]`.
pub(crate) fn key(name: &str) -> String {
    if restricted_loader::is_lua_name(name) {
        name.to_string()
    } else {
        format!("[{}]", lua_string(name))
    }
}

/// `text` as a double-quoted Lua string literal.
pub(crate) fn lua_string(text: &str) -> String {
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

/// A note's step volume as stored: none at 1, the level a bare note plays
/// at. A tie keeps its 1, since a bare tie follows the note it holds.
pub(crate) fn note_volume(volume: f32) -> Option<f32> {
    (volume != 1.0).then_some(volume)
}
