//! A **song** (ADR 0028): rows by up to 8 **tracks**, each cell a
//! **chain** or empty; a chain is a list of **phrases**, and a phrase is one
//! track's steps with its own `steps_per_beat` and a starting instrument.
//!
//! [`compile`] turns a [`SongSpec`] (what `song.compile` read from Lua, or
//! what a song file holds) into a [`Song`], resolving every name and
//! refusing what can't play, each error naming its place. A compiled phrase
//! is a one-track [`Pattern`] at the song's tempo and the phrase's step
//! rate, so a track plays it through the pattern clock and step playback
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
/// past any pattern's (which count up from 1), so a song never shares an
/// owner with a pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SongHandle {
    id: u64,
}

impl SongHandle {
    /// The first song's id: `2^32`, which no pattern's id reaches.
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

/// A song as written, its parts linked by name.
#[derive(Debug, Clone)]
pub struct SongSpec {
    pub bpm: f32,
    pub looping: bool,
    pub instruments: BTreeMap<String, InstrumentOpts>,
    pub phrases: BTreeMap<String, PhraseSpec>,
    /// Each chain's entries, in order.
    pub chains: BTreeMap<String, Vec<EntrySpec>>,
    /// Each row's cells, left to right: a chain's name or empty.
    pub rows: Vec<Vec<Option<String>>>,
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
}

/// A compiled song. Every name is resolved: a row's cells index
/// [`Song::chains`], a chain's entries [`Song::phrases`]. The phrases
/// come in name order, then a copy of a phrase for each transpose a chain
/// entry plays it at.
#[derive(Debug, Clone)]
pub struct Song {
    pub phrases: Vec<Phrase>,
    pub chains: Vec<Chain>,
    pub rows: Vec<[Option<usize>; MAX_TRACKS]>,
    /// At its first empty row a track goes back to its first row; without
    /// `looping` it falls silent there.
    pub looping: bool,
}

impl Song {
    /// The phrase `track` plays at `row`, chain entry `entry`: `None` for
    /// an empty cell, or a row or entry the song doesn't have.
    pub fn phrase_at(&self, track: usize, row: usize, entry: usize) -> Option<&Phrase> {
        let chain = (*self.rows.get(row)?.get(track)?)?;
        let phrase = *self.chains[chain].entries.get(entry)?;
        Some(&self.phrases[phrase])
    }

    /// Where `track` goes once the phrase at `row`, entry `entry` ends:
    /// the chain's next entry, else its own next row, else (at its first
    /// empty row) back to its first row if the song loops. `None` when it
    /// falls silent.
    pub fn next_entry(&self, track: usize, row: usize, entry: usize) -> Option<(usize, usize)> {
        if self.phrase_at(track, row, entry + 1).is_some() {
            return Some((row, entry + 1));
        }
        if self.phrase_at(track, row + 1, 0).is_some() {
            return Some((row + 1, 0));
        }
        (self.looping && self.phrase_at(track, 0, 0).is_some()).then_some((0, 0))
    }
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
/// where (rows, tracks and entries counted from 1, as written in Lua).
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
        chains.push(Chain { entries: resolved });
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
    Ok(Song {
        phrases,
        chains,
        rows,
        looping: spec.looping,
    })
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
    pub(crate) fn one_row(bpm: f32, looping: bool, tracks: &[(&str, f32)]) -> SongSpec {
        let mut spec = SongSpec {
            bpm,
            looping,
            instruments: BTreeMap::from([("blip".to_string(), blip())]),
            phrases: BTreeMap::new(),
            chains: BTreeMap::new(),
            rows: vec![vec![]],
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
}
