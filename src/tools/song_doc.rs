//! The Song document: one song file's contents (`songs/<name>.lua`, ADR
//! 0028) as the song editor sees them. No drawing: [`load`] turns file
//! text into a [`Song`] (or the reason the file opens read-only), [`save`]
//! turns it back into file text, and [`Document`] edits it with one undo
//! history for the whole file: its phrases, chains and rows alike.
//!
//! The phrase screen edits one **phrase** at a time, by name. Its steps
//! are the pattern editor's [`Step`]s, each with the instrument it may
//! change to; the step volume and step command rules are the pattern
//! editor's ([`pattern_doc`]), so the editor never writes what
//! `song.compile` refuses.

use super::instrument_doc::format_number;
use super::pattern_doc::{
    self, HIGHEST_NOTE, LOWEST_NOTE, Step, TOKENS_PER_LINE, Tokens, key, lua_string,
};
use super::restricted_loader::{self, Data};
use crate::song::{MAX_CHAIN_ENTRIES, MAX_NAME_LEN, MAX_TRACKS, is_valid_name};
use crate::step_command::StepCommand;

/// The first lines of every file the editor writes.
const HEADER: &str = "\
-- Song file written by the nekomata song editor.
-- Hand edits that aren't plain data are lost when the editor saves.
";

/// `song.compile`'s defaults for what a file leaves out.
pub(crate) const DEFAULT_BPM: f32 = 120.0;
pub(crate) const DEFAULT_STEPS_PER_BEAT: f32 = 4.0;

/// How many rests a new phrase starts with: a bar at four steps a beat.
pub(crate) const NEW_PHRASE_STEPS: usize = 16;

/// The most steps the editor gives a phrase, as many as a pattern track
/// holds. A longer phrase written by hand still opens.
pub(crate) const MAX_PHRASE_STEPS: usize = pattern_doc::MAX_ROWS;

/// One step of a phrase: a note, rest or tie (with its step volume and
/// step command), and the instrument it changes to, if it names one. A
/// step that names none keeps the instrument before it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PhraseStep {
    pub step: Step,
    pub instrument: Option<String>,
}

impl PhraseStep {
    pub(crate) const REST: PhraseStep = PhraseStep {
        step: Step::REST,
        instrument: None,
    };
}

/// A phrase: one track's steps, its step rate and the instrument it
/// starts on.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Phrase {
    pub name: String,
    pub steps_per_beat: f32,
    /// The instrument it starts on, by its name in the song's
    /// `instruments`; `None` when its first step names one, or nothing
    /// does yet.
    pub instrument: Option<String>,
    pub steps: Vec<PhraseStep>,
}

impl Phrase {
    /// The instrument step `step` plays, and where it was named: `Some`
    /// step at or before it, `None` for the phrase's own. `None` when
    /// nothing names one.
    pub(crate) fn instrument_at(&self, step: usize) -> Option<(&str, Option<usize>)> {
        let named = self
            .steps
            .iter()
            .enumerate()
            .take(step + 1)
            .rev()
            .find_map(|(i, s)| s.instrument.as_deref().map(|name| (name, Some(i))));
        named.or_else(|| self.instrument.as_deref().map(|name| (name, None)))
    }
}

/// A chain entry: the phrase it plays and its transpose, in whole
/// semitones.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ChainEntry {
    pub phrase: String,
    pub transpose: i32,
}

/// A chain: its chain entries, in order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Chain {
    pub name: String,
    pub entries: Vec<ChainEntry>,
}

/// An instrument the song links: the name its phrases use, and the
/// instrument file (`require("instruments.<file>")`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Link {
    pub name: String,
    pub file: String,
}

/// A song file's contents. Instruments, phrases and chains keep the order
/// the file wrote them in; new ones go last.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Song {
    pub bpm: f32,
    pub looping: bool,
    pub instruments: Vec<Link>,
    pub phrases: Vec<Phrase>,
    pub chains: Vec<Chain>,
    /// Each row's song cells, left to right: a chain's name or empty.
    pub rows: Vec<Vec<Option<String>>>,
}

impl Song {
    pub(crate) fn phrase(&self, name: &str) -> Option<&Phrase> {
        self.phrases.iter().find(|p| p.name == name)
    }

    fn phrase_mut(&mut self, name: &str) -> Option<&mut Phrase> {
        self.phrases.iter_mut().find(|p| p.name == name)
    }

    /// The instrument file the song links under `name`.
    pub(crate) fn link(&self, name: &str) -> Option<&str> {
        self.instruments
            .iter()
            .find(|l| l.name == name)
            .map(|l| l.file.as_str())
    }

    /// The name the song links instrument file `file` under, if it does.
    pub(crate) fn linked_as(&self, file: &str) -> Option<&str> {
        self.instruments
            .iter()
            .find(|l| l.file == file)
            .map(|l| l.name.as_str())
    }
}

/// A new song: no instruments, phrases, chains or rows, and
/// `song.compile`'s defaults.
pub(crate) fn new_song() -> Song {
    Song {
        bpm: DEFAULT_BPM,
        looping: true,
        instruments: Vec::new(),
        phrases: Vec::new(),
        chains: Vec::new(),
        rows: Vec::new(),
    }
}

/// The name a new phrase gets: the lowest free `01`, `02`, ... (ADR
/// 0028), then `100` and on.
pub(crate) fn next_phrase_name(song: &Song) -> String {
    (1..)
        .map(|n| format!("{n:02}"))
        .find(|name| song.phrase(name).is_none())
        .expect("some number is free")
}

/// Why `new` can't be phrase `old`'s name, or `None` when it can.
pub(crate) fn phrase_name_problem(song: &Song, old: Option<&str>, new: &str) -> Option<String> {
    if !is_valid_name(new) {
        return Some(format!(
            "\"{new}\" isn't a phrase name: use 1 to {MAX_NAME_LEN} of a-z, 0-9 and _"
        ));
    }
    (old != Some(new) && song.phrase(new).is_some())
        .then(|| format!("a phrase named {new} already exists"))
}

// ---------------------------------------------------------------- loading

/// Reads a song file's text into a song, or the reason it opens
/// read-only.
pub(crate) fn load(text: &str) -> Result<Song, String> {
    let Data::Table(entries) = restricted_loader::read(text)? else {
        return Err("it doesn't return a table".into());
    };
    let mut song = new_song();
    for (key, value) in entries {
        let Data::Str(key) = key else {
            return Err(format!(
                "it has a {} key; a song file's fields are named",
                kind(&key)
            ));
        };
        match key.as_str() {
            "bpm" => {
                song.bpm = number(&value)
                    .filter(|v| *v > 0.0)
                    .ok_or("`bpm` must be a positive number")?
            }
            "loop" => {
                let Data::Bool(looping) = value else {
                    return Err(format!("`loop` is a {}, not a boolean", kind(&value)));
                };
                song.looping = looping;
            }
            "instruments" => song.instruments = read_links(value)?,
            "phrases" => song.phrases = read_phrases(value)?,
            "chains" => song.chains = read_chains(value)?,
            "rows" => song.rows = read_rows(value)?,
            _ => {
                return Err(format!(
                    "`{key}` isn't part of a song file; it has `bpm`, `loop`, `instruments`, \
                     `phrases`, `chains` and `rows`"
                ));
            }
        }
    }
    Ok(song)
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
    value.float().filter(|v| v.is_finite()).map(|v| v as f32)
}

/// The entries of table `field`, keyed by name.
fn named(field: &str, value: Data) -> Result<Vec<(String, Data)>, String> {
    let Data::Table(entries) = value else {
        return Err(format!("`{field}` is a {}, not a table", kind(&value)));
    };
    entries
        .into_iter()
        .map(|(key, value)| match key {
            Data::Str(name) => Ok((name, value)),
            other => Err(format!(
                "`{field}` has a {} key; names are strings",
                kind(&other)
            )),
        })
        .collect()
}

/// The entries of list `place`, in order.
fn list(place: &str, value: Data) -> Result<Vec<Data>, String> {
    let Data::Table(entries) = value else {
        return Err(format!("{place} is a {}, not a list", kind(&value)));
    };
    entries
        .into_iter()
        .enumerate()
        .map(|(i, (key, value))| match key {
            Data::Int(n) if n == i as i64 + 1 => Ok(value),
            _ => Err(format!(
                "{place} has a named or out-of-order entry; it is a list"
            )),
        })
        .collect()
}

/// A name, or `None` for `false` and `""`, as `song.compile` reads them.
fn name_or_empty(place: &str, value: Data) -> Result<Option<String>, String> {
    match value {
        Data::Bool(false) => Ok(None),
        Data::Str(s) if s.is_empty() => Ok(None),
        Data::Str(s) => Ok(Some(s)),
        other => Err(format!("{place} is a {}, not a name", kind(&other))),
    }
}

fn read_links(value: Data) -> Result<Vec<Link>, String> {
    named("instruments", value)?
        .into_iter()
        .map(|(name, value)| match value {
            Data::InstrumentLink(file) => Ok(Link { name, file }),
            _ => Err(format!(
                "`instruments.{name}` isn't require(\"instruments.<name>\")"
            )),
        })
        .collect()
}

fn read_phrases(value: Data) -> Result<Vec<Phrase>, String> {
    let mut phrases = Vec::new();
    for (name, value) in named("phrases", value)? {
        if !is_valid_name(&name) {
            return Err(format!(
                "phrase '{name}': a name is 1 to {MAX_NAME_LEN} of a-z, 0-9 and _"
            ));
        }
        let place = format!("phrase `{name}`");
        let Data::Table(fields) = value else {
            return Err(format!("{place} is a {}, not a table", kind(&value)));
        };
        let mut phrase = Phrase {
            name: name.clone(),
            steps_per_beat: DEFAULT_STEPS_PER_BEAT,
            instrument: None,
            steps: Vec::new(),
        };
        let mut steps = None;
        for (key, value) in fields {
            let Data::Str(key) = key else {
                return Err(format!("{place} has a {} key", kind(&key)));
            };
            match key.as_str() {
                "steps_per_beat" => {
                    phrase.steps_per_beat = number(&value).filter(|v| *v > 0.0).ok_or(format!(
                        "{place}: `steps_per_beat` must be a positive number"
                    ))?;
                }
                "instrument" => {
                    phrase.instrument = name_or_empty(&format!("{place}'s `instrument`"), value)?
                }
                "steps" => steps = Some(read_steps(&place, value)?),
                _ => {
                    return Err(format!(
                        "{place} has `{key}`; a phrase has `steps_per_beat`, `instrument` and `steps`"
                    ));
                }
            }
        }
        phrase.steps = steps.ok_or(format!("{place} has no `steps`"))?;
        phrases.push(phrase);
    }
    Ok(phrases)
}

/// A phrase's `steps`: a step string or a token array.
fn read_steps(place: &str, value: Data) -> Result<Vec<PhraseStep>, String> {
    let steps: Vec<PhraseStep> = match value {
        Data::Str(text) => crate::pattern::parse_step_string(&text)
            .map_err(|e| format!("{place}: {e}"))?
            .into_iter()
            .map(|s| PhraseStep {
                step: pattern_doc::from_engine(s),
                instrument: None,
            })
            .collect(),
        Data::Table(entries) => pattern_doc::read_tokens(place, entries, Tokens::Phrase)?
            .into_iter()
            .map(|(step, instrument)| PhraseStep { step, instrument })
            .collect(),
        other => {
            return Err(format!(
                "{place}: `steps` is a {}, not a step string or token array",
                kind(&other)
            ));
        }
    };
    if steps.is_empty() {
        return Err(format!("{place} has no steps"));
    }
    Ok(steps)
}

fn read_chains(value: Data) -> Result<Vec<Chain>, String> {
    let mut chains = Vec::new();
    for (name, value) in named("chains", value)? {
        if !is_valid_name(&name) {
            return Err(format!(
                "chain '{name}': a name is 1 to {MAX_NAME_LEN} of a-z, 0-9 and _"
            ));
        }
        let place = format!("chain `{name}`");
        let entries = list(&place, value)?;
        if entries.is_empty() {
            return Err(format!("{place} has no chain entries"));
        }
        if entries.len() > MAX_CHAIN_ENTRIES {
            return Err(format!(
                "{place} has {} chain entries; a chain has at most {MAX_CHAIN_ENTRIES}",
                entries.len()
            ));
        }
        let entries = entries
            .into_iter()
            .enumerate()
            .map(|(i, entry)| read_entry(&format!("{place}: chain entry {}", i + 1), entry))
            .collect::<Result<_, _>>()?;
        chains.push(Chain { name, entries });
    }
    Ok(chains)
}

/// A chain entry: `"name"` or `{ phrase = "name", transpose = 12 }`.
fn read_entry(place: &str, entry: Data) -> Result<ChainEntry, String> {
    let fields = match entry {
        Data::Str(phrase) => {
            return Ok(ChainEntry {
                phrase,
                transpose: 0,
            });
        }
        Data::Table(fields) => fields,
        other => {
            return Err(format!(
                "{place} is a {}, not a phrase's name",
                kind(&other)
            ));
        }
    };
    let mut phrase = None;
    let mut transpose = 0;
    for (key, value) in fields {
        match (key, value) {
            (Data::Str(k), Data::Str(name)) if k == "phrase" => phrase = Some(name),
            (Data::Str(k), value) if k == "transpose" => {
                transpose = number(&value)
                    .filter(|t| t.fract() == 0.0)
                    .ok_or(format!("{place}: transpose must be whole semitones"))?
                    as i32;
            }
            _ => {
                return Err(format!(
                    "{place} is a phrase's name or {{ phrase = name, transpose = n }}"
                ));
            }
        }
    }
    let phrase = phrase.ok_or(format!("{place} names no phrase"))?;
    Ok(ChainEntry { phrase, transpose })
}

fn read_rows(value: Data) -> Result<Vec<Vec<Option<String>>>, String> {
    let mut rows = Vec::new();
    for (r, row) in list("`rows`", value)?.into_iter().enumerate() {
        let place = format!("row {}", r + 1);
        let cells = list(&place, row)?;
        if cells.len() > MAX_TRACKS {
            return Err(format!(
                "{place} has {} tracks; a song has at most {MAX_TRACKS}",
                cells.len()
            ));
        }
        let cells = cells
            .into_iter()
            .enumerate()
            .map(|(t, cell)| name_or_empty(&format!("{place}, track {}", t + 1), cell))
            .collect::<Result<_, _>>()?;
        rows.push(cells);
    }
    Ok(rows)
}

// ----------------------------------------------------------------- saving

/// The file text for a song: plain data (ADR 0014), each part in the
/// order the song holds it.
pub(crate) fn save(song: &Song) -> String {
    let mut out = String::from(HEADER);
    out.push_str("return {\n");
    out.push_str(&format!("  bpm = {},\n", format_number(song.bpm)));
    out.push_str(&format!("  loop = {},\n", song.looping));
    out.push_str("  instruments = {\n");
    for link in &song.instruments {
        out.push_str(&format!(
            "    {} = require(\"instruments.{}\"),\n",
            key(&link.name),
            link.file
        ));
    }
    out.push_str("  },\n  phrases = {\n");
    for phrase in &song.phrases {
        out.push_str(&format!("    {} = {{\n", key(&phrase.name)));
        out.push_str(&format!(
            "      steps_per_beat = {},\n",
            format_number(phrase.steps_per_beat)
        ));
        if let Some(instrument) = &phrase.instrument {
            out.push_str(&format!("      instrument = {},\n", lua_string(instrument)));
        }
        out.push_str("      steps = {\n");
        for line in phrase.steps.chunks(TOKENS_PER_LINE) {
            let entries: Vec<String> = line
                .iter()
                .map(|s| pattern_doc::token_entry_naming(s.step, s.instrument.as_deref()))
                .collect();
            out.push_str(&format!("        {},\n", entries.join(", ")));
        }
        out.push_str("      },\n    },\n");
    }
    out.push_str("  },\n  chains = {\n");
    for chain in &song.chains {
        let entries: Vec<String> = chain
            .entries
            .iter()
            .map(|e| match e.transpose {
                0 => lua_string(&e.phrase),
                t => format!("{{ phrase = {}, transpose = {t} }}", lua_string(&e.phrase)),
            })
            .collect();
        out.push_str(&format!(
            "    {} = {{ {} }},\n",
            key(&chain.name),
            entries.join(", ")
        ));
    }
    out.push_str("  },\n  rows = {\n");
    for row in &song.rows {
        let cells: Vec<String> = row
            .iter()
            .map(|cell| cell.as_deref().map_or("false".into(), lua_string))
            .collect();
        if cells.is_empty() {
            out.push_str("    {},\n");
        } else {
            out.push_str(&format!("    {{ {} }},\n", cells.join(", ")));
        }
    }
    out.push_str("  },\n}\n");
    out
}

// ---------------------------------------------------------------- editing

/// One edit to a [`Document`]. A gesture is the commands between
/// [`Command::Begin`] and [`Command::End`]; any other command is a gesture
/// on its own. Undo takes back one gesture. Step edits name their phrase
/// and step (from 0); a phrase or step the song doesn't have changes
/// nothing.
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
    /// Adds phrase `name` ([`NEW_PHRASE_STEPS`] rests at
    /// [`DEFAULT_STEPS_PER_BEAT`]) starting on `instrument`. Refused for a
    /// name [`phrase_name_problem`] refuses.
    NewPhrase {
        name: String,
        instrument: Option<String>,
    },
    /// Renames phrase `old` to `new`, and every chain entry that plays
    /// it. Refused for a name [`phrase_name_problem`] refuses.
    RenamePhrase { old: String, new: String },
    /// Writes `step` (a note, a rest or a tie) at `at`, keeping the
    /// instrument the step names.
    Set {
        phrase: String,
        at: usize,
        step: Step,
    },
    /// Wrapping insert at `at`: the steps from it on shift down one and the
    /// last wraps into `at`. The length doesn't change.
    Insert { phrase: String, at: usize },
    /// Deletes step `at`: the steps below move up one and a rest fills the
    /// end. The length doesn't change.
    Delete { phrase: String, at: usize },
    /// Moves the note at `at` by `semitones`, keeping it in
    /// [`LOWEST_NOTE`]..=[`HIGHEST_NOTE`].
    Transpose {
        phrase: String,
        at: usize,
        semitones: i32,
    },
    /// Sets the step volume of the note or tie at `at`, held to 0..=1.
    SetVolume {
        phrase: String,
        at: usize,
        volume: f32,
    },
    /// Sets the step command at `at` (`None` clears it). One the step's
    /// kind doesn't allow changes nothing.
    SetCmd {
        phrase: String,
        at: usize,
        cmd: Option<StepCommand>,
    },
    /// Makes step `at` change to instrument `name` (`None`: keep the one
    /// before). The name must be one the song links ([`Command::Link`]).
    SetStepInstrument {
        phrase: String,
        at: usize,
        name: Option<String>,
    },
    /// Sets the instrument a phrase starts on (a name the song links).
    SetPhraseInstrument {
        phrase: String,
        name: Option<String>,
    },
    /// Sets a phrase's step rate. The steps stay as they are: the phrase
    /// plays them faster or slower. A value that isn't positive changes
    /// nothing.
    SetStepsPerBeat { phrase: String, steps_per_beat: f32 },
    /// Makes a phrase `len` steps long (1 to [`MAX_PHRASE_STEPS`]):
    /// lengthening adds rests. Inside a gesture it works from the phrase
    /// the gesture started on, so a knob drag that shortens and lengthens
    /// again loses nothing.
    SetLength { phrase: String, len: usize },
    /// Sets the song's `bpm`. A value that isn't positive changes nothing.
    SetBpm(f32),
    /// Links instrument file `file` under its own name, unless the song
    /// links it already. Refused when another file has that name.
    Link { file: String },
}

/// A song being edited, with its undo history. Editor state that isn't
/// saved (the cursor, the phrase on screen) lives in the tab.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Document {
    now: Song,
    undo: Vec<Song>,
    /// What undo took back, latest last; a new edit clears it.
    redo: Vec<Song>,
    /// The song before the open gesture.
    gesture: Option<Song>,
}

impl Document {
    pub(crate) fn new(song: Song) -> Self {
        Document {
            now: song,
            undo: Vec::new(),
            redo: Vec::new(),
            gesture: None,
        }
    }

    pub(crate) fn song(&self) -> &Song {
        &self.now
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

    /// Applies `command`, or refuses it with the reason, changing nothing.
    pub(crate) fn apply(&mut self, command: Command) -> Result<(), String> {
        match command {
            Command::Begin => {
                self.end_gesture();
                self.gesture = Some(self.now.clone());
            }
            Command::End => self.end_gesture(),
            Command::Undo => {
                self.end_gesture();
                if let Some(before) = self.undo.pop() {
                    let undone = std::mem::replace(&mut self.now, before);
                    self.redo.push(undone);
                }
            }
            Command::Redo => {
                self.end_gesture();
                if let Some(after) = self.redo.pop() {
                    let before = std::mem::replace(&mut self.now, after);
                    self.undo.push(before);
                }
            }
            edit => {
                let mut song = self.now.clone();
                change(&mut song, self.gesture.as_ref(), edit)?;
                let own_gesture = self.gesture.is_none();
                if own_gesture {
                    self.gesture = Some(std::mem::replace(&mut self.now, song));
                    self.end_gesture();
                } else {
                    self.now = song;
                }
            }
        }
        Ok(())
    }
}

/// Applies an edit to `song`; `start` is the song the open gesture began
/// on, if one is open.
fn change(song: &mut Song, start: Option<&Song>, edit: Command) -> Result<(), String> {
    match edit {
        Command::Begin | Command::End | Command::Undo | Command::Redo => {
            unreachable!("not an edit")
        }
        Command::NewPhrase { name, instrument } => {
            if let Some(problem) = phrase_name_problem(song, None, &name) {
                return Err(problem);
            }
            song.phrases.push(Phrase {
                name,
                steps_per_beat: DEFAULT_STEPS_PER_BEAT,
                instrument,
                steps: vec![PhraseStep::REST; NEW_PHRASE_STEPS],
            });
        }
        Command::RenamePhrase { old, new } => {
            if old == new || song.phrase(&old).is_none() {
                return Ok(());
            }
            if let Some(problem) = phrase_name_problem(song, Some(&old), &new) {
                return Err(problem);
            }
            if let Some(phrase) = song.phrase_mut(&old) {
                phrase.name = new.clone();
            }
            for entry in song
                .chains
                .iter_mut()
                .flat_map(|c| &mut c.entries)
                .filter(|e| e.phrase == old)
            {
                entry.phrase = new.clone();
            }
        }
        Command::Link { file } => {
            if song.linked_as(&file).is_some() {
                return Ok(());
            }
            if !super::editor_file::is_file_name(&file) {
                return Err(format!("\"{file}\" isn't an instrument file's name"));
            }
            if song.link(&file).is_some() {
                return Err(format!("the song already names another instrument {file}"));
            }
            song.instruments.push(Link {
                name: file.clone(),
                file,
            });
        }
        Command::SetBpm(bpm) => {
            if bpm.is_finite() && bpm > 0.0 {
                song.bpm = bpm;
            }
        }
        Command::SetStepsPerBeat {
            phrase,
            steps_per_beat,
        } => {
            if let Some(p) = song.phrase_mut(&phrase)
                && steps_per_beat.is_finite()
                && steps_per_beat > 0.0
            {
                p.steps_per_beat = steps_per_beat;
            }
        }
        Command::SetLength { phrase, len } => {
            if !(1..=MAX_PHRASE_STEPS).contains(&len) {
                return Ok(());
            }
            let from = start
                .and_then(|s| s.phrase(&phrase))
                .map(|p| p.steps.clone());
            if let Some(p) = song.phrase_mut(&phrase) {
                let mut steps = from.unwrap_or_else(|| p.steps.clone());
                steps.resize(len, PhraseStep::REST);
                p.steps = steps;
            }
        }
        Command::SetPhraseInstrument { phrase, name } => {
            if name.as_deref().is_some_and(|n| song.link(n).is_none()) {
                return Err(unlinked(name.as_deref().unwrap_or_default()));
            }
            if let Some(p) = song.phrase_mut(&phrase) {
                p.instrument = name;
            }
        }
        Command::SetStepInstrument { phrase, at, name } => {
            if name.as_deref().is_some_and(|n| song.link(n).is_none()) {
                return Err(unlinked(name.as_deref().unwrap_or_default()));
            }
            if let Some(s) = step_mut(song, &phrase, at) {
                s.instrument = name;
            }
        }
        Command::Set { phrase, at, step } => {
            if let Some(s) = step_mut(song, &phrase, at) {
                s.step = step;
            }
        }
        Command::Insert { phrase, at } => {
            if let Some(steps) = steps_from(song, &phrase, at) {
                steps.rotate_right(1);
            }
        }
        Command::Delete { phrase, at } => {
            if let Some(steps) = steps_from(song, &phrase, at) {
                steps.rotate_left(1);
                if let Some(last) = steps.last_mut() {
                    *last = PhraseStep::REST;
                }
            }
        }
        Command::Transpose {
            phrase,
            at,
            semitones,
        } => {
            if let Some(PhraseStep {
                step: Step::Note { midi, .. },
                ..
            }) = step_mut(song, &phrase, at)
            {
                let moved = *midi + semitones;
                if (LOWEST_NOTE..=HIGHEST_NOTE).contains(&moved) {
                    *midi = moved;
                }
            }
        }
        Command::SetVolume { phrase, at, volume } => {
            if !volume.is_finite() {
                return Ok(());
            }
            let volume = volume.clamp(0.0, 1.0);
            match step_mut(song, &phrase, at).map(|s| &mut s.step) {
                Some(Step::Note { volume: held, .. }) => *held = pattern_doc::note_volume(volume),
                Some(Step::Tie { volume: held, .. }) => *held = Some(volume),
                _ => {}
            }
        }
        Command::SetCmd { phrase, at, cmd } => {
            if let Some(s) = step_mut(song, &phrase, at)
                && let Some(new) = s.step.with_cmd(cmd)
            {
                s.step = new;
            }
        }
    }
    Ok(())
}

/// The refusal for an instrument name the song doesn't link.
fn unlinked(name: &str) -> String {
    format!("the song links no instrument named {name}")
}

fn step_mut<'a>(song: &'a mut Song, phrase: &str, at: usize) -> Option<&'a mut PhraseStep> {
    song.phrase_mut(phrase)?.steps.get_mut(at)
}

/// A phrase's steps from `at` on, when `at` is one of its steps.
fn steps_from<'a>(song: &'a mut Song, phrase: &str, at: usize) -> Option<&'a mut [PhraseStep]> {
    let steps = song.phrase_mut(phrase)?.steps.get_mut(at..)?;
    (!steps.is_empty()).then_some(steps)
}

/// Song files, as [`editor_file`](super::editor_file) handles them.
pub(crate) struct SongKind;

impl super::editor_file::Kind for SongKind {
    type Data = Song;
    type Doc = Document;
    type Command = Command;
    type Moved = ();

    fn noun(&self) -> &'static str {
        "song"
    }
    fn load(&self, text: &str) -> Result<Song, String> {
        load(text)
    }
    fn save(&self, song: &Song) -> String {
        save(song)
    }
    fn new_text(&self) -> String {
        save(&new_song())
    }
    fn stem(&self) -> &str {
        "song"
    }
    fn open(&self, song: Song) -> Document {
        Document::new(song)
    }
    fn data<'a>(&self, doc: &'a Document) -> &'a Song {
        doc.song()
    }
    fn apply(&self, doc: &mut Document, command: Command) -> Result<(), String> {
        doc.apply(command)
    }
    fn in_gesture(&self, doc: &Document) -> bool {
        doc.in_gesture()
    }
    fn move_file(&self, dir: &std::path::Path, old: &str, new: &str) -> Result<(), String> {
        super::editor_file::plain_move(dir, old, new)
    }
}

// ---------------------------------------------------------------- playing

/// The song `song.play` would play for phrase `phrase` alone: the song's
/// `bpm` and instruments, a chain holding just the phrase, on one row of
/// one track, looping. `load` reads an instrument file by name, or says
/// why it can't.
pub(crate) fn audition_spec(
    song: &Song,
    phrase: &str,
    load: impl Fn(&str) -> Result<crate::audio_engine::InstrumentOpts, String>,
) -> Result<crate::song::SongSpec, String> {
    use crate::song::{EntrySpec, PhraseSpec, SongSpec};
    use std::collections::BTreeMap;
    let p = song
        .phrase(phrase)
        .ok_or_else(|| format!("the song has no phrase {phrase}"))?;
    // Only the instruments the phrase names: one that doesn't load
    // elsewhere in the song never stops it playing.
    let mut instruments = BTreeMap::new();
    let names = p
        .instrument
        .iter()
        .chain(p.steps.iter().filter_map(|s| s.instrument.as_ref()));
    for name in names {
        if instruments.contains_key(name) {
            continue;
        }
        let file = song.link(name).ok_or_else(|| unlinked(name))?;
        instruments.insert(name.clone(), load(file)?);
    }
    let spec = PhraseSpec {
        steps: p.steps.iter().map(|s| engine_step(s.step)).collect(),
        steps_per_beat: p.steps_per_beat,
        instrument: p.instrument.clone(),
        step_instruments: p
            .steps
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((i, s.instrument.clone()?)))
            .collect(),
    };
    Ok(SongSpec {
        bpm: song.bpm,
        looping: true,
        instruments,
        phrases: BTreeMap::from([(phrase.to_string(), spec)]),
        chains: BTreeMap::from([(phrase.to_string(), vec![EntrySpec::from(phrase)])]),
        rows: vec![vec![Some(phrase.to_string())]],
    })
}

/// A document step as the engine plays it.
fn engine_step(step: Step) -> crate::pattern::Step {
    use crate::pattern::{Step as E, StepParams};
    match step {
        Step::Note { midi, volume, cmd } => E::Pitch(
            crate::pattern::midi_to_freq(midi),
            StepParams { volume, cmd },
        ),
        Step::Rest { cmd } => E::Rest { cmd },
        Step::Tie { volume, cmd } => E::Tie { volume, cmd },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step_command::CommandType;

    /// A song file as the editor writes it: two instruments, a phrase
    /// whose steps change instrument and carry volumes and commands, a
    /// transposed chain entry, and rows with an empty song cell.
    const SONG: &str = "\
-- Song file written by the nekomata song editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  bpm = 112,
  loop = false,
  instruments = {
    bass = require(\"instruments.bass\"),
    lead = require(\"instruments.lead\"),
  },
  phrases = {
    [\"01\"] = {
      steps_per_beat = 4,
      instrument = \"bass\",
      steps = {
        \"A2\", \"-\", { note = \"C3\", volume = 0.5, instrument = \"lead\" }, \"&\",
        { note = \"E3\", cmd = \"PSL05\" }, { note = \"-\", instrument = \"bass\" },
      },
    },
    hook = {
      steps_per_beat = 2,
      steps = {
        { note = \"C4\", instrument = \"lead\" }, \"-\",
      },
    },
  },
  chains = {
    verse = { \"01\", { phrase = \"hook\", transpose = -5 } },
    tail = { \"hook\" },
  },
  rows = {
    { \"verse\", false, \"tail\" },
    { false, \"tail\" },
  },
}
";

    fn doc(text: &str) -> Document {
        Document::new(load(text).expect("loads"))
    }

    fn edit(doc: &mut Document, command: Command) {
        doc.apply(command).expect("applies");
    }

    fn phrase<'a>(doc: &'a Document, name: &str) -> &'a Phrase {
        doc.song().phrase(name).expect("the phrase")
    }

    #[test]
    fn a_song_file_loads_and_saves_to_identical_text() {
        assert_eq!(save(&load(SONG).unwrap()), SONG);
    }

    #[test]
    fn a_step_naming_an_instrument_loads_with_it() {
        let song = load(SONG).unwrap();
        let p = song.phrase("01").unwrap();
        assert_eq!(p.steps.len(), 6);
        assert_eq!(p.steps[2].instrument.as_deref(), Some("lead"));
        assert_eq!(p.steps[2].step.volume(), Some(0.5));
        assert_eq!(p.instrument_at(1), Some(("bass", None)));
        assert_eq!(p.instrument_at(3), Some(("lead", Some(2))));
        assert_eq!(p.instrument_at(5), Some(("bass", Some(5))));
        assert_eq!(song.chains[0].entries[1].transpose, -5);
        assert_eq!(song.rows[1], [None, Some("tail".to_string())]);
    }

    #[test]
    fn a_file_migrate_wrote_opens_and_saves_the_same_song() {
        let text = std::fs::read_to_string("examples/band/songs/verse.lua").unwrap();
        let song = load(&text).expect("migrate's song opens");
        assert_eq!(load(&save(&song)).unwrap(), song);
        assert_eq!(song.bpm, 112.0);
        assert_eq!(song.link("bass"), Some("bass"));
    }

    #[test]
    fn a_file_that_isnt_plain_song_data_opens_read_only_with_the_reason() {
        let read_only = |text: &str| load(text).unwrap_err();
        assert!(read_only("local x = 1 return { bpm = x }").contains("local"));
        assert_eq!(
            read_only("return { tempo = 3 }"),
            "`tempo` isn't part of a song file; it has `bpm`, `loop`, `instruments`, `phrases`, \
             `chains` and `rows`"
        );
        assert_eq!(
            read_only("return { phrases = { Verse = { steps = { \"C4\" } } } }"),
            "phrase 'Verse': a name is 1 to 8 of a-z, 0-9 and _"
        );
        assert_eq!(
            read_only("return { chains = { c = { { phrase = \"a\", transpose = 0.5 } } } }"),
            "chain `c`: chain entry 1: transpose must be whole semitones"
        );
        assert_eq!(
            read_only("return { phrases = { a = { steps = { { note = \"C4\", slide = 1 } } } } }"),
            format!("phrase `a`: step 1: {}", crate::pattern::SLIDE_RETIRED)
        );
        assert!(
            read_only(
                "return { phrases = { a = { steps = { { note = \"-\", cmd = \"PSL05\" } } } } }"
            )
            .starts_with("phrase `a`: step 1:"),
            "a command its step refuses names the step"
        );
    }

    #[test]
    fn a_new_song_opens_and_its_first_phrase_is_named_01() {
        let mut doc = Document::new(load(&save(&new_song())).unwrap());
        assert_eq!(next_phrase_name(doc.song()), "01");
        edit(
            &mut doc,
            Command::NewPhrase {
                name: "01".into(),
                instrument: None,
            },
        );
        assert_eq!(next_phrase_name(doc.song()), "02");
        let p = phrase(&doc, "01");
        assert_eq!(p.steps, vec![PhraseStep::REST; NEW_PHRASE_STEPS]);
        assert_eq!(p.steps_per_beat, 4.0);
        assert_eq!(
            doc.apply(Command::NewPhrase {
                name: "01".into(),
                instrument: None,
            }),
            Err("a phrase named 01 already exists".into())
        );
    }

    #[test]
    fn written_steps_instruments_and_commands_save_and_reopen_unchanged() {
        let mut doc = doc(&save(&new_song()));
        edit(
            &mut doc,
            Command::Link {
                file: "lead".into(),
            },
        );
        edit(
            &mut doc,
            Command::NewPhrase {
                name: "01".into(),
                instrument: Some("lead".into()),
            },
        );
        let p = || "01".to_string();
        edit(
            &mut doc,
            Command::Set {
                phrase: p(),
                at: 0,
                step: Step::note(60, 1.0),
            },
        );
        edit(
            &mut doc,
            Command::SetVolume {
                phrase: p(),
                at: 0,
                volume: 0.25,
            },
        );
        let cmd = Some(StepCommand {
            kind: CommandType::Psl,
            value: 5,
        });
        edit(
            &mut doc,
            Command::SetCmd {
                phrase: p(),
                at: 0,
                cmd,
            },
        );
        edit(
            &mut doc,
            Command::Set {
                phrase: p(),
                at: 1,
                step: Step::TIE,
            },
        );
        edit(
            &mut doc,
            Command::Link {
                file: "bass".into(),
            },
        );
        edit(
            &mut doc,
            Command::SetStepInstrument {
                phrase: p(),
                at: 4,
                name: Some("bass".into()),
            },
        );
        let text = save(doc.song());
        assert!(
            text.contains(
                "{ note = \"C4\", volume = 0.25, cmd = \"PSL05\" }, \"&\", \"-\", \"-\",\n        \
                 { note = \"-\", instrument = \"bass\" },"
            ),
            "{text}"
        );
        assert_eq!(load(&text).unwrap(), *doc.song());
        assert_eq!(save(&load(&text).unwrap()), text);
    }

    #[test]
    fn a_step_instrument_must_be_one_the_song_links() {
        let mut doc = doc(SONG);
        assert_eq!(
            doc.apply(Command::SetStepInstrument {
                phrase: "01".into(),
                at: 0,
                name: Some("pad".into()),
            }),
            Err("the song links no instrument named pad".into())
        );
        edit(&mut doc, Command::Link { file: "pad".into() });
        assert_eq!(doc.song().link("pad"), Some("pad"));
        edit(&mut doc, Command::Link { file: "pad".into() });
        assert_eq!(doc.song().instruments.len(), 3, "linked once");
    }

    #[test]
    fn renaming_a_phrase_renames_every_chain_entry_that_plays_it() {
        let mut doc = doc(SONG);
        edit(
            &mut doc,
            Command::RenamePhrase {
                old: "hook".into(),
                new: "riff".into(),
            },
        );
        let song = doc.song();
        assert!(song.phrase("hook").is_none());
        assert!(song.phrase("riff").is_some());
        let plays: Vec<(&str, &str)> = song
            .chains
            .iter()
            .flat_map(|c| {
                c.entries
                    .iter()
                    .map(|e| (c.name.as_str(), e.phrase.as_str()))
            })
            .collect();
        assert_eq!(
            plays,
            [("verse", "01"), ("verse", "riff"), ("tail", "riff")]
        );
        assert_eq!(
            song.chains[0].entries[1].transpose, -5,
            "keeps its transpose"
        );
    }

    #[test]
    fn a_phrase_name_the_song_cant_hold_is_refused() {
        let mut doc = doc(SONG);
        let rename = |new: &str| Command::RenamePhrase {
            old: "hook".into(),
            new: new.into(),
        };
        assert_eq!(
            doc.apply(rename("01")),
            Err("a phrase named 01 already exists".into())
        );
        assert_eq!(
            doc.apply(rename("Hook")),
            Err("\"Hook\" isn't a phrase name: use 1 to 8 of a-z, 0-9 and _".into())
        );
        assert!(doc.apply(rename("toolongname")).is_err());
        assert_eq!(doc.song(), &load(SONG).unwrap(), "nothing changed");
    }

    #[test]
    fn undo_takes_back_each_edit_and_redo_puts_it_back() {
        let original = load(SONG).unwrap();
        let mut doc = Document::new(original.clone());
        let p = || "01".to_string();
        let edits = [
            Command::Set {
                phrase: p(),
                at: 1,
                step: Step::note(64, 1.0),
            },
            Command::Insert { phrase: p(), at: 0 },
            Command::Delete { phrase: p(), at: 2 },
            Command::Transpose {
                phrase: p(),
                at: 1,
                semitones: 12,
            },
            Command::SetVolume {
                phrase: p(),
                at: 1,
                volume: 0.3,
            },
            Command::SetCmd {
                phrase: p(),
                at: 4,
                cmd: None,
            },
            Command::SetStepInstrument {
                phrase: p(),
                at: 1,
                name: Some("lead".into()),
            },
            Command::SetPhraseInstrument {
                phrase: p(),
                name: None,
            },
            Command::SetStepsPerBeat {
                phrase: p(),
                steps_per_beat: 3.0,
            },
            Command::SetLength {
                phrase: p(),
                len: 9,
            },
            Command::SetBpm(90.0),
            Command::Link { file: "pad".into() },
            Command::NewPhrase {
                name: "02".into(),
                instrument: None,
            },
            Command::RenamePhrase {
                old: "01".into(),
                new: "intro".into(),
            },
        ];
        let mut seen = vec![original.clone()];
        for command in edits {
            edit(&mut doc, command.clone());
            assert_ne!(doc.song(), seen.last().unwrap(), "{command:?} changed it");
            seen.push(doc.song().clone());
        }
        for before in seen.iter().rev().skip(1) {
            edit(&mut doc, Command::Undo);
            assert_eq!(doc.song(), before);
        }
        edit(&mut doc, Command::Redo);
        assert_eq!(doc.song(), &seen[1]);
    }

    #[test]
    fn insert_and_delete_move_each_steps_instrument_with_it() {
        let mut doc = doc(SONG);
        edit(
            &mut doc,
            Command::Insert {
                phrase: "01".into(),
                at: 2,
            },
        );
        let p = phrase(&doc, "01");
        assert_eq!(p.steps[3].instrument.as_deref(), Some("lead"));
        assert_eq!(
            p.steps[2].instrument.as_deref(),
            Some("bass"),
            "the last wrapped"
        );
        assert_eq!(p.steps.len(), 6);
        edit(
            &mut doc,
            Command::Delete {
                phrase: "01".into(),
                at: 0,
            },
        );
        let p = phrase(&doc, "01");
        assert_eq!(p.steps[2].instrument.as_deref(), Some("lead"));
        assert_eq!(p.steps[5], PhraseStep::REST);
    }

    #[test]
    fn a_length_drag_shortens_and_lengthens_again_without_losing_steps() {
        let mut doc = doc(SONG);
        let len = |len| Command::SetLength {
            phrase: "01".into(),
            len,
        };
        let before = phrase(&doc, "01").steps.clone();
        edit(&mut doc, Command::Begin);
        edit(&mut doc, len(2));
        assert_eq!(phrase(&doc, "01").steps.len(), 2);
        edit(&mut doc, len(8));
        edit(&mut doc, Command::End);
        let p = phrase(&doc, "01");
        assert_eq!(p.steps[..6], before[..]);
        assert_eq!(p.steps[6..], [PhraseStep::REST, PhraseStep::REST]);
        edit(&mut doc, Command::Undo);
        assert_eq!(phrase(&doc, "01").steps, before, "one undo");
        edit(&mut doc, len(0));
        edit(&mut doc, len(MAX_PHRASE_STEPS + 1));
        assert_eq!(phrase(&doc, "01").steps, before, "out of range");
    }

    #[test]
    fn a_command_the_step_doesnt_allow_changes_nothing() {
        let mut doc = doc(SONG);
        let psl = Some(StepCommand {
            kind: CommandType::Psl,
            value: 3,
        });
        edit(
            &mut doc,
            Command::SetCmd {
                phrase: "01".into(),
                at: 1,
                cmd: psl,
            },
        );
        assert_eq!(phrase(&doc, "01").steps[1].step, Step::REST);
    }

    #[test]
    fn the_audition_is_a_one_row_song_of_just_the_phrase_at_the_songs_bpm() {
        use crate::song::EntrySpec;
        let song = load(SONG).unwrap();
        let mut asked = std::cell::RefCell::new(Vec::new());
        let spec = audition_spec(&song, "01", |file| {
            asked.borrow_mut().push(file.to_string());
            Ok(crate::audio_engine::InstrumentOpts::default())
        })
        .unwrap();
        assert_eq!(asked.get_mut().as_slice(), ["bass", "lead"]);
        assert_eq!(spec.bpm, 112.0);
        assert!(spec.looping);
        assert_eq!(spec.rows, [[Some("01".to_string())]]);
        assert_eq!(spec.chains["01"], [EntrySpec::from("01")]);
        let p = &spec.phrases["01"];
        assert_eq!(p.instrument.as_deref(), Some("bass"));
        assert_eq!(
            p.step_instruments,
            [(2, "lead".to_string()), (5, "bass".to_string())]
        );
        let compiled = crate::song::compile(spec).expect("compiles as song.compile would");
        assert_eq!(compiled.rows.len(), 1);
    }

    #[test]
    fn an_instrument_that_doesnt_load_is_why_the_audition_cant_play() {
        let song = load(SONG).unwrap();
        let err = audition_spec(&song, "hook", |file| Err(format!("{file} is missing")));
        assert_eq!(err.unwrap_err(), "lead is missing");
    }
}
