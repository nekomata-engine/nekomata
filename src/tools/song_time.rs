//! The **song overview**'s time layout (ADR 0036): which step of which
//! phrase each track plays at which beat, as the song plays from a row.
//! No drawing: the arrangement screen draws it, and follows the playhead
//! and picks places with it.
//!
//! Time is in beats, which every track shares: a phrase's steps run at
//! its own steps per beat, and a `TPO` changes how long a beat lasts, not
//! where a step falls on the beat (ADR 0028). The tempo map turns beats
//! into play time.
//!
//! Rows line up in time (ADR 0036): every track starts a row together,
//! and a row lasts as long as its longest chain's one pass. A shorter
//! chain repeats to fill the row and is cut off at its end; an empty song
//! cell is silence for the row, and an all-empty row lasts no time. A
//! `HOP` is followed (ADR 0035): it ends its phrase's span after its step
//! and starts the next span on its step, one in a chain's last entry
//! starting the chain over on that step; a `HOPFF` leaves the track
//! silent until the row ends. A `HOP` on a `CHA` step is taken to play,
//! as it does unless the dice skip it, except under a `CHA00`, which
//! never plays.
//!
//! After a row its row markers apply: a stop ends the layout, and a loop
//! back goes to its loop start once, the first time it would go to a row
//! the layout doesn't hold yet. Going back to a row it holds ends the
//! layout, which then shows each row play can reach from where it starts.

use super::song_doc::Song;
use crate::song::MAX_TRACKS;
use crate::song_player::TrackPosition;
use crate::step_command::CommandType;
use std::ops::Range;

/// One chain entry's phrase as a track plays it: where in the song it
/// is, and the beats it runs over.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Span {
    pub row: usize,
    pub chain_entry: usize,
    pub chain: String,
    pub phrase: String,
    /// The beat its first step starts on, from the song's start.
    pub start: f64,
    /// The phrase's step it starts on: 0, or where a `HOP` sent it.
    pub first: usize,
    /// How many of the phrase's steps start in it, from `first`: to its
    /// end, to a `HOP`, or to its row's end.
    pub steps: usize,
    pub steps_per_beat: f64,
    /// The beat it ends on: after its last step, or at its row's end where
    /// that cuts it off.
    until: f64,
}

impl Span {
    /// How many beats it runs.
    pub(crate) fn beats(&self) -> f64 {
        self.until - self.start
    }

    pub(crate) fn end(&self) -> f64 {
        self.until
    }

    /// The phrase's steps it plays.
    pub(crate) fn played(&self) -> Range<usize> {
        self.first..self.first + self.steps
    }

    /// The beat the phrase's step `step` starts on, for a step it plays.
    pub(crate) fn step_start(&self, step: usize) -> f64 {
        self.start + (step as f64 - self.first as f64) / self.steps_per_beat
    }

    /// Cut off at beat `end`, if it runs past it.
    fn cut(mut self, end: f64) -> Self {
        if self.until > end + EPSILON {
            self.until = end;
            let started = ((end - self.start) * self.steps_per_beat - EPSILON).ceil();
            self.steps = (started.max(1.0) as usize).min(self.steps);
        }
        self
    }
}

/// One row as the layout plays it, from beat `start` to `end`: the same
/// for every track. An all-empty row starts and ends on the same beat.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowTime {
    pub row: usize,
    pub start: f64,
    pub end: f64,
}

/// A song laid out in time.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimeLayout {
    /// Each track's spans, in time order.
    pub tracks: [Vec<Span>; MAX_TRACKS],
    /// The rows in the order they play, each where it starts and ends.
    pub rows: Vec<RowTime>,
    /// Each loop the layout plays to its loop back, in beats: from its
    /// loop start's row (or the layout's start, played from inside it) to
    /// the end of its loop back's row.
    pub loops: Vec<Range<f64>>,
    /// How many beats the layout runs.
    pub beats: f64,
    /// Each tempo the song plays, from the beat it starts on: the song's
    /// bpm from beat 0, then each `TPO`'s.
    tempo: Vec<(f64, f32)>,
}

/// The song's tempos as `tracks` play them: its bpm from beat 0, then
/// each `TPO` from its step's start, the rightmost track's winning where
/// steps start together (ADR 0028).
fn tempo_map(song: &Song, tracks: &[Vec<Span>; MAX_TRACKS]) -> Vec<(f64, f32)> {
    // (beat, track, bpm)
    let mut changes: Vec<(f64, usize, f32)> = Vec::new();
    for (track, spans) in tracks.iter().enumerate() {
        for span in spans {
            let Some(phrase) = song.phrase(&span.phrase) else {
                continue;
            };
            for (i, step) in phrase
                .steps
                .iter()
                .enumerate()
                .take(span.played().end)
                .skip(span.first)
            {
                if let Some(cmd) = step.step.cmds().get(CommandType::Tpo)
                    && cmd.value > 0
                {
                    changes.push((span.step_start(i), track, f32::from(cmd.value)));
                }
            }
        }
    }
    changes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut tempo = vec![(0.0, song.bpm)];
    for (beat, _, bpm) in changes {
        match tempo.last_mut() {
            // Steps that start together: the rightmost track sorts last.
            Some(last) if (last.0 - beat).abs() < EPSILON => last.1 = bpm,
            _ => tempo.push((beat, bpm)),
        }
    }
    tempo
}

impl TimeLayout {
    /// `song` as it plays from row `from` (as `song_registry::play_row`
    /// plays it): row by row, following each row's markers, until a stop,
    /// the last row, or a loop back to a row already laid out.
    pub(crate) fn new(song: &Song, from: usize) -> Self {
        let mut tracks: [Vec<Span>; MAX_TRACKS] = Default::default();
        let mut rows: Vec<RowTime> = Vec::new();
        let mut loops = Vec::new();
        let mut laid = vec![false; song.rows.len()];
        let mut next = (from < song.rows.len()).then_some(from);
        let mut at = 0.0;
        while let Some(row) = next {
            let end = at + row_beats(song, row);
            for (track, spans) in tracks.iter_mut().enumerate() {
                spans.extend(fill(song, track, row, at, end));
            }
            rows.push(RowTime {
                row,
                start: at,
                end,
            });
            laid[row] = true;
            at = end;
            let markers = song.markers_at(row);
            next = if markers.stop {
                None
            } else if markers.loop_back {
                let start = loop_start_for(song, row);
                let begin = rows
                    .iter()
                    .rev()
                    .find(|r| r.row == start)
                    .map_or(0.0, |r| r.start);
                loops.push(begin..at);
                (!laid[start]).then_some(start)
            } else {
                Some(row + 1).filter(|r| *r < song.rows.len())
            };
        }
        let tempo = tempo_map(song, &tracks);
        Self {
            tracks,
            rows,
            loops,
            beats: at,
            tempo,
        }
    }

    /// Whether the layout plays row `row`.
    pub(crate) fn holds_row(&self, row: usize) -> bool {
        self.rows.iter().any(|r| r.row == row)
    }

    /// Where the playhead is while the song is on row `row`: at the start
    /// of the steps the playing tracks are on (`positions`, by track), or
    /// at the row's start when none plays. `None` for a row the layout
    /// doesn't play. A row the layout plays more than once, and a step a
    /// row holds more than once (a chain that repeats), are taken at or
    /// after `previous`, the playhead before, else from the first; a
    /// step is told apart by the track whose step comes round least.
    pub(crate) fn playhead(
        &self,
        row: Option<usize>,
        positions: &[Option<TrackPosition>],
        previous: Option<f64>,
    ) -> Option<f64> {
        let row = row?;
        let after = previous.unwrap_or(0.0) - EPSILON;
        let mut times = self.rows.iter().filter(|r| r.row == row && r.end > r.start);
        let first = times.clone().next()?;
        // The time that holds `previous` (a step's start, so before the
        // row's end), or a later one.
        let time = times
            .find(|r| previous.is_none_or(|p| r.end > p + EPSILON))
            .unwrap_or(first);
        let beats = positions
            .iter()
            .enumerate()
            .filter_map(|(track, p)| {
                let p = (*p).filter(|p| p.row == row)?;
                let beats: Vec<f64> = self
                    .tracks
                    .get(track)?
                    .iter()
                    .filter(|s| {
                        s.start >= time.start - EPSILON
                            && s.start < time.end - EPSILON
                            && s.chain_entry == p.entry
                            && s.played().contains(&p.step)
                    })
                    .map(|s| s.step_start(p.step))
                    .collect();
                (!beats.is_empty()).then_some(beats)
            })
            .min_by_key(Vec::len);
        let Some(beats) = beats else {
            return Some(time.start);
        };
        beats
            .iter()
            .copied()
            .find(|b| *b >= after)
            .or(beats.first().copied())
    }

    /// The song's tempo at `beat`, in bpm.
    pub(crate) fn bpm_at(&self, beat: f64) -> f32 {
        let i = self.tempo.partition_point(|(at, _)| *at <= beat + EPSILON);
        self.tempo[i.saturating_sub(1)].1
    }

    /// How many seconds into the song `beat` is, at each tempo the song
    /// plays on the way.
    pub(crate) fn seconds_at(&self, beat: f64) -> f64 {
        let mut seconds = 0.0;
        for (i, &(at, bpm)) in self.tempo.iter().enumerate() {
            if at >= beat {
                break;
            }
            let until = self
                .tempo
                .get(i + 1)
                .map_or(beat, |(next, _)| next.min(beat));
            seconds += (until - at) * 60.0 / f64::from(bpm);
        }
        seconds
    }

    /// What `track` plays at `beat`: `None` before the song starts, and
    /// where the track is silent.
    pub(crate) fn at(&self, track: usize, beat: f64) -> Option<Place<'_>> {
        let spans = self.tracks.get(track)?;
        // The last span starting at or before the beat.
        let i = spans.partition_point(|s| s.start <= beat + EPSILON);
        let span = spans.get(i.checked_sub(1)?)?;
        if beat >= span.end() - EPSILON {
            return None;
        }
        let step = ((beat - span.start) * span.steps_per_beat + EPSILON)
            .floor()
            .max(0.0);
        Some(Place {
            row: span.row,
            entry: span.chain_entry,
            chain: &span.chain,
            phrase: &span.phrase,
            step: span.first + (step as usize).min(span.steps - 1),
        })
    }
}

/// How far apart two beats can be and still be the same: sums of steps at
/// rates like 3 a beat are never exact.
const EPSILON: f64 = 1e-9;

/// The first beat a view `visible` beats wide shows, of a layout `total`
/// beats long, so that beat `focus` is on it: unchanged while it is, else
/// a page turned to start a tenth of the view before it. Held within the
/// layout.
pub(crate) fn scrolled(first: f64, focus: f64, visible: f64, total: f64) -> f64 {
    let first = if focus < first || focus >= first + visible {
        focus - visible / 10.0
    } else {
        first
    };
    first.min(total - visible).max(0.0)
}

/// A step of a phrase, where a track plays it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Place<'a> {
    pub row: usize,
    pub entry: usize,
    pub chain: &'a str,
    pub phrase: &'a str,
    pub step: usize,
}

/// The `HOP` value that stops a track (ADR 0035).
const HOP_STOP: u8 = 0xFF;

/// Where a track goes after one pass through its chain.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Then {
    /// The chain starts over, its first phrase from this step: 0, or
    /// where a `HOP` in its last entry sent it.
    Again { step: usize },
    /// A `HOPFF` stopped it until the row ends.
    Stopped,
}

/// One pass through a chain: its spans, and where the track goes after.
#[derive(Debug, Clone)]
struct Pass {
    spans: Vec<Span>,
    then: Then,
}

/// The first `HOP` the phrase's steps from `first` on play, and its step:
/// one under a `CHA00` never plays.
fn first_hop(phrase: &super::song_doc::Phrase, first: usize) -> Option<(usize, u8)> {
    phrase
        .steps
        .iter()
        .enumerate()
        .skip(first)
        .find_map(|(i, step)| {
            let cmds = step.step.cmds();
            let skipped = cmds.get(CommandType::Cha).is_some_and(|c| c.value == 0);
            let hop = cmds.get(CommandType::Hop).filter(|_| !skipped)?;
            Some((i, hop.value))
        })
}

/// One pass through the chain song cell (`row`, `track`) plays, from beat
/// `start`, its first phrase from step `step` (0 where it is shorter).
/// `None` for an empty song cell, and for one whose chain plays no time:
/// a name the song lacks, an empty chain or phrase, or a step rate that
/// isn't positive (a read-only song may hold any of them).
fn chain_pass(song: &Song, track: usize, row: usize, mut step: usize, start: f64) -> Option<Pass> {
    let name = song.song_cell(row, track)?;
    let chain = song.chain(name)?;
    let mut spans = Vec::with_capacity(chain.entries.len());
    let mut at = start;
    for (entry, e) in chain.entries.iter().enumerate() {
        let phrase = song.phrase(&e.phrase)?;
        let steps_per_beat = f64::from(phrase.steps_per_beat);
        if phrase.steps.is_empty() || !steps_per_beat.is_finite() || steps_per_beat <= 0.0 {
            return None;
        }
        let first = if step < phrase.steps.len() { step } else { 0 };
        let hop = first_hop(phrase, first);
        let last = hop.map_or(phrase.steps.len() - 1, |(i, _)| i);
        let steps = last + 1 - first;
        let span = Span {
            row,
            chain_entry: entry,
            chain: name.to_string(),
            phrase: phrase.name.clone(),
            start: at,
            first,
            steps,
            steps_per_beat,
            until: at + steps as f64 / steps_per_beat,
        };
        at = span.end();
        spans.push(span);
        match hop {
            Some((_, HOP_STOP)) => {
                return Some(Pass {
                    spans,
                    then: Then::Stopped,
                });
            }
            Some((_, to)) => step = usize::from(to),
            None => step = 0,
        }
    }
    (!spans.is_empty()).then_some(Pass {
        spans,
        then: Then::Again { step },
    })
}

/// How many beats row `row` lasts: its longest chain's one pass from step
/// 0, following its `HOP`s and ending at a `HOPFF`.
fn row_beats(song: &Song, row: usize) -> f64 {
    (0..MAX_TRACKS)
        .filter_map(|t| chain_pass(song, t, row, 0, 0.0))
        .filter_map(|pass| pass.spans.last().map(Span::end))
        .fold(0.0, f64::max)
}

/// Track `track`'s spans on row `row`, from beat `start` to `end`: its
/// chain over and over, the last pass cut off at `end`, or until a
/// `HOPFF`.
fn fill(song: &Song, track: usize, row: usize, start: f64, end: f64) -> Vec<Span> {
    let mut spans = Vec::new();
    let (mut at, mut step) = (start, 0);
    while at < end - EPSILON {
        let Some(pass) = chain_pass(song, track, row, step, at) else {
            break;
        };
        at = pass.spans.last().map_or(end, Span::end);
        spans.extend(
            pass.spans
                .into_iter()
                .take_while(|s| s.start < end - EPSILON)
                .map(|s| s.cut(end)),
        );
        match pass.then {
            Then::Again { step: next } => step = next,
            Then::Stopped => break,
        }
    }
    spans
}

/// The row a loop back on row `row` goes to: the nearest loop start at or
/// above it, else row 0.
fn loop_start_for(song: &Song, row: usize) -> usize {
    (0..=row)
        .rev()
        .find(|r| song.markers_at(*r).loop_start)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(text: &str) -> Song {
        super::super::song_doc::read(text).unwrap()
    }

    /// Each track's spans as (chain, phrase, start beat, beats).
    fn spans(layout: &TimeLayout, track: usize) -> Vec<(String, String, f64, f64)> {
        layout.tracks[track]
            .iter()
            .map(|s| (s.chain.clone(), s.phrase.clone(), s.start, s.beats()))
            .collect()
    }

    fn span(chain: &str, phrase: &str, start: f64, beats: f64) -> (String, String, f64, f64) {
        (chain.into(), phrase.into(), start, beats)
    }

    /// The rows as (row, start beat, end beat).
    fn rows(layout: &TimeLayout) -> Vec<(usize, f64, f64)> {
        layout
            .rows
            .iter()
            .map(|r| (r.row, r.start, r.end))
            .collect()
    }

    /// Track 1: chain `ab` (`a`, 8 steps at 4 a beat, then `b`, 3 at 3 a
    /// beat) on two rows. Track 2: chain `c` (`c`, 6 steps at 2 a beat)
    /// on row 1 only.
    const TWO_RATES: &str = "\
return {
  bpm = 120,
  instruments = { bass = require(\"instruments.bass\") },
  phrases = {
    a = { steps_per_beat = 4, instrument = \"bass\", steps = { \"C4\", \"-\", \"-\", \"-\", \"-\", \"-\", \"-\", \"-\" } },
    b = { steps_per_beat = 3, instrument = \"bass\", steps = { \"C4\", \"-\", \"-\" } },
    c = { steps_per_beat = 2, instrument = \"bass\", steps = { \"C4\", \"-\", \"-\", \"-\", \"-\", \"-\" } },
  },
  chains = { ab = { \"a\", \"b\" }, c = { \"c\" } },
  rows = { { \"ab\", \"c\" }, { \"ab\" } },
}
";

    #[test]
    fn each_phrase_runs_its_steps_at_its_own_steps_per_beat() {
        let layout = TimeLayout::new(&song(TWO_RATES), 0);
        assert_eq!(
            spans(&layout, 0),
            [
                span("ab", "a", 0.0, 2.0),
                span("ab", "b", 2.0, 1.0),
                span("ab", "a", 3.0, 2.0),
                span("ab", "b", 5.0, 1.0),
            ]
        );
        assert_eq!(spans(&layout, 1), [span("c", "c", 0.0, 3.0)]);
        assert!(layout.tracks[2..].iter().all(Vec::is_empty));
        let entries: Vec<_> = layout.tracks[0]
            .iter()
            .map(|s| (s.row, s.chain_entry))
            .collect();
        assert_eq!(entries, [(0, 0), (0, 1), (1, 0), (1, 1)]);
        assert_eq!(rows(&layout), [(0, 0.0, 3.0), (1, 3.0, 6.0)]);
        assert_eq!(layout.beats, 6.0);
        // Steps that start together, whatever their rates.
        let (a, b, c) = (
            &layout.tracks[0][0],
            &layout.tracks[0][1],
            &layout.tracks[1][0],
        );
        assert_eq!(a.step_start(4), c.step_start(2));
        assert_eq!(b.step_start(0), c.step_start(4));
        assert_eq!(b.step_start(1), 2.0 + 1.0 / 3.0);
    }

    /// Row 0: `long` (8 steps at 2 a beat: 4 beats) on track 1, `tri` (3
    /// steps at 2 a beat: 1.5 beats) on track 2. Row 1 is empty. Row 2:
    /// `tri` on track 1, `long` on track 3.
    const UNEQUAL: &str = "\
return {
  bpm = 120,
  instruments = { bass = require(\"instruments.bass\") },
  phrases = {
    long = { steps_per_beat = 2, instrument = \"bass\", steps = { \"C4\", \"-\", \"-\", \"-\", \"-\", \"-\", \"-\", \"-\" } },
    tri = { steps_per_beat = 2, instrument = \"bass\", steps = { \"C4\", \"-\", \"-\" } },
  },
  chains = { long = { \"long\" }, tri = { \"tri\" } },
  rows = { { \"long\", \"tri\" }, { false, false }, { \"tri\", false, \"long\" } },
}
";

    #[test]
    fn a_row_lasts_its_longest_chain_and_a_shorter_one_repeats_cut_off_at_its_end() {
        let layout = TimeLayout::new(&song(UNEQUAL), 0);
        assert_eq!(spans(&layout, 0)[0], span("long", "long", 0.0, 4.0));
        assert_eq!(
            spans(&layout, 1),
            [
                span("tri", "tri", 0.0, 1.5),
                span("tri", "tri", 1.5, 1.5),
                span("tri", "tri", 3.0, 1.0),
            ]
        );
        assert_eq!(layout.tracks[1][2].steps, 2, "the cut repeat's two steps");
        assert_eq!(rows(&layout)[0], (0, 0.0, 4.0));
        assert_eq!(plays(&layout, 1, 3.9), Some((0, 0, "tri".into(), 1)));
        assert_eq!(plays(&layout, 1, 4.0), None, "cut off at the row's end");
    }

    #[test]
    fn an_empty_song_cell_is_blank_for_its_row_and_an_all_empty_row_takes_no_time() {
        let layout = TimeLayout::new(&song(UNEQUAL), 0);
        assert_eq!(rows(&layout), [(0, 0.0, 4.0), (1, 4.0, 4.0), (2, 4.0, 8.0)]);
        assert_eq!(layout.beats, 8.0);
        // Row 2: track 1 repeats `tri`, track 2 is blank, track 3 `long`.
        let row_two = |t: usize| -> Vec<_> {
            spans(&layout, t)
                .into_iter()
                .filter(|s| s.2 >= 4.0)
                .collect()
        };
        assert_eq!(
            row_two(0),
            [
                span("tri", "tri", 4.0, 1.5),
                span("tri", "tri", 5.5, 1.5),
                span("tri", "tri", 7.0, 1.0),
            ]
        );
        assert!(row_two(1).is_empty(), "track 2 is silent on row 2");
        assert_eq!(plays(&layout, 1, 5.0), None);
        assert_eq!(spans(&layout, 2), [span("long", "long", 4.0, 4.0)]);
        assert_eq!(plays(&layout, 2, 3.0), None, "blank on row 0");
    }

    /// What `track` plays at `beat`, as (row, chain entry, phrase, step).
    fn plays(
        layout: &TimeLayout,
        track: usize,
        beat: f64,
    ) -> Option<(usize, usize, String, usize)> {
        layout
            .at(track, beat)
            .map(|p| (p.row, p.entry, p.phrase.to_string(), p.step))
    }

    #[test]
    fn the_step_a_track_plays_at_a_beat() {
        let layout = TimeLayout::new(&song(TWO_RATES), 0);
        assert_eq!(plays(&layout, 0, 0.0), Some((0, 0, "a".into(), 0)));
        assert_eq!(plays(&layout, 0, 1.9), Some((0, 0, "a".into(), 7)));
        assert_eq!(plays(&layout, 0, 2.5), Some((0, 1, "b".into(), 1)));
        // A third of a beat, summed in floating point, is still step 1.
        assert_eq!(
            plays(&layout, 0, 2.0 + 1.0 / 3.0),
            Some((0, 1, "b".into(), 1))
        );
        assert_eq!(plays(&layout, 0, 5.99), Some((1, 1, "b".into(), 2)));
        assert_eq!(plays(&layout, 1, 2.9), Some((0, 0, "c".into(), 5)));
        assert_eq!(
            plays(&layout, 1, 3.0),
            None,
            "track 2 has no chain on row 1"
        );
        assert_eq!(plays(&layout, 2, 0.0), None, "track 3 is empty");
        assert_eq!(plays(&layout, 0, -1.0), None);
    }

    /// At 120 bpm: track 1 plays `p` (8 steps at 2 a beat, `TPO` 60 bpm
    /// at beats 1 and 2.5), track 2 `q` (1 step a beat, `TPO` 240 bpm on
    /// its second step, so at beats 1 and 3 as it repeats).
    const TEMPOS: &str = "\
return {
  bpm = 120,
  instruments = { bass = require(\"instruments.bass\") },
  phrases = {
    p = { steps_per_beat = 2, instrument = \"bass\", steps = {
      \"C4\", \"-\", { note = \"-\", cmd = \"TPO3C\" }, \"-\", \"-\", { note = \"-\", cmd = \"TPO3C\" }, \"-\", \"-\",
    } },
    q = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\", { note = \"-\", cmd = \"TPOF0\" } } },
  },
  chains = { p = { \"p\" }, q = { \"q\" } },
  rows = { { \"p\", \"q\", loop_back = true } },
}
";

    #[test]
    fn a_tpo_sets_the_song_tempo_from_its_step_and_the_rightmost_track_wins_a_tie() {
        let layout = TimeLayout::new(&song(TEMPOS), 0);
        assert_eq!(layout.bpm_at(0.5), 120.0);
        assert_eq!(layout.bpm_at(1.0), 240.0, "track 2 wins the tie on beat 1");
        assert_eq!(layout.bpm_at(2.5), 60.0);
        assert_eq!(layout.bpm_at(3.5), 240.0, "track 2's repeat");
        assert_eq!(layout.seconds_at(0.0), 0.0);
        assert_eq!(layout.seconds_at(1.0), 0.5);
        assert_eq!(layout.seconds_at(2.0), 0.75);
        assert_eq!(layout.seconds_at(4.0), 1.625);
    }

    fn at(row: usize, entry: usize, step: usize) -> Option<TrackPosition> {
        Some(TrackPosition { row, entry, step })
    }

    #[test]
    fn the_playhead_is_the_beat_the_tracks_positions_start_on_in_the_songs_row() {
        let layout = TimeLayout::new(&song(UNEQUAL), 0);
        let mut positions = [None; MAX_TRACKS];
        positions[0] = at(0, 0, 4);
        positions[1] = at(0, 0, 1);
        assert_eq!(layout.playhead(Some(0), &positions, None), Some(2.0));
        assert_eq!(layout.playhead(None, &positions, None), None, "ended");
        // Track 2 alone repeats in its row: taken on from where it was.
        let mut alone = [None; MAX_TRACKS];
        alone[1] = at(0, 0, 1);
        assert_eq!(layout.playhead(Some(0), &alone, None), Some(0.5));
        assert_eq!(layout.playhead(Some(0), &alone, Some(1.6)), Some(2.0));
        // No track plays: the row's start.
        assert_eq!(
            layout.playhead(Some(2), &[None; MAX_TRACKS], None),
            Some(4.0)
        );
    }

    /// Track 1: chain `ab` of `a` (a `HOP02` on its step 1) then `b`, 4
    /// steps a beat each. Track 2: chain `hops`, phrase `h` (6 steps, a
    /// `HOP01` on its step 2), and track 3 chain `stop`, phrase `s` (a
    /// `HOPFF` on its step 1). Track 4: `long`, 10 steps. Row 2 is `ab`
    /// and `stop` alone.
    const HOPS: &str = "\
return {
  bpm = 120,
  instruments = { bass = require(\"instruments.bass\") },
  phrases = {
    a = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\", { note = \"-\", cmd = \"HOP02\" }, \"-\", \"-\" } },
    b = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\", \"-\", \"C4\", \"-\" } },
    h = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\", \"-\", { note = \"-\", cmd = \"HOP01\" }, \"-\", \"-\", \"-\" } },
    s = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\", { note = \"-\", cmd = \"HOPFF\" }, \"-\" } },
    long = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\", \"-\", \"-\", \"-\", \"-\", \"-\", \"-\", \"-\", \"-\", \"-\" } },
  },
  chains = { ab = { \"a\", \"b\" }, hops = { \"h\" }, stop = { \"s\" }, long = { \"long\" } },
  rows = { { \"ab\", \"hops\", \"stop\", \"long\" }, { \"ab\", false, \"stop\" } },
}
";

    /// Each of `track`'s spans as (phrase, start beat, first step, steps).
    fn played(layout: &TimeLayout, track: usize) -> Vec<(String, f64, usize, usize)> {
        layout.tracks[track]
            .iter()
            .map(|s| (s.phrase.clone(), s.start, s.first, s.steps))
            .collect()
    }

    fn of(phrase: &str, start: f64, first: usize, steps: usize) -> (String, f64, usize, usize) {
        (phrase.into(), start, first, steps)
    }

    #[test]
    fn a_hop_ends_its_phrase_and_starts_the_next_on_its_step_as_the_chain_repeats() {
        let layout = TimeLayout::new(&song(HOPS), 0);
        assert_eq!(
            played(&layout, 0)[..4],
            [
                of("a", 0.0, 0, 2),
                of("b", 2.0, 2, 2),
                of("a", 4.0, 0, 2),
                of("b", 6.0, 2, 2),
            ]
        );
        assert_eq!(plays(&layout, 0, 1.5), Some((0, 0, "a".into(), 1)));
        assert_eq!(plays(&layout, 0, 2.5), Some((0, 1, "b".into(), 2)));
        assert_eq!(plays(&layout, 0, 3.5), Some((0, 1, "b".into(), 3)));
        let mut positions = [None; MAX_TRACKS];
        positions[3] = at(0, 0, 3);
        positions[0] = at(0, 1, 3);
        assert_eq!(layout.playhead(Some(0), &positions, None), Some(3.0));
    }

    #[test]
    fn a_hop_in_a_chains_last_entry_restarts_it_on_that_step_until_the_row_ends() {
        let layout = TimeLayout::new(&song(HOPS), 0);
        assert_eq!(
            played(&layout, 1),
            [
                of("h", 0.0, 0, 3),
                of("h", 3.0, 1, 2),
                of("h", 5.0, 1, 2),
                of("h", 7.0, 1, 2),
                of("h", 9.0, 1, 1),
            ],
            "the last pass is cut off at the row's end"
        );
    }

    #[test]
    fn hopff_leaves_its_track_blank_until_the_row_ends() {
        let layout = TimeLayout::new(&song(HOPS), 0);
        assert_eq!(
            played(&layout, 2),
            [of("s", 0.0, 0, 2), of("s", 10.0, 0, 2)],
            "it plays once on each row"
        );
        assert_eq!(plays(&layout, 2, 5.0), None);
    }

    #[test]
    fn a_rows_length_counts_hops() {
        // Row 1: `ab`'s one pass is 4 beats (its `HOP02` skips two of
        // `b`'s steps), longer than `stop`'s 2.
        let layout = TimeLayout::new(&song(HOPS), 0);
        assert_eq!(rows(&layout), [(0, 0.0, 10.0), (1, 10.0, 14.0)]);
    }

    #[test]
    fn a_hop_under_cha00_never_plays() {
        let text = HOPS.replace(
            r#"{ note = "-", cmd = "HOP02" }"#,
            r#"{ note = "D4", cmd = "CHA00", cmd2 = "HOP02" }"#,
        );
        assert_ne!(text, HOPS);
        let layout = TimeLayout::new(&song(&text), 0);
        assert_eq!(
            played(&layout, 0)[..2],
            [of("a", 0.0, 0, 4), of("b", 4.0, 0, 4)]
        );
    }

    /// Rows 0 to 3 each play a one-beat chain on track 1: row 1 has a loop
    /// start, row 2 a loop back.
    const LOOPS: &str = "\
return {
  bpm = 120,
  instruments = { bass = require(\"instruments.bass\") },
  phrases = { n = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\" } } },
  chains = { a = { \"n\" }, b = { \"n\" }, c = { \"n\" }, d = { \"n\" } },
  rows = { { \"a\" }, { \"b\", loop_start = true }, { \"c\", loop_back = true }, { \"d\" } },
}
";

    #[test]
    fn a_loop_back_is_followed_once_and_its_loop_bracketed() {
        // From the top: the loop plays once, and row 3 is never reached.
        let layout = TimeLayout::new(&song(LOOPS), 0);
        assert_eq!(rows(&layout), [(0, 0.0, 1.0), (1, 1.0, 2.0), (2, 2.0, 3.0)]);
        assert_eq!(layout.loops, [1.0..3.0]);
        assert_eq!(layout.beats, 3.0);
        assert!(!layout.holds_row(3));
        // From inside the loop: to its end, then once round from its start.
        let layout = TimeLayout::new(&song(LOOPS), 2);
        assert_eq!(rows(&layout), [(2, 0.0, 1.0), (1, 1.0, 2.0), (2, 2.0, 3.0)]);
        assert_eq!(layout.loops, [0.0..1.0, 1.0..3.0]);
        // Past the loop: to the last row.
        let layout = TimeLayout::new(&song(LOOPS), 3);
        assert_eq!(rows(&layout), [(3, 0.0, 1.0)]);
        assert!(layout.loops.is_empty());
    }

    #[test]
    fn a_stop_ends_the_layout_after_its_row() {
        let text = LOOPS.replace("loop_start = true", "stop = true");
        let layout = TimeLayout::new(&song(&text), 0);
        assert_eq!(rows(&layout), [(0, 0.0, 1.0), (1, 1.0, 2.0)]);
        assert!(layout.loops.is_empty());
    }

    #[test]
    fn the_playhead_follows_a_loop_back_to_its_loop_start() {
        let layout = TimeLayout::new(&song(LOOPS), 2);
        let on = |row| {
            let mut positions = [None; MAX_TRACKS];
            positions[0] = at(row, 0, 0);
            positions
        };
        assert_eq!(layout.playhead(Some(2), &on(2), None), Some(0.0));
        assert_eq!(layout.playhead(Some(1), &on(1), Some(0.0)), Some(1.0));
        assert_eq!(layout.playhead(Some(2), &on(2), Some(1.0)), Some(2.0));
        assert_eq!(
            layout.playhead(Some(1), &on(1), Some(2.0)),
            Some(1.0),
            "back to the loop start"
        );
        assert_eq!(
            layout.playhead(Some(0), &on(0), Some(1.0)),
            None,
            "not laid out"
        );
    }

    #[test]
    fn a_view_of_part_of_the_song_turns_a_page_to_keep_the_playhead_on_it() {
        // 100 beats, 40 shown.
        assert_eq!(scrolled(0.0, 10.0, 40.0, 100.0), 0.0, "on it");
        assert_eq!(
            scrolled(0.0, 45.0, 40.0, 100.0),
            41.0,
            "a page on, a little before"
        );
        assert_eq!(scrolled(80.0, 2.0, 40.0, 100.0), 0.0, "back to the start");
        assert_eq!(
            scrolled(41.0, 99.0, 40.0, 100.0),
            60.0,
            "never past the end"
        );
        assert_eq!(scrolled(30.0, 5.0, 200.0, 100.0), 0.0, "all of it fits");
    }
}
