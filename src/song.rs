//! A **song** (ADR 0028): rows by up to 8 **tracks**, each cell a
//! **chain** or empty; a chain is a list of **phrases**, and a phrase is one
//! track's steps with its own `steps_per_beat` and a starting instrument.
//!
//! Rows line up in time (ADR 0036): every track plays the same row, which
//! lasts as long as its longest chain, in beats ([`Song::row_beats`]), and
//! play goes down the rows as their **row markers** say
//! ([`Song::row_after`]).
//!
//! [`compile`] turns a [`SongSpec`] (what `song.compile` read from Lua, or
//! what a song file holds) into a [`Song`], resolving every name and
//! refusing what can't play, each error naming its place. A compiled phrase
//! is a one-track [`Pattern`] at the song's tempo and the phrase's step
//! rate, so a track plays it through the step clock and step playback
//! (ADR 0017, ADR 0023): see `song_player`.

use crate::audio_engine::{Bus, InstrumentOpts};
use crate::pattern::{ParseError, Pattern, Step, Track};
use std::collections::BTreeMap;

/// The most tracks a song has: the cells of one row.
pub const MAX_TRACKS: usize = 8;

/// The most chain entries a chain holds.
pub const MAX_CHAIN_ENTRIES: usize = 16;

/// The longest name a chain or phrase takes.
pub const MAX_NAME_LEN: usize = 8;

/// Whether `name` fits a chain or phrase: 1 to [`MAX_NAME_LEN`] of
/// lowercase `a-z`, digits and `_`, what the song editor shows and types.
pub fn is_valid_name(name: &str) -> bool {
    (1..=MAX_NAME_LEN).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// The error a name that isn't [valid](is_valid_name) gives, naming
/// its `kind` ("chain" or "phrase").
fn check_name(kind: &str, name: &str) -> Result<(), ParseError> {
    if is_valid_name(name) {
        Ok(())
    } else {
        Err(error(format!(
            "{kind} '{name}': a name is 1 to {MAX_NAME_LEN} of a-z, 0-9 and _"
        )))
    }
}

/// A compiled song's handle, as `song.compile` gives it to Lua. Its id is
/// also the owner the mixer gives the song's voices, so stopping the song
/// stops only its own: song ids count up from [`SongHandle::FIRST_ID`],
/// clear of the owner sound effects' voices carry (0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SongHandle {
    id: u64,
}

impl SongHandle {
    /// The first song's id: `2^32`.
    pub const FIRST_ID: u64 = 1 << 32;

    pub fn new(id: u64) -> Self {
        Self { id }
    }

    /// The id, which is also its voices' owner.
    pub fn id(self) -> u64 {
        self.id
    }
}

/// A phrase as written: its steps, step rate and starting instrument's
/// name.
#[derive(Debug, Clone)]
pub struct PhraseSpec {
    pub steps: Vec<Step>,
    pub steps_per_beat: f32,
    /// The instrument the phrase starts on; `None` when it names none.
    pub instrument: Option<String>,
    /// The steps that name an instrument, as (step from 0, its name), in
    /// step order. A step that names none keeps the one before it.
    pub step_instruments: Vec<(usize, String)>,
}

/// A chain entry as written: the phrase it plays, and the semitones that
/// shift every note of it, a whole number.
#[derive(Debug, Clone, PartialEq)]
pub struct EntrySpec {
    pub phrase: String,
    pub transpose: f32,
}

impl From<&str> for EntrySpec {
    /// An entry playing `phrase` untransposed.
    fn from(phrase: &str) -> Self {
        Self {
            phrase: phrase.into(),
            transpose: 0.0,
        }
    }
}

/// Why a song that still has the retired `loop` field is refused
/// (ADR 0036): `song.compile`'s error, and the reason the song editor
/// opens such a file read-only.
pub const LOOP_IS_GONE: &str = "`loop` is gone (ADR 0036): a row's `loop_back = true` loops \
     the song; run `nekomata migrate` in the project to move its song files";

/// A row's **row markers** (ADR 0036), each acting at the row's end.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RowMarkers {
    /// Where a loop back returns to.
    pub loop_start: bool,
    /// Play goes to the nearest loop start at or above, or row 0.
    pub loop_back: bool,
    /// The song ends.
    pub stop: bool,
}

impl RowMarkers {
    /// A row with a loop start and nothing else.
    #[cfg(test)]
    pub const LOOP_START: Self = Self {
        loop_start: true,
        loop_back: false,
        stop: false,
    };
    /// A row with a loop back and nothing else.
    pub const LOOP_BACK: Self = Self {
        loop_start: false,
        loop_back: true,
        stop: false,
    };
    /// A row with a stop and nothing else.
    #[cfg(test)]
    pub const STOP: Self = Self {
        loop_start: false,
        loop_back: false,
        stop: true,
    };
}

/// One of a row's three [row markers](RowMarkers), as a song file and
/// `song.compile` name it: a key beside the row's song cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker {
    LoopStart,
    LoopBack,
    Stop,
}

impl Marker {
    /// In the order the song grid's row-number column and a song file show
    /// them.
    pub const ALL: [Marker; 3] = [Marker::LoopStart, Marker::LoopBack, Marker::Stop];

    /// Its key on a row's table.
    pub fn key(self) -> &'static str {
        match self {
            Marker::LoopStart => "loop_start",
            Marker::LoopBack => "loop_back",
            Marker::Stop => "stop",
        }
    }

    /// The marker row key `key` names, if it names one.
    pub fn of_key(key: &str) -> Option<Marker> {
        Marker::ALL.into_iter().find(|m| m.key() == key)
    }

    /// Its flag in `markers`.
    pub fn of(self, markers: &mut RowMarkers) -> &mut bool {
        match self {
            Marker::LoopStart => &mut markers.loop_start,
            Marker::LoopBack => &mut markers.loop_back,
            Marker::Stop => &mut markers.stop,
        }
    }

    /// Whether `markers` has it.
    #[cfg(desktop)]
    pub fn on(self, mut markers: RowMarkers) -> bool {
        *self.of(&mut markers)
    }

    /// How the song grid's row-number column shows it: `[` loop start,
    /// `]` loop back, `■` stop.
    #[cfg(desktop)]
    pub fn glyph(self) -> char {
        match self {
            Marker::LoopStart => '[',
            Marker::LoopBack => ']',
            Marker::Stop => '■',
        }
    }
}

/// The refusal of a key on row `row` (from 0) that is neither a song cell nor
/// a [`Marker`]'s: `song.compile`'s, and the song editor's.
pub fn unknown_row_key(row: usize, key: &str) -> String {
    format!(
        "row {row}: unknown key `{key}`; a row holds chain names and \
         `loop_start`, `loop_back`, `stop`"
    )
}

/// The refusal of marker key `key` on row `row` (from 0) holding a `got`
/// in place of true or false.
pub fn marker_not_a_bool(row: usize, key: &str, got: &str) -> String {
    format!("row {row}: `{key}` must be true or false, got a {got}")
}

/// The loop start a loop back on `row` returns to: the nearest row at or
/// above it with a loop start, else row 0. `markers` are by row; a row
/// past their end has none.
pub fn loop_start(markers: &[RowMarkers], row: usize) -> usize {
    (0..=row)
        .rev()
        .find(|r| markers.get(*r).is_some_and(|m| m.loop_start))
        .unwrap_or(0)
}

/// Whether a loop back on `row` would loop only rows that play no chain,
/// spinning for ever: `plays(r)` says whether row `r` plays one.
pub fn loop_is_empty(markers: &[RowMarkers], row: usize, plays: impl Fn(usize) -> bool) -> bool {
    (loop_start(markers, row)..=row).all(|r| !plays(r))
}

/// A song as written, its parts linked by name.
#[derive(Debug, Clone)]
pub struct SongSpec {
    pub bpm: f32,
    pub instruments: BTreeMap<String, InstrumentOpts>,
    pub phrases: BTreeMap<String, PhraseSpec>,
    /// Each chain's entries, in order.
    pub chains: BTreeMap<String, Vec<EntrySpec>>,
    /// Each row's cells, left to right: a chain's name or empty.
    pub rows: Vec<Vec<Option<String>>>,
    /// Each row's markers, by row; a row past the end has none.
    pub markers: Vec<RowMarkers>,
}

/// A compiled phrase: a one-track pattern at the song's tempo and the
/// phrase's own step rate, playing its starting instrument.
#[derive(Debug, Clone)]
pub struct Phrase {
    pub pattern: Pattern,
}

/// A compiled chain: the phrases it plays, as indexes into
/// [`Song::phrases`]. A transposed entry's is a transposed copy.
#[derive(Debug, Clone)]
pub struct Chain {
    pub entries: Vec<usize>,
    /// One pass through it from step 0, in beats: each entry from the
    /// step the `HOP` before sends it to, to its last step or its own
    /// `HOP`, and no further than a `HOPFF` (ADR 0036).
    pub beats: f64,
}

/// A compiled song. Every name is resolved: a row's cells index
/// [`Song::chains`], a chain's entries [`Song::phrases`]. The phrases
/// come in name order, then a copy of a phrase for each transpose a chain
/// entry plays it at.
#[derive(Debug, Clone)]
pub struct Song {
    /// The tempo it starts at.
    pub bpm: f32,
    pub phrases: Vec<Phrase>,
    pub chains: Vec<Chain>,
    pub rows: Vec<[Option<usize>; MAX_TRACKS]>,
    /// Each row's markers, one per row.
    pub markers: Vec<RowMarkers>,
}

impl Song {
    /// The phrase `track` plays at `row`, chain entry `entry`: `None` for
    /// an empty cell, or a row or entry the song doesn't have.
    pub fn phrase_at(&self, track: usize, row: usize, entry: usize) -> Option<&Phrase> {
        let chain = self.chain_at(track, row)?;
        let phrase = *chain.entries.get(entry)?;
        Some(&self.phrases[phrase])
    }

    /// The chain `track` plays at `row`: `None` for an empty song cell.
    pub fn chain_at(&self, track: usize, row: usize) -> Option<&Chain> {
        let chain = (*self.rows.get(row)?.get(track)?)?;
        Some(&self.chains[chain])
    }

    /// The track whose chain sets `row`'s length: the longest, the
    /// leftmost of a tie. `None` for a row of empty song cells, which lasts no
    /// time. Doesn't allocate.
    pub fn row_leader(&self, row: usize) -> Option<usize> {
        let mut leader: Option<(usize, f64)> = None;
        for track in 0..MAX_TRACKS {
            let Some(chain) = self.chain_at(track, row) else {
                continue;
            };
            if leader.is_none_or(|(_, beats)| chain.beats > beats) {
                leader = Some((track, chain.beats));
            }
        }
        leader.map(|(track, _)| track)
    }

    /// How long `row` lasts, in beats: its longest chain's, 0 for a row
    /// of empty song cells.
    pub fn row_beats(&self, row: usize) -> f64 {
        self.row_leader(row)
            .and_then(|track| self.chain_at(track, row))
            .map_or(0.0, |chain| chain.beats)
    }

    /// Where play goes at `row`'s end, as its markers say: nowhere after
    /// a stop, the nearest loop start at or above after a loop back (row
    /// 0 without one), else the next row; `None` past the last.
    pub fn row_after(&self, row: usize) -> Option<usize> {
        let markers = self.markers.get(row).copied().unwrap_or_default();
        if markers.stop {
            None
        } else if markers.loop_back {
            Some(self.loop_start_for(row))
        } else {
            (row + 1 < self.rows.len()).then_some(row + 1)
        }
    }

    /// The loop start a loop back on `row` returns to: the nearest at or
    /// above it, else row 0.
    pub fn loop_start_for(&self, row: usize) -> usize {
        loop_start(&self.markers, row)
    }

    /// An error unless the song has row `row` (from 0), naming its row
    /// count: what `song.play` and `song.jump` refuse.
    pub fn check_row(&self, row: usize) -> Result<(), String> {
        let rows = self.rows.len();
        if row < rows {
            return Ok(());
        }
        let span = match rows {
            0 => String::new(),
            n => format!(" (0 to {})", n - 1),
        };
        Err(format!("row {row} is past the song's {rows} rows{span}"))
    }

    /// The first row from `row` on that takes time, following the markers
    /// of the rows of empty song cells passed on the way: `None` once the song
    /// ends. [`compile`] refuses a loop of empty rows, so this ends.
    pub fn settle(&self, mut row: Option<usize>) -> Option<usize> {
        while let Some(r) = row {
            if r >= self.rows.len() {
                return None;
            }
            if self.row_leader(r).is_some() {
                return Some(r);
            }
            row = self.row_after(r);
        }
        None
    }
}

/// What a **bounce** plays of a song (ADR 0038).
#[cfg(desktop)]
impl Song {
    /// The first row from `from` on that ends a pass: with a loop back or a
    /// stop, or the last row.
    fn pass_end(&self, from: usize) -> usize {
        (from..self.rows.len())
            .find(|row| {
                self.markers
                    .get(*row)
                    .is_some_and(|m| m.loop_back || m.stop)
            })
            .unwrap_or(self.rows.len().saturating_sub(1))
    }

    /// The rows play goes through once from row `from`, in order, as the
    /// row markers say: to the first loop back or stop it reaches, or the
    /// last row. Rows of empty song cells, which take no time, are left out.
    pub fn pass_from(&self, from: usize) -> Vec<usize> {
        (from..=self.pass_end(from))
            .filter(|row| self.row_leader(*row).is_some())
            .collect()
    }

    /// The first loop play reaches from row `from`: the rows played until
    /// it has gone round once, then the loop's own, from its loop start to
    /// its loop back. `None` when play ends in place of going round one.
    pub fn loop_from(&self, from: usize) -> Option<(Vec<usize>, Vec<usize>)> {
        // The loop start the pass from `row` goes back to.
        let back = |row| {
            let end = self.pass_end(row);
            let m = self.markers.get(end)?;
            (m.loop_back && !m.stop).then(|| self.loop_start_for(end))
        };
        let start = back(from)?;
        back(start)?;
        let round = self.pass_from(start);
        let mut before = self.pass_from(from);
        // Started inside the loop: its first pass there is only a part.
        if from > start {
            before.extend(&round);
        }
        Some((before, round))
    }

    /// The song playing `rows` in order, with no row markers: it ends after
    /// the last.
    pub fn of_rows(&self, rows: &[usize]) -> Song {
        Song {
            rows: rows.iter().map(|row| self.rows[*row]).collect(),
            markers: vec![RowMarkers::default(); rows.len()],
            ..self.clone()
        }
    }
}

#[cfg(test)]
impl Song {
    /// Counts every chain's length again: for tests that edit a compiled
    /// song's steps.
    pub(crate) fn recount_beats(&mut self) {
        for chain in &mut self.chains {
            chain.beats = pass_beats(&self.phrases, &chain.entries);
        }
    }
}

/// The first `HOP` a phrase plays from its step `first` on, and its step,
/// given each step's commands: one under a `CHA00` never plays. One on
/// another `CHA` step is taken to play, as it does unless the dice skip
/// it.
pub(crate) fn first_hop(
    steps: impl IntoIterator<Item = crate::step_command::StepCommands>,
    first: usize,
) -> Option<(usize, u8)> {
    use crate::step_command::CommandType;
    steps
        .into_iter()
        .enumerate()
        .skip(first)
        .find_map(|(i, cmds)| {
            let skipped = cmds.get(CommandType::Cha).is_some_and(|c| c.value == 0);
            let hop = cmds.get(CommandType::Hop).filter(|_| !skipped)?;
            Some((i, hop.value))
        })
}

/// One pass through a chain of `entries` (indexes into `phrases`), in
/// beats: see [`Chain::beats`].
fn pass_beats(phrases: &[Phrase], entries: &[usize]) -> f64 {
    let mut beats = 0.0;
    let mut from = 0;
    for &entry in entries {
        let pattern = &phrases[entry].pattern;
        let steps = &pattern.tracks[0].steps;
        let first = if from < steps.len() { from } else { 0 };
        let hop = first_hop(steps.iter().map(Step::cmds), first);
        let last = hop.map_or(steps.len() - 1, |(i, _)| i);
        beats += (last + 1 - first) as f64 / f64::from(pattern.steps_per_beat);
        match hop {
            Some((_, crate::step_command::HOP_STOP)) => break,
            Some((_, to)) => from = usize::from(to),
            None => from = 0,
        }
    }
    beats
}

/// A tempo or step rate a clock can run at: NaN and infinity aren't.
fn positive(x: f32) -> bool {
    x.is_finite() && x > 0.0
}

fn error(message: String) -> ParseError {
    ParseError { message }
}

/// The index of phrase `index` shifted by `semitones`, making the copy the
/// first time a chain asks for it. `copies` remembers the ones made.
fn transposed(
    phrases: &mut Vec<Phrase>,
    copies: &mut BTreeMap<(usize, u32), usize>,
    index: usize,
    semitones: f32,
) -> usize {
    *copies
        .entry((index, semitones.to_bits()))
        .or_insert_with(|| {
            let ratio = 2f32.powf(semitones / 12.0);
            let mut copy = phrases[index].clone();
            for track in &mut copy.pattern.tracks {
                for step in &mut track.steps {
                    if let Step::Pitch(hz, _) = step {
                        *hz *= ratio;
                    }
                }
            }
            phrases.push(copy);
            phrases.len() - 1
        })
}

/// Compiles `spec`, checking everything: each error names what is wrong and
/// where (rows, tracks and entries counted from 1, as written in Lua,
/// but for the row-marker errors, whose rows count from 0 as `song.play`
/// and the song grid do).
pub fn compile(spec: SongSpec) -> Result<Song, ParseError> {
    if !positive(spec.bpm) {
        return Err(error("bpm must be positive".into()));
    }
    let phrase_index: BTreeMap<&str, usize> = spec
        .phrases
        .keys()
        .enumerate()
        .map(|(i, name)| (name.as_str(), i))
        .collect();
    let mut phrases = Vec::with_capacity(spec.phrases.len());
    for (name, phrase) in &spec.phrases {
        check_name("phrase", name)?;
        if !positive(phrase.steps_per_beat) {
            return Err(error(format!(
                "phrase '{name}': steps_per_beat must be positive"
            )));
        }
        if phrase.steps.is_empty() {
            return Err(error(format!("phrase '{name}' has no steps")));
        }
        let mut changes = Vec::with_capacity(phrase.step_instruments.len());
        for (step, instrument) in &phrase.step_instruments {
            let Some(patch) = spec.instruments.get(instrument) else {
                return Err(error(format!(
                    "phrase '{name}': step {}: unknown instrument '{instrument}'",
                    step + 1
                )));
            };
            changes.push((*step, *patch));
        }
        changes.sort_by_key(|(step, _)| *step);
        // A phrase whose first step names an instrument needs no other to
        // start on.
        let patch = match &phrase.instrument {
            Some(instrument) => *spec.instruments.get(instrument).ok_or_else(|| {
                error(format!(
                    "phrase '{name}': unknown instrument '{instrument}'"
                ))
            })?,
            None => match changes.first() {
                Some((0, patch)) => *patch,
                _ => return Err(error(format!("phrase '{name}' names no instrument"))),
            },
        };
        phrases.push(Phrase {
            pattern: Pattern {
                tracks: vec![Track {
                    name: name.clone(),
                    steps: phrase.steps.clone(),
                    patch,
                    instrument_changes: changes,
                }],
                bpm: spec.bpm,
                steps_per_beat: phrase.steps_per_beat,
                // A phrase runs out at its end, and the track moves on.
                looping: false,
                bus: Bus::Music,
            },
        });
    }
    let chain_index: BTreeMap<&str, usize> = spec
        .chains
        .keys()
        .enumerate()
        .map(|(i, name)| (name.as_str(), i))
        .collect();
    let mut chains = Vec::with_capacity(spec.chains.len());
    // The transposed copies made so far: (phrase, transpose's bits).
    let mut copies = BTreeMap::new();
    for (name, entries) in &spec.chains {
        if entries.is_empty() {
            return Err(error(format!("chain '{name}' has no entries")));
        }
        check_name("chain", name)?;
        if entries.len() > MAX_CHAIN_ENTRIES {
            return Err(error(format!(
                "chain '{name}' has {} entries; a chain has at most {MAX_CHAIN_ENTRIES}",
                entries.len()
            )));
        }
        let mut resolved = Vec::with_capacity(entries.len());
        for (i, entry) in entries.iter().enumerate() {
            let place = || format!("chain '{name}': entry {}", i + 1);
            let phrase = &entry.phrase;
            let Some(&index) = phrase_index.get(phrase.as_str()) else {
                return Err(error(format!("{}: unknown phrase '{phrase}'", place())));
            };
            if !entry.transpose.is_finite() {
                return Err(error(format!("{}: transpose must be a number", place())));
            }
            if entry.transpose.fract() != 0.0 {
                return Err(error(format!(
                    "{}: transpose must be whole semitones",
                    place()
                )));
            }
            resolved.push(if entry.transpose == 0.0 {
                index
            } else {
                transposed(&mut phrases, &mut copies, index, entry.transpose)
            });
        }
        let beats = pass_beats(&phrases, &resolved);
        chains.push(Chain {
            entries: resolved,
            beats,
        });
    }
    if spec.rows.is_empty() {
        return Err(error("a song needs at least one row".into()));
    }
    let mut rows = Vec::with_capacity(spec.rows.len());
    for (r, cells) in spec.rows.iter().enumerate() {
        if cells.len() > MAX_TRACKS {
            return Err(error(format!(
                "row {} has {} tracks; a song has at most {MAX_TRACKS}",
                r + 1,
                cells.len()
            )));
        }
        let mut row = [None; MAX_TRACKS];
        for (t, cell) in cells.iter().enumerate() {
            if let Some(chain) = cell {
                row[t] = Some(chain_index.get(chain.as_str()).copied().ok_or_else(|| {
                    error(format!(
                        "row {}, track {}: unknown chain '{chain}'",
                        r + 1,
                        t + 1
                    ))
                })?);
            }
        }
        rows.push(row);
    }
    let markers = (0..rows.len())
        .map(|r| spec.markers.get(r).copied().unwrap_or_default())
        .collect();
    let song = Song {
        bpm: spec.bpm,
        phrases,
        chains,
        rows,
        markers,
    };
    // A loop of rows that take no time would spin forever.
    for (r, m) in song.markers.iter().enumerate() {
        if m.loop_back
            && !m.stop
            && loop_is_empty(&song.markers, r, |r| song.row_leader(r).is_some())
        {
            return Err(error(format!(
                "row {r}: the loop back to row {} plays no chain",
                song.loop_start_for(r)
            )));
        }
    }
    Ok(song)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::audio_engine::PartOpts;
    use crate::pattern::parse_step_string;

    pub(crate) fn blip() -> InstrumentOpts {
        InstrumentOpts {
            volume: Some(0.5),
            ..PartOpts {
                model: Some(0),
                attack_ms: Some(1.0),
                hold_ms: Some(0.0),
                decay_ms: Some(10.0),
                sustain: Some(0.0),
                release_ms: Some(5.0),
                ..Default::default()
            }
            .into()
        }
    }

    /// A one-row song: track `t` plays chain `c<t>`, whose one phrase
    /// `p<t>` plays `steps` at `steps_per_beat`, on instrument `blip`.
    /// `looping` puts a loop back on the row.
    pub(crate) fn one_row(bpm: f32, looping: bool, tracks: &[(&str, f32)]) -> SongSpec {
        let mut spec = SongSpec {
            bpm,
            instruments: BTreeMap::from([("blip".to_string(), blip())]),
            phrases: BTreeMap::new(),
            chains: BTreeMap::new(),
            rows: vec![vec![]],
            markers: looping_markers(looping, 1),
        };
        for (t, (steps, steps_per_beat)) in tracks.iter().enumerate() {
            spec.phrases.insert(
                format!("p{t}"),
                PhraseSpec {
                    steps: parse_step_string(steps).unwrap(),
                    steps_per_beat: *steps_per_beat,
                    instrument: Some("blip".into()),
                    step_instruments: Vec::new(),
                },
            );
            spec.chains
                .insert(format!("c{t}"), vec![format!("p{t}").as_str().into()]);
            spec.rows[0].push(Some(format!("c{t}")));
        }
        spec
    }

    /// The markers of a song of `rows` rows: a loop back on the last when
    /// `looping`, else none.
    pub(crate) fn looping_markers(looping: bool, rows: usize) -> Vec<RowMarkers> {
        if !looping {
            return Vec::new();
        }
        let mut markers = vec![RowMarkers::default(); rows];
        markers[rows - 1].loop_back = true;
        markers
    }

    fn error_of(spec: SongSpec) -> String {
        match compile(spec) {
            Ok(_) => panic!("expected the song to be refused"),
            Err(e) => e.message,
        }
    }

    #[test]
    fn a_one_row_song_places_each_tracks_phrase_at_its_own_step_rate() {
        let song = compile(one_row(90.0, true, &[("C4, D4", 2.0), ("E4", 3.0)])).unwrap();
        let bass = song.phrase_at(0, 0, 0).unwrap();
        assert_eq!(bass.pattern.steps_per_beat, 2.0);
        assert_eq!(bass.pattern.bpm, 90.0);
        assert_eq!(bass.pattern.tracks[0].steps.len(), 2);
        assert_eq!(song.phrase_at(1, 0, 0).unwrap().pattern.steps_per_beat, 3.0);
        assert!(song.phrase_at(2, 0, 0).is_none(), "an empty cell");
    }

    #[test]
    fn an_unknown_phrase_or_bad_transpose_names_its_chain_and_entry() {
        let mut spec = one_row(120.0, true, &[("C4", 4.0)]);
        spec.chains
            .insert("c0".into(), vec!["p0".into(), "verse".into()]);
        assert_eq!(
            error_of(spec.clone()),
            "chain 'c0': entry 2: unknown phrase 'verse'"
        );
        spec.chains.get_mut("c0").unwrap()[1] = EntrySpec {
            phrase: "p0".into(),
            transpose: f32::NAN,
        };
        assert_eq!(
            error_of(spec),
            "chain 'c0': entry 2: transpose must be a number"
        );
    }

    #[test]
    fn a_fractional_transpose_names_its_chain_and_entry() {
        let mut spec = one_row(120.0, true, &[("C4", 4.0)]);
        spec.chains.get_mut("c0").unwrap().push(EntrySpec {
            phrase: "p0".into(),
            transpose: 2.5,
        });
        assert_eq!(
            error_of(spec.clone()),
            "chain 'c0': entry 2: transpose must be whole semitones"
        );
        spec.chains.get_mut("c0").unwrap()[1].transpose = -7.0;
        assert!(compile(spec).is_ok());
    }

    #[test]
    fn a_chain_of_more_than_sixteen_entries_is_refused() {
        let mut spec = one_row(120.0, true, &[("C4", 4.0)]);
        spec.chains.insert("c0".into(), vec!["p0".into(); 16]);
        assert!(compile(spec.clone()).is_ok());
        spec.chains.get_mut("c0").unwrap().push("p0".into());
        assert_eq!(
            error_of(spec),
            "chain 'c0' has 17 entries; a chain has at most 16"
        );
    }

    #[test]
    fn a_bad_chain_or_phrase_name_is_refused() {
        let mut spec = one_row(120.0, true, &[("C4", 4.0)]);
        let phrase = spec.phrases.remove("p0").unwrap();
        spec.phrases.insert("a_23456789".into(), phrase.clone());
        spec.chains.insert("c0".into(), vec!["a_23456789".into()]);
        assert_eq!(
            error_of(spec.clone()),
            "phrase 'a_23456789': a name is 1 to 8 of a-z, 0-9 and _"
        );
        spec.phrases.clear();
        spec.phrases.insert("a_234567".into(), phrase);
        spec.chains.insert("c0".into(), vec!["a_234567".into()]);
        assert!(compile(spec.clone()).is_ok());
        for bad in ["Verse", "", "drum-1"] {
            let mut spec = spec.clone();
            let entries = spec.chains.remove("c0").unwrap();
            spec.chains.insert(bad.into(), entries);
            spec.rows[0][0] = Some(bad.into());
            assert_eq!(
                error_of(spec),
                format!("chain '{bad}': a name is 1 to 8 of a-z, 0-9 and _")
            );
        }
    }

    #[test]
    fn an_unknown_chain_names_its_row_and_track() {
        let mut spec = one_row(120.0, true, &[("C4", 4.0)]);
        spec.rows[0].push(Some("drums".into()));
        assert_eq!(error_of(spec), "row 1, track 2: unknown chain 'drums'");
    }

    #[test]
    fn an_unknown_instrument_names_its_phrase() {
        let mut spec = one_row(120.0, true, &[("C4", 4.0)]);
        spec.phrases.get_mut("p0").unwrap().instrument = Some("leed".into());
        assert_eq!(error_of(spec), "phrase 'p0': unknown instrument 'leed'");
    }

    #[test]
    fn an_unknown_instrument_on_a_step_names_its_phrase_and_step() {
        let mut spec = one_row(120.0, true, &[("C4, D4, E4", 4.0)]);
        spec.phrases.get_mut("p0").unwrap().step_instruments = vec![(2, "leed".into())];
        assert_eq!(
            error_of(spec),
            "phrase 'p0': step 3: unknown instrument 'leed'"
        );
    }

    #[test]
    fn a_phrase_whose_first_step_names_an_instrument_needs_no_starting_one() {
        let mut spec = one_row(120.0, true, &[("C4, D4", 4.0)]);
        let phrase = spec.phrases.get_mut("p0").unwrap();
        phrase.instrument = None;
        phrase.step_instruments = vec![(1, "blip".into())];
        assert_eq!(error_of(spec.clone()), "phrase 'p0' names no instrument");
        spec.phrases.get_mut("p0").unwrap().step_instruments = vec![(0, "blip".into())];
        assert!(compile(spec).is_ok());
    }

    #[test]
    fn a_phrase_without_an_instrument_is_refused() {
        let mut spec = one_row(120.0, true, &[("C4", 4.0)]);
        spec.phrases.get_mut("p0").unwrap().instrument = None;
        assert_eq!(error_of(spec), "phrase 'p0' names no instrument");
    }

    #[test]
    fn a_row_of_more_than_eight_tracks_is_refused() {
        let spec = one_row(120.0, true, &[("C4", 4.0); 9]);
        assert_eq!(error_of(spec), "row 1 has 9 tracks; a song has at most 8");
    }

    #[test]
    fn a_bad_tempo_or_step_rate_or_empty_part_is_refused() {
        assert_eq!(
            error_of(one_row(0.0, true, &[("C4", 4.0)])),
            "bpm must be positive"
        );
        assert_eq!(
            error_of(one_row(120.0, true, &[("C4", 0.0)])),
            "phrase 'p0': steps_per_beat must be positive"
        );
        let mut spec = one_row(120.0, true, &[("C4", 4.0)]);
        spec.chains.insert("c0".into(), vec![]);
        assert_eq!(error_of(spec), "chain 'c0' has no entries");
        let mut spec = one_row(120.0, true, &[("C4", 4.0)]);
        spec.rows.clear();
        assert_eq!(error_of(spec), "a song needs at least one row");
    }

    /// `spec` with its one row's cells copied onto `rows` rows, carrying
    /// `markers` (row from 0, markers).
    fn rows_of(mut spec: SongSpec, rows: &[bool], markers: &[(usize, RowMarkers)]) -> SongSpec {
        let cells = spec.rows[0].clone();
        spec.rows = rows
            .iter()
            .map(|full| if *full { cells.clone() } else { vec![] })
            .collect();
        spec.markers = vec![RowMarkers::default(); rows.len()];
        for (row, m) in markers {
            spec.markers[*row] = *m;
        }
        spec
    }

    #[test]
    fn a_rows_length_is_its_longest_chain_in_beats_and_an_empty_row_takes_none() {
        let spec = one_row(120.0, false, &[("C4, D4", 1.0), ("C4, D4, E4", 2.0)]);
        let song = compile(rows_of(spec, &[true, false], &[])).unwrap();
        assert_eq!(song.row_beats(0), 2.0, "two beats beat a beat and a half");
        assert_eq!(song.row_leader(0), Some(0));
        assert_eq!(song.row_beats(1), 0.0);
        assert_eq!(song.row_leader(1), None);
    }

    #[test]
    fn a_chains_length_follows_its_hops_and_ends_at_a_hopff() {
        use crate::step_command::{StepCommand, StepCommands};
        let hop = |step: Step, text: &str| {
            step.with_cmds(StepCommands::one(Some(
                StepCommand::parse(text, step.kind()).unwrap(),
            )))
        };
        let mut spec = one_row(
            120.0,
            false,
            &[("C4, D4, E4, F4", 1.0), ("C4, D4, E4, F4", 1.0)],
        );
        spec.chains
            .insert("c0".into(), vec!["p0".into(), "p1".into(), "p0".into()]);
        // p0 hops on its step 1 to p1's step 2: 2 + 2 + 2 beats.
        let steps = &mut spec.phrases.get_mut("p0").unwrap().steps;
        steps[1] = hop(steps[1], "HOP02");
        assert_eq!(compile(spec.clone()).unwrap().row_beats(0), 6.0);
        // A HOPFF on p1's step 2 ends the pass there: 2 + 1.
        let steps = &mut spec.phrases.get_mut("p1").unwrap().steps;
        steps[2] = hop(steps[2], "HOPFF");
        assert_eq!(compile(spec).unwrap().row_beats(0), 3.0);
    }

    #[test]
    fn markers_steer_play_at_each_rows_end() {
        let spec = one_row(120.0, false, &[("C4", 1.0)]);
        let song = compile(rows_of(
            spec,
            &[true; 6],
            &[
                (1, RowMarkers::LOOP_START),
                (2, RowMarkers::LOOP_BACK),
                (3, RowMarkers::STOP),
            ],
        ))
        .unwrap();
        let after: Vec<_> = (0..6).map(|r| song.row_after(r)).collect();
        assert_eq!(after, [Some(1), Some(2), Some(1), None, Some(5), None]);
    }

    #[test]
    fn a_loop_back_without_a_loop_start_above_goes_to_row_0() {
        let spec = one_row(120.0, false, &[("C4", 1.0)]);
        let song = compile(rows_of(
            spec,
            &[true; 3],
            &[(2, RowMarkers::LOOP_START), (1, RowMarkers::LOOP_BACK)],
        ))
        .unwrap();
        assert_eq!(
            song.row_after(1),
            Some(0),
            "the loop start below doesn't count"
        );
    }

    #[test]
    fn one_row_can_loop_on_itself() {
        let spec = one_row(120.0, false, &[("C4", 1.0)]);
        let both = RowMarkers {
            loop_start: true,
            loop_back: true,
            stop: false,
        };
        let song = compile(rows_of(spec, &[true; 3], &[(1, both)])).unwrap();
        assert_eq!(song.row_after(1), Some(1));
    }

    #[test]
    fn settling_passes_empty_rows_and_follows_their_markers() {
        let spec = one_row(120.0, false, &[("C4", 1.0)]);
        let song = compile(rows_of(
            spec,
            &[true, false, false, true, false],
            &[(2, RowMarkers::LOOP_BACK), (4, RowMarkers::STOP)],
        ))
        .unwrap();
        assert_eq!(song.settle(Some(1)), Some(0), "row 3's loop back");
        assert_eq!(song.settle(Some(3)), Some(3));
        assert_eq!(song.settle(Some(4)), None, "an empty row's stop");
        assert_eq!(song.settle(Some(9)), None);
    }

    #[test]
    fn a_loop_that_plays_no_chain_names_its_row() {
        let spec = one_row(120.0, false, &[("C4", 1.0)]);
        let spec = rows_of(
            spec,
            &[true, false, false, true],
            &[(1, RowMarkers::LOOP_START), (2, RowMarkers::LOOP_BACK)],
        );
        assert_eq!(
            error_of(spec.clone()),
            "row 2: the loop back to row 1 plays no chain"
        );
        let mut stopped = spec;
        stopped.markers[2].stop = true;
        assert!(compile(stopped).is_ok(), "a stop ends it first");
    }
}
