//! The Song document: one song file's contents (`songs/<name>.lua`, ADR
//! 0028) as the song editor sees them. No drawing: [`load`] turns file
//! text into a [`Song`] (or the reason the file opens read-only), [`save`]
//! turns it back into file text, and [`Document`] edits it with one undo
//! history for the whole file: its phrases, chains and rows alike.
//!
//! The editor never leaves a song `song.compile` refuses: [`load`] opens
//! one that doesn't compile read-only with the compile error, and
//! [`Document::apply`] refuses an edit that would make one
//! ([`compile_problem`]).
//!
//! The arrangement screen edits the **song grid** (rows of **song cells**,
//! each naming a chain or empty) and the **chain entries** of a chain:
//! placing, clearing, pasting and moving song cells, adding, copying,
//! removing, pasting and moving chain entries, cloning and renaming
//! chains and phrases ([`clone_name`]), and clearing the chains and
//! phrases the song grid doesn't reach ([`unused`]).
//!
//! The phrase screen edits one **phrase** at a time, by name. Its steps
//! are [`Step`]s, each with the instrument it may change to; the step
//! volume and step command rules are [`step_doc`]'s, so the editor never
//! writes what `song.compile` refuses.

use super::instrument_doc::format_number;
use super::restricted_loader::{self, Data};
use super::step_doc::{
    self, HIGHEST_NOTE, LOWEST_NOTE, Step, TOKENS_PER_LINE, Tokens, key, lua_string,
};
use crate::song::{MAX_CHAIN_ENTRIES, MAX_NAME_LEN, MAX_TRACKS, RowMarkers, is_valid_name};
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

/// The most steps the editor gives a phrase. A longer phrase written by
/// hand still opens.
pub(crate) const MAX_PHRASE_STEPS: usize = 64;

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
    /// `instruments`; `None` when its first step names one.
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
    pub instruments: Vec<Link>,
    pub phrases: Vec<Phrase>,
    pub chains: Vec<Chain>,
    /// Each row's song cells, left to right: a chain's name or empty.
    pub rows: Vec<Vec<Option<String>>>,
    /// Each row's row markers (ADR 0036), by row; a row past the end has
    /// none. Never longer than `rows`.
    pub markers: Vec<RowMarkers>,
}

/// One of a row's three **row markers** (ADR 0036).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Marker {
    LoopStart,
    LoopBack,
    Stop,
}

impl Marker {
    /// In the order the row-number column and the file show them.
    pub(crate) const ALL: [Marker; 3] = [Marker::LoopStart, Marker::LoopBack, Marker::Stop];

    /// Its key on a row's table in a song file.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Marker::LoopStart => "loop_start",
            Marker::LoopBack => "loop_back",
            Marker::Stop => "stop",
        }
    }

    /// Its flag in `markers`.
    pub(crate) fn of(self, markers: &mut RowMarkers) -> &mut bool {
        match self {
            Marker::LoopStart => &mut markers.loop_start,
            Marker::LoopBack => &mut markers.loop_back,
            Marker::Stop => &mut markers.stop,
        }
    }

    /// Whether `markers` has it.
    pub(crate) fn on(self, mut markers: RowMarkers) -> bool {
        *self.of(&mut markers)
    }
}

impl Song {
    pub(crate) fn phrase(&self, name: &str) -> Option<&Phrase> {
        self.phrases.iter().find(|p| p.name == name)
    }

    fn phrase_mut(&mut self, name: &str) -> Option<&mut Phrase> {
        self.phrases.iter_mut().find(|p| p.name == name)
    }

    pub(crate) fn chain(&self, name: &str) -> Option<&Chain> {
        self.chains.iter().find(|c| c.name == name)
    }

    fn chain_mut(&mut self, name: &str) -> Option<&mut Chain> {
        self.chains.iter_mut().find(|c| c.name == name)
    }

    /// The chain song cell (`row`, `track`) names, if it names one.
    pub(crate) fn song_cell(&self, row: usize, track: usize) -> Option<&str> {
        self.rows.get(row)?.get(track)?.as_deref()
    }

    /// Row `row`'s row markers.
    pub(crate) fn markers_at(&self, row: usize) -> RowMarkers {
        self.markers.get(row).copied().unwrap_or_default()
    }

    /// Turns `marker` on or off on row `row`, adding the rows it needs.
    fn toggle_marker(&mut self, row: usize, marker: Marker) {
        if self.rows.len() <= row {
            self.rows.resize(row + 1, Vec::new());
        }
        if self.markers.len() <= row {
            self.markers.resize(row + 1, RowMarkers::default());
        }
        let flag = marker.of(&mut self.markers[row]);
        *flag = !*flag;
    }

    /// Writes song cell (`row`, `track`), adding the rows and song cells
    /// it needs.
    fn set_song_cell(&mut self, row: usize, track: usize, chain: Option<String>) {
        if chain.is_none() && self.song_cell(row, track).is_none() {
            return;
        }
        if self.rows.len() <= row {
            self.rows.resize(row + 1, Vec::new());
        }
        let cells = &mut self.rows[row];
        if cells.len() <= track {
            cells.resize(track + 1, None);
        }
        cells[track] = chain;
    }

    /// Drops what an edit to the song grid left empty at the ends: each
    /// row's trailing empty song cells, and the trailing empty rows.
    fn tidy_rows(&mut self) {
        for row in &mut self.rows {
            while row.last().is_some_and(Option::is_none) {
                row.pop();
            }
        }
        trim_rows(self);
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
        instruments: Vec::new(),
        phrases: Vec::new(),
        chains: Vec::new(),
        rows: Vec::new(),
        markers: Vec::new(),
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

/// The name a new chain gets: the lowest free `01`, `02`, ...
pub(crate) fn next_chain_name(song: &Song) -> String {
    (1..)
        .map(|n| format!("{n:02}"))
        .find(|name| song.chain(name).is_none())
        .expect("some number is free")
}

/// A clone's name: `name`'s first characters, `_` and the lowest number
/// `taken` doesn't refuse, eight characters at most (`abcdefgh` ->
/// `abcde_01`, ..., `abcd_100`, ... `a_999999`). A clone of a clone
/// counts on from its stem (`abcde_01` -> `abcde_02`). `None` when every
/// number is taken.
pub(crate) fn clone_name(name: &str, taken: impl Fn(&str) -> bool) -> Option<String> {
    let stem = match name.rsplit_once('_') {
        Some((stem, number))
            if !stem.is_empty()
                && !number.is_empty()
                && number.bytes().all(|b| b.is_ascii_digit()) =>
        {
            stem
        }
        _ => name,
    };
    (1..1_000_000).find_map(|n| {
        let number = format!("{n:02}");
        let keep = MAX_NAME_LEN.checked_sub(number.len() + 1)?;
        let clone = format!("{}_{number}", &stem[..stem.len().min(keep)]);
        (keep > 0 && !taken(&clone)).then_some(clone)
    })
}

/// Why `new` can't be chain `old`'s name, or `None` when it can.
pub(crate) fn chain_name_problem(song: &Song, old: Option<&str>, new: &str) -> Option<String> {
    if !is_valid_name(new) {
        return Some(format!(
            "\"{new}\" isn't a chain name: use 1 to {MAX_NAME_LEN} of a-z, 0-9 and _"
        ));
    }
    (old != Some(new) && song.chain(new).is_some())
        .then(|| format!("a chain named {new} already exists"))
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
/// read-only: it isn't plain song data, or it doesn't compile
/// ([`compile_problem`]).
pub(crate) fn load(text: &str) -> Result<Song, String> {
    let song = read(text)?;
    match compile_problem(&song) {
        Some(problem) => Err(problem),
        None => Ok(song),
    }
}

/// Reads a song file's text into a song without compiling it: what a
/// read-only file still draws. The reason when it isn't plain song data.
/// Trailing empty rows are dropped, as the editor doesn't write them.
pub(crate) fn read(text: &str) -> Result<Song, String> {
    let Data::Table(entries) = restricted_loader::read(text)? else {
        return Err("it doesn't return a table".into());
    };
    let mut song = new_song();
    // The retired `loop`, read until `nekomata migrate` retires it.
    let mut looping = false;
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
                let Data::Bool(on) = value else {
                    return Err(format!("`loop` is a {}, not a boolean", kind(&value)));
                };
                looping = on;
            }
            "instruments" => song.instruments = read_links(value)?,
            "phrases" => song.phrases = read_phrases(value)?,
            "chains" => song.chains = read_chains(value)?,
            "rows" => (song.rows, song.markers) = read_rows(value)?,
            _ => {
                return Err(format!(
                    "`{key}` isn't part of a song file; it has `bpm`, `instruments`, \
                     `phrases`, `chains` and `rows`"
                ));
            }
        }
    }
    trim_rows(&mut song);
    if looping {
        loop_back_at_the_end(&mut song);
    }
    Ok(song)
}

/// The retired `loop = true` as `song.compile` reads it: a loop back on
/// the last row, unless the loop it closes holds no chain.
fn loop_back_at_the_end(song: &mut Song) {
    let Some(last) = song.rows.len().checked_sub(1) else {
        return;
    };
    let start = (0..=last)
        .rev()
        .find(|r| song.markers_at(*r).loop_start)
        .unwrap_or(0);
    if song.rows[start..=last]
        .iter()
        .flatten()
        .any(Option::is_some)
    {
        song.markers.resize(song.rows.len(), RowMarkers::default());
        song.markers[last].loop_back = true;
    }
}

/// Drops the trailing empty rows that carry no row marker: the grid
/// scrolls past the last filled row, and nothing below it is written.
fn trim_rows(song: &mut Song) {
    while song
        .rows
        .last()
        .is_some_and(|row| row.iter().all(Option::is_none))
        && song.markers_at(song.rows.len() - 1) == RowMarkers::default()
    {
        song.rows.pop();
    }
    song.markers.truncate(song.rows.len());
    while song.markers.last() == Some(&RowMarkers::default()) {
        song.markers.pop();
    }
}

/// Why `song.compile` would refuse `song`, or `None` when it compiles. The
/// links stand for their instruments, so no instrument file is read. A
/// song with no rows passes: the editor writes one empty row.
pub(crate) fn compile_problem(song: &Song) -> Option<String> {
    use crate::song::{EntrySpec, SongSpec};
    let instruments: std::collections::BTreeMap<_, _> = song
        .instruments
        .iter()
        .map(|l| {
            (
                l.name.clone(),
                crate::audio_engine::InstrumentOpts::default(),
            )
        })
        .collect();
    let phrases = song
        .phrases
        .iter()
        .map(|p| (p.name.clone(), phrase_spec(p)))
        .collect();
    let chains = song
        .chains
        .iter()
        .map(|c| {
            let entries = c
                .entries
                .iter()
                .map(|e| EntrySpec {
                    phrase: e.phrase.clone(),
                    transpose: e.transpose as f32,
                })
                .collect();
            (c.name.clone(), entries)
        })
        .collect();
    let rows = if song.rows.is_empty() {
        vec![Vec::new()]
    } else {
        song.rows.clone()
    };
    let spec = SongSpec {
        bpm: song.bpm,
        looping: false,
        instruments,
        phrases,
        chains,
        rows,
        markers: song.markers.clone(),
    };
    crate::song::compile(spec).err().map(|e| e.message)
}

/// A song's **unused** chains and phrases, by name, in the song's order.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Unused {
    pub chains: Vec<String>,
    pub phrases: Vec<String>,
}

impl Unused {
    pub(crate) fn is_empty(&self) -> bool {
        self.chains.is_empty() && self.phrases.is_empty()
    }
}

/// What the song grid doesn't reach: the chains no song cell names, and
/// the phrases no chain entry of a chain a song cell names plays.
pub(crate) fn unused(song: &Song) -> Unused {
    let placed: std::collections::BTreeSet<&str> = song
        .rows
        .iter()
        .flatten()
        .flatten()
        .map(String::as_str)
        .collect();
    let played: std::collections::BTreeSet<&str> = song
        .chains
        .iter()
        .filter(|c| placed.contains(c.name.as_str()))
        .flat_map(|c| &c.entries)
        .map(|e| e.phrase.as_str())
        .collect();
    Unused {
        chains: song
            .chains
            .iter()
            .filter(|c| !placed.contains(c.name.as_str()))
            .map(|c| c.name.clone())
            .collect(),
        phrases: song
            .phrases
            .iter()
            .filter(|p| !played.contains(p.name.as_str()))
            .map(|p| p.name.clone())
            .collect(),
    }
}

/// A phrase as `song.compile` reads it.
fn phrase_spec(p: &Phrase) -> crate::song::PhraseSpec {
    crate::song::PhraseSpec {
        steps: p.steps.iter().map(|s| engine_step(s.step)).collect(),
        steps_per_beat: p.steps_per_beat,
        instrument: p.instrument.clone(),
        step_instruments: p
            .steps
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((i, s.instrument.clone()?)))
            .collect(),
    }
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
                step: step_doc::from_engine(s),
                instrument: None,
            })
            .collect(),
        Data::Table(entries) => step_doc::read_tokens(place, entries, Tokens::Phrase)?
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

/// Each row's song cells, left to right: a chain's name or empty.
type Rows = Vec<Vec<Option<String>>>;

/// The rows' song cells, and their row markers: keys beside the cells,
/// as `song.compile` reads them.
fn read_rows(value: Data) -> Result<(Rows, Vec<RowMarkers>), String> {
    let mut rows = Vec::new();
    let mut markers = Vec::new();
    for (r, row) in list("`rows`", value)?.into_iter().enumerate() {
        let place = format!("row {}", r + 1);
        let Data::Table(entries) = row else {
            return Err(format!("{place} is a {}, not a list", kind(&row)));
        };
        let mut marks = RowMarkers::default();
        let mut cells = Vec::new();
        for (key, value) in entries {
            let Data::Str(key) = key else {
                cells.push((key, value));
                continue;
            };
            let Some(marker) = Marker::ALL.into_iter().find(|m| m.key() == key) else {
                return Err(format!(
                    "{place}: unknown key `{key}`; a row holds chain names and \
                     `loop_start`, `loop_back`, `stop`"
                ));
            };
            let Data::Bool(on) = value else {
                return Err(format!(
                    "{place}: `{key}` must be true or false, got a {}",
                    kind(&value)
                ));
            };
            *marker.of(&mut marks) = on;
        }
        let cells = list(&place, Data::Table(cells))?;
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
        markers.push(marks);
    }
    Ok((rows, markers))
}

// ----------------------------------------------------------------- saving

/// The file text for a song: plain data (ADR 0014), each part in the
/// order the song holds it.
pub(crate) fn save(song: &Song) -> String {
    let mut out = String::from(HEADER);
    out.push_str("return {\n");
    out.push_str(&format!("  bpm = {},\n", format_number(song.bpm)));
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
                .map(|s| step_doc::file_token_with_instrument(s.step, s.instrument.as_deref()))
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
    if song.rows.is_empty() {
        // `song.compile` wants a row.
        out.push_str("    {},\n");
    }
    for (r, row) in song.rows.iter().enumerate() {
        let marks = song.markers_at(r);
        let cells: Vec<String> = row
            .iter()
            .map(|cell| cell.as_deref().map_or("false".into(), lua_string))
            .chain(
                Marker::ALL
                    .into_iter()
                    .filter(|m| m.on(marks))
                    .map(|m| format!("{} = true", m.key())),
            )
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
    /// Sets the step command in command column `column` (0 to 2) of the
    /// step at `at` (`None` clears it). One the step's kind doesn't allow
    /// changes nothing.
    SetCmd {
        phrase: String,
        at: usize,
        column: usize,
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
    /// Turns row marker `marker` on or off on row `row`.
    ToggleMarker { row: usize, marker: Marker },
    /// Inserts an empty row at `at`, the rows from it on, with their row
    /// markers, moving down one.
    InsertRow { at: usize },
    /// Deletes rows, their song cells and row markers; the rows below move
    /// up.
    DeleteRows(std::ops::Range<usize>),
    /// Puts a new chain (the next `01`, `02`, ...) in song cell (`row`,
    /// `track`), with one chain entry playing a new phrase (the next free
    /// name too) that starts on `instrument`: a name the song links, or an
    /// instrument file, which is linked under its own name. Refused
    /// without one ([`NO_INSTRUMENT`]).
    NewChainAt {
        row: usize,
        track: usize,
        instrument: Option<String>,
    },
    /// Makes song cell (`row`, `track`) name `chain`, or empty. Refused
    /// for a chain the song doesn't have.
    SetCell {
        row: usize,
        track: usize,
        chain: Option<String>,
    },
    /// Empties song cells in place; nothing shifts.
    ClearCells(Cells),
    /// Writes `cells` (rows of song cells) down and right from (`row`,
    /// `track`), over what is there. What falls right of track 8 is
    /// dropped.
    PasteCells {
        row: usize,
        track: usize,
        cells: Vec<Vec<Option<String>>>,
    },
    /// Moves song cells one row up or down, each track's song cell they
    /// pass taking the place they leave. Refused past the first row.
    MoveCells { cells: Cells, up: bool },
    /// Renames chain `old` to `new`, and every song cell that names it.
    /// Refused for a name [`chain_name_problem`] refuses.
    RenameChain { old: String, new: String },
    /// Copies each distinct chain the song cells name, once, under its
    /// [clone name](clone_name), and puts the copy in those song cells
    /// only. `deep` copies each distinct phrase of those chains once too,
    /// the copies keeping the originals' sharing. Refused when the song
    /// cells name no chain.
    CloneCells { cells: Cells, deep: bool },
    /// Writes chain entry `at` of `chain`; `at` one past the last adds it.
    SetEntry {
        chain: String,
        at: usize,
        entry: ChainEntry,
    },
    /// Adds a chain entry at `at` in `chain` (one past the last adds it at
    /// the end), pushing the rest down, playing a new phrase that starts on
    /// `instrument`, as [`Command::NewChainAt`]'s. Refused for a 17th
    /// chain entry.
    NewEntry {
        chain: String,
        at: usize,
        instrument: Option<String>,
    },
    /// Copies chain entry `at`, transpose included, pushing the rest down.
    InsertEntry { chain: String, at: usize },
    /// Removes chain entries, closing the gap; their phrases stay in the
    /// song. Refused for every chain entry of the chain.
    RemoveEntries {
        chain: String,
        entries: std::ops::Range<usize>,
    },
    /// Writes `entries` from chain entry `at` down, over what is there;
    /// what falls past the 16th is dropped.
    PasteEntries {
        chain: String,
        at: usize,
        entries: Vec<ChainEntry>,
    },
    /// Moves chain entries one place up or down, the one they pass taking
    /// the place they leave. Refused past either end.
    MoveEntries {
        chain: String,
        entries: std::ops::Range<usize>,
        up: bool,
    },
    /// Copies each distinct phrase of the chain entries once, under its
    /// clone name, and makes those chain entries play the copy.
    CloneEntries {
        chain: String,
        entries: std::ops::Range<usize>,
    },
    /// Removes the song's [`unused`] chains and phrases. What the
    /// song grid reaches stays as it is, so the song plays the same.
    ClearUnused,
}

/// A rectangle of song cells: its rows and tracks (from 0, ends
/// excluded).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Cells {
    pub rows: std::ops::Range<usize>,
    pub tracks: std::ops::Range<usize>,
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
                // The editor never leaves a song `song.compile` refuses.
                if let Some(problem) = compile_problem(&song) {
                    return Err(problem);
                }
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
        Command::Link { file } => link(song, file)?,
        Command::ClearUnused => {
            let Unused { chains, phrases } = unused(song);
            song.chains.retain(|c| !chains.contains(&c.name));
            song.phrases.retain(|p| !phrases.contains(&p.name));
        }
        Command::ToggleMarker { row, marker } => {
            song.toggle_marker(row, marker);
            song.tidy_rows();
        }
        Command::InsertRow { at } => {
            if at < song.rows.len() {
                song.rows.insert(at, Vec::new());
            }
            if at < song.markers.len() {
                song.markers.insert(at, RowMarkers::default());
            }
        }
        Command::DeleteRows(rows) => {
            let cut = |len: usize| rows.start.min(len)..rows.end.min(len);
            song.rows.drain(cut(song.rows.len()));
            song.markers.drain(cut(song.markers.len()));
            song.tidy_rows();
        }
        Command::NewChainAt {
            row,
            track,
            instrument,
        } => {
            if track >= MAX_TRACKS {
                return Ok(());
            }
            let phrase = new_phrase(song, instrument)?;
            let name = next_chain_name(song);
            song.chains.push(Chain {
                name: name.clone(),
                entries: vec![ChainEntry {
                    phrase,
                    transpose: 0,
                }],
            });
            song.set_song_cell(row, track, Some(name));
            song.tidy_rows();
        }
        Command::SetCell { row, track, chain } => {
            if let Some(name) = chain.as_deref()
                && song.chain(name).is_none()
            {
                return Err(format!("the song has no chain {name}"));
            }
            if track < MAX_TRACKS {
                song.set_song_cell(row, track, chain);
                song.tidy_rows();
            }
        }
        Command::ClearCells(Cells { rows, tracks }) => {
            for row in rows {
                for track in tracks.clone() {
                    song.set_song_cell(row, track, None);
                }
            }
            song.tidy_rows();
        }
        Command::PasteCells { row, track, cells } => {
            for (r, line) in cells.into_iter().enumerate() {
                for (t, chain) in line.into_iter().enumerate() {
                    if track + t < MAX_TRACKS {
                        song.set_song_cell(row + r, track + t, chain);
                    }
                }
            }
            song.tidy_rows();
        }
        Command::MoveCells { cells, up } => {
            let Cells { rows, tracks } = cells;
            if rows.is_empty() {
                return Ok(());
            }
            if up && rows.start == 0 {
                return Err("move: the song cells are on the first row".into());
            }
            for track in tracks.start..tracks.end.min(MAX_TRACKS) {
                // The song cells the block passes, and the block's.
                let (from, to) = if up {
                    (rows.start - 1, rows.end)
                } else {
                    (rows.start, rows.end + 1)
                };
                let mut column: Vec<Option<String>> = (from..to)
                    .map(|r| song.song_cell(r, track).map(str::to_string))
                    .collect();
                if up {
                    column.rotate_left(1);
                } else {
                    column.rotate_right(1);
                }
                for (r, chain) in (from..to).zip(column) {
                    song.set_song_cell(r, track, chain);
                }
            }
            // Song cells on every track are whole rows: their row
            // markers move with them.
            if tracks.start == 0 && tracks.end >= MAX_TRACKS {
                let (from, to) = if up {
                    (rows.start - 1, rows.end)
                } else {
                    (rows.start, rows.end + 1)
                };
                if song.markers.len() < to {
                    song.markers.resize(to, RowMarkers::default());
                }
                if up {
                    song.markers[from..to].rotate_left(1);
                } else {
                    song.markers[from..to].rotate_right(1);
                }
                if song.rows.len() < to {
                    song.rows.resize(to, Vec::new());
                }
            }
            song.tidy_rows();
        }
        Command::RenameChain { old, new } => {
            if old == new || song.chain(&old).is_none() {
                return Ok(());
            }
            if let Some(problem) = chain_name_problem(song, Some(&old), &new) {
                return Err(problem);
            }
            if let Some(chain) = song.chain_mut(&old) {
                chain.name = new.clone();
            }
            for cell in song.rows.iter_mut().flatten() {
                if cell.as_deref() == Some(old.as_str()) {
                    *cell = Some(new.clone());
                }
            }
        }
        Command::CloneCells { cells, deep } => {
            let Cells { rows, tracks } = cells;
            let tracks = tracks.start..tracks.end.min(MAX_TRACKS);
            // Each original's copy, by name.
            let mut chains: Vec<(String, String)> = Vec::new();
            let mut phrases: Vec<(String, String)> = Vec::new();
            for row in rows {
                for track in tracks.clone() {
                    let Some(name) = song.song_cell(row, track).map(str::to_string) else {
                        continue;
                    };
                    let copy = match chains.iter().find(|(from, _)| *from == name) {
                        Some((_, copy)) => copy.clone(),
                        None => {
                            let copy = clone_chain(song, &name, deep, &mut phrases)?;
                            chains.push((name, copy.clone()));
                            copy
                        }
                    };
                    song.set_song_cell(row, track, Some(copy));
                }
            }
            if chains.is_empty() {
                return Err("clone: no chain in the song cells".into());
            }
        }
        Command::SetEntry { chain, at, entry } => {
            let entries = &mut chain_of(song, &chain)?.entries;
            if at < entries.len() {
                entries[at] = entry;
            } else if at == entries.len() {
                room_for_one(&chain, entries)?;
                entries.push(entry);
            }
        }
        Command::NewEntry {
            chain,
            at,
            instrument,
        } => {
            let len = chain_of(song, &chain)?.entries.len();
            if at > len {
                return Ok(());
            }
            room_for_one(&chain, &chain_of(song, &chain)?.entries)?;
            let phrase = new_phrase(song, instrument)?;
            let entry = ChainEntry {
                phrase,
                transpose: 0,
            };
            chain_of(song, &chain)?.entries.insert(at, entry);
        }
        Command::InsertEntry { chain, at } => {
            let entries = &mut chain_of(song, &chain)?.entries;
            if let Some(entry) = entries.get(at).cloned() {
                room_for_one(&chain, entries)?;
                entries.insert(at, entry);
            }
        }
        Command::RemoveEntries { chain, entries } => {
            let list = &mut chain_of(song, &chain)?.entries;
            let range = entries.start.min(list.len())..entries.end.min(list.len());
            if range.len() == list.len() {
                return Err(format!("chain {chain} keeps at least one chain entry"));
            }
            list.drain(range);
        }
        Command::PasteEntries { chain, at, entries } => {
            let list = &mut chain_of(song, &chain)?.entries;
            if at > list.len() {
                return Ok(());
            }
            for (i, entry) in entries.into_iter().enumerate() {
                match at + i {
                    n if n >= MAX_CHAIN_ENTRIES => break,
                    n if n < list.len() => list[n] = entry,
                    _ => list.push(entry),
                }
            }
        }
        Command::MoveEntries { chain, entries, up } => {
            let list = &mut chain_of(song, &chain)?.entries;
            if entries.is_empty() || entries.end > list.len() {
                return Ok(());
            }
            if up && entries.start == 0 {
                return Err("move: the chain entries are first in the chain".into());
            }
            if !up && entries.end == list.len() {
                return Err("move: the chain entries are last in the chain".into());
            }
            if up {
                list[entries.start - 1..entries.end].rotate_left(1);
            } else {
                list[entries.start..entries.end + 1].rotate_right(1);
            }
        }
        Command::CloneEntries { chain, entries } => {
            let len = chain_of(song, &chain)?.entries.len();
            let mut phrases: Vec<(String, String)> = Vec::new();
            for at in entries.start..entries.end.min(len) {
                let original = chain_of(song, &chain)?.entries[at].phrase.clone();
                let copy = clone_phrase(song, &original, &mut phrases)?;
                chain_of(song, &chain)?.entries[at].phrase = copy;
            }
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
                Some(Step::Note { volume: held, .. }) => *held = step_doc::note_volume(volume),
                Some(Step::Tie { volume: held, .. }) => *held = Some(volume),
                _ => {}
            }
        }
        Command::SetCmd {
            phrase,
            at,
            column,
            cmd,
        } => {
            if let Some(s) = step_mut(song, &phrase, at)
                && column < crate::step_command::COLUMNS
                && let Some(new) = s.step.with_cmd(column, cmd)
            {
                s.step = new;
            }
        }
    }
    Ok(())
}

/// Links instrument file `file` under its own name, unless the song links
/// it already.
fn link(song: &mut Song, file: String) -> Result<(), String> {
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
    Ok(())
}

/// The refusal for a new phrase with no instrument to start on.
pub(crate) const NO_INSTRUMENT: &str =
    "no instrument for a new phrase to start on: make one in the Instruments tab";

/// Adds a new phrase under the next free name, starting on `instrument`
/// (a name the song links, else an instrument file it links now), and
/// returns its name. Refused without an instrument: `song.compile`
/// refuses a phrase naming none.
fn new_phrase(song: &mut Song, instrument: Option<String>) -> Result<String, String> {
    let instrument = match instrument {
        Some(name) if song.link(&name).is_some() => name,
        Some(file) => {
            link(song, file.clone())?;
            song.linked_as(&file)
                .map(str::to_string)
                .ok_or_else(|| unlinked(&file))?
        }
        None => return Err(NO_INSTRUMENT.into()),
    };
    let name = next_phrase_name(song);
    song.phrases.push(Phrase {
        name: name.clone(),
        steps_per_beat: DEFAULT_STEPS_PER_BEAT,
        instrument: Some(instrument),
        steps: vec![PhraseStep::REST; NEW_PHRASE_STEPS],
    });
    Ok(name)
}

/// Chain `name`, or the refusal for one the song doesn't have.
fn chain_of<'a>(song: &'a mut Song, name: &str) -> Result<&'a mut Chain, String> {
    song.chain_mut(name)
        .ok_or_else(|| format!("the song has no chain {name}"))
}

/// Refuses a 17th chain entry.
fn room_for_one(chain: &str, entries: &[ChainEntry]) -> Result<(), String> {
    if entries.len() >= MAX_CHAIN_ENTRIES {
        return Err(format!(
            "chain {chain} already has {MAX_CHAIN_ENTRIES} chain entries"
        ));
    }
    Ok(())
}

/// Copies chain `name` under its clone name and returns it; `deep` copies
/// its phrases too, once each: `phrases` pairs each original copied so
/// far with its copy.
fn clone_chain(
    song: &mut Song,
    name: &str,
    deep: bool,
    phrases: &mut Vec<(String, String)>,
) -> Result<String, String> {
    let Some(mut chain) = song.chain(name).cloned() else {
        return Err(format!("the song has no chain {name}"));
    };
    let copy = clone_name(name, |n| song.chain(n).is_some())
        .ok_or_else(|| format!("clone: no free name left for a clone of chain {name}"))?;
    if deep {
        for entry in &mut chain.entries {
            entry.phrase = clone_phrase(song, &entry.phrase, phrases)?;
        }
    }
    chain.name = copy.clone();
    song.chains.push(chain);
    Ok(copy)
}

/// Phrase `name`'s copy: the one made already (`phrases` pairs each
/// original copied so far with its copy), else a new one under its clone
/// name.
fn clone_phrase(
    song: &mut Song,
    name: &str,
    phrases: &mut Vec<(String, String)>,
) -> Result<String, String> {
    if let Some((_, copy)) = phrases.iter().find(|(from, _)| from == name) {
        return Ok(copy.clone());
    }
    let Some(mut phrase) = song.phrase(name).cloned() else {
        return Err(format!("the song has no phrase {name}"));
    };
    let copy = clone_name(name, |n| song.phrase(n).is_some())
        .ok_or_else(|| format!("clone: no free name left for a clone of phrase {name}"))?;
    phrase.name = copy.clone();
    song.phrases.push(phrase);
    phrases.push((name.to_string(), copy.clone()));
    Ok(copy)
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
    use crate::song::{EntrySpec, SongSpec};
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
    let spec = phrase_spec(p);
    Ok(SongSpec {
        bpm: song.bpm,
        looping: true,
        instruments,
        phrases: BTreeMap::from([(phrase.to_string(), spec)]),
        chains: BTreeMap::from([(phrase.to_string(), vec![EntrySpec::from(phrase)])]),
        rows: vec![vec![Some(phrase.to_string())]],
        markers: Vec::new(),
    })
}

/// The song `song.play` would play for `rows` of the song's song cells
/// and their row `markers`: the whole song (its own rows and markers), or
/// a chain alone (one row of it, with a loop back). Only the chains the rows name go in, with their phrases
/// and the instruments those name, so a part the rows don't reach never
/// stops them playing. `load` reads an instrument file by name, or says
/// why it can't.
pub(crate) fn arrangement_spec(
    song: &Song,
    rows: Vec<Vec<Option<String>>>,
    markers: Vec<RowMarkers>,
    load: impl Fn(&str) -> Result<crate::audio_engine::InstrumentOpts, String>,
) -> Result<crate::song::SongSpec, String> {
    use crate::song::{EntrySpec, SongSpec};
    use std::collections::BTreeMap;
    let mut chains = BTreeMap::new();
    let mut phrases = BTreeMap::new();
    let mut instruments = BTreeMap::new();
    for name in rows.iter().flatten().flatten() {
        if chains.contains_key(name) {
            continue;
        }
        let chain = song
            .chain(name)
            .ok_or_else(|| format!("the song has no chain {name}"))?;
        for entry in &chain.entries {
            if phrases.contains_key(&entry.phrase) {
                continue;
            }
            let p = song
                .phrase(&entry.phrase)
                .ok_or_else(|| format!("the song has no phrase {}", entry.phrase))?;
            let names = p
                .instrument
                .iter()
                .chain(p.steps.iter().filter_map(|s| s.instrument.as_ref()));
            for name in names {
                if !instruments.contains_key(name) {
                    let file = song.link(name).ok_or_else(|| unlinked(name))?;
                    instruments.insert(name.clone(), load(file)?);
                }
            }
            phrases.insert(entry.phrase.clone(), phrase_spec(p));
        }
        let entries = chain
            .entries
            .iter()
            .map(|e| EntrySpec {
                phrase: e.phrase.clone(),
                transpose: e.transpose as f32,
            })
            .collect();
        chains.insert(name.clone(), entries);
    }
    Ok(SongSpec {
        bpm: song.bpm,
        looping: false,
        instruments,
        phrases,
        chains,
        rows: if rows.is_empty() {
            vec![Vec::new()]
        } else {
            rows
        },
        markers,
    })
}

/// A document step as the engine plays it.
fn engine_step(step: Step) -> crate::pattern::Step {
    use crate::pattern::{Step as E, StepParams};
    match step {
        Step::Note { midi, volume, cmds } => E::Pitch(
            crate::pattern::midi_to_freq(midi),
            StepParams { volume, cmds },
        ),
        Step::Rest { cmds } => E::Rest { cmds },
        Step::Tie { volume, cmds } => E::Tie { volume, cmds },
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
    fn three_command_columns_with_gaps_load_and_save_to_identical_text() {
        let text = SONG.replace(
            "{ note = \"E3\", cmd = \"PSL05\" }",
            "{ note = \"E3\", cmd = \"PSL05\", cmd3 = \"ARP37\" }, \
             { note = \"&\", cmd2 = \"ARC12\", cmd3 = \"PVX42\" }",
        );
        let song = load(&text).unwrap();
        let cmds = |i: usize| {
            song.phrase("01").unwrap().steps[i]
                .step
                .cmds()
                .0
                .map(|c| c.map(|c| c.to_string()))
        };
        assert_eq!(cmds(4), [Some("PSL05".into()), None, Some("ARP37".into())]);
        assert_eq!(cmds(5), [None, Some("ARC12".into()), Some("PVX42".into())]);
        assert_eq!(save(&song), text);
    }

    #[test]
    fn send_commands_load_and_save_to_identical_text() {
        let text = SONG.replace(
            "{ note = \"E3\", cmd = \"PSL05\" }",
            "{ note = \"E3\", cmd = \"SRV40\", cmd2 = \"SDLC0\" }, \
             { note = \"-\", cmd3 = \"SRVFF\" }",
        );
        let song = load(&text).unwrap();
        let cmds = |i: usize| {
            song.phrase("01").unwrap().steps[i]
                .step
                .cmds()
                .0
                .map(|c| c.map(|c| c.to_string()))
        };
        assert_eq!(cmds(4), [Some("SRV40".into()), Some("SDLC0".into()), None]);
        assert_eq!(cmds(5), [None, None, Some("SRVFF".into())]);
        assert_eq!(save(&song), text);
    }

    #[test]
    fn a_bad_command_in_any_column_is_refused_naming_it() {
        for key in ["cmd", "cmd2", "cmd3"] {
            let text = SONG.replace(
                "{ note = \"E3\", cmd = \"PSL05\" }",
                &format!("{{ note = \"-\", {key} = \"PSL05\" }}"),
            );
            let err = load(&text).unwrap_err();
            assert!(err.contains(&format!("{key} \"PSL05\"")), "{key}: {err}");
        }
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
            "`tempo` isn't part of a song file; it has `bpm`, `instruments`, `phrases`, \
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
    fn a_song_that_doesnt_compile_opens_read_only_with_the_compile_error() {
        let text = SONG.replace("tail = { \"hook\" }", "tail = { \"gone\" }");
        assert_eq!(
            load(&text).unwrap_err(),
            "chain 'tail': entry 1: unknown phrase 'gone'"
        );
        let drawn = read(&text).expect("still reads, to be drawn");
        assert_eq!(drawn.chains[1].entries[0].phrase, "gone");
        let text = SONG.replace("{ false, \"tail\" }", "{ false, \"tale\" }");
        assert_eq!(
            load(&text).unwrap_err(),
            "row 2, track 2: unknown chain 'tale'"
        );
    }

    #[test]
    fn a_phrase_naming_no_instrument_opens_read_only_as_song_compile_refuses_it() {
        let text = "return { phrases = { a = { steps = { \"C4\" } } } }";
        assert_eq!(load(text).unwrap_err(), "phrase 'a' names no instrument");
    }

    #[test]
    fn a_new_phrase_with_no_instrument_to_start_on_is_refused() {
        let mut doc = doc(&save(&new_song()));
        let refusal = Err(NO_INSTRUMENT.to_string());
        assert_eq!(
            doc.apply(Command::NewChainAt {
                row: 0,
                track: 0,
                instrument: None,
            }),
            refusal
        );
        assert_eq!(doc.song(), &new_song());
    }

    #[test]
    fn a_phrase_never_loses_the_instrument_it_starts_on() {
        let mut doc = doc(&save(&new_song()));
        edit(
            &mut doc,
            Command::NewChainAt {
                row: 0,
                track: 0,
                instrument: Some("lead".into()),
            },
        );
        assert_eq!(doc.song().link("lead"), Some("lead"), "linked");
        let before = doc.song().clone();
        assert_eq!(
            doc.apply(Command::SetPhraseInstrument {
                phrase: "01".into(),
                name: None,
            }),
            Err("phrase '01' names no instrument".into())
        );
        assert_eq!(doc.song(), &before);
    }

    #[test]
    fn a_song_with_no_rows_still_opens() {
        let text = "return { instruments = { bass = require(\"instruments.bass\") }, \
                    phrases = { a = { instrument = \"bass\", steps = { \"C4\" } } } }";
        assert!(load(text).is_ok());
        // The editor writes one empty row, so the file compiles in game.
        let saved = save(&load(text).unwrap());
        assert!(saved.contains("  rows = {\n    {},\n  },\n"), "{saved}");
        assert_eq!(load(&saved).unwrap(), load(text).unwrap());
    }

    #[test]
    fn trailing_empty_rows_arent_written() {
        let text = SONG.replace(
            "{ false, \"tail\" },",
            "{ false, \"tail\" },\n    {}, { false },",
        );
        assert_eq!(save(&load(&text).unwrap()), SONG);
    }

    #[test]
    fn a_new_song_opens_and_its_first_phrase_is_named_01() {
        let mut doc = Document::new(load(&save(&new_song())).unwrap());
        assert_eq!(next_phrase_name(doc.song()), "01");
        edit(
            &mut doc,
            Command::NewChainAt {
                row: 0,
                track: 0,
                instrument: Some("bass".into()),
            },
        );
        assert_eq!(next_phrase_name(doc.song()), "02");
        let p = phrase(&doc, "01");
        assert_eq!(p.steps, vec![PhraseStep::REST; NEW_PHRASE_STEPS]);
        assert_eq!(p.steps_per_beat, 4.0);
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
            Command::NewChainAt {
                row: 0,
                track: 0,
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
                column: 0,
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
                column: 0,
                cmd: None,
            },
            Command::SetStepInstrument {
                phrase: p(),
                at: 1,
                name: Some("lead".into()),
            },
            Command::SetPhraseInstrument {
                phrase: p(),
                name: Some("lead".into()),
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
            Command::NewEntry {
                chain: "tail".into(),
                at: 0,
                instrument: Some("pad".into()),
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
                column: 0,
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

    // ------------------------------------------------------ arrangement

    /// Each row's song cells, `""` for an empty one.
    fn grid(doc: &Document) -> Vec<Vec<&str>> {
        doc.song()
            .rows
            .iter()
            .map(|row| row.iter().map(|c| c.as_deref().unwrap_or("")).collect())
            .collect()
    }

    fn cells(rows: std::ops::Range<usize>, tracks: std::ops::Range<usize>) -> Cells {
        Cells { rows, tracks }
    }

    #[test]
    fn a_clone_takes_the_first_characters_an_underscore_and_the_lowest_free_number() {
        let none = |_: &str| false;
        assert_eq!(clone_name("abcdefgh", none).unwrap(), "abcde_01");
        assert_eq!(clone_name("lead", none).unwrap(), "lead_01");
        let taken = |n: &str| n == "abcde_01";
        assert_eq!(clone_name("abcde_01", taken).unwrap(), "abcde_02");
        assert_eq!(clone_name("01", none).unwrap(), "01_01");
        // Past 99 the number takes a character more of the eight.
        let below_100 = |n: &str| n.starts_with("abcde_");
        assert_eq!(clone_name("abcdefgh", below_100).unwrap(), "abcd_100");
        let below_100000 = |n: &str| n.len() == 8 && !n.starts_with("a_");
        assert_eq!(clone_name("abcdefgh", below_100000).unwrap(), "a_100000");
        assert_eq!(clone_name("abcdefgh", |_| true), None, "no free name left");
    }

    #[test]
    fn a_new_chain_on_an_empty_song_cell_plays_a_new_phrase() {
        let mut doc = doc(SONG);
        edit(
            &mut doc,
            Command::NewChainAt {
                row: 3,
                track: 2,
                instrument: Some("bass".into()),
            },
        );
        assert_eq!(
            grid(&doc),
            [
                vec!["verse", "", "tail"],
                vec!["", "tail"],
                vec![],
                vec!["", "", "01"]
            ]
        );
        let chain = doc.song().chain("01").unwrap();
        assert_eq!(
            chain.entries,
            [ChainEntry {
                phrase: "02".into(),
                transpose: 0
            }]
        );
        let p = phrase(&doc, "02");
        assert_eq!(p.instrument.as_deref(), Some("bass"));
        assert_eq!(p.steps.len(), NEW_PHRASE_STEPS);
        assert_eq!(load(&save(doc.song())).unwrap(), *doc.song(), "saves");
    }

    #[test]
    fn a_new_phrase_links_an_instrument_file_the_song_doesnt_link_yet() {
        let mut doc = doc(&save(&new_song()));
        edit(
            &mut doc,
            Command::NewChainAt {
                row: 0,
                track: 0,
                instrument: Some("pad".into()),
            },
        );
        assert_eq!(doc.song().link("pad"), Some("pad"));
        assert_eq!(phrase(&doc, "01").instrument.as_deref(), Some("pad"));
    }

    #[test]
    fn song_cells_take_a_chain_and_clear_in_place() {
        let mut doc = doc(SONG);
        edit(
            &mut doc,
            Command::SetCell {
                row: 1,
                track: 0,
                chain: Some("verse".into()),
            },
        );
        assert_eq!(grid(&doc)[1], ["verse", "tail"]);
        assert_eq!(
            doc.apply(Command::SetCell {
                row: 0,
                track: 1,
                chain: Some("chorus".into()),
            }),
            Err("the song has no chain chorus".into())
        );
        edit(&mut doc, Command::ClearCells(cells(0..2, 0..2)));
        assert_eq!(grid(&doc), [vec!["", "", "tail"]], "nothing shifts");
        edit(&mut doc, Command::ClearCells(cells(0..1, 2..3)));
        assert_eq!(grid(&doc), Vec::<Vec<&str>>::new(), "no rows left");
        assert!(compile_problem(doc.song()).is_none());
    }

    #[test]
    fn a_paste_overwrites_down_and_right_and_stops_at_track_8() {
        let mut doc = doc(SONG);
        let clip = vec![
            vec![Some("tail".to_string()), None, Some("verse".to_string())],
            vec![Some("verse".to_string()), Some("tail".to_string()), None],
        ];
        edit(
            &mut doc,
            Command::PasteCells {
                row: 1,
                track: 6,
                cells: clip,
            },
        );
        assert_eq!(
            grid(&doc),
            [
                vec!["verse", "", "tail"],
                vec!["", "tail", "", "", "", "", "tail"],
                vec!["", "", "", "", "", "", "verse", "tail"],
            ]
        );
    }

    #[test]
    fn moving_song_cells_swaps_them_with_the_row_they_pass() {
        let mut doc = doc(SONG);
        edit(
            &mut doc,
            Command::MoveCells {
                cells: cells(0..1, 0..2),
                up: false,
            },
        );
        assert_eq!(grid(&doc), [vec!["", "tail", "tail"], vec!["verse"]]);
        edit(
            &mut doc,
            Command::MoveCells {
                cells: cells(1..2, 0..1),
                up: true,
            },
        );
        assert_eq!(grid(&doc), [vec!["verse", "tail", "tail"]]);
        let before = doc.song().clone();
        assert_eq!(
            doc.apply(Command::MoveCells {
                cells: cells(0..1, 0..1),
                up: true,
            }),
            Err("move: the song cells are on the first row".into())
        );
        assert_eq!(doc.song(), &before);
    }

    /// Chain `name`'s chain entries as `phrase` or `phrase+transpose`.
    fn entries(doc: &Document, name: &str) -> Vec<String> {
        doc.song()
            .chain(name)
            .unwrap()
            .entries
            .iter()
            .map(|e| match e.transpose {
                0 => e.phrase.clone(),
                t => format!("{}{t:+}", e.phrase),
            })
            .collect()
    }

    fn entry(phrase: &str, transpose: i32) -> ChainEntry {
        ChainEntry {
            phrase: phrase.into(),
            transpose,
        }
    }

    #[test]
    fn a_chain_entry_is_set_added_copied_and_removed() {
        let mut doc = doc(SONG);
        let chain = || "verse".to_string();
        edit(
            &mut doc,
            Command::SetEntry {
                chain: chain(),
                at: 0,
                entry: entry("hook", 12),
            },
        );
        assert_eq!(entries(&doc, "verse"), ["hook+12", "hook-5"]);
        edit(
            &mut doc,
            Command::SetEntry {
                chain: chain(),
                at: 2,
                entry: entry("01", 0),
            },
        );
        assert_eq!(entries(&doc, "verse"), ["hook+12", "hook-5", "01"]);
        edit(
            &mut doc,
            Command::InsertEntry {
                chain: chain(),
                at: 0,
            },
        );
        assert_eq!(
            entries(&doc, "verse"),
            ["hook+12", "hook+12", "hook-5", "01"]
        );
        edit(
            &mut doc,
            Command::RemoveEntries {
                chain: chain(),
                entries: 1..3,
            },
        );
        assert_eq!(entries(&doc, "verse"), ["hook+12", "01"]);
        assert!(doc.song().phrase("hook").is_some(), "its phrase stays");
        edit(
            &mut doc,
            Command::NewEntry {
                chain: chain(),
                at: 2,
                instrument: Some("lead".into()),
            },
        );
        assert_eq!(entries(&doc, "verse"), ["hook+12", "01", "02"]);
        assert_eq!(phrase(&doc, "02").instrument.as_deref(), Some("lead"));
    }

    #[test]
    fn a_chain_keeps_one_to_sixteen_chain_entries() {
        let mut doc = doc(SONG);
        let before = doc.song().clone();
        assert_eq!(
            doc.apply(Command::RemoveEntries {
                chain: "verse".into(),
                entries: 0..2,
            }),
            Err("chain verse keeps at least one chain entry".into())
        );
        let full = vec![entry("01", 0); MAX_CHAIN_ENTRIES - 1];
        edit(
            &mut doc,
            Command::PasteEntries {
                chain: "tail".into(),
                at: 1,
                entries: full,
            },
        );
        let full = doc.song().clone();
        let refused = [
            Command::InsertEntry {
                chain: "tail".into(),
                at: 0,
            },
            Command::SetEntry {
                chain: "tail".into(),
                at: 16,
                entry: entry("01", 0),
            },
            Command::NewEntry {
                chain: "tail".into(),
                at: 16,
                instrument: None,
            },
        ];
        for command in refused {
            assert_eq!(
                doc.apply(command),
                Err("chain tail already has 16 chain entries".into())
            );
            assert_eq!(doc.song(), &full);
        }
        edit(&mut doc, Command::Undo);
        assert_eq!(doc.song(), &before);
    }

    #[test]
    fn a_paste_of_chain_entries_overwrites_and_stops_at_line_16() {
        let mut doc = doc(SONG);
        edit(
            &mut doc,
            Command::PasteEntries {
                chain: "verse".into(),
                at: 1,
                entries: vec![entry("hook", 3), entry("01", 0)],
            },
        );
        assert_eq!(entries(&doc, "verse"), ["01", "hook+3", "01"]);
        edit(
            &mut doc,
            Command::PasteEntries {
                chain: "verse".into(),
                at: 3,
                entries: vec![entry("hook", 0); 15],
            },
        );
        assert_eq!(entries(&doc, "verse").len(), 16, "cut short at line 16");
    }

    #[test]
    fn moving_chain_entries_swaps_them_with_the_one_they_pass() {
        let mut doc = doc(SONG);
        edit(
            &mut doc,
            Command::PasteEntries {
                chain: "verse".into(),
                at: 2,
                entries: vec![entry("hook", 0)],
            },
        );
        edit(
            &mut doc,
            Command::MoveEntries {
                chain: "verse".into(),
                entries: 1..3,
                up: true,
            },
        );
        assert_eq!(entries(&doc, "verse"), ["hook-5", "hook", "01"]);
        for (entries, up) in [(0..1, true), (2..3, false)] {
            assert!(
                doc.apply(Command::MoveEntries {
                    chain: "verse".into(),
                    entries,
                    up,
                })
                .unwrap_err()
                .starts_with("move: ")
            );
        }
    }

    #[test]
    fn renaming_a_chain_renames_every_song_cell_that_names_it() {
        let mut doc = doc(SONG);
        edit(
            &mut doc,
            Command::RenameChain {
                old: "tail".into(),
                new: "outro".into(),
            },
        );
        assert_eq!(grid(&doc), [vec!["verse", "", "outro"], vec!["", "outro"]]);
        assert!(doc.song().chain("tail").is_none());
        let before = doc.song().clone();
        for new in ["verse", "Outro", "much_too_long"] {
            assert!(
                doc.apply(Command::RenameChain {
                    old: "outro".into(),
                    new: new.into(),
                })
                .is_err()
            );
        }
        assert_eq!(doc.song(), &before);
    }

    #[test]
    fn a_clone_of_song_cells_copies_each_distinct_chain_once() {
        let mut doc = doc(SONG);
        edit(
            &mut doc,
            Command::SetCell {
                row: 1,
                track: 0,
                chain: Some("verse".into()),
            },
        );
        // Rows 0 and 1, tracks 0 and 1: verse twice and tail once.
        edit(
            &mut doc,
            Command::CloneCells {
                cells: cells(0..2, 0..2),
                deep: false,
            },
        );
        assert_eq!(
            grid(&doc),
            [vec!["verse_01", "", "tail"], vec!["verse_01", "tail_01"]],
            "only the cloned range takes the copy"
        );
        assert_eq!(entries(&doc, "verse_01"), entries(&doc, "verse"));
        assert_eq!(
            entries(&doc, "verse_01"),
            ["01", "hook-5"],
            "phrases shared"
        );
        assert_eq!(doc.song().phrases.len(), 2);
    }

    #[test]
    fn a_deep_clone_also_copies_each_distinct_phrase_once() {
        let mut doc = doc(SONG);
        edit(
            &mut doc,
            Command::CloneCells {
                cells: cells(0..1, 0..3),
                deep: true,
            },
        );
        assert_eq!(
            grid(&doc),
            [vec!["verse_01", "", "tail_01"], vec!["", "tail"]]
        );
        // `hook` is in both chains: one copy, shared by both clones.
        assert_eq!(entries(&doc, "verse_01"), ["01_01", "hook_01-5"]);
        assert_eq!(entries(&doc, "tail_01"), ["hook_01"]);
        assert_eq!(phrase(&doc, "hook_01").steps, phrase(&doc, "hook").steps);
        assert_eq!(entries(&doc, "tail"), ["hook"], "the original is untouched");
    }

    #[test]
    fn a_clone_of_chain_entries_copies_their_phrases() {
        let mut doc = doc(SONG);
        edit(
            &mut doc,
            Command::PasteEntries {
                chain: "verse".into(),
                at: 2,
                entries: vec![entry("hook", 0)],
            },
        );
        edit(
            &mut doc,
            Command::CloneEntries {
                chain: "verse".into(),
                entries: 1..3,
            },
        );
        assert_eq!(entries(&doc, "verse"), ["01", "hook_01-5", "hook_01"]);
        assert_eq!(entries(&doc, "tail"), ["hook"]);
    }

    #[test]
    fn a_clone_of_empty_song_cells_or_with_no_free_name_is_refused() {
        let mut doc = doc(SONG);
        let before = doc.song().clone();
        assert_eq!(
            doc.apply(Command::CloneCells {
                cells: cells(1..2, 0..1),
                deep: false,
            }),
            Err("clone: no chain in the song cells".into())
        );
        assert_eq!(doc.song(), &before);
    }

    // ------------------------------------------------------ row markers

    /// Each row's row markers as the row-number column shows them: `[`
    /// loop start, `]` loop back, `■` stop, `""` for none.
    fn marks(doc: &Document) -> Vec<String> {
        let song = doc.song();
        (0..song.rows.len())
            .map(|r| {
                let m = song.markers_at(r);
                [(m.loop_start, '['), (m.loop_back, ']'), (m.stop, '■')]
                    .into_iter()
                    .filter_map(|(on, glyph)| on.then_some(glyph))
                    .collect()
            })
            .collect()
    }

    fn toggle(row: usize, marker: Marker) -> Command {
        Command::ToggleMarker { row, marker }
    }

    #[test]
    fn toggling_each_row_marker_is_one_undo() {
        let mut doc = doc(SONG);
        edit(&mut doc, toggle(1, Marker::LoopStart));
        assert_eq!(marks(&doc), ["", "["]);
        edit(&mut doc, toggle(1, Marker::LoopBack));
        assert_eq!(marks(&doc), ["", "[]"]);
        edit(&mut doc, toggle(0, Marker::Stop));
        assert_eq!(marks(&doc), ["■", "[]"]);
        edit(&mut doc, toggle(1, Marker::LoopStart));
        assert_eq!(marks(&doc), ["■", "]"], "a second toggle takes it off");
        edit(&mut doc, Command::Undo);
        assert_eq!(marks(&doc), ["■", "[]"]);
        edit(&mut doc, Command::Undo);
        assert_eq!(marks(&doc), ["", "[]"]);
        edit(&mut doc, Command::Undo);
        assert_eq!(marks(&doc), ["", "["]);
        edit(&mut doc, Command::Undo);
        assert_eq!(marks(&doc), ["", ""]);
        assert_eq!(doc.song(), &load(SONG).unwrap());
        edit(&mut doc, Command::Redo);
        assert_eq!(marks(&doc), ["", "["]);
    }

    #[test]
    fn row_markers_are_written_as_row_keys_and_read_back() {
        let mut doc = doc(SONG);
        edit(&mut doc, toggle(0, Marker::LoopStart));
        edit(&mut doc, toggle(1, Marker::LoopBack));
        edit(&mut doc, toggle(1, Marker::Stop));
        // A marker on a row with no song cells keeps the row.
        edit(&mut doc, toggle(3, Marker::Stop));
        let saved = save(doc.song());
        assert!(
            saved.contains(
                "  rows = {\n    { \"verse\", false, \"tail\", loop_start = true },\n    \
                 { false, \"tail\", loop_back = true, stop = true },\n    {},\n    \
                 { stop = true },\n  },\n"
            ),
            "{saved}"
        );
        assert!(!saved.contains("loop ="), "no `loop`: {saved}");
        assert_eq!(load(&saved).unwrap(), *doc.song());
        assert_eq!(marks(&doc), ["[", "]■", "", "■"]);
        // Clearing the song cells above it keeps the marked row.
        edit(&mut doc, Command::ClearCells(cells(0..2, 0..3)));
        assert_eq!(marks(&doc), ["[", "]■", "", "■"]);
    }

    #[test]
    fn a_row_marker_that_isnt_a_boolean_or_an_unknown_row_key_opens_read_only() {
        let text = SONG.replace("{ false, \"tail\" }", "{ false, \"tail\", stop = 1 }");
        assert_eq!(
            load(&text).unwrap_err(),
            "row 2: `stop` must be true or false, got a number"
        );
        let text = SONG.replace("{ false, \"tail\" }", "{ false, \"tail\", fade = true }");
        assert_eq!(
            load(&text).unwrap_err(),
            "row 2: unknown key `fade`; a row holds chain names and `loop_start`, \
             `loop_back`, `stop`"
        );
    }

    #[test]
    fn a_file_with_loop_reads_as_a_loop_back_on_its_last_row() {
        let looping = SONG.replace("  bpm = 112,\n", "  bpm = 112,\n  loop = true,\n");
        let song = load(&looping).unwrap();
        assert_eq!(marks(&Document::new(song.clone())), ["", "]"]);
        assert_eq!(
            save(&song),
            SONG.replace(
                "{ false, \"tail\" }",
                "{ false, \"tail\", loop_back = true }"
            )
        );
        let once = SONG.replace("  bpm = 112,\n", "  bpm = 112,\n  loop = false,\n");
        assert_eq!(save(&load(&once).unwrap()), SONG);
        // A new song's one empty row has no chain to loop.
        let empty = save(&new_song()).replace("  bpm = 120,\n", "  bpm = 120,\n  loop = true,\n");
        assert_eq!(load(&empty).unwrap(), new_song());
    }

    #[test]
    fn a_toggle_that_would_leave_a_loop_with_no_chain_is_refused() {
        let mut doc = doc(SONG);
        edit(&mut doc, toggle(2, Marker::LoopStart));
        let before = doc.clone();
        assert_eq!(
            doc.apply(toggle(2, Marker::LoopBack)),
            Err("row 3: the loop back to row 3 plays no chain".into())
        );
        assert_eq!(doc, before, "nothing changed, the undo history included");
    }

    #[test]
    fn row_markers_move_with_inserted_deleted_and_moved_rows() {
        let mut doc = doc(SONG);
        edit(&mut doc, toggle(0, Marker::LoopStart));
        edit(&mut doc, toggle(1, Marker::LoopBack));
        edit(&mut doc, Command::InsertRow { at: 1 });
        assert_eq!(
            grid(&doc),
            [vec!["verse", "", "tail"], vec![], vec!["", "tail"]]
        );
        assert_eq!(marks(&doc), ["[", "", "]"]);
        edit(&mut doc, Command::InsertRow { at: 0 });
        assert_eq!(marks(&doc), ["", "[", "", "]"]);
        edit(&mut doc, Command::DeleteRows(0..2));
        assert_eq!(grid(&doc), [vec![], vec!["", "tail"]]);
        assert_eq!(marks(&doc), ["", "]"]);
        edit(&mut doc, Command::Undo);
        assert_eq!(marks(&doc), ["", "[", "", "]"], "one undo");
        // A selection across every track moves whole rows, markers too.
        edit(
            &mut doc,
            Command::MoveCells {
                cells: cells(3..4, 0..MAX_TRACKS),
                up: true,
            },
        );
        assert_eq!(
            grid(&doc),
            [vec![], vec!["verse", "", "tail"], vec!["", "tail"]]
        );
        assert_eq!(marks(&doc), ["", "[", "]"]);
        edit(
            &mut doc,
            Command::MoveCells {
                cells: cells(1..3, 0..MAX_TRACKS),
                up: true,
            },
        );
        assert_eq!(marks(&doc), ["[", "]"]);
        // Song cells on fewer tracks move without the markers.
        edit(
            &mut doc,
            Command::MoveCells {
                cells: cells(0..1, 0..1),
                up: false,
            },
        );
        assert_eq!(marks(&doc), ["[", "]"]);
    }

    #[test]
    fn the_song_plays_with_just_the_chains_phrases_and_instruments_its_rows_name() {
        let mut doc = doc(SONG);
        // A phrase and chain no row names, on an instrument that's missing.
        edit(&mut doc, Command::Link { file: "pad".into() });
        edit(
            &mut doc,
            Command::NewChainAt {
                row: 0,
                track: 7,
                instrument: Some("pad".into()),
            },
        );
        edit(&mut doc, Command::ClearCells(cells(0..1, 7..8)));
        let loads = |file: &str| match file {
            "pad" => Err("pad is missing".to_string()),
            _ => Ok(crate::audio_engine::InstrumentOpts::default()),
        };
        edit(
            &mut doc,
            Command::ToggleMarker {
                row: 1,
                marker: Marker::LoopBack,
            },
        );
        let song = doc.song();
        let spec = arrangement_spec(song, song.rows.clone(), song.markers.clone(), loads).unwrap();
        assert_eq!(spec.rows, doc.song().rows);
        assert_eq!(spec.markers, doc.song().markers, "the song's own markers");
        assert_eq!(spec.chains.keys().collect::<Vec<_>>(), ["tail", "verse"]);
        assert_eq!(spec.phrases.keys().collect::<Vec<_>>(), ["01", "hook"]);
        assert_eq!(
            spec.instruments.keys().collect::<Vec<_>>(),
            ["bass", "lead"]
        );
        assert!(crate::song::compile(spec).is_ok());
        // A chain alone: one row, on the first track, looping.
        let back = vec![RowMarkers {
            loop_back: true,
            ..RowMarkers::default()
        }];
        let spec = arrangement_spec(
            doc.song(),
            vec![vec![Some("tail".into())]],
            back.clone(),
            loads,
        )
        .unwrap();
        assert_eq!(spec.chains.keys().collect::<Vec<_>>(), ["tail"]);
        assert_eq!(spec.phrases.keys().collect::<Vec<_>>(), ["hook"]);
        let spec = arrangement_spec(doc.song(), vec![vec![Some("01".into())]], back, loads);
        assert_eq!(spec.unwrap_err(), "pad is missing");
    }

    #[test]
    fn every_arrangement_edit_is_one_undo_and_leaves_a_song_that_compiles() {
        let original = load(SONG).unwrap();
        let mut doc = Document::new(original.clone());
        let edits = [
            Command::ToggleMarker {
                row: 1,
                marker: Marker::LoopBack,
            },
            Command::InsertRow { at: 1 },
            Command::DeleteRows(1..2),
            Command::NewChainAt {
                row: 2,
                track: 0,
                instrument: Some("lead".into()),
            },
            Command::SetCell {
                row: 0,
                track: 1,
                chain: Some("01".into()),
            },
            Command::PasteCells {
                row: 1,
                track: 0,
                cells: vec![vec![Some("tail".into())]],
            },
            Command::MoveCells {
                cells: cells(1..2, 0..2),
                up: false,
            },
            Command::ClearCells(cells(2..3, 1..2)),
            Command::RenameChain {
                old: "verse".into(),
                new: "intro".into(),
            },
            Command::CloneCells {
                cells: cells(0..1, 0..3),
                deep: true,
            },
            Command::SetEntry {
                chain: "tail".into(),
                at: 0,
                entry: entry("hook", 7),
            },
            Command::NewEntry {
                chain: "tail".into(),
                at: 0,
                instrument: Some("bass".into()),
            },
            Command::InsertEntry {
                chain: "tail".into(),
                at: 0,
            },
            Command::MoveEntries {
                chain: "tail".into(),
                entries: 1..2,
                up: false,
            },
            Command::PasteEntries {
                chain: "tail".into(),
                at: 3,
                entries: vec![entry("01", 0)],
            },
            Command::CloneEntries {
                chain: "tail".into(),
                entries: 0..2,
            },
            Command::RemoveEntries {
                chain: "tail".into(),
                entries: 1..3,
            },
        ];
        let mut seen = vec![original];
        for command in edits {
            edit(&mut doc, command.clone());
            assert_ne!(doc.song(), seen.last().unwrap(), "{command:?} changed it");
            assert_eq!(compile_problem(doc.song()), None, "after {command:?}");
            assert_eq!(load(&save(doc.song())).unwrap(), *doc.song());
            seen.push(doc.song().clone());
        }
        for before in seen.iter().rev().skip(1) {
            edit(&mut doc, Command::Undo);
            assert_eq!(doc.song(), before);
        }
    }

    /// [`SONG`] with a chain no song cell names, `draft`, playing `lone`
    /// (which nothing else plays) and `hook` (which `tail` plays too).
    fn with_draft() -> Song {
        let mut song = load(SONG).unwrap();
        let mut lone = song.phrase("hook").unwrap().clone();
        lone.name = "lone".into();
        song.phrases.push(lone);
        song.chains.push(Chain {
            name: "draft".into(),
            entries: vec![entry("lone", 0), entry("hook", 3)],
        });
        song
    }

    #[test]
    fn unused_is_what_the_song_grid_does_not_reach() {
        let found = unused(&with_draft());
        assert_eq!(found.chains, ["draft"]);
        assert_eq!(found.phrases, ["lone"]);
        assert!(!found.is_empty());
    }

    #[test]
    fn a_song_whose_grid_reaches_everything_has_nothing_unused() {
        let found = unused(&load(SONG).unwrap());
        assert!(found.is_empty());
    }

    #[test]
    fn a_phrase_no_chain_plays_is_unused() {
        let mut song = load(SONG).unwrap();
        let mut spare = song.phrase("hook").unwrap().clone();
        spare.name = "spare".into();
        song.phrases.push(spare);
        let found = unused(&song);
        assert!(found.chains.is_empty());
        assert_eq!(found.phrases, ["spare"]);
    }

    #[test]
    fn clearing_unused_removes_them_and_the_song_plays_the_same() {
        let before = with_draft();
        let mut doc = Document::new(before.clone());
        edit(&mut doc, Command::ClearUnused);
        let after = doc.song();
        assert!(after.chain("draft").is_none());
        assert!(after.phrase("lone").is_none());
        assert_eq!(after.chains, before.chains[..2]);
        assert_eq!(after.phrases, before.phrases[..2]);
        assert_eq!(after.rows, before.rows);
        assert!(unused(after).is_empty());
        assert_eq!(compile_problem(after), None);
        assert_eq!(load(&save(after)).unwrap(), *after);
        let layout = |s: &Song| super::super::song_time::TimeLayout::new(s, 0);
        assert_eq!(layout(after), layout(&before));
    }

    #[test]
    fn one_undo_puts_back_what_clearing_unused_removed() {
        let before = with_draft();
        let mut doc = Document::new(before.clone());
        edit(&mut doc, Command::ClearUnused);
        let cleared = doc.song().clone();
        edit(&mut doc, Command::Undo);
        assert_eq!(*doc.song(), before);
        edit(&mut doc, Command::Redo);
        assert_eq!(*doc.song(), cleared);
    }

    #[test]
    fn clearing_unused_with_nothing_unused_adds_no_undo_step() {
        let mut doc = doc(SONG);
        edit(&mut doc, Command::SetBpm(90.0));
        edit(&mut doc, Command::ClearUnused);
        edit(&mut doc, Command::Undo);
        assert_eq!(*doc.song(), load(SONG).unwrap());
    }
}
