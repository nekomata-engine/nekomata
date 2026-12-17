//! The game-thread side of song playback, as `pattern_registry` is for
//! patterns. Compiled songs live here by handle; playing one hands a
//! [`SongPlayer`] and a copy of the song to the mixer, which keeps time and
//! sounds the steps on the audio thread (ADR 0017, ADR 0028). A stop is an
//! event through the audio engine's ring; each track's position and a
//! one-shot's end come back from atomics the mixer publishes. The pause
//! menu's and the background's pause of music sequencing
//! ([`AudioEngine::set_sequencing_paused`](crate::audio_engine::AudioEngine::set_sequencing_paused))
//! stops songs too.
//!
//! The mixer can't allocate or free, so what it's handed stays owned here
//! and is freed once the engine reports it has applied the event that let
//! go of it.

use crate::audio_engine::{Event, MAX_SONGS, engine};
use crate::song::{MAX_TRACKS, Song};
use crate::song_player::{SongPlayer, TrackPosition};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

lazy_static::lazy_static! {
    static ref SONG_REGISTRY: Mutex<SongRegistry> = Mutex::new(SongRegistry::new());
}

/// Song handles count up from here, so a song's voices never share an
/// owner with a pattern's (whose handles count up from 1).
const FIRST_ID: u64 = 1 << 32;

/// A compiled song.
struct Entry {
    song: Song,
    /// What the mixer holds, while it plays.
    live: Option<Live>,
}

/// What a playing song has handed the mixer.
struct Live {
    slot: usize,
    player: *mut SongPlayer,
    song: *mut Song,
}

/// Memory the mixer let go of, freed once it has applied the event numbered
/// `after`. `None` until the events queued before it reach the ring.
struct Retired {
    after: Option<usize>,
    player: *mut SongPlayer,
    song: *mut Song,
}

struct SongRegistry {
    entries: HashMap<u64, Entry>,
    next_id: u64,
    /// Which song plays in each mixer slot.
    slots: [Option<u64>; MAX_SONGS],
    /// Events waiting for room in the ring, oldest first. Never dropped:
    /// they carry memory the mixer must get or let go of.
    outbox: VecDeque<Event>,
    /// The sequence number of the last event this registry got into the ring.
    last_posted: Option<usize>,
    retired: Vec<Retired>,
}

// SAFETY: the raw pointers are the registry's own allocations, shared only
// with the mixer under the hand-off rules above.
unsafe impl Send for SongRegistry {}

impl SongRegistry {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            next_id: FIRST_ID,
            slots: [None; MAX_SONGS],
            outbox: VecDeque::new(),
            last_posted: None,
            retired: Vec::new(),
        }
    }

    fn add(&mut self, song: Song) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.entries.insert(id, Entry { song, live: None });
        id
    }

    fn play(&mut self, id: u64) -> bool {
        let Some(entry) = self.entries.get_mut(&id) else {
            return false;
        };
        if entry.live.is_some() {
            return true;
        }
        let Some(slot) = self.slots.iter().position(Option::is_none) else {
            crate::msg::warn!("song.play: {MAX_SONGS} songs are already playing; stop one first");
            return false;
        };
        let player = Box::into_raw(Box::new(SongPlayer::new(id, &entry.song)));
        let song = Box::into_raw(Box::new(entry.song.clone()));
        entry.live = Some(Live { slot, player, song });
        self.slots[slot] = Some(id);
        self.post(Event::SongStart { slot, player, song });
        true
    }

    fn stop(&mut self, id: u64) -> bool {
        let Some(entry) = self.entries.remove(&id) else {
            return false;
        };
        if let Some(live) = entry.live {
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
        let ids: Vec<u64> = self.entries.keys().copied().collect();
        for id in ids {
            self.stop(id);
        }
    }

    /// Takes the one-shot songs the mixer ended, forgetting them, and frees
    /// what the mixer has let go of.
    fn poll(&mut self) -> Vec<u64> {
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
            if let Some(Entry {
                live: Some(live), ..
            }) = self.entries.remove(&id)
            {
                self.retire(live);
            }
            ended.push(id);
        }
        self.flush();
        self.free_retired();
        ended
    }

    fn position(&self, id: u64, track: usize) -> Option<TrackPosition> {
        let entry = self.entries.get(&id)?;
        if track >= MAX_TRACKS {
            return None;
        }
        // Until the mixer has it, the song is where it starts.
        let start = entry.song.phrase_at(track, 0, 0).map(|_| TrackPosition {
            row: 0,
            entry: 0,
            step: 0,
        });
        match &entry.live {
            Some(live) => engine()
                .song_position(live.slot, id, track)
                .unwrap_or(start),
            None => start,
        }
    }

    /// Queues `ev` for the mixer and sends what fits.
    fn post(&mut self, ev: Event) {
        self.outbox.push_back(ev);
        self.flush();
        self.free_retired();
    }

    fn flush(&mut self) {
        while let Some(&ev) = self.outbox.front() {
            let Some(seq) = engine().post_counted(ev) else {
                return;
            };
            self.outbox.pop_front();
            self.last_posted = Some(seq);
        }
        for r in self.retired.iter_mut().filter(|r| r.after.is_none()) {
            r.after = self.last_posted;
        }
    }

    /// Frees what `live` handed the mixer once the mixer is done with it:
    /// after it applies every event sent so far.
    fn retire(&mut self, live: Live) {
        let after = if self.outbox.is_empty() {
            self.last_posted
        } else {
            None
        };
        self.retired.push(Retired {
            after,
            player: live.player,
            song: live.song,
        });
    }

    fn free_retired(&mut self) {
        self.retired.retain(|r| {
            let done = r.after.is_some_and(|seq| engine().has_applied(seq));
            if done {
                // SAFETY: allocated by `Box::into_raw` here, and the mixer
                // has applied the event that let go of it.
                unsafe {
                    drop(Box::from_raw(r.player));
                    drop(Box::from_raw(r.song));
                }
            }
            !done
        });
    }
}

/// Registers a compiled song and returns its handle. It doesn't play until
/// [`play`].
pub fn add(song: Song) -> u64 {
    SONG_REGISTRY.lock().unwrap().add(song)
}

/// Starts a song from the start of every track; a playing song plays on.
/// False on an unknown handle, or when [`MAX_SONGS`] songs already play.
pub fn play(id: u64) -> bool {
    SONG_REGISTRY.lock().unwrap().play(id)
}

/// Stops a song and forgets its handle. The mixer releases its voices.
/// False on an unknown handle.
pub fn stop(id: u64) -> bool {
    SONG_REGISTRY.lock().unwrap().stop(id)
}

/// Stops every song and forgets every handle: a reset and a live reload
/// call it, so a song never plays on under its edited copy.
pub fn stop_all() {
    SONG_REGISTRY.lock().unwrap().stop_all()
}

/// Call once a frame: returns the one-shot songs that ended since (their
/// handles are gone), and frees what the mixer let go of. Timing doesn't
/// depend on it.
pub fn poll() -> Vec<u64> {
    SONG_REGISTRY.lock().unwrap().poll()
}

/// Where `track` (0 to 7) of a song is: `None` for an unknown handle, a
/// track with no chain, and a one-shot track that has fallen silent.
pub fn position(id: u64, track: usize) -> Option<TrackPosition> {
    SONG_REGISTRY.lock().unwrap().position(id, track)
}

/// The song a handle plays, as compiled: lets tests check what
/// `song.compile` built.
#[cfg(test)]
pub(crate) fn compiled(id: u64) -> Option<Song> {
    let registry = SONG_REGISTRY.lock().unwrap();
    registry.entries.get(&id).map(|e| e.song.clone())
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
    fn run(frames: usize) -> Vec<u64> {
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
    fn held(id: u64) -> usize {
        engine()
            .held_voices()
            .into_iter()
            .filter(|(owner, _)| *owner == id)
            .count()
    }

    fn reset() {
        engine().install_part_renderers_for_test();
        stop_all();
        engine().set_sequencing_paused(false);
        let _ = run(STEP / 4);
    }

    /// A one-row song at 60 bpm whose notes hold until released.
    fn song(tracks: &[(&str, f32)], looping: bool) -> u64 {
        let mut spec = one_row(60.0, looping, tracks);
        let blip = spec.instruments.get_mut("blip").unwrap();
        let part = blip.parts[0].as_mut().unwrap();
        part.shape = Some(1); // ADSR: held until released
        part.sustain = Some(0.8);
        add(compile(spec).unwrap())
    }

    fn step_of(id: u64, track: usize) -> Option<usize> {
        position(id, track).map(|at| at.step)
    }

    #[test]
    fn a_playing_song_keeps_time_in_the_mixer_and_reports_each_tracks_step() {
        let _guard = lock_engine_for_test();
        reset();
        let s = song(&[("C4, D4", 1.0), ("E4, F4, G4", 2.0)], true);
        assert_eq!(
            (step_of(s, 0), step_of(s, 1), step_of(s, 2)),
            (Some(0), Some(0), None)
        );
        assert!(play(s));
        // Two and a half beats with no game frames at all.
        for _ in 0..5 {
            let _ = engine().render_for_test(STEP / 2);
        }
        assert_eq!(step_of(s, 0), Some(0), "the third step of two: wrapped");
        assert_eq!(step_of(s, 1), Some(1), "the fifth step of three: wrapped");
        assert_eq!(held(s), 2, "both tracks sound");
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
    fn a_one_shot_song_ends_once_every_track_is_silent_and_its_handle_goes() {
        let _guard = lock_engine_for_test();
        reset();
        let s = song(&[("C4", 1.0), ("E4, F4", 1.0)], false);
        assert!(play(s));
        assert!(run(STEP + STEP / 2).is_empty());
        assert_eq!((step_of(s, 0), step_of(s, 1)), (None, Some(1)));
        assert_eq!(run(STEP), vec![s], "the song has ended");
        assert_eq!(held(s), 0);
        assert_eq!(position(s, 1), None);
        reset();
    }

    #[test]
    fn a_track_falling_silent_between_the_other_tracks_steps_reports_it_at_once() {
        let _guard = lock_engine_for_test();
        reset();
        // Track 0 runs out half a beat in, mid-way through track 1's step.
        let s = song(&[("C4", 2.0), ("E4, F4", 1.0)], false);
        assert!(play(s));
        let _ = run(STEP / 4);
        assert_eq!((step_of(s, 0), step_of(s, 1)), (Some(0), Some(0)));
        let _ = run(STEP / 2);
        assert_eq!((step_of(s, 0), step_of(s, 1)), (None, Some(0)));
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
