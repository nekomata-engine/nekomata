//! One playing **song**, on the audio side: a [`PatternPlayer`] per track,
//! each playing its phrase (a one-track pattern) on its own pattern clock
//! at the phrase's step rate and the song's tempo. Every clock starts on the
//! same sample and counts output samples, so the tracks' steps start on
//! their exact samples and always meet on the beat (ADR 0017, ADR 0028).
//!
//! Rows line up in time (ADR 0036). Every track plays the song's row: once
//! a phrase runs out, the track plays its chain's next entry, carrying its
//! clock on into the next phrase from the exact sample the step would have
//! started ([`PatternPlayer::continue_into`]), and after the chain's last
//! entry it starts the chain again. A `HOPxx` ends its phrase early and
//! starts the next (or, in the chain's last entry, the chain again) on its
//! step xx; a `HOPFF` silences the track. A row ends when its longest
//! chain's first pass does ([`Song::row_leader`]): on that sample every
//! track starts the next row, the one the row's markers send play to
//! ([`Song::row_after`]) or a jump sends it to ([`SongPlayer::jump`]),
//! cut off wherever it was, and a track with an
//! empty song cell there is silent for the row. Rows of empty cells take no
//! time ([`Song::settle`]). The song has ended once there is no next row.
//!
//! A `TPO` on any track's step sets the song's tempo: before any track
//! plays that sample, every track's clock takes the new tempo from the
//! step's exact start, part-way through its own step or not, the rightmost
//! track winning a tie ([`PatternPlayer::tempo_due`]). Each keeps its own
//! step rate, so the tracks still meet on the beat (ADR 0028), and a row
//! keeps its length in beats.
//!
//! Pure and allocation-free once built, like [`PatternPlayer`]: the main
//! thread builds it and hands it to the mixer, which ticks it once a sample.

#[cfg(desktop)]
use crate::effect::Xorshift32;
use crate::pattern_player::{Action, PatternPlayer, PhraseEnd};
use crate::song::{MAX_TRACKS, Song};

/// Where a track is in its song: its row, the entry of that row's chain,
/// and the step of that entry's phrase, all from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackPosition {
    pub row: usize,
    pub entry: usize,
    pub step: usize,
}

/// One track of a playing song: the chain entry it plays on the song's
/// row, `None` while it is silent there, and the player of its phrases,
/// kept while it is silent too (the mixer must never allocate or free).
#[derive(Debug)]
struct TrackPlayer {
    entry: Option<usize>,
    player: PatternPlayer,
}

/// A playing song's tracks.
#[derive(Debug)]
pub struct SongPlayer {
    /// The song's handle id; voices it starts carry it as their owner.
    id: u64,
    /// The row playing; `None` once the song has ended.
    row: Option<usize>,
    /// The row a `song.jump` sends play to at the row's end, in place of
    /// its markers.
    jump: Option<usize>,
    /// Every track's, or none for a song with no phrase at all.
    tracks: [Option<TrackPlayer>; MAX_TRACKS],
    /// The tempo, as the last `TPO` set it.
    bpm: f32,
    /// The sample the next tick plays, from the first.
    sample: u64,
    /// The exact sample the playing row started on.
    #[cfg(desktop)]
    row_at: f64,
    /// The one track that sounds; `None` for them all. The others play on
    /// unheard: they still set the tempo and give their rows their length.
    only: Option<usize>,
}

/// How much shorter than its row a chain is when it repeats to fill it:
/// one as long is cut off by the row's end instead.
const REPEAT_EPSILON_BEATS: f64 = 1e-9;

impl SongPlayer {
    /// A player for `song`, about to start its first row.
    /// Allocates: build it on the main thread.
    #[cfg(test)]
    pub fn new(id: u64, song: &Song) -> Self {
        Self::starting_at(id, song, 0)
    }

    /// A player for `song` about to start row `row` (or the first row
    /// after it that takes time) on every track: a track with an empty
    /// song cell there is silent for the row. Allocates: build it on the
    /// main thread.
    pub fn starting_at(id: u64, song: &Song, row: usize) -> Self {
        let row = song.settle(Some(row));
        let tracks = std::array::from_fn(|track| {
            let here = row.and_then(|row| song.phrase_at(track, row, 0));
            let phrase = here.or(song.phrases.first())?;
            let mut player = PatternPlayer::for_phrase(id, &phrase.pattern);
            if here.is_none() {
                player.cut(&mut |_| {});
            }
            Some(TrackPlayer {
                entry: here.map(|_| 0),
                player,
            })
        });
        Self {
            id,
            row,
            jump: None,
            tracks,
            bpm: song.bpm,
            sample: 0,
            #[cfg(desktop)]
            row_at: 0.0,
            only: None,
        }
    }

    /// The player with every track's `CHA` dice drawn from `seed`: the same
    /// steps play every time, as a **bounce** needs (ADR 0038). A game's
    /// playback keeps the fresh dice [`starting_at`](Self::starting_at)
    /// gives it.
    #[cfg(desktop)]
    pub fn seeded(mut self, seed: u32) -> Self {
        // Spread out, so seeds next to each other draw unlike dice.
        let mut seeds = Xorshift32::new(seed.wrapping_mul(0x9E37_79B9));
        for slot in &mut self.tracks {
            let seed = seeds.next_u32();
            if let Some(t) = slot {
                t.player.seed_tracks(seed);
            }
        }
        self
    }

    /// The player with only `track` (from 0) sounding: the song plays the
    /// same, the other tracks' voices left out (ADR 0038).
    #[cfg(desktop)]
    pub fn only_track(mut self, track: usize) -> Self {
        self.only = Some(track);
        self
    }

    /// The exact sample the playing row started on, before the clock
    /// rounded it to the one it sounds on.
    #[cfg(desktop)]
    pub fn row_started_at(&self) -> f64 {
        self.row_at
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    /// The row playing: `None` once the song has ended.
    pub fn row(&self) -> Option<usize> {
        self.row
    }

    /// Where `track` is: `None` for a track silent on its row, and once
    /// the song has ended.
    pub fn position(&self, track: usize) -> Option<TrackPosition> {
        let row = self.row?;
        let t = self.tracks.get(track)?.as_ref()?;
        let entry = t.entry?;
        if t.player.is_finished() {
            return None;
        }
        Some(TrackPosition {
            row,
            entry,
            step: t.player.track_row(0).unwrap_or(t.player.current_step()),
        })
    }

    /// Sends play to `row` when the playing row ends, in place of where
    /// its loop back and stop markers would send it; `row`'s own markers
    /// apply after it. A second jump before then replaces the first.
    /// Nothing on a song that has ended. Doesn't allocate.
    pub fn jump(&mut self, row: usize) {
        if self.row.is_some() {
            self.jump = Some(row);
        }
    }

    /// There is no next row: the song has ended.
    pub fn is_finished(&self) -> bool {
        self.row.is_none()
    }

    /// How many of the next [`tick`](Self::tick)s sound nothing and move
    /// nothing, so the mixer can render that many samples at once and
    /// still start every step on its sample. A song only acts on a sample
    /// where a track's clock starts a tick: a step, one of its ticks, a
    /// phrase's or a row's end, a `TPO`.
    pub fn quiet_samples(&self) -> u64 {
        if self.row.is_none() {
            return u64::MAX;
        }
        self.tracks
            .iter()
            .flatten()
            .filter(|t| t.entry.is_some())
            .map(|t| t.player.quiet_samples())
            .min()
            .unwrap_or(u64::MAX)
    }

    /// Moves on over the [quiet samples](Self::quiet_samples) before the
    /// next one the song acts on, as that many [`tick`](Self::tick)s
    /// would, and returns how many: what lets a **bounce** find where a
    /// song's rows start without playing it. None once the song has ended.
    #[cfg(desktop)]
    pub fn skip_quiet(&mut self) -> u64 {
        let quiet = match self.quiet_samples() {
            u64::MAX => 0,
            quiet => quiet,
        };
        for t in self.tracks.iter_mut().flatten() {
            if t.entry.is_some() {
                t.player.skip(quiet);
            }
        }
        self.sample += quiet;
        quiet
    }

    /// Advances one output sample on every track, sending what to sound to
    /// `emit`; `next_voice` hands out fresh voice ids. True when a position
    /// moved: a step started on a track, a track fell silent (which a
    /// track running out does on the sample its next step would start), or
    /// a row began. Doesn't allocate.
    pub fn tick(
        &mut self,
        song: &Song,
        next_voice: &mut impl FnMut() -> u32,
        emit: &mut impl FnMut(Action),
    ) -> bool {
        let Some(mut row) = self.row else {
            return false;
        };
        let only = self.only;
        let mut heard = |track: usize, action: Action| {
            if only.is_none_or(|t| t == track) {
                emit(action);
            }
        };
        let mut moved = false;
        // The row ends first, so no track starts its chain again on the
        // sample the next row starts.
        if let Some(at) = self.row_ends_at(song, row) {
            moved = true;
            let after = self.jump.take().or_else(|| song.row_after(row));
            match song.settle(after) {
                Some(next) => {
                    self.start_row(song, next, at, &mut heard);
                    row = next;
                }
                None => {
                    for (track, slot) in self.tracks.iter_mut().enumerate() {
                        let Some(t) = slot else { continue };
                        t.player.cut(&mut |action| heard(track, action));
                        t.entry = None;
                    }
                    self.row = None;
                    return true;
                }
            }
        }
        // Every track moves on to its next phrase next, so the steps about
        // to start are known: a `TPO` on one sets the song's tempo on every
        // track before any plays (ADR 0028). The rightmost wins a tie.
        let row_beats = song.row_beats(row);
        let mut tempo = None;
        for (track, slot) in self.tracks.iter_mut().enumerate() {
            let Some(t) = slot else { continue };
            let Some(entry) = t.entry else { continue };
            let (Some(chain), Some(mut phrase)) =
                (song.chain_at(track, row), song.phrase_at(track, row, entry))
            else {
                continue;
            };
            // A phrase left to end, on its last step or a `HOPFF`, plays no
            // more: the track falls silent until the row ends.
            if let Some(PhraseEnd::Next { from }) = t.player.ends_next(&phrase.pattern) {
                let next = if entry + 1 < chain.entries.len() {
                    Some(entry + 1)
                } else {
                    // A shorter chain starts again to fill its row.
                    (chain.beats < row_beats - REPEAT_EPSILON_BEATS).then_some(0)
                };
                if let Some(next) = next
                    && let Some(p) = song.phrase_at(track, row, next)
                {
                    (t.entry, phrase) = (Some(next), p);
                    t.player.continue_into(&phrase.pattern, from);
                }
            }
            tempo = t.player.tempo_due(&phrase.pattern).or(tempo);
        }
        if let Some((bpm, at)) = tempo {
            self.bpm = bpm;
            for t in self.tracks.iter_mut().flatten() {
                if t.entry.is_some() {
                    t.player.retime(bpm, at);
                }
            }
        }
        for (track, slot) in self.tracks.iter_mut().enumerate() {
            let Some(t) = slot else { continue };
            let Some(entry) = t.entry else { continue };
            let Some(phrase) = song.phrase_at(track, row, entry) else {
                continue;
            };
            moved |= t.player.tick(&phrase.pattern, next_voice, &mut |action| {
                heard(track, action);
            });
            if t.player.is_finished() {
                t.entry = None;
                moved = true;
            }
        }
        self.sample += 1;
        moved
    }

    /// The exact sample `row` ends on, when it ends on this one: its
    /// longest chain's first pass ends here, past its last entry or at a
    /// `HOPFF`.
    fn row_ends_at(&self, song: &Song, row: usize) -> Option<f64> {
        let leader = song.row_leader(row)?;
        let t = self.tracks[leader].as_ref()?;
        let entry = t.entry?;
        let phrase = song.phrase_at(leader, row, entry)?;
        let last = song.chain_at(leader, row)?.entries.len() - 1;
        match t.player.ends_next(&phrase.pattern)? {
            PhraseEnd::Next { .. } if entry < last => None,
            _ => Some(t.player.next_tick_at()),
        }
    }

    /// Starts `row` on every track at exact sample `at`: each with a chain
    /// there plays it from its first step, the others are cut off. `heard`
    /// takes a track and what it sounds.
    fn start_row(
        &mut self,
        song: &Song,
        row: usize,
        at: f64,
        heard: &mut impl FnMut(usize, Action),
    ) {
        self.row = Some(row);
        #[cfg(desktop)]
        {
            self.row_at = at;
        }
        for (track, slot) in self.tracks.iter_mut().enumerate() {
            let Some(t) = slot else { continue };
            match song.phrase_at(track, row, 0) {
                Some(phrase) => {
                    t.player
                        .start_at(&phrase.pattern, 0, self.bpm, at, self.sample);
                    t.entry = Some(0);
                }
                None => {
                    t.player.cut(&mut |action| heard(track, action));
                    t.entry = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::Step;
    use crate::song::compile;
    use crate::song::tests::one_row;

    /// Runs `song` for `samples` samples: each note-on's sample and pitch.
    fn onsets(song: &Song, samples: u64) -> Vec<(u64, f32)> {
        let mut player = SongPlayer::new(3, song);
        let mut voices = 0;
        let mut out = Vec::new();
        for sample in 0..samples {
            player.tick(
                song,
                &mut || {
                    voices += 1;
                    voices
                },
                &mut |a| {
                    if let Action::NoteOn { note, .. } = a {
                        out.push((sample, note.patch.freq_hz.unwrap()));
                    }
                },
            );
        }
        out
    }

    /// Plays `song` for `samples` samples, checking that every tick
    /// [`SongPlayer::quiet_samples`] calls quiet sounds and moves nothing,
    /// and that it counts down to each tick that does: what lets the mixer
    /// render the samples between steps a block at a time.
    fn assert_quiet_holds(song: &Song, samples: u64) {
        let mut player = SongPlayer::new(3, song);
        let mut voices = 0;
        let mut acted = 0;
        let mut quiet = 0u64;
        for sample in 0..samples {
            let promised = player.quiet_samples();
            // Ended (or every track silent): quiet for good.
            if quiet > 0 && quiet != u64::MAX {
                assert_eq!(promised, quiet - 1, "counts down, sample {sample}");
            }
            quiet = promised;
            let mut emitted = 0;
            let moved = player.tick(
                song,
                &mut || {
                    voices += 1;
                    voices
                },
                &mut |_| emitted += 1,
            );
            if promised > 0 {
                assert!(
                    emitted == 0 && !moved,
                    "sample {sample} was to be quiet for {promised} more"
                );
            } else {
                acted += 1;
            }
        }
        assert!(acted > 0, "the song played something");
    }

    fn at(onsets: &[(u64, f32)], note: &str) -> Vec<u64> {
        let hz = crate::pattern::parse_note_token(note).unwrap();
        let crate::pattern::Step::Pitch(hz, _) = hz else {
            unreachable!()
        };
        onsets
            .iter()
            .filter(|(_, f)| *f == hz)
            .map(|(s, _)| *s)
            .collect()
    }

    /// Samples in one step at 60 bpm, one step a beat.
    const STEP: u64 = crate::synth::SAMPLE_RATE as u64;

    /// A player of `song` and the song.
    struct Playing {
        song: Song,
        player: SongPlayer,
        voices: u32,
    }

    impl Playing {
        fn new(tracks: &[(&str, f32)], looping: bool) -> Self {
            let song = compile(one_row(60.0, looping, tracks)).unwrap();
            let player = SongPlayer::new(3, &song);
            Self {
                song,
                player,
                voices: 0,
            }
        }

        /// Runs `samples` samples; what was asked of the voices.
        fn run(&mut self, samples: u64) -> Vec<Action> {
            let mut out = Vec::new();
            let voices = &mut self.voices;
            for _ in 0..samples {
                self.player.tick(
                    &self.song,
                    &mut || {
                        *voices += 1;
                        *voices
                    },
                    &mut |a| out.push(a),
                );
            }
            out
        }

        fn steps(&self) -> Vec<Option<usize>> {
            (0..3)
                .map(|t| self.player.position(t).map(|p| p.step))
                .collect()
        }
    }

    /// A song at 60 bpm of `phrases` (name, steps, steps_per_beat) on
    /// instrument `blip`, `chains` (name, entries of phrase and transpose)
    /// and `rows`, where `""` is an empty cell.
    fn arranged(
        looping: bool,
        phrases: &[(&str, &str, f32)],
        chains: &[(&str, &[(&str, f32)])],
        rows: &[&[&str]],
    ) -> Song {
        arranged_at(60.0, looping, phrases, chains, rows)
    }

    /// [`arranged`] at `bpm`.
    fn arranged_at(
        bpm: f32,
        looping: bool,
        phrases: &[(&str, &str, f32)],
        chains: &[(&str, &[(&str, f32)])],
        rows: &[&[&str]],
    ) -> Song {
        use crate::pattern::parse_step_string;
        use crate::song::PhraseSpec;
        let mut spec = one_row(bpm, looping, &[]);
        for (name, steps, steps_per_beat) in phrases {
            spec.phrases.insert(
                name.to_string(),
                PhraseSpec {
                    steps: parse_step_string(steps).unwrap(),
                    steps_per_beat: *steps_per_beat,
                    instrument: Some("blip".into()),
                    step_instruments: Vec::new(),
                },
            );
        }
        for (name, entries) in chains {
            spec.chains.insert(
                name.to_string(),
                entries
                    .iter()
                    .map(|(phrase, transpose)| crate::song::EntrySpec {
                        phrase: phrase.to_string(),
                        transpose: *transpose,
                    })
                    .collect(),
            );
        }
        spec.rows = rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|c| (!c.is_empty()).then(|| c.to_string()))
                    .collect()
            })
            .collect();
        spec.markers = crate::song::tests::looping_markers(looping, rows.len());
        compile(spec).unwrap()
    }

    impl Playing {
        fn of(song: Song) -> Self {
            let player = SongPlayer::new(3, &song);
            Self {
                song,
                player,
                voices: 0,
            }
        }

        /// Each of the first `n` tracks' (row, entry, step), or `None`.
        fn at(&self, n: usize) -> Vec<Option<(usize, usize, usize)>> {
            (0..n)
                .map(|t| self.player.position(t).map(|p| (p.row, p.entry, p.step)))
                .collect()
        }
    }

    /// Sixteen steps of one note.
    const SIXTEEN: &str = "C4,-,-,-,-,-,-,-,-,-,-,-,-,-,-,-";

    #[test]
    fn every_track_moves_to_the_next_row_together_when_its_longest_chain_ends() {
        let mut song = Playing::of(arranged(
            false,
            &[("a", SIXTEEN, 1.0), ("b", SIXTEEN, 1.0)],
            &[
                ("long", &[("a", 0.0), ("b", 0.0)]),
                ("short", &[("b", 0.0)]),
            ],
            &[&["long", "short"], &["long", "short"]],
        ));
        song.run(16 * STEP);
        assert_eq!(song.at(2), [Some((0, 0, 15)), Some((0, 0, 15))]);
        song.run(1);
        assert_eq!(
            song.at(2),
            [Some((0, 1, 0)), Some((0, 0, 0))],
            "the long chain's second entry, the short one again on its row"
        );
        song.run(16 * STEP);
        assert_eq!(song.at(2), [Some((1, 0, 0)), Some((1, 0, 0))]);
    }

    /// A rows-only song at 60 bpm: `long` plays four one-beat steps `C4`,
    /// `short` two, `E4, F4`, and `next` one, `G4`.
    fn rows_of(rows: &[&[&str]]) -> Song {
        arranged(
            false,
            &[
                ("l", "C4, C4, C4, C4", 1.0),
                ("s", "E4, F4", 1.0),
                ("n", "G4", 1.0),
            ],
            &[
                ("long", &[("l", 0.0)]),
                ("short", &[("s", 0.0)]),
                ("next", &[("n", 0.0)]),
            ],
            rows,
        )
    }

    #[test]
    fn a_row_lasts_as_long_as_its_longest_chain() {
        let notes = onsets(&rows_of(&[&["short", "long"], &["next"]]), 6 * STEP);
        assert_eq!(at(&notes, "G4"), [4 * STEP], "after four beats, not two");
    }

    #[test]
    fn a_shorter_chain_repeats_and_is_cut_off_on_its_rows_last_sample() {
        let song = arranged(
            false,
            &[("l", "C4, C4, C4", 1.0), ("s", "E4, F4", 1.0)],
            &[("long", &[("l", 0.0)]), ("short", &[("s", 0.0)])],
            &[&["long", "short"]],
        );
        let notes = onsets(&song, 4 * STEP);
        assert_eq!(at(&notes, "E4"), [0, 2 * STEP], "it starts again");
        assert_eq!(at(&notes, "F4"), [STEP], "and is cut off before its F4");

        let mut playing = Playing::of(song);
        playing.run(3 * STEP);
        assert_eq!(playing.at(2), [Some((0, 0, 2)), Some((0, 0, 0))]);
        assert!(!playing.player.is_finished(), "on the row's last sample");
        let cut = playing.run(1);
        assert!(playing.player.is_finished());
        assert!(
            cut.contains(&Action::NoteOff { voice: 6 }),
            "the repeated E4 is released: {cut:?}"
        );
    }

    #[test]
    fn an_empty_song_cell_is_silent_for_its_row() {
        let mut song = Playing::of(rows_of(&[&["long", ""], &["next", "short"]]));
        song.run(STEP);
        assert_eq!(song.at(2), [Some((0, 0, 0)), None]);
        assert_eq!(song.player.row(), Some(0));
        let notes = onsets(&song.song, 6 * STEP);
        assert_eq!(at(&notes, "E4"), [4 * STEP], "track 2 comes in on row 2");
        assert_eq!(
            at(&notes, "G4"),
            [4 * STEP, 5 * STEP],
            "repeating under `short`"
        );
    }

    #[test]
    fn a_row_of_empty_song_cells_takes_no_time() {
        let notes = onsets(&rows_of(&[&["short"], &[], &["", ""], &["next"]]), 4 * STEP);
        assert_eq!(at(&notes, "G4"), [2 * STEP]);
    }

    #[test]
    fn a_loop_backs_next_row_starts_on_the_exact_sample_its_row_ends() {
        // 70 bpm at 48 kHz: a beat is 41 142.857 samples. An intro of a
        // beat, then a loop of a beat and a third.
        let mut song = arranged_at(
            70.0,
            false,
            &[("i", "C4,C4,C4", 3.0), ("b", "E4,E4,E4,E4", 3.0)],
            &[("intro", &[("i", 0.0)]), ("body", &[("b", 0.0)])],
            &[&["intro"], &["body"]],
        );
        song.markers[1].loop_start = true;
        song.markers[1].loop_back = true;
        let played = onsets(&song, 41_143 * 15);
        let beat = |b: f64| (b * 41_142.857_142_857).round() as u64;
        let body: Vec<u64> = (0..4)
            .map(|pass| beat(1.0 + pass as f64 * 4.0 / 3.0))
            .collect();
        let e4 = at(&played, "E4");
        for start in body {
            assert!(e4.contains(&start), "a pass at {start}: {e4:?}");
        }
        assert_eq!(at(&played, "C4").len(), 3, "the intro plays once");
    }

    #[test]
    fn a_song_is_quiet_between_the_samples_it_acts_on() {
        assert_quiet_holds(&rows_of(&[&["long", "short"], &["next"]]), 5 * STEP);
        let triplets = arranged_at(
            70.0,
            true,
            &[
                ("tri", "E4,E4,E4", 3.0),
                ("eig", "C2,C2", 2.0),
                ("six", "G5", 4.0),
            ],
            &[("a", &[("tri", 0.0), ("eig", 0.0)]), ("b", &[("six", 0.0)])],
            &[&["a", "b"]],
        );
        assert_quiet_holds(&triplets, 41_143 * 6);
        let one_shot = compile(one_row(
            60.0,
            false,
            &[("C4, D4", 1.0), ("E4, F4, G4, A4", 1.0)],
        ))
        .unwrap();
        assert_quiet_holds(&one_shot, 6 * STEP);
    }

    #[test]
    fn skipping_the_quiet_samples_plays_every_note_on_the_same_sample() {
        use crate::step_command::{StepCommand, StepCommands};
        let mut song = arranged_at(
            70.0,
            false,
            &[("tri", "E4,E4,E4", 3.0), ("eig", "C2,D2", 2.0)],
            &[("a", &[("tri", 0.0), ("eig", 0.0)]), ("b", &[("eig", 0.0)])],
            &[&["a", "b"], &["", "b"]],
        );
        // A tempo change mid-row, off the sample.
        let steps = &mut song.phrases[1].pattern.tracks[0].steps;
        let cmd = StepCommand::parse("TPO5B", steps[1].kind()).unwrap();
        steps[1] = steps[1].with_cmds(StepCommands::one(Some(cmd)));
        let ticked = onsets(&song, 41_143 * 6);
        let mut player = SongPlayer::new(3, &song);
        let mut skipped = Vec::new();
        let mut sample = 0;
        while !player.is_finished() {
            player.tick(&song, &mut || 0, &mut |a| {
                if let Action::NoteOn { note, .. } = a {
                    skipped.push((sample, note.patch.freq_hz.unwrap()));
                }
            });
            sample += 1 + player.skip_quiet();
        }
        assert_eq!(skipped, ticked);
    }

    #[test]
    fn a_tpo_mid_row_keeps_the_rows_length_in_beats() {
        use crate::step_command::{StepCommand, StepCommands};
        let mut song = rows_of(&[&["long", "short"], &["next"]]);
        // `l` is phrase 0: a TPO78 on its step 1 doubles the tempo.
        let steps = &mut song.phrases[0].pattern.tracks[0].steps;
        let cmd = StepCommand::parse("TPO78", steps[1].kind()).unwrap();
        steps[1] = steps[1].with_cmds(StepCommands::one(Some(cmd)));
        let notes = onsets(&song, 4 * STEP);
        let fast = STEP / 2;
        assert_eq!(at(&notes, "G4"), [STEP + 3 * fast], "four beats");
        assert_eq!(
            at(&notes, "E4"),
            [0, STEP + fast],
            "short repeats on the beat"
        );
    }

    #[test]
    fn a_chain_entrys_transpose_shifts_every_note_of_its_phrase() {
        let song = arranged(
            false,
            &[("riff", "C4, E4, -, G4", 1.0)],
            &[("a", &[("riff", 0.0), ("riff", 12.0), ("riff", -5.0)])],
            &[&["a"]],
        );
        let played = onsets(&song, 12 * STEP);
        let pitches: Vec<f32> = played.iter().map(|(_, f)| *f).collect();
        let expect = |notes: &[&str]| -> Vec<f32> {
            notes
                .iter()
                .map(|n| match crate::pattern::parse_note_token(n).unwrap() {
                    crate::pattern::Step::Pitch(hz, _) => hz,
                    _ => unreachable!(),
                })
                .collect()
        };
        let want = expect(&["C4", "E4", "G4", "C5", "E5", "G5", "G3", "B3", "D4"]);
        assert_eq!(pitches.len(), want.len(), "{played:?}");
        for (got, want) in pitches.iter().zip(&want) {
            assert!((got / want - 1.0).abs() < 1e-4, "{got} Hz, want {want} Hz");
        }
        assert_eq!(
            played.iter().map(|(s, _)| s / STEP).collect::<Vec<_>>(),
            [0, 1, 3, 4, 5, 7, 8, 9, 11]
        );
    }

    #[test]
    fn a_song_played_from_a_row_starts_every_track_there() {
        let song = rows_of(&[&["long"], &["short", "", "next"], &["next"]]);
        let mut from_1 = Playing {
            player: SongPlayer::starting_at(3, &song, 1),
            song,
            voices: 0,
        };
        assert_eq!(
            from_1.at(3),
            [Some((1, 0, 0)), None, Some((1, 0, 0))],
            "a track with an empty song cell there is silent"
        );
        from_1.run(2 * STEP);
        assert_eq!(from_1.at(3), [Some((1, 0, 1)), None, Some((1, 0, 0))]);
        from_1.run(1);
        assert_eq!(from_1.at(3), [Some((2, 0, 0)), None, None]);
        let past_the_end = SongPlayer::starting_at(3, &from_1.song, 9);
        assert!(past_the_end.is_finished());
    }

    #[test]
    fn a_jumps_row_starts_on_the_exact_sample_after_the_row_it_was_queued_in() {
        // 70 bpm at 48 kHz: a beat is 41 142.857 samples, so row 0's four
        // beats end mid-sample.
        let song = arranged_at(
            70.0,
            false,
            &[
                ("l", "C4, C4, C4, C4", 1.0),
                ("s", "E4, F4", 1.0),
                ("n", "G4", 1.0),
            ],
            &[
                ("long", &[("l", 0.0)]),
                ("short", &[("s", 0.0)]),
                ("next", &[("n", 0.0)]),
            ],
            &[&["long"], &["short"], &["next"]],
        );
        let mut playing = Playing::of(song);
        playing.run(41_143);
        playing.player.jump(2);
        let mut notes = Vec::new();
        for sample in 41_143..41_143 * 6 {
            for a in playing.run(1) {
                if let Action::NoteOn { note, .. } = a {
                    notes.push((sample, note.patch.freq_hz.unwrap()));
                }
            }
        }
        let row_end = (4.0 * 41_142.857_142_857_f64).round() as u64;
        assert_eq!(at(&notes, "G4"), [row_end], "row 2, on row 0's end");
        assert!(at(&notes, "E4").is_empty(), "row 1 is skipped: {notes:?}");
        assert_eq!(playing.player.row(), None, "row 2's end ends the song");
    }

    #[test]
    fn a_chain_of_phrases_at_different_step_rates_stays_on_the_beat() {
        // 70 bpm at 48 kHz: a beat is 41 142.857 samples. Track 1 plays a
        // beat of triplets then a beat of eighths; track 2 a sixteenth.
        let song = arranged_at(
            70.0,
            true,
            &[
                ("tri", "E4,E4,E4", 3.0),
                ("eig", "C2,C2", 2.0),
                ("six", "G5", 4.0),
            ],
            &[("a", &[("tri", 0.0), ("eig", 0.0)]), ("b", &[("six", 0.0)])],
            &[&["a", "b"]],
        );
        let played = onsets(&song, 41_143 * 40 + 1);
        let beat = |b: u64| (b as f64 * 41_142.857_142_857).round() as u64;
        let (tri, eig, six) = (at(&played, "E4"), at(&played, "C2"), at(&played, "G5"));
        for b in 0..40 {
            let on = if b % 2 == 0 { &tri } else { &eig };
            assert!(on.contains(&beat(b)), "beat {b} at {}: {on:?}", beat(b));
            assert!(six.contains(&beat(b)), "beat {b} on the sixteenths");
        }
        assert_eq!(
            tri.len(),
            61,
            "three triplets every other beat, then beat 40"
        );
        assert_eq!(six.len(), 161);
    }

    #[test]
    fn a_looping_one_row_song_repeats_its_shorter_chain_within_the_row() {
        let mut song = Playing::new(&[("C4, D4", 1.0), ("E4, F4, G4", 1.0)], true);
        assert_eq!(song.steps(), [Some(0), Some(0), None], "before it plays");
        let mut seen = Vec::new();
        for _ in 0..7 {
            song.run(STEP);
            seen.push(song.steps());
        }
        let col = |t: usize| seen.iter().map(|s| s[t].unwrap()).collect::<Vec<_>>();
        assert_eq!(col(0), [0, 1, 0, 0, 1, 0, 0], "cut off at each row's end");
        assert_eq!(col(1), [0, 1, 2, 0, 1, 2, 0]);
        assert!(!song.player.is_finished());
        let at = song.player.position(1).unwrap();
        assert_eq!((at.row, at.entry), (0, 0));
    }

    #[test]
    fn a_one_shot_song_ends_after_its_last_row_and_releases_its_notes() {
        let mut song = Playing::new(&[("C4, D4", 1.0), ("E4, F4, G4, A4", 1.0)], false);
        song.run(2 * STEP);
        assert_eq!(song.steps()[..2], [Some(1), Some(1)]);
        song.run(STEP);
        assert_eq!(
            song.steps()[..2],
            [Some(0), Some(2)],
            "the short chain again"
        );
        song.run(STEP);
        assert!(!song.player.is_finished());
        let released = song.run(1);
        assert_eq!(song.steps()[..2], [None, None]);
        assert!(song.player.is_finished(), "past its last row");
        assert_eq!(song.player.row(), None);
        assert!(
            released.contains(&Action::NoteOff { voice: 7 })
                && released.contains(&Action::NoteOff { voice: 8 }),
            "the notes are released: {released:?}"
        );
        assert!(song.run(STEP).is_empty(), "an ended song plays nothing");
    }

    /// A one-track song playing `steps`, one a beat, on instrument `blip`
    /// (volume 0.5), whose steps name instruments as `changes` says: `soft`
    /// (volume 0.25) or `blip`.
    fn switching(steps: &str, changes: &[(usize, &str)]) -> Playing {
        switching_steps(crate::pattern::parse_step_string(steps).unwrap(), changes)
    }

    /// [`switching`], its steps as written.
    fn switching_steps(steps: Vec<Step>, changes: &[(usize, &str)]) -> Playing {
        let mut spec = one_row(60.0, true, &[("C4", 1.0)]);
        spec.phrases.get_mut("p0").unwrap().steps = steps;
        spec.instruments.insert(
            "soft".into(),
            crate::audio_engine::InstrumentOpts {
                volume: Some(0.25),
                ..crate::song::tests::blip()
            },
        );
        spec.phrases.get_mut("p0").unwrap().step_instruments = changes
            .iter()
            .map(|(step, name)| (*step, name.to_string()))
            .collect();
        let song = compile(spec).unwrap();
        let player = SongPlayer::new(3, &song);
        Playing {
            song,
            player,
            voices: 0,
        }
    }

    fn note(name: &str) -> Step {
        crate::pattern::parse_note_token(name).unwrap()
    }

    /// A `PSL03` into `name`.
    fn glide(name: &str) -> Step {
        let Step::Pitch(hz, _) = note(name) else {
            unreachable!()
        };
        let cmd =
            crate::step_command::StepCommand::parse("PSL03", crate::step_command::StepKind::Note);
        Step::Pitch(
            hz,
            crate::pattern::StepParams {
                volume: None,
                cmds: crate::step_command::StepCommands::one(Some(cmd.unwrap())),
            },
        )
    }

    /// The volume of each note started, in order: which instrument it is.
    fn note_volumes(actions: &[Action]) -> Vec<f32> {
        actions
            .iter()
            .filter_map(|a| match a {
                Action::NoteOn { note, .. } | Action::GlideNote { note, .. } => note.patch.volume,
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_step_naming_an_instrument_plays_it_and_the_steps_after_it_keep_it() {
        let mut song = switching("C4, D4, E4, F4", &[(1, "soft"), (3, "blip")]);
        assert_eq!(
            note_volumes(&song.run(4 * STEP)),
            [0.5, 0.25, 0.25, 0.5],
            "blip, then soft carried to the third step, then blip"
        );
    }

    #[test]
    fn the_next_phrase_of_a_chain_starts_on_its_own_instrument() {
        // Phrase A switches to `soft` on its last step; phrase B, next in
        // the chain, starts on `blip` all the same.
        let mut spec = one_row(60.0, true, &[("C4, D4", 1.0), ("E4, F4", 1.0)]);
        spec.instruments = std::collections::BTreeMap::from([
            ("blip".into(), crate::song::tests::blip()),
            (
                "soft".into(),
                crate::audio_engine::InstrumentOpts {
                    volume: Some(0.25),
                    ..crate::song::tests::blip()
                },
            ),
        ]);
        spec.phrases.get_mut("p0").unwrap().step_instruments = vec![(1, "soft".into())];
        spec.chains
            .insert("c0".into(), vec!["p0".into(), "p1".into()]);
        spec.rows = vec![vec![Some("c0".into())]];
        let mut song = Playing::of(compile(spec).unwrap());
        assert_eq!(
            note_volumes(&song.run(4 * STEP)),
            [0.5, 0.25, 0.5, 0.5],
            "blip, soft, then phrase B on its own blip"
        );
    }

    #[test]
    fn a_phrase_starts_on_its_own_instrument_however_its_last_pass_ended() {
        let mut song = switching("C4, D4", &[(1, "soft")]);
        assert_eq!(
            note_volumes(&song.run(4 * STEP)),
            [0.5, 0.25, 0.5, 0.25],
            "each pass starts on blip, though the last ended on soft"
        );
    }

    #[test]
    fn a_tie_naming_another_instrument_holds_the_note_and_the_next_note_takes_it() {
        let held = Step::Tie {
            volume: Some(0.5),
            cmds: crate::step_command::StepCommands::NONE,
        };
        let mut song = switching_steps(vec![note("C4"), held, note("D4")], &[(1, "soft")]);
        let played = song.run(3 * STEP);
        assert!(
            played.contains(&Action::SetVolume {
                voice: 1,
                volume: 0.25
            }),
            "the held blip note at blip's 0.5 × 0.5: {played:?}"
        );
        assert_eq!(note_volumes(&played), [0.5, 0.25]);
    }

    #[test]
    fn a_glide_into_another_instrument_starts_a_fresh_voice_from_the_old_pitch() {
        let mut song = switching_steps(vec![note("C4"), glide("D4"), glide("E4")], &[(1, "soft")]);
        let played = song.run(3 * STEP);
        let glides: Vec<_> = played
            .iter()
            .filter_map(|a| match a {
                Action::NoteOn { note, .. } if note.glide.is_some() => Some("fresh"),
                Action::GlideNote { .. } => Some("legato"),
                _ => None,
            })
            .collect();
        assert_eq!(glides, ["fresh", "legato"], "{played:?}");
        assert!(played.contains(&Action::NoteOff { voice: 1 }));
        assert_eq!(note_volumes(&played), [0.5, 0.25, 0.25]);
    }

    /// A chain of phrase A, `C4, D4` switching to `soft` (volume 0.25) on
    /// its last step, then phrase B playing `steps` on `blip` (0.5).
    fn after_soft(steps: Vec<Step>) -> Playing {
        let mut spec = one_row(60.0, false, &[("C4, D4", 1.0), ("C4", 1.0)]);
        spec.instruments.insert(
            "soft".into(),
            crate::audio_engine::InstrumentOpts {
                volume: Some(0.25),
                ..crate::song::tests::blip()
            },
        );
        spec.phrases.get_mut("p0").unwrap().step_instruments = vec![(1, "soft".into())];
        spec.phrases.get_mut("p1").unwrap().steps = steps;
        spec.chains
            .insert("c0".into(), vec!["p0".into(), "p1".into()]);
        spec.rows = vec![vec![Some("c0".into())]];
        Playing::of(compile(spec).unwrap())
    }

    #[test]
    fn a_tie_opening_a_phrase_scales_the_held_notes_own_instrument() {
        let held = Step::Tie {
            volume: Some(0.5),
            cmds: crate::step_command::StepCommands::NONE,
        };
        let mut song = after_soft(vec![held]);
        let played = song.run(3 * STEP);
        assert!(
            played.contains(&Action::SetVolume {
                voice: 2,
                volume: 0.125
            }),
            "the held soft note at soft's 0.25 × 0.5: {played:?}"
        );
    }

    #[test]
    fn a_glide_opening_a_phrase_on_another_instrument_starts_a_fresh_voice() {
        let mut song = after_soft(vec![glide("E4")]);
        let played = song.run(3 * STEP);
        assert!(
            played.contains(&Action::NoteOff { voice: 2 }),
            "the soft note is released: {played:?}"
        );
        assert!(
            !played.iter().any(|a| matches!(a, Action::GlideNote { .. })),
            "no legato from soft into blip: {played:?}"
        );
        assert_eq!(note_volumes(&played), [0.5, 0.25, 0.5]);
    }

    #[test]
    fn tracks_at_two_three_and_four_steps_a_beat_start_their_steps_on_exact_samples() {
        // 70 bpm at 48 kHz: a beat is 41 142.857 samples.
        let song = compile(one_row(
            70.0,
            true,
            &[("C2,C2", 2.0), ("E4,E4,E4", 3.0), ("G5,G5,G5,G5", 4.0)],
        ))
        .unwrap();
        let played = onsets(&song, 123_430);
        assert_eq!(
            at(&played, "C2"),
            [0, 20_571, 41_143, 61_714, 82_286, 102_857, 123_429]
        );
        assert_eq!(
            at(&played, "E4"),
            [
                0, 13_714, 27_429, 41_143, 54_857, 68_571, 82_286, 96_000, 109_714, 123_429
            ]
        );
        assert_eq!(
            at(&played, "G5"),
            [
                0, 10_286, 20_571, 30_857, 41_143, 51_429, 61_714, 72_000, 82_286, 92_571, 102_857,
                113_143, 123_429
            ]
        );
    }

    /// `TPO` sets the song's tempo, on every track (ADR 0028).
    mod tempo {
        use super::*;
        use crate::step_command::StepCommand;

        /// A step at 120 bpm, one step a beat: half a 60 bpm one.
        const FAST: u64 = STEP / 2;

        /// `step` with step command `text`.
        fn with(step: Step, text: &str) -> Step {
            let cmd = Some(StepCommand::parse(text, step.kind()).unwrap());
            step.with_cmds(crate::step_command::StepCommands::one(cmd))
        }

        /// A one-row song at `bpm`: a track per (steps, steps_per_beat),
        /// with `commands` (track, step, command) on its steps.
        fn song(
            bpm: f32,
            looping: bool,
            tracks: &[(&str, f32)],
            commands: &[(usize, usize, &str)],
        ) -> Song {
            let mut spec = one_row(bpm, looping, tracks);
            for (track, step, text) in commands {
                let steps = &mut spec.phrases.get_mut(&format!("p{track}")).unwrap().steps;
                steps[*step] = with(steps[*step], text);
            }
            compile(spec).unwrap()
        }

        /// Runs `song` for `samples` samples: each note-on's sample, pitch
        /// and the tempo its synced LFOs take.
        fn played(player: &mut SongPlayer, song: &Song, samples: u64) -> Vec<(u64, f32, f32)> {
            let mut voices = 0;
            let mut out = Vec::new();
            for sample in 0..samples {
                player.tick(
                    song,
                    &mut || {
                        voices += 1;
                        voices
                    },
                    &mut |a| {
                        if let Action::NoteOn { note, .. } = a {
                            out.push((sample, note.patch.freq_hz.unwrap(), note.tempo_bpm));
                        }
                    },
                );
            }
            out
        }

        fn starts(notes: &[(u64, f32, f32)], note: &str) -> Vec<u64> {
            let pairs: Vec<(u64, f32)> = notes.iter().map(|(s, f, _)| (*s, *f)).collect();
            at(&pairs, note)
        }

        #[test]
        fn a_song_retimed_by_a_tpo_is_quiet_between_its_ticks() {
            let song = song(
                60.0,
                false,
                &[("C4,C4,C4,C4", 1.0), ("E4,E4,E4,E4,E4,E4,E4,E4", 2.0)],
                &[(0, 1, "TPO78")],
            );
            assert_quiet_holds(&song, 4 * STEP);
        }

        #[test]
        fn a_tpo_on_one_track_sets_the_tempo_of_every_track_from_its_step() {
            let song = song(
                60.0,
                false,
                &[("C4,C4,C4,C4", 1.0), ("E4,E4,E4,E4,E4,E4,E4,E4", 2.0)],
                &[(0, 1, "TPO78")],
            );
            let notes = played(&mut SongPlayer::new(3, &song), &song, 4 * STEP);
            assert_eq!(
                starts(&notes, "C4"),
                [0, STEP, STEP + FAST, STEP + 2 * FAST]
            );
            assert_eq!(
                starts(&notes, "E4"),
                [
                    0,
                    STEP / 2,
                    STEP,
                    STEP + FAST / 2,
                    STEP + FAST,
                    STEP + 3 * FAST / 2,
                    STEP + 2 * FAST,
                    STEP + 5 * FAST / 2
                ]
            );
        }

        #[test]
        fn a_tpo_on_a_step_cha_skips_sets_no_tempo() {
            use crate::step_command::{StepCommands, StepKind};
            let cmd = |text| Some(StepCommand::parse(text, StepKind::Note).unwrap());
            for (cha, want) in [("CHA00", 2 * STEP), ("CHAFF", STEP + FAST)] {
                let mut spec = one_row(60.0, false, &[("C4,E4,G4", 1.0)]);
                let steps = &mut spec.phrases.get_mut("p0").unwrap().steps;
                steps[1] = steps[1].with_cmds(StepCommands([cmd(cha), cmd("TPO78"), None]));
                let song = compile(spec).unwrap();
                let notes = played(&mut SongPlayer::new(3, &song), &song, 2 * STEP + 1);
                assert_eq!(starts(&notes, "G4"), [want], "{cha}");
            }
        }

        #[test]
        fn a_tpo_part_way_through_another_tracks_step_shortens_the_rest_of_it() {
            // Half a beat in, track 2 doubles the tempo: track 1's last
            // half beat takes a quarter of a 60 bpm beat, so both still
            // meet on the beat.
            let song = song(
                60.0,
                false,
                &[("C4,C4", 1.0), ("E4,E4,E4", 2.0)],
                &[(1, 1, "TPO78")],
            );
            let notes = played(&mut SongPlayer::new(3, &song), &song, 2 * STEP);
            assert_eq!(starts(&notes, "C4"), [0, STEP / 2 + FAST / 2]);
            assert_eq!(
                starts(&notes, "E4"),
                [0, STEP / 2, STEP / 2 + FAST / 2, STEP],
                "and starts again, a beat and a half in, to fill its row"
            );
        }

        #[test]
        fn tracks_retimed_by_a_tpo_stay_on_the_beat_without_drift() {
            // 70 bpm at 48 kHz, a beat 41 142.857 samples; a quarter beat
            // in, track 2's TPO5B makes it 91 bpm, a beat 31 648.352.
            let song = song(
                70.0,
                true,
                &[("C4,C4,C4", 3.0), ("E4,E4,E4,E4", 4.0)],
                &[(1, 1, "TPO5B")],
            );
            let notes = played(&mut SongPlayer::new(3, &song), &song, 41_143 + 31_649 * 60);
            let (tri, six) = (starts(&notes, "C4"), starts(&notes, "E4"));
            let tpo = 41_142.857_142_857 / 4.0;
            let fast_beat = 48_000.0 * 60.0 / 91.0;
            for b in 1..60 {
                let beat = (tpo + (b as f64 - 0.25) * fast_beat).round() as u64;
                assert!(tri.contains(&beat), "beat {b} at {beat} on the triplets");
                assert!(six.contains(&beat), "beat {b} at {beat} on the sixteenths");
            }
        }

        #[test]
        fn the_rightmost_tpo_on_a_tick_wins_and_every_note_on_it_takes_it() {
            // 0x1E is 30 bpm, 0x78 120.
            let song = song(
                60.0,
                false,
                &[("C4,C4,C4", 1.0), ("E4,E4,E4", 1.0)],
                &[(0, 1, "TPO1E"), (1, 1, "TPO78")],
            );
            let notes = played(&mut SongPlayer::new(3, &song), &song, STEP + FAST + 1);
            assert_eq!(starts(&notes, "C4"), [0, STEP, STEP + FAST]);
            assert_eq!(starts(&notes, "E4"), [0, STEP, STEP + FAST]);
            let tempos: Vec<f32> = notes.iter().map(|(.., bpm)| *bpm).collect();
            assert_eq!(tempos, [60.0, 60.0, 120.0, 120.0, 120.0, 120.0]);
        }

        #[test]
        fn the_tempo_holds_through_a_loop_and_a_fresh_play_starts_at_the_songs_bpm() {
            let song = song(
                60.0,
                true,
                &[("C4,C4", 1.0), ("E4", 1.0)],
                &[(0, 1, "TPO78")],
            );
            let mut player = SongPlayer::new(3, &song);
            let notes = played(&mut player, &song, STEP + 3 * FAST + 1);
            assert_eq!(
                starts(&notes, "E4"),
                [0, STEP, STEP + FAST, STEP + 2 * FAST, STEP + 3 * FAST]
            );
            let notes = played(&mut SongPlayer::new(3, &song), &song, STEP + 1);
            assert_eq!(starts(&notes, "E4"), [0, STEP], "back at 60 bpm");
        }
    }

    /// A `HOP` in a song ends its phrase (ADR 0035).
    mod hop {
        use super::*;
        use crate::step_command::{StepCommand, StepCommands};

        /// `song` with step command `text` on step `step` of phrase
        /// `phrase` (an index into its phrases, which are in name order).
        fn with(mut song: Song, phrase: usize, step: usize, text: &str) -> Song {
            let steps = &mut song.phrases[phrase].pattern.tracks[0].steps;
            let cmd = Some(StepCommand::parse(text, steps[step].kind()).unwrap());
            steps[step] = steps[step].with_cmds(StepCommands::one(cmd));
            song.recount_beats();
            song
        }

        /// A chain of phrase `a` then `b`, `b` four steps of its own, with
        /// `hop` on `a`'s step 1.
        fn a_then_b(looping: bool, hop: &str) -> Song {
            let song = arranged(
                looping,
                &[("a", "C4, D4, E4, F4", 1.0), ("b", "G4, A4, B4, C5", 1.0)],
                &[("ab", &[("a", 0.0), ("b", 0.0)])],
                &[&["ab"]],
            );
            with(song, 0, 1, hop)
        }

        #[test]
        fn a_song_with_hops_is_quiet_between_its_ticks() {
            for hop in ["HOP02", "HOP04", "HOPFF"] {
                assert_quiet_holds(&a_then_b(false, hop), 6 * STEP);
                assert_quiet_holds(&a_then_b(true, hop), 6 * STEP);
            }
        }

        #[test]
        fn after_its_step_the_track_plays_the_next_phrase_from_step_xx() {
            let song = a_then_b(false, "HOP02");
            let notes = onsets(&song, 5 * STEP);
            assert_eq!(at(&notes, "C4"), [0]);
            assert_eq!(at(&notes, "D4"), [STEP]);
            assert_eq!(
                at(&notes, "E4"),
                [0u64; 0],
                "a's steps after the HOP don't play"
            );
            assert_eq!(at(&notes, "B4"), [2 * STEP], "b from its step 2");
            assert_eq!(at(&notes, "C5"), [3 * STEP]);
            assert_eq!(notes.len(), 4, "{notes:?}");

            let mut playing = Playing::of(a_then_b(false, "HOP02"));
            playing.run(2 * STEP + 1);
            assert_eq!(playing.at(1), [Some((0, 1, 2))]);
        }

        #[test]
        fn a_hop_on_the_phrases_last_step_starts_the_next_phrase_from_step_xx() {
            let song = arranged(
                false,
                &[("a", "C4, D4", 1.0), ("b", "G4, A4, B4, C5", 1.0)],
                &[("ab", &[("a", 0.0), ("b", 0.0)])],
                &[&["ab"]],
            );
            let notes = onsets(&with(song, 0, 1, "HOP03"), 4 * STEP);
            assert_eq!(at(&notes, "C5"), [2 * STEP]);
            assert_eq!(at(&notes, "G4"), [0u64; 0]);
        }

        #[test]
        fn a_hop_past_the_next_phrases_end_starts_it_from_its_first_step() {
            let notes = onsets(&a_then_b(false, "HOP04"), 4 * STEP);
            assert_eq!(at(&notes, "E4"), [0u64; 0]);
            assert_eq!(at(&notes, "G4"), [2 * STEP]);
        }

        #[test]
        fn hopff_on_the_rows_longest_chain_ends_the_row_and_releases_its_note() {
            let mut playing = Playing::of(a_then_b(false, "HOPFF"));
            playing.run(2 * STEP);
            let released = playing.run(1);
            assert!(
                released.contains(&Action::NoteOff { voice: 2 }),
                "{released:?}"
            );
            assert_eq!(playing.at(1), [None]);
            assert!(playing.player.is_finished());
        }

        #[test]
        fn hopff_silences_its_track_until_the_row_ends() {
            let song = arranged(
                true,
                &[
                    ("a", "C4, D4, E4, F4", 1.0),
                    ("beat", "C2, C2, C2, C2", 1.0),
                ],
                &[("a", &[("a", 0.0)]), ("beat", &[("beat", 0.0)])],
                &[&["a", "beat"]],
            );
            let song = with(song, 0, 1, "HOPFF");
            let mut playing = Playing::of(song.clone());
            playing.run(2 * STEP + 1);
            assert_eq!(playing.at(2)[0], None, "silent for the rest of its row");
            assert_eq!(playing.player.row(), Some(0));
            let notes = onsets(&song, 12 * STEP);
            assert_eq!(
                at(&notes, "C4"),
                [0, 4 * STEP, 8 * STEP],
                "and back on each new row"
            );
            assert_eq!(at(&notes, "E4"), [0u64; 0]);
            assert_eq!(at(&notes, "C2").len(), 12, "the other track plays on");
        }

        #[test]
        fn a_hop_in_a_chains_last_entry_starts_the_chain_again_at_step_xx() {
            let song = arranged(
                false,
                &[
                    ("a", "C4, D4, E4, F4", 1.0),
                    ("beat", "C2,C2,C2,C2,C2,C2", 1.0),
                ],
                &[("a", &[("a", 0.0)]), ("beat", &[("beat", 0.0)])],
                &[&["a", "beat"]],
            );
            let notes = onsets(&with(song, 0, 1, "HOP02"), 7 * STEP);
            assert_eq!(at(&notes, "C4"), [0, 4 * STEP]);
            assert_eq!(at(&notes, "D4"), [STEP, 5 * STEP]);
            assert_eq!(at(&notes, "E4"), [2 * STEP], "from step 2, within its row");
            assert_eq!(at(&notes, "F4"), [3 * STEP]);
            assert_eq!(at(&notes, "C2").len(), 6, "the row ends after six beats");
        }

        #[test]
        fn a_rows_length_counts_its_chains_hops() {
            // `a` hops off its step 1 into `b` at step 0: 2 + 4 beats.
            let song = arranged(
                false,
                &[
                    ("a", "C4, D4, E4, F4", 1.0),
                    ("b", "G4, A4, B4, C5", 1.0),
                    ("beat", "C2,C2,C2,C2,C2", 1.0),
                    ("next", "D2", 1.0),
                ],
                &[
                    ("ab", &[("a", 0.0), ("b", 0.0)]),
                    ("beat", &[("beat", 0.0)]),
                    ("next", &[("next", 0.0)]),
                ],
                &[&["ab", "beat"], &["next"]],
            );
            let notes = onsets(&with(song, 0, 1, "HOP00"), 8 * STEP);
            assert_eq!(at(&notes, "D2"), [6 * STEP]);
            assert_eq!(
                at(&notes, "C2"),
                [0, STEP, 2 * STEP, 3 * STEP, 4 * STEP, 5 * STEP]
            );
        }

        #[test]
        fn a_looping_one_phrase_song_starts_its_row_again_from_step_0() {
            let song = arranged(
                true,
                &[("a", "C4, D4, E4, F4", 1.0)],
                &[("a", &[("a", 0.0)])],
                &[&["a"]],
            );
            let notes = onsets(&with(song, 0, 2, "HOP01"), 7 * STEP);
            assert_eq!(at(&notes, "C4"), [0, 3 * STEP, 6 * STEP]);
            assert_eq!(at(&notes, "D4"), [STEP, 4 * STEP]);
            assert_eq!(at(&notes, "E4"), [2 * STEP, 5 * STEP]);
            assert_eq!(at(&notes, "F4"), [0u64; 0]);
        }
    }
}
