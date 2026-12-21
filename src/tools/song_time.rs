//! The **song overview**'s time layout (ADR 0028): which step of which
//! phrase each track plays at which beat, as the song plays from a row.
//! No drawing: the arrangement screen draws it, and follows the playhead
//! and picks places with it.
//!
//! Time is in beats, which every track shares: a phrase's steps run at
//! its own steps per beat, and a `TPO` changes how long a beat lasts, not
//! where a step falls on the beat (ADR 0028). The tempo map turns beats
//! into play time. A `HOP` is followed (ADR 0035): it ends its phrase's
//! span after its step and starts the next span on its step, and a
//! `HOPFF` ends the track. A `HOP` on a `CHA` step is taken to play, as
//! it does unless the dice skip it, except under a `CHA00`, which never
//! plays.

use super::song_doc::Song;
use crate::song::MAX_TRACKS;
use crate::song_player::TrackPosition;
use crate::step_command::CommandType;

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
    /// How many of the phrase's steps it plays, from `first`: to its end,
    /// or to a `HOP`.
    pub steps: usize,
    pub steps_per_beat: f64,
}

impl Span {
    /// How many beats it runs.
    pub(crate) fn beats(&self) -> f64 {
        self.steps as f64 / self.steps_per_beat
    }

    pub(crate) fn end(&self) -> f64 {
        self.start + self.beats()
    }

    /// The phrase's steps it plays.
    pub(crate) fn played(&self) -> std::ops::Range<usize> {
        self.first..self.first + self.steps
    }

    /// The beat the phrase's step `step` starts on, for a step it plays.
    pub(crate) fn step_start(&self, step: usize) -> f64 {
        self.start + (step as f64 - self.first as f64) / self.steps_per_beat
    }
}

/// A song laid out in time.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimeLayout {
    /// Each track's spans, in time order.
    pub tracks: [Vec<Span>; MAX_TRACKS],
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
    /// `song` as it plays from row `from`: each track with a chain there
    /// starts on it, the others stay silent (as `song_registry::play_from`
    /// plays it).
    ///
    /// It runs until the last track's first walk down its column ends (with
    /// `loop`, from a row past the first, until its walk from the first row
    /// after that ends too). With `loop`, a track that ends sooner starts
    /// over from its first row, as many times as fit.
    pub(crate) fn new(song: &Song, from: usize) -> Self {
        // Until the overview lays out rows in time (#425), a loop back
        // anywhere reads as the old `loop`.
        let looping = song.markers.iter().any(|m| m.loop_back);
        let first: [Walk; MAX_TRACKS] = std::array::from_fn(|t| walk(song, t, from, 0, 0.0));
        // A lap goes on from the step the last `HOP` before it sent the
        // track to; a track that played nothing has no laps.
        let lap_from = |t: usize, then: Then, at: f64| match then {
            Then::EmptyRow { step } if looping && !first[t].spans.is_empty() => {
                Some(walk(song, t, 0, step, at))
            }
            _ => None,
        };
        let laps: [Option<Walk>; MAX_TRACKS] =
            std::array::from_fn(|t| lap_from(t, first[t].then, 0.0));
        let end = |spans: &[Span]| spans.last().map_or(0.0, Span::end);
        let beats = (0..MAX_TRACKS)
            .map(|t| {
                let lap = laps[t].as_ref().map_or(0.0, |l| end(&l.spans));
                end(&first[t].spans) + if from > 0 { lap } else { 0.0 }
            })
            .fold(0.0, f64::max);
        let tracks = std::array::from_fn(|t| {
            let mut spans = first[t].spans.clone();
            let mut then = first[t].then;
            let mut offset = end(&spans);
            // Each lap is walked afresh, as a `HOP` may start it on
            // another step than the one before.
            while offset < beats {
                let Some(lap) =
                    lap_from(t, then, offset).filter(|lap| end(&lap.spans) > offset + EPSILON)
                else {
                    break;
                };
                offset = end(&lap.spans);
                then = lap.then;
                spans.extend(lap.spans);
            }
            spans
        });
        let tempo = tempo_map(song, &tracks);
        Self {
            tracks,
            beats,
            tempo,
        }
    }

    /// Where the playhead is, at the start of the steps the playing tracks
    /// are on (`positions`, by track), or `None` when none plays. A step
    /// the layout holds more than once (a track that started over) is told
    /// apart by the track whose step comes round least, then taken at or
    /// after `previous`, the playhead before; past the layout's end it
    /// starts over from the first.
    pub(crate) fn playhead(
        &self,
        positions: &[Option<TrackPosition>],
        previous: Option<f64>,
    ) -> Option<f64> {
        let beats = positions
            .iter()
            .enumerate()
            .filter_map(|(track, p)| {
                let p = (*p)?;
                let beats: Vec<f64> = self
                    .tracks
                    .get(track)?
                    .iter()
                    .filter(|s| {
                        s.row == p.row && s.chain_entry == p.entry && s.played().contains(&p.step)
                    })
                    .map(|s| s.step_start(p.step))
                    .collect();
                (!beats.is_empty()).then_some(beats)
            })
            .min_by_key(Vec::len)?;
        let after = previous.unwrap_or(0.0) - EPSILON;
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

/// Where a track goes after a span or a walk.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Then {
    /// To its next phrase (or, after a walk, past its empty row), from
    /// this step: 0, or where a `HOP` sent it.
    EmptyRow { step: usize },
    /// A `HOPFF` stopped it.
    Stopped,
}

/// A track's spans down its column, and where it goes after them.
#[derive(Debug, Clone)]
struct Walk {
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

/// The spans of the chain song cell (`row`, `track`) plays, from beat
/// `start`, its first phrase from step `step` (0 where it is shorter),
/// and where the track goes after them. `None` for an empty song cell,
/// and for one whose chain plays no time: a name the song lacks, an empty
/// chain or phrase, or a step rate that isn't positive (a read-only song
/// may hold any of them).
fn chain_spans(song: &Song, track: usize, row: usize, mut step: usize, start: f64) -> Option<Walk> {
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
        let span = Span {
            row,
            chain_entry: entry,
            chain: name.to_string(),
            phrase: phrase.name.clone(),
            start: at,
            first,
            steps: last + 1 - first,
            steps_per_beat,
        };
        at = span.end();
        spans.push(span);
        match hop {
            Some((_, HOP_STOP)) => {
                return Some(Walk {
                    spans,
                    then: Then::Stopped,
                });
            }
            Some((_, to)) => step = usize::from(to),
            None => step = 0,
        }
    }
    (!spans.is_empty()).then_some(Walk {
        spans,
        then: Then::EmptyRow { step },
    })
}

/// Track `track`'s spans from row `from` down its own column to its first
/// empty row or a `HOPFF`, from beat `start`, its first phrase from step
/// `step`.
fn walk(song: &Song, track: usize, from: usize, step: usize, start: f64) -> Walk {
    let mut walked = Walk {
        spans: Vec::new(),
        then: Then::EmptyRow { step },
    };
    let mut row = from;
    while let Then::EmptyRow { step } = walked.then {
        let start = walked.spans.last().map_or(start, Span::end);
        let Some(chain) = chain_spans(song, track, row, step, start) else {
            break;
        };
        walked.spans.extend(chain.spans);
        walked.then = chain.then;
        row += 1;
    }
    walked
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

    /// Track 1: chain `ab` (`a`, 8 steps at 4 a beat, then `b`, 3 at 3 a
    /// beat) on two rows. Track 2: chain `c` (`c`, 6 steps at 2 a beat)
    /// on row 1 only.
    const TWO_RATES: &str = "\
return {
  bpm = 120,
  loop = false,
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
    fn each_phrase_runs_its_steps_at_its_own_steps_per_beat_down_its_own_track() {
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
        let rows: Vec<_> = layout.tracks[0]
            .iter()
            .map(|s| (s.row, s.chain_entry))
            .collect();
        assert_eq!(rows, [(0, 0), (0, 1), (1, 0), (1, 1)]);
        assert_eq!(layout.beats, 6.0, "it runs until the last track ends");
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

    fn looping(text: &str) -> Song {
        let mut song = song(text);
        song.markers.resize(song.rows.len(), Default::default());
        song.markers.last_mut().expect("a row").loop_back = true;
        song
    }

    #[test]
    fn with_loop_a_shorter_track_starts_over_until_the_longest_ends() {
        let layout = TimeLayout::new(&looping(TWO_RATES), 0);
        assert_eq!(layout.beats, 6.0);
        assert_eq!(
            spans(&layout, 1),
            [span("c", "c", 0.0, 3.0), span("c", "c", 3.0, 3.0)]
        );
        assert_eq!(layout.tracks[0].len(), 4, "the longest plays once");
    }

    #[test]
    fn from_a_row_the_tracks_with_a_chain_there_start_on_it() {
        let once = TimeLayout::new(&song(TWO_RATES), 1);
        assert_eq!(
            spans(&once, 0),
            [span("ab", "a", 0.0, 2.0), span("ab", "b", 2.0, 1.0)]
        );
        assert!(once.tracks[1].is_empty(), "track 2 has no chain on row 1");
        assert_eq!(once.beats, 3.0);
        // With loop, track 1 goes on from row 0 at its empty row, and the
        // overview shows that whole pass too; track 2 stays silent.
        let looped = TimeLayout::new(&looping(TWO_RATES), 1);
        let rows: Vec<_> = looped.tracks[0].iter().map(|s| (s.row, s.start)).collect();
        assert_eq!(
            rows,
            [(1, 0.0), (1, 2.0), (0, 3.0), (0, 5.0), (1, 6.0), (1, 8.0)]
        );
        assert!(looped.tracks[1].is_empty());
        assert_eq!(looped.beats, 9.0);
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
        assert_eq!(plays(&layout, 1, 3.0), None, "track 2 has ended");
        assert_eq!(plays(&layout, 2, 0.0), None, "track 3 is empty");
        assert_eq!(plays(&layout, 0, -1.0), None);
    }

    /// At 120 bpm, looping: track 1 plays `p` (8 steps at 2 a beat, `TPO`
    /// 60 bpm at beats 1 and 2.5), track 2 `q` (1 step a beat, `TPO` 240
    /// bpm on its second step, so at beats 1 and 3).
    const TEMPOS: &str = "\
return {
  bpm = 120,
  loop = true,
  instruments = { bass = require(\"instruments.bass\") },
  phrases = {
    p = { steps_per_beat = 2, instrument = \"bass\", steps = {
      \"C4\", \"-\", { note = \"-\", cmd = \"TPO3C\" }, \"-\", \"-\", { note = \"-\", cmd = \"TPO3C\" }, \"-\", \"-\",
    } },
    q = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\", { note = \"-\", cmd = \"TPOF0\" } } },
  },
  chains = { p = { \"p\" }, q = { \"q\" } },
  rows = { { \"p\", \"q\" } },
}
";

    #[test]
    fn a_tpo_sets_the_song_tempo_from_its_step_and_the_rightmost_track_wins_a_tie() {
        let layout = TimeLayout::new(&song(TEMPOS), 0);
        assert_eq!(layout.bpm_at(0.5), 120.0);
        assert_eq!(layout.bpm_at(1.0), 240.0, "track 2 wins the tie on beat 1");
        assert_eq!(layout.bpm_at(2.5), 60.0);
        assert_eq!(layout.bpm_at(3.5), 240.0, "track 2's second lap");
        assert_eq!(layout.seconds_at(0.0), 0.0);
        assert_eq!(layout.seconds_at(1.0), 0.5);
        assert_eq!(layout.seconds_at(2.0), 0.75);
        assert_eq!(layout.seconds_at(4.0), 1.625);
    }

    fn at(row: usize, entry: usize, step: usize) -> Option<TrackPosition> {
        Some(TrackPosition { row, entry, step })
    }

    #[test]
    fn the_playhead_is_the_beat_the_tracks_positions_start_on() {
        let once = TimeLayout::new(&song(TWO_RATES), 0);
        let mut positions = [None; MAX_TRACKS];
        positions[0] = at(1, 0, 4);
        assert_eq!(once.playhead(&positions, None), Some(4.0));
        assert_eq!(once.playhead(&[None; MAX_TRACKS], None), None);
        // With loop, track 2's steps come round twice; track 1's place
        // tells them apart.
        let looped = TimeLayout::new(&looping(TWO_RATES), 0);
        positions[0] = at(1, 0, 0);
        positions[1] = at(0, 0, 0);
        assert_eq!(looped.playhead(&positions, None), Some(3.0));
        // With track 2 alone, the playhead goes on from where it was, and
        // starts over past the end.
        let mut alone = [None; MAX_TRACKS];
        alone[1] = at(0, 0, 2);
        assert_eq!(looped.playhead(&alone, None), Some(1.0));
        assert_eq!(looped.playhead(&alone, Some(3.5)), Some(4.0));
        assert_eq!(looped.playhead(&alone, Some(4.5)), Some(1.0));
    }

    /// Track 1: chain `ab` of `a` (a `HOP02` on its step 1) then `b`, 4
    /// steps a beat each. Track 2: chain `hops`, phrase `h` (6 steps, a
    /// `HOP01` on its step 2), and track 3 chain `stop`, phrase `s` (a
    /// `HOPFF` on its step 1). Track 4: `long`, 10 steps.
    const HOPS: &str = "\
return {
  bpm = 120,
  loop = false,
  instruments = { bass = require(\"instruments.bass\") },
  phrases = {
    a = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\", { note = \"-\", cmd = \"HOP02\" }, \"-\", \"-\" } },
    b = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\", \"-\", \"C4\", \"-\" } },
    h = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\", \"-\", { note = \"-\", cmd = \"HOP01\" }, \"-\", \"-\", \"-\" } },
    s = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\", { note = \"-\", cmd = \"HOPFF\" }, \"-\" } },
    long = { steps_per_beat = 1, instrument = \"bass\", steps = { \"C4\", \"-\", \"-\", \"-\", \"-\", \"-\", \"-\", \"-\", \"-\", \"-\" } },
  },
  chains = { ab = { \"a\", \"b\" }, hops = { \"h\" }, stop = { \"s\" }, long = { \"long\" } },
  rows = { { \"ab\", \"hops\", \"stop\", \"long\" } },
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
    fn a_hop_ends_its_phrase_and_starts_the_next_on_its_step() {
        let layout = TimeLayout::new(&song(HOPS), 0);
        assert_eq!(played(&layout, 0), [of("a", 0.0, 0, 2), of("b", 2.0, 2, 2)]);
        assert_eq!(plays(&layout, 0, 1.5), Some((0, 0, "a".into(), 1)));
        assert_eq!(plays(&layout, 0, 2.5), Some((0, 1, "b".into(), 2)));
        assert_eq!(plays(&layout, 0, 3.5), Some((0, 1, "b".into(), 3)));
        assert_eq!(plays(&layout, 0, 4.0), None, "the track has ended");
        let mut positions = [None; MAX_TRACKS];
        positions[0] = at(0, 1, 3);
        assert_eq!(layout.playhead(&positions, None), Some(3.0));
    }

    #[test]
    fn hopff_ends_the_track_even_in_a_looping_song() {
        let layout = TimeLayout::new(&looping(HOPS), 0);
        assert_eq!(played(&layout, 2), [of("s", 0.0, 0, 2)]);
        assert_eq!(layout.beats, 10.0);
    }

    #[test]
    fn with_loop_each_lap_starts_where_the_hop_before_it_sent_the_track() {
        let layout = TimeLayout::new(&looping(HOPS), 0);
        assert_eq!(
            played(&layout, 1),
            [
                of("h", 0.0, 0, 3),
                of("h", 3.0, 1, 2),
                of("h", 5.0, 1, 2),
                of("h", 7.0, 1, 2),
                of("h", 9.0, 1, 2),
            ]
        );
        // a, then b from step 2: each lap after the first starts `a` on
        // step 0 again, as `b` has no `HOP`.
        assert_eq!(
            played(&layout, 0)[2..4],
            [of("a", 4.0, 0, 2), of("b", 6.0, 2, 2)]
        );
    }

    #[test]
    fn a_hop_under_cha00_never_plays() {
        let text = HOPS.replace(
            r#"{ note = "-", cmd = "HOP02" }"#,
            r#"{ note = "D4", cmd = "CHA00", cmd2 = "HOP02" }"#,
        );
        assert_ne!(text, HOPS);
        let layout = TimeLayout::new(&song(&text), 0);
        assert_eq!(played(&layout, 0), [of("a", 0.0, 0, 4), of("b", 4.0, 0, 4)]);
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
