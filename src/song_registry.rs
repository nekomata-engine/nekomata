//! The game-thread side of song playback. Compiled songs live here by
//! handle; playing one hands a
//! [`SongPlayer`] and a copy of the song to the mixer, which keeps time and
//! sounds the steps on the audio thread (ADR 0017, ADR 0028). A stop is an
//! event through the audio engine's ring; each track's position and a
//! song's end come back from atomics the mixer publishes. The pause
//! menu's and the background's pause of music sequencing
//! ([`AudioEngine::set_sequencing_paused`](crate::audio_engine::AudioEngine::set_sequencing_paused))
//! stops songs too.
//!
//! The mixer can't allocate or free, so what it's handed stays owned here
//! and is freed through the [`MixerHandoff`] once the engine reports it
//! has applied the event that let go of it.

use crate::audio_engine::{Event, MAX_SONGS, engine};
use crate::mixer_handoff::MixerHandoff;
use crate::song::{MAX_TRACKS, Song, SongHandle};
use crate::song_player::{SongPlayer, TrackPosition};
use std::collections::HashMap;
use std::sync::Mutex;

lazy_static::lazy_static! {
    static ref SONG_REGISTRY: Mutex<SongRegistry> = Mutex::new(SongRegistry::new());
}

/// A compiled song.
struct Compiled {
    song: Song,
    /// The row every track starts on.
    start_row: usize,
    /// What the mixer holds, while it plays.
    live: Option<Live>,
}

impl Compiled {
    /// The row it starts on: the first that takes time from the one it
    /// was played from.
    fn start_row(&self) -> Option<usize> {
        self.song.settle(Some(self.start_row))
    }
}

/// What a playing song has handed the mixer.
struct Live {
    slot: usize,
    player: *mut SongPlayer,
    song: *mut Song,
}

struct SongRegistry {
    songs: HashMap<u64, Compiled>,
    next_id: u64,
    /// Which song plays in each mixer slot.
    slots: [Option<u64>; MAX_SONGS],
    mixer: MixerHandoff,
}

// SAFETY: the raw pointers are the registry's own allocations, shared only
// with the mixer under the hand-off rules above.
unsafe impl Send for SongRegistry {}

impl SongRegistry {
    fn new() -> Self {
        Self {
            songs: HashMap::new(),
            next_id: SongHandle::FIRST_ID,
            slots: [None; MAX_SONGS],
            mixer: MixerHandoff::new(),
        }
    }

    fn add(&mut self, song: Song) -> SongHandle {
        let id = self.next_id;
        self.next_id += 1;
        self.songs.insert(
            id,
            Compiled {
                song,
                start_row: 0,
                live: None,
            },
        );
        SongHandle::new(id)
    }

    /// Starts a song from `row`: Ok(false) for an unknown handle or no
    /// free slot, an error for a row it doesn't have.
    fn play(&mut self, handle: SongHandle, row: usize) -> Result<bool, String> {
        let id = handle.id();
        let Some(compiled) = self.songs.get_mut(&id) else {
            return Ok(false);
        };
        compiled.song.check_row(row)?;
        if compiled.live.is_some() {
            return Ok(true);
        }
        let Some(slot) = self.slots.iter().position(Option::is_none) else {
            crate::msg::warn!("song.play: {MAX_SONGS} songs are already playing; stop one first");
            return Ok(false);
        };
        compiled.start_row = row;
        let player = Box::new(SongPlayer::starting_at(id, &compiled.song, row));
        let player = Box::into_raw(player);
        let song = Box::into_raw(Box::new(compiled.song.clone()));
        compiled.live = Some(Live { slot, player, song });
        self.slots[slot] = Some(id);
        self.post(Event::SongStart { slot, player, song });
        Ok(true)
    }

    /// Queues a jump to `row` for a playing song. Nothing for an unknown
    /// handle or a song not playing; an error for a row it doesn't have.
    fn jump(&mut self, handle: SongHandle, row: usize) -> Result<(), String> {
        let id = handle.id();
        let Some(compiled) = self.songs.get(&id) else {
            return Ok(());
        };
        compiled.song.check_row(row)?;
        if let Some(live) = &compiled.live {
            let slot = live.slot;
            self.post(Event::SongJump { slot, id, row });
        }
        Ok(())
    }

    fn stop(&mut self, handle: SongHandle) -> bool {
        let id = handle.id();
        let Some(compiled) = self.songs.remove(&id) else {
            return false;
        };
        if let Some(live) = compiled.live {
            self.slots[live.slot] = None;
            self.post(Event::SongStop {
                slot: live.slot,
                id,
            });
            self.retire(live);
        }
        true
    }

    fn stop_all(&mut self) {
        let ids: Vec<u64> = self.songs.keys().copied().collect();
        for id in ids {
            self.stop(SongHandle::new(id));
        }
    }

    /// Takes the songs the mixer ended (a stop marker, or past the last
    /// row), forgetting them, and frees
    /// what the mixer has let go of.
    fn poll(&mut self) -> Vec<SongHandle> {
        let mut ended = Vec::new();
        for slot in 0..MAX_SONGS {
            let Some(id) = engine().take_song_ended(slot) else {
                continue;
            };
            // A song stopped here before the mixer ended it is gone
            // already, and the slot may hold another.
            if self.slots[slot] != Some(id) {
                continue;
            }
            self.slots[slot] = None;
            if let Some(Compiled {
                live: Some(live), ..
            }) = self.songs.remove(&id)
            {
                self.retire(live);
            }
            ended.push(SongHandle::new(id));
        }
        self.mixer.pump();
        ended
    }

    fn position(&self, handle: SongHandle, track: usize) -> Option<TrackPosition> {
        let id = handle.id();
        let compiled = self.songs.get(&id)?;
        if track >= MAX_TRACKS {
            return None;
        }
        let live = compiled.live.as_ref()?;
        engine()
            .song_position(live.slot, id, track)
            .unwrap_or_else(|| {
                // Until the mixer has it, the song is where it starts.
                let row = compiled.start_row()?;
                compiled.song.phrase_at(track, row, 0)?;
                Some(TrackPosition {
                    row,
                    entry: 0,
                    step: 0,
                })
            })
    }

    /// The row a song is on: `None` for an unknown handle, a song not
    /// playing, and once it has ended.
    fn row(&self, handle: SongHandle) -> Option<usize> {
        let id = handle.id();
        let compiled = self.songs.get(&id)?;
        let live = compiled.live.as_ref()?;
        engine()
            .song_row(live.slot, id)
            .unwrap_or_else(|| compiled.start_row())
    }

    /// Queues `ev` for the mixer and sends what fits.
    fn post(&mut self, ev: Event) {
        self.mixer.post(ev);
    }

    /// Frees what `live` handed the mixer once the mixer is done with it:
    /// after it applies every event sent so far.
    fn retire(&mut self, live: Live) {
        // SAFETY: the registry's own boxes, retired once, which the events
        // posted so far take from the mixer.
        unsafe {
            self.mixer.retire(live.player);
            self.mixer.retire(live.song);
        }
    }
}

/// Registers a compiled song and returns its handle. It doesn't play until
/// [`play`].
pub fn add(song: Song) -> SongHandle {
    SONG_REGISTRY.lock().unwrap().add(song)
}

/// Starts a song from its first row; a playing song plays on.
/// False on an unknown handle, or when [`MAX_SONGS`] songs already play.
pub fn play(handle: SongHandle) -> bool {
    // Every song has row 0.
    SONG_REGISTRY
        .lock()
        .unwrap()
        .play(handle, 0)
        .unwrap_or(false)
}

/// Starts a song from row `row` (from 0), as `song.play` does and the
/// song editor plays from its cursor's row: each track with a chain there
/// starts on it, the others are silent for the row (see
/// [`SongPlayer::starting_at`]). A playing song plays on. An error for a
/// row the song doesn't have, naming its row count; Ok(false) as
/// [`play`]'s false.
pub fn play_row(handle: SongHandle, row: usize) -> Result<bool, String> {
    SONG_REGISTRY.lock().unwrap().play(handle, row)
}

/// Moves a playing song to row `row` (from 0) when its playing row ends,
/// in place of that row's loop back and stop markers; `row`'s own markers
/// apply after it. A second jump before then replaces the first. Nothing
/// for an unknown handle or a song not playing; an error for a row the
/// song doesn't have, naming its row count.
pub fn jump(handle: SongHandle, row: usize) -> Result<(), String> {
    SONG_REGISTRY.lock().unwrap().jump(handle, row)
}

/// Stops a song and forgets its handle. The mixer releases its voices.
/// False on an unknown handle.
pub fn stop(handle: SongHandle) -> bool {
    SONG_REGISTRY.lock().unwrap().stop(handle)
}

/// Stops every song and forgets every handle: a reset and a live reload
/// call it, so a song never plays on under its edited copy.
pub fn stop_all() {
    SONG_REGISTRY.lock().unwrap().stop_all()
}

/// Call once a frame: returns the songs that ended since (their
/// handles are gone), and frees what the mixer let go of. Timing doesn't
/// depend on it.
pub fn poll() -> Vec<SongHandle> {
    SONG_REGISTRY.lock().unwrap().poll()
}

/// Where `track` (0 to 7) of a song is: `None` for an unknown handle, a
/// song not playing, a track silent on its row (an empty song cell or a
/// `HOPFF`), and once the song has ended. [`row`] gives the row of a silent track.
pub fn position(handle: SongHandle, track: usize) -> Option<TrackPosition> {
    SONG_REGISTRY.lock().unwrap().position(handle, track)
}

/// The row a song is on (from 0), every track's: `None` for an unknown
/// handle, a song not playing, and once the song has ended.
pub fn row(handle: SongHandle) -> Option<usize> {
    SONG_REGISTRY.lock().unwrap().row(handle)
}

/// The song a handle plays, as compiled: lets tests check what
/// `song.compile` built.
#[cfg(test)]
pub(crate) fn compiled(handle: SongHandle) -> Option<Song> {
    let registry = SONG_REGISTRY.lock().unwrap();
    registry.songs.get(&handle.id()).map(|e| e.song.clone())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::audio_engine::lock_engine_for_test;
    use crate::song::compile;
    use crate::song::tests::one_row;

    /// Samples in one step at 60 bpm, one step a beat.
    const STEP: usize = crate::synth::SAMPLE_RATE as usize;

    /// Renders `frames` frames of the global engine in buffer-sized chunks,
    /// polling between them as the game loop would. The songs that ended.
    pub(crate) fn run(frames: usize) -> Vec<SongHandle> {
        let mut ended = Vec::new();
        let mut left = frames;
        while left > 0 {
            let n = left.min(512);
            let _ = engine().render_for_test(n);
            ended.extend(poll());
            left -= n;
        }
        ended
    }

    /// How many voices song `id` holds.
    fn held(handle: SongHandle) -> usize {
        engine()
            .held_voices()
            .into_iter()
            .filter(|(owner, _)| *owner == handle.id())
            .count()
    }

    fn reset() {
        engine().install_part_renderers_for_test();
        stop_all();
        engine().set_sequencing_paused(false);
        let _ = run(STEP / 4);
    }

    /// A one-row song at 60 bpm whose notes hold until released.
    fn song(tracks: &[(&str, f32)], looping: bool) -> SongHandle {
        let mut spec = one_row(60.0, looping, tracks);
        let blip = spec.instruments.get_mut("blip").unwrap();
        let part = blip.parts[0].as_mut().unwrap();
        part.shape = Some(1); // ADSR: held until released
        part.sustain = Some(0.8);
        add(compile(spec).unwrap())
    }

    fn step_of(handle: SongHandle, track: usize) -> Option<usize> {
        position(handle, track).map(|at| at.step)
    }

    #[test]
    fn a_playing_song_keeps_time_in_the_mixer_and_reports_each_tracks_step() {
        let _guard = lock_engine_for_test();
        reset();
        let s = song(&[("C4, D4", 1.0), ("E4, F4, G4", 2.0)], true);
        assert!(play(s));
        assert_eq!(
            (step_of(s, 0), step_of(s, 1), step_of(s, 2)),
            (Some(0), Some(0), None),
            "where it starts, before the mixer has it"
        );
        // Two and a half beats with no game frames at all.
        for _ in 0..5 {
            let _ = engine().render_for_test(STEP / 2);
        }
        let _ = engine().render_for_test(100);
        assert_eq!(step_of(s, 0), Some(0), "the row's second pass");
        assert_eq!(step_of(s, 1), Some(1), "the second step of three, again");
        assert_eq!(held(s), 2, "both tracks sound");
        reset();
    }

    #[test]
    fn a_compiled_song_never_played_is_on_no_row_and_no_step() {
        let _guard = lock_engine_for_test();
        reset();
        let s = song(&[("C4, D4", 1.0)], true);
        assert_eq!(row(s), None);
        assert_eq!(position(s, 0), None);
        let _ = run(STEP / 2);
        assert_eq!(
            (row(s), position(s, 0)),
            (None, None),
            "it still isn't playing"
        );
        assert!(play(s));
        assert_eq!(row(s), Some(0));
        reset();
    }

    #[test]
    fn a_song_played_from_a_row_reports_each_track_from_there() {
        let _guard = lock_engine_for_test();
        reset();
        let mut spec = one_row(60.0, true, &[("C4, D4", 1.0), ("E4", 1.0)]);
        spec.rows.push(vec![None, Some("c1".into())]);
        let s = add(compile(spec).unwrap());
        let row_entry = |t| position(s, t).map(|p| (p.row, p.entry));
        assert_eq!(play_row(s, 1), Ok(true));
        assert_eq!((row_entry(0), row_entry(1)), (None, Some((1, 0))));
        let _ = run(STEP / 2);
        assert_eq!((row_entry(0), row_entry(1)), (None, Some((1, 0))));
        reset();
    }

    #[test]
    fn stop_releases_a_song_and_forgets_its_handle() {
        let _guard = lock_engine_for_test();
        reset();
        let s = song(&[("C4", 1.0)], true);
        assert!(play(s));
        let _ = run(STEP / 4);
        assert_eq!(held(s), 1);
        assert!(stop(s));
        let _ = run(STEP / 4);
        assert_eq!(held(s), 0);
        assert_eq!(position(s, 0), None);
        assert!(!play(s), "the handle is gone");
        reset();
    }

    #[test]
    fn a_song_ends_after_its_last_row_and_its_handle_goes() {
        let _guard = lock_engine_for_test();
        reset();
        let s = song(&[("C4", 1.0), ("E4, F4", 1.0)], false);
        assert!(play(s));
        assert!(run(STEP + STEP / 2).is_empty());
        assert_eq!((step_of(s, 0), step_of(s, 1)), (Some(0), Some(1)));
        assert_eq!(row(s), Some(0));
        assert_eq!(run(STEP), vec![s], "the song has ended");
        assert_eq!(held(s), 0);
        assert_eq!(position(s, 1), None);
        assert_eq!(row(s), None);
        reset();
    }

    #[test]
    fn a_track_falling_silent_between_the_other_tracks_steps_reports_it_at_once() {
        let _guard = lock_engine_for_test();
        reset();
        // Track 0's HOPFF silences it half a beat in, mid-way through
        // track 1's step.
        let mut spec = one_row(60.0, false, &[("C4, D4", 2.0), ("E4, F4", 1.0)]);
        let steps = &mut spec.phrases.get_mut("p0").unwrap().steps;
        let cmd = crate::step_command::StepCommand::parse("HOPFF", steps[0].kind()).unwrap();
        steps[0] = steps[0].with_cmds(crate::step_command::StepCommands::one(Some(cmd)));
        let s = add(compile(spec).unwrap());
        assert!(play(s));
        let _ = run(STEP / 4);
        assert_eq!((step_of(s, 0), step_of(s, 1)), (Some(0), Some(0)));
        let _ = run(STEP / 2);
        assert_eq!((step_of(s, 0), step_of(s, 1)), (None, Some(0)));
        assert_eq!(row(s), Some(0), "the song plays on");
        reset();
    }

    #[test]
    fn at_most_eight_songs_play_and_a_ninth_fails() {
        let _guard = lock_engine_for_test();
        reset();
        for _ in 0..MAX_SONGS {
            assert!(play(song(&[("-", 1.0)], true)));
        }
        let ninth = song(&[("-", 1.0)], true);
        assert!(!play(ninth));
        stop_all();
        assert!(!play(ninth), "stop_all forgets every handle");
        assert!(play(song(&[("-", 1.0)], true)), "a slot is free again");
        reset();
    }

    #[test]
    fn pausing_every_clock_stops_songs_too() {
        let _guard = lock_engine_for_test();
        reset();
        let s = song(&[("C4, D4, E4", 1.0)], true);
        assert!(play(s));
        let _ = run(STEP / 2);
        engine().set_sequencing_paused(true);
        let _ = run(3 * STEP);
        assert_eq!(step_of(s, 0), Some(0), "the clock stood still");
        engine().set_sequencing_paused(false);
        let _ = run(STEP);
        assert_eq!(step_of(s, 0), Some(1));
        reset();
    }
}
