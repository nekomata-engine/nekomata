//! One playing **song**, on the audio side: a [`PatternPlayer`] per track,
//! each playing its phrase (a one-track pattern) on its own pattern clock
//! at the phrase's step rate and the song's tempo. Every clock starts on the
//! same sample and counts output samples, so the tracks' steps start on
//! their exact samples and always meet on the beat (ADR 0017, ADR 0028).
//!
//! A track plays the phrase of its first row's chain's first entry: with
//! `loop` it repeats it on its own length, without it falls silent at its
//! end, and the song has ended once every track has.
//!
//! Pure and allocation-free once built, like [`PatternPlayer`]: the main
//! thread builds it and hands it to the mixer, which ticks it once a sample.

use crate::pattern_player::{Action, PatternPlayer};
use crate::song::{MAX_TRACKS, Song};

/// Where a track is in its song: its row, the entry of that row's chain,
/// and the step of that entry's phrase, all from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackPosition {
    pub row: usize,
    pub entry: usize,
    pub step: usize,
}

/// One track of a playing song: where it is, and the player of the phrase
/// it plays there. `None` once the track is silent.
#[derive(Debug)]
struct TrackPlayer {
    row: usize,
    entry: usize,
    player: PatternPlayer,
}

/// A playing song's tracks.
#[derive(Debug)]
pub struct SongPlayer {
    /// The song's handle id; voices it starts carry it as their owner.
    id: u64,
    tracks: [Option<TrackPlayer>; MAX_TRACKS],
    finished: bool,
}

impl SongPlayer {
    /// A player for `song`, about to start every track's first step.
    /// Allocates: build it on the main thread.
    pub fn new(id: u64, song: &Song) -> Self {
        let tracks = std::array::from_fn(|track| {
            let phrase = song.phrase_at(track, 0, 0)?;
            Some(TrackPlayer {
                row: 0,
                entry: 0,
                player: PatternPlayer::new(id, &phrase.pattern, 0),
            })
        });
        let mut player = Self {
            id,
            tracks,
            finished: false,
        };
        player.finished = player.tracks.iter().all(Option::is_none);
        player
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    /// Where `track` is: `None` for a track with no chain and one that has
    /// fallen silent.
    pub fn position(&self, track: usize) -> Option<TrackPosition> {
        let t = self.tracks.get(track)?.as_ref()?;
        Some(TrackPosition {
            row: t.row,
            entry: t.entry,
            step: t.player.track_row(0).unwrap_or(t.player.current_step()),
        })
    }

    /// Every track has fallen silent: a one-shot song has ended.
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Advances one output sample on every track, sending what to sound to
    /// `emit`; `next_voice` hands out fresh voice ids. True when a step
    /// started on any track, so a position moved. Doesn't allocate.
    pub fn tick(
        &mut self,
        song: &Song,
        next_voice: &mut impl FnMut() -> u32,
        emit: &mut impl FnMut(Action),
    ) -> bool {
        if self.finished {
            return false;
        }
        let mut started = false;
        for (track, slot) in self.tracks.iter_mut().enumerate() {
            let Some(t) = slot else { continue };
            let Some(phrase) = song.phrase_at(track, t.row, t.entry) else {
                *slot = None;
                continue;
            };
            started |= t.player.tick(&phrase.pattern, next_voice, emit);
            if t.player.is_finished() {
                *slot = None;
            }
        }
        self.finished = self.tracks.iter().all(Option::is_none);
        started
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

    #[test]
    fn a_looping_song_repeats_each_tracks_phrase_on_its_own_length() {
        let mut song = Playing::new(&[("C4, D4", 1.0), ("E4, F4, G4", 1.0)], true);
        assert_eq!(song.steps(), [Some(0), Some(0), None], "before it plays");
        let mut seen = Vec::new();
        for _ in 0..7 {
            song.run(STEP);
            seen.push(song.steps());
        }
        let col = |t: usize| seen.iter().map(|s| s[t].unwrap()).collect::<Vec<_>>();
        assert_eq!(col(0), [0, 1, 0, 1, 0, 1, 0]);
        assert_eq!(col(1), [0, 1, 2, 0, 1, 2, 0]);
        assert!(!song.player.is_finished());
        let at = song.player.position(1).unwrap();
        assert_eq!((at.row, at.entry), (0, 0));
    }

    #[test]
    fn a_one_shot_track_falls_silent_at_its_end_and_the_song_ends_with_the_last() {
        let mut song = Playing::new(&[("C4, D4", 1.0), ("E4, F4, G4, A4", 1.0)], false);
        song.run(2 * STEP);
        assert_eq!(song.steps()[..2], [Some(1), Some(1)]);
        let released = song.run(STEP);
        assert_eq!(
            song.steps()[..2],
            [None, Some(2)],
            "the short track is silent"
        );
        assert!(
            released.contains(&Action::NoteOff { voice: 3 }),
            "its last note is released: {released:?}"
        );
        song.run(STEP);
        assert!(!song.player.is_finished());
        song.run(STEP);
        assert_eq!(song.steps()[..2], [None, None]);
        assert!(song.player.is_finished(), "every track is silent");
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
                cmd: Some(cmd.unwrap()),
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
            cmd: None,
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

    #[test]
    fn tracks_at_two_three_and_four_steps_a_beat_start_their_steps_on_exact_samples() {
        // 70 bpm at 48 kHz: a beat is 41 142.857 samples.
        let song = compile(one_row(
            70.0,
            true,
            &[("C2", 2.0), ("E4", 3.0), ("G5", 4.0)],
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
}
