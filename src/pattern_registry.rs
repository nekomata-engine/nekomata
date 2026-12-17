//! The game-thread side of pattern playback. Compiled patterns live here by
//! handle; playing one hands a [`PatternPlayer`] and a copy of the pattern
//! to the mixer, which keeps time and sounds the steps on the audio thread
//! (ADR 0017). Everything after that is an event through the audio engine's
//! ring: pause, seek, stop, and a new copy of the pattern when the pattern
//! editor changes a playing track. The step and a one-shot's end come back
//! from atomics the mixer publishes.
//!
//! The mixer can't allocate or free, so what it's handed stays owned here.
//! Whatever it lets go of (a stopped or finished pattern, a pattern copy a
//! swap replaced) is freed once the engine reports it has applied the event
//! that let go of it.

use crate::audio_engine::{Event, MAX_PATTERNS, engine};
use crate::pattern::{Pattern, PatternHandle};
use crate::pattern_player::PatternPlayer;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

lazy_static::lazy_static! {
    static ref PATTERN_REGISTRY: Mutex<PatternRegistry> = Mutex::new(PatternRegistry::new());
}

/// A compiled pattern.
struct Entry {
    /// The pattern as compiled, with any live track edits.
    pattern: Pattern,
    /// Where it plays from until it plays: step 0, or where a seek put it.
    start_step: usize,
    /// What the mixer holds, while it plays.
    live: Option<Live>,
}

/// What a playing pattern has handed the mixer.
struct Live {
    slot: usize,
    player: *mut PatternPlayer,
    /// The mixer's copy of the pattern.
    pattern: *mut Pattern,
}

/// Memory the mixer let go of, freed once it has applied the event numbered
/// `after`. `None` until the events queued before it reach the ring.
struct Retired {
    after: Option<usize>,
    player: Option<*mut PatternPlayer>,
    pattern: *mut Pattern,
}

struct PatternRegistry {
    entries: HashMap<u64, Entry>,
    next_id: u64,
    /// Which pattern plays in each mixer slot.
    slots: [Option<u64>; MAX_PATTERNS],
    /// Events waiting for room in the ring, oldest first. Pattern events
    /// are never dropped: they carry memory the mixer must get or let go of.
    outbox: VecDeque<Event>,
    /// The sequence number of the last event this registry got into the ring.
    last_posted: Option<usize>,
    retired: Vec<Retired>,
}

// SAFETY: the raw pointers are the registry's own allocations, shared only
// with the mixer under the hand-off rules above.
unsafe impl Send for PatternRegistry {}

impl PatternRegistry {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            next_id: 1,
            slots: [None; MAX_PATTERNS],
            outbox: VecDeque::new(),
            last_posted: None,
            retired: Vec::new(),
        }
    }

    fn add(&mut self, pattern: Pattern) -> PatternHandle {
        let id = self.next_id;
        self.next_id += 1;
        self.entries.insert(
            id,
            Entry {
                pattern,
                start_step: 0,
                live: None,
            },
        );
        PatternHandle::new(id)
    }

    fn play(&mut self, handle: PatternHandle) -> bool {
        let id = handle.id();
        let Some(entry) = self.entries.get(&id) else {
            return false;
        };
        if let Some(live) = &entry.live {
            let slot = live.slot;
            self.post(Event::PatternPause {
                slot,
                id,
                paused: false,
            });
            return true;
        }
        let Some(slot) = self.slots.iter().position(Option::is_none) else {
            crate::msg::warn!(
                "pattern.play: {MAX_PATTERNS} patterns are already playing; stop one first"
            );
            return false;
        };
        let player = Box::into_raw(Box::new(PatternPlayer::new(
            id,
            &entry.pattern,
            entry.start_step,
        )));
        let pattern = Box::into_raw(Box::new(entry.pattern.clone()));
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.live = Some(Live {
                slot,
                player,
                pattern,
            });
        }
        self.slots[slot] = Some(id);
        self.post(Event::PatternStart {
            slot,
            player,
            pattern,
        });
        true
    }

    fn stop(&mut self, handle: PatternHandle) -> bool {
        let id = handle.id();
        let Some(entry) = self.entries.remove(&id) else {
            return false;
        };
        if let Some(live) = entry.live {
            self.slots[live.slot] = None;
            self.post(Event::PatternStop {
                slot: live.slot,
                id,
            });
            self.retire(Some(live.player), live.pattern);
        }
        true
    }

    fn stop_all(&mut self) -> Vec<u64> {
        let ids: Vec<u64> = self.entries.keys().copied().collect();
        for &id in &ids {
            self.stop(PatternHandle::new(id));
        }
        ids
    }

    /// Takes the one-shot patterns the mixer finished, forgetting them, and
    /// frees what the mixer has let go of.
    fn poll(&mut self) -> Vec<u64> {
        let mut ended = Vec::new();
        for slot in 0..MAX_PATTERNS {
            let Some(id) = engine().take_pattern_ended(slot) else {
                continue;
            };
            // A pattern stopped here before the mixer finished it is gone
            // already, and the slot may hold another.
            if self.slots[slot] != Some(id) {
                continue;
            }
            self.slots[slot] = None;
            if let Some(Entry {
                live: Some(live), ..
            }) = self.entries.remove(&id)
            {
                self.retire(Some(live.player), live.pattern);
            }
            ended.push(id);
        }
        self.flush();
        self.free_retired();
        ended
    }

    fn current_step(&self, handle: PatternHandle) -> usize {
        let Some(entry) = self.entries.get(&handle.id()) else {
            return 0;
        };
        entry
            .live
            .as_ref()
            .and_then(|live| engine().pattern_step(live.slot, handle.id()))
            .unwrap_or(entry.start_step)
    }

    #[cfg(desktop)]
    fn track_row(&self, handle: PatternHandle, track: &str) -> Option<usize> {
        let entry = self.entries.get(&handle.id())?;
        let track = entry.pattern.tracks.iter().position(|t| t.name == track)?;
        let reported = entry
            .live
            .as_ref()
            .and_then(|live| engine().pattern_row(live.slot, handle.id(), track));
        // Until the mixer starts a step, the track is where the pattern
        // starts: no `HOP` has moved it yet.
        reported.unwrap_or_else(|| entry.pattern.track_row(track, entry.start_step))
    }

    fn set_paused(&mut self, handle: PatternHandle, paused: bool) {
        let id = handle.id();
        if let Some(slot) = self.live_slot(id) {
            self.post(Event::PatternPause { slot, id, paused });
        }
    }

    fn live_slot(&self, id: u64) -> Option<usize> {
        Some(self.entries.get(&id)?.live.as_ref()?.slot)
    }

    #[cfg(desktop)]
    fn seek(&mut self, handle: PatternHandle, step: usize) {
        let id = handle.id();
        let Some(entry) = self.entries.get_mut(&id) else {
            return;
        };
        entry.start_step = step;
        if let Some(slot) = self.live_slot(id) {
            self.post(Event::PatternSeek { slot, id, step });
        }
    }

    /// Edits the named track of a compiled pattern and, if it plays, hands
    /// the mixer the edited copy. False when the handle or the track isn't
    /// there.
    #[cfg(desktop)]
    fn edit_track(
        &mut self,
        handle: PatternHandle,
        track: &str,
        edit: impl FnOnce(&mut crate::pattern::Track),
    ) -> bool {
        let id = handle.id();
        let Some(entry) = self.entries.get_mut(&id) else {
            return false;
        };
        let Some(t) = entry.pattern.tracks.iter_mut().find(|t| t.name == track) else {
            return false;
        };
        edit(t);
        let Some(live) = &mut entry.live else {
            return true;
        };
        let old = live.pattern;
        live.pattern = Box::into_raw(Box::new(entry.pattern.clone()));
        let (slot, pattern) = (live.slot, live.pattern);
        self.post(Event::PatternSwap { slot, id, pattern });
        self.retire(None, old);
        true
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

    /// Frees `player` and `pattern` once the mixer is done with them: after
    /// it applies every event sent so far.
    fn retire(&mut self, player: Option<*mut PatternPlayer>, pattern: *mut Pattern) {
        let after = if self.outbox.is_empty() {
            self.last_posted
        } else {
            None
        };
        self.retired.push(Retired {
            after,
            player,
            pattern,
        });
    }

    fn free_retired(&mut self) {
        self.retired.retain(|r| {
            let done = r.after.is_some_and(|seq| engine().has_applied(seq));
            if done {
                // SAFETY: allocated by `Box::into_raw` here, and the mixer
                // has applied the event that let go of it.
                unsafe {
                    if let Some(player) = r.player {
                        drop(Box::from_raw(player));
                    }
                    drop(Box::from_raw(r.pattern));
                }
            }
            !done
        });
    }
}

/// Registers a compiled pattern. It doesn't play until [`play`].
pub fn compile_and_add(pattern: Pattern) -> PatternHandle {
    PATTERN_REGISTRY.lock().unwrap().add(pattern)
}

/// Starts a pattern from its first step (or where [`seek`] put it), or
/// resumes a paused one. False on an unknown handle, or when
/// [`MAX_PATTERNS`] patterns already play.
pub fn play(handle: PatternHandle) -> bool {
    PATTERN_REGISTRY.lock().unwrap().play(handle)
}

/// Stops a pattern and forgets its handle. The mixer releases its voices.
/// False on an unknown handle.
pub fn stop(handle: PatternHandle) -> bool {
    PATTERN_REGISTRY.lock().unwrap().stop(handle)
}

/// Stops every pattern; returns their ids.
pub fn stop_all() -> Vec<u64> {
    PATTERN_REGISTRY.lock().unwrap().stop_all()
}

/// Call once a frame: returns the one-shot patterns that finished since
/// (their handles are gone), and frees what the mixer let go of. Timing
/// doesn't depend on it.
pub fn poll() -> Vec<u64> {
    PATTERN_REGISTRY.lock().unwrap().poll()
}

/// The step a pattern last started: wrapped in loop mode, the track length
/// once a one-shot ran out. 0 for an unknown handle.
pub fn current_step(handle: PatternHandle) -> usize {
    PATTERN_REGISTRY.lock().unwrap().current_step(handle)
}

/// The row the named track of a pattern plays: its own after a `HOP`, the
/// step a seek put it on until it plays. `None` once a one-shot track has
/// run out, and for an unknown handle or track. Lets the pattern editor
/// draw each track's playhead.
#[cfg(desktop)]
pub(crate) fn track_row(handle: PatternHandle, track: &str) -> Option<usize> {
    PATTERN_REGISTRY.lock().unwrap().track_row(handle, track)
}

/// Pauses or resumes one playing pattern.
#[allow(dead_code)]
pub fn set_paused(handle: PatternHandle, paused: bool) {
    PATTERN_REGISTRY.lock().unwrap().set_paused(handle, paused)
}

/// Stops or restarts every pattern's and every song's clock (the pause
/// menu, the app in the background). Lock-free, so any thread may call it.
pub fn set_paused_all(paused: bool) {
    engine().set_patterns_paused(paused);
}

/// Moves a pattern to the start of `step`: that step plays next, at once
/// if the pattern plays. Lets the pattern editor play from its cursor.
#[cfg(desktop)]
pub(crate) fn seek(handle: PatternHandle, step: usize) {
    PATTERN_REGISTRY.lock().unwrap().seek(handle, step)
}

/// Replaces the patch one track of a pattern sounds with, without stopping
/// it: notes already sounding keep the old patch, the next note-on uses
/// `patch`. Lets the pattern editor pick up a re-saved patch file. False
/// when the handle or the track isn't there.
#[cfg(desktop)]
pub(crate) fn set_track_patch(
    handle: PatternHandle,
    track: &str,
    patch: crate::audio_engine::InstrumentOpts,
) -> bool {
    PATTERN_REGISTRY
        .lock()
        .unwrap()
        .edit_track(handle, track, |t| t.patch = patch)
}

/// Replaces the steps one track of a pattern plays, without stopping it:
/// the next step plays the new steps. Lets the pattern editor mute and solo
/// tracks in its preview. False when the handle or the track isn't there.
#[cfg(desktop)]
pub(crate) fn set_track_steps(
    handle: PatternHandle,
    track: &str,
    steps: Vec<crate::pattern::Step>,
) -> bool {
    PATTERN_REGISTRY
        .lock()
        .unwrap()
        .edit_track(handle, track, |t| t.steps = steps)
}

/// The pattern a handle plays, as compiled and edited: lets tests check
/// what `pattern.compile` built.
#[cfg(test)]
pub(crate) fn compiled(handle: PatternHandle) -> Option<Pattern> {
    let registry = PATTERN_REGISTRY.lock().unwrap();
    registry
        .entries
        .get(&handle.id())
        .map(|e| e.pattern.clone())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::audio_engine::lock_engine_for_test;
    use crate::audio_engine::{Bus, InstrumentOpts, PartOpts};
    use crate::pattern::{compile_pattern, midi_to_freq};

    /// Samples in one step at 60 bpm, one step a beat.
    const STEP: usize = crate::synth::SAMPLE_RATE as usize;

    /// Renders `frames` frames of the global engine in buffer-sized chunks,
    /// polling between them as the game loop would. Returns the mix (left
    /// channel) and the patterns that ended.
    pub(crate) fn run(frames: usize) -> (Vec<f32>, Vec<u64>) {
        let mut mix = Vec::with_capacity(frames);
        let mut ended = Vec::new();
        let mut left = frames;
        while left > 0 {
            let n = left.min(512);
            let buf = engine().render_for_test(n);
            mix.extend(buf.chunks(2).map(|f| f[0]));
            ended.extend(poll());
            left -= n;
        }
        (mix, ended)
    }

    /// Runs `frames` frames of the global engine. The pitches pattern `id`
    /// holds at the end.
    pub(crate) fn held_after(id: u64, frames: usize) -> Vec<f32> {
        let _ = run(frames);
        engine()
            .held_voices()
            .into_iter()
            .filter(|(owner, _)| *owner == id)
            .map(|(_, f)| f)
            .collect()
    }

    fn reset() {
        // Every part plays a model: give the global engine's voices theirs.
        engine().install_part_renderers_for_test();
        let _ = stop_all();
        set_paused_all(false);
        // Let the mixer take the stops and the voices fade.
        let _ = run(STEP / 4);
    }

    fn sustaining() -> InstrumentOpts {
        InstrumentOpts {
            volume: Some(0.5),
            ..PartOpts {
                model: Some(0),
                shape: Some(1), // ADSR: held until released
                attack_ms: Some(1.0),
                hold_ms: Some(0.0),
                decay_ms: Some(10.0),
                sustain: Some(0.8),
                release_ms: Some(5.0),
                ..Default::default()
            }
            .into()
        }
    }

    fn compile(notes: &str, looping: bool) -> PatternHandle {
        compile_and_add(
            compile_pattern(notes, 60.0, 1.0, sustaining(), looping, Bus::Music).unwrap(),
        )
    }

    #[test]
    fn a_compiled_pattern_is_silent_until_it_plays() {
        let _guard = lock_engine_for_test();
        reset();
        let h = compile("A4, C4", true);
        assert!(held_after(h.id(), STEP / 2).is_empty());
        assert!(play(h));
        assert_eq!(held_after(h.id(), 1), vec![midi_to_freq(69)]);
        reset();
    }

    #[test]
    fn a_playing_pattern_keeps_time_with_no_polling() {
        let _guard = lock_engine_for_test();
        reset();
        let h = compile("A4, C4, E4, G4", true);
        assert!(play(h));
        // Two and a half seconds of audio with no game frames at all.
        for _ in 0..5 {
            let _ = engine().render_for_test(STEP / 2);
        }
        assert_eq!(current_step(h), 2);
        assert_eq!(held_after(h.id(), 0), vec![midi_to_freq(64)], "E4 sounds");
        reset();
    }

    #[test]
    fn note_onsets_fall_on_exact_step_boundaries_whatever_the_frame_lengths() {
        let _guard = lock_engine_for_test();
        reset();
        // 120 bpm, 4 steps a beat: an eighth of a second a step. A rest
        // between notes lets each fade to silence before the next starts.
        let step_samples = STEP as f64 / 8.0;
        let mut patch = sustaining();
        patch.parts[0].as_mut().unwrap().shape = Some(0); // AHD: a short blip
        let pattern = compile_pattern(
            "A4, -, A4, -, A4, -, A4, -",
            120.0,
            4.0,
            patch,
            false,
            Bus::Music,
        )
        .unwrap();
        let h = compile_and_add(pattern);
        assert!(play(h));
        // Render in irregular buffers, polling between them like frames of
        // uneven length would.
        let mut mix = Vec::new();
        for (i, frames) in [37, 1500, 913, 4096, 7, 2211, 640]
            .iter()
            .cycle()
            .enumerate()
        {
            if mix.len() >= 8 * (step_samples.ceil() as usize) {
                break;
            }
            let buf = engine().render_for_test(*frames);
            mix.extend(buf.chunks(2).map(|f| f[0]));
            if i % 2 == 0 {
                let _ = poll();
            }
        }
        // Every note is the same blip, so each one's first audible sample
        // sits exactly as far past its step's start as step 0's does.
        let first_sound = |from: usize| from + mix[from..].iter().position(|s| *s != 0.0).unwrap();
        let lead_in = first_sound(0);
        assert!(lead_in < 4, "step 0 sounds at once");
        for step in [2usize, 4, 6] {
            let onset = (step as f64 * step_samples).round() as usize;
            assert!(
                mix[onset - 2000..onset].iter().all(|s| *s == 0.0),
                "silent before step {step}"
            );
            assert_eq!(first_sound(onset - 2000), onset + lead_in, "step {step}");
        }
        reset();
    }

    #[test]
    fn note_onsets_after_a_tpo_fall_on_exact_samples_of_its_tempo() {
        use crate::pattern::{Step, compile_multi_track_pattern_with_steps, parse_note_token};
        use crate::step_command::{StepCommand, StepKind};
        let _guard = lock_engine_for_test();
        reset();
        // 120 bpm, 4 steps a beat: 6 000 samples a step. The rest on step
        // 1 sets 0xF0 = 240 bpm: 3 000 samples a step from step 1's start.
        let mut patch = sustaining();
        patch.parts[0].as_mut().unwrap().shape = Some(0); // AHD: a short blip
        let a4 = parse_note_token("A4").unwrap();
        let tpo = Step::Rest {
            cmd: Some(StepCommand::parse("TPOF0", StepKind::Rest).unwrap()),
        };
        let steps = vec![a4, tpo, a4, Step::REST, a4, Step::REST, a4, Step::REST];
        let tracks = std::collections::BTreeMap::from([("blip".to_string(), steps)]);
        let patches = std::collections::BTreeMap::from([("blip".to_string(), patch)]);
        let h = compile_and_add(
            compile_multi_track_pattern_with_steps(
                &tracks,
                120.0,
                4.0,
                &patches,
                false,
                Bus::Music,
            )
            .unwrap(),
        );
        assert!(play(h));
        let mut mix = Vec::new();
        for frames in [37, 1500, 913, 4096, 7, 2211, 640].iter().cycle() {
            if mix.len() >= 24_000 {
                break;
            }
            let buf = engine().render_for_test(*frames);
            mix.extend(buf.chunks(2).map(|f| f[0]));
        }
        let first_sound = |from: usize| from + mix[from..].iter().position(|s| *s != 0.0).unwrap();
        let lead_in = first_sound(0);
        assert!(lead_in < 4, "step 0 sounds at once");
        for (step, onset) in [(2, 9_000), (4, 15_000), (6, 21_000)] {
            assert!(
                mix[onset - 2000..onset].iter().all(|s| *s == 0.0),
                "silent before step {step}"
            );
            assert_eq!(first_sound(onset - 2000), onset + lead_in, "step {step}");
        }
        reset();
    }

    #[test]
    fn the_current_step_follows_a_tpo() {
        use crate::pattern::{Step, compile_multi_track_pattern_with_steps, parse_note_token};
        use crate::step_command::{StepCommand, StepKind};
        let _guard = lock_engine_for_test();
        reset();
        // 60 bpm, a step a beat; step 1's 0x78 = 120 bpm halves the steps.
        let tie = Step::Tie {
            volume: None,
            cmd: Some(StepCommand::parse("TPO78", StepKind::Tie).unwrap()),
        };
        let steps = vec![parse_note_token("A4").unwrap(), tie, Step::TIE, Step::TIE];
        let tracks = std::collections::BTreeMap::from([("lead".to_string(), steps)]);
        let patches = std::collections::BTreeMap::from([("lead".to_string(), sustaining())]);
        let h = compile_and_add(
            compile_multi_track_pattern_with_steps(&tracks, 60.0, 1.0, &patches, false, Bus::Music)
                .unwrap(),
        );
        assert!(play(h));
        let _ = run(STEP + STEP / 2);
        assert_eq!(current_step(h), 1, "step 2 starts on the sample after");
        let _ = run(1);
        assert_eq!(current_step(h), 2);
        let _ = run(STEP / 2);
        assert_eq!(current_step(h), 3);
        reset();
    }

    #[test]
    fn each_track_reports_its_own_row_after_a_hop() {
        use crate::pattern::{Step, compile_multi_track_pattern_with_steps, parse_note_token};
        use crate::step_command::{StepCommand, StepKind};
        let _guard = lock_engine_for_test();
        reset();
        let note = |name| parse_note_token(name).unwrap();
        let Step::Pitch(freq, params) = note("D4") else {
            unreachable!()
        };
        let cmd = Some(StepCommand::parse("HOP00", StepKind::Note).unwrap());
        let hop = Step::Pitch(freq, crate::pattern::StepParams { cmd, ..params });
        let tracks = std::collections::BTreeMap::from([
            ("a".to_string(), vec![note("C4"), hop, note("E4")]),
            ("b".to_string(), vec![note("A2"), note("B2"), note("C3")]),
        ]);
        let patches = tracks.keys().map(|n| (n.clone(), sustaining())).collect();
        let h = compile_and_add(
            compile_multi_track_pattern_with_steps(&tracks, 60.0, 1.0, &patches, true, Bus::Music)
                .unwrap(),
        );
        let rows = || (track_row(h, "a"), track_row(h, "b"));
        seek(h, 1);
        assert_eq!(rows(), (Some(1), Some(1)));
        assert!(play(h));
        let _ = run(STEP + STEP / 2);
        assert_eq!(current_step(h), 2);
        assert_eq!(rows(), (Some(0), Some(2)));
        assert_eq!(track_row(h, "c"), None, "no such track");
        reset();
    }

    #[test]
    fn pausing_all_patterns_stops_their_clocks() {
        let _guard = lock_engine_for_test();
        reset();
        let h = compile("A4, C4, E4", true);
        assert!(play(h));
        let _ = run(STEP / 2);
        set_paused_all(true);
        let _ = run(3 * STEP);
        assert_eq!(current_step(h), 0);
        set_paused_all(false);
        let _ = run(STEP / 2 + 1);
        assert_eq!(current_step(h), 1, "it picks up where it stopped");
        reset();
    }

    #[test]
    fn pausing_one_pattern_leaves_the_others_playing() {
        let _guard = lock_engine_for_test();
        reset();
        let a = compile("A4, C4, E4", true);
        let b = compile("A4, C4, E4", true);
        assert!(play(a) && play(b));
        let _ = run(STEP / 2);
        set_paused(a, true);
        let _ = run(STEP);
        assert_eq!((current_step(a), current_step(b)), (0, 1));
        assert!(play(a), "play resumes a paused pattern");
        let _ = run(STEP / 2 + 1);
        assert_eq!((current_step(a), current_step(b)), (1, 2));
        reset();
    }

    #[test]
    fn stop_releases_one_pattern_and_forgets_its_handle() {
        let _guard = lock_engine_for_test();
        reset();
        let a = compile("A4, C4", true);
        let b = compile("E4, G4", true);
        assert!(play(a) && play(b));
        let _ = run(STEP + 1);
        assert!(stop(a));
        assert!(held_after(a.id(), 1).is_empty(), "a's voice is released");
        assert_eq!(held_after(b.id(), 0), vec![midi_to_freq(67)]);
        assert_eq!(current_step(a), 0);
        assert!(!stop(a));
        assert!(!play(a));
        reset();
    }

    #[test]
    fn a_one_shot_ends_and_its_handle_goes() {
        let _guard = lock_engine_for_test();
        reset();
        let h = compile("A4, C4", false);
        assert!(play(h));
        let (_, ended) = run(STEP + 1);
        assert!(ended.is_empty());
        assert_eq!(current_step(h), 1);
        let (_, ended) = run(STEP);
        assert_eq!(ended, vec![h.id()]);
        assert!(held_after(h.id(), 1).is_empty(), "its voices are released");
        assert_eq!(current_step(h), 0);
        assert!(!stop(h));
        reset();
    }

    #[test]
    fn at_most_eight_patterns_play_and_a_ninth_fails() {
        let _guard = lock_engine_for_test();
        reset();
        let playing: Vec<_> = (0..MAX_PATTERNS).map(|_| compile("A4, C4", true)).collect();
        assert!(playing.iter().all(|&h| play(h)));
        let ninth = compile("E4", true);
        assert!(!play(ninth));
        let _ = run(STEP + 1);
        assert!(
            playing.iter().all(|&h| current_step(h) == 1),
            "the eight play on"
        );
        assert!(stop(playing[0]));
        assert!(play(ninth), "a stopped pattern frees its slot");
        reset();
    }

    #[test]
    fn a_pattern_sought_to_a_step_plays_from_that_step() {
        let _guard = lock_engine_for_test();
        reset();
        let h = compile("A4, C4, E4, G4", true);
        seek(h, 2);
        assert_eq!(current_step(h), 2);
        assert!(play(h));
        assert_eq!(held_after(h.id(), 1), vec![midi_to_freq(64)], "E4 at once");
        // A seek while it plays takes effect at once too.
        seek(h, 0);
        assert_eq!(held_after(h.id(), 1), vec![midi_to_freq(69)]);
        let _ = run(STEP);
        assert_eq!(current_step(h), 1);
        reset();
    }

    #[test]
    fn a_swapped_track_patch_sounds_from_the_next_note_without_stopping() {
        let _guard = lock_engine_for_test();
        reset();
        let h = compile("A4, C4, E4", true);
        assert!(play(h));
        let _ = run(STEP / 2);
        let track = compiled(h).unwrap().tracks[0].name.clone();
        let detuned = InstrumentOpts {
            volume: Some(0.9),
            ..sustaining()
        };
        assert!(set_track_patch(h, &track, detuned));
        assert!(!set_track_patch(h, "nope", detuned));
        assert_eq!(compiled(h).unwrap().tracks[0].patch.volume, Some(0.9));
        assert_eq!(held_after(h.id(), STEP / 2 + 1), vec![midi_to_freq(60)]);
        assert_eq!(current_step(h), 1, "playback carried on");
        reset();
    }

    #[test]
    fn new_steps_reach_a_playing_pattern_at_its_next_step() {
        let _guard = lock_engine_for_test();
        reset();
        let h = compile("A4, C4, E4", true);
        assert!(play(h));
        let _ = run(STEP / 2);
        let track = compiled(h).unwrap().tracks[0].name.clone();
        let g4 = crate::pattern::parse_note_token("G4").unwrap();
        assert!(set_track_steps(h, &track, vec![g4; 3]));
        assert_eq!(held_after(h.id(), STEP / 2 + 1), vec![midi_to_freq(67)]);
        reset();
    }

    #[test]
    fn stop_all_before_recompile_leaves_only_the_new_pattern() {
        let _guard = lock_engine_for_test();
        reset();
        let old = compile("A4, C4, E4", true);
        assert!(play(old));
        let _ = run(STEP + 1);
        assert!(stop_all().contains(&old.id()));
        let new = compile("G4, A4, B4", true);
        assert!(play(new));
        let _ = run(STEP + 1);
        let owners: Vec<u64> = engine().held_voices().iter().map(|(o, _)| *o).collect();
        assert_eq!(owners, vec![new.id()]);
        assert_eq!(current_step(old), 0);
        assert_eq!(current_step(new), 1);
        reset();
    }

    /// Patterns playing instruments of two parts (ADR 0021): step volume,
    /// a `PSL` glide, ties and rests act on the whole instrument.
    mod instruments {
        use super::*;
        use crate::pattern::{Step, StepParams, compile_multi_track_pattern_with_steps};
        use crate::step_command::{CommandType, StepCommand};
        use std::collections::BTreeMap;

        fn hz(name: &str) -> f32 {
            match crate::pattern::parse_note_token(name).unwrap() {
                Step::Pitch(f, _) => f,
                s => panic!("{name} is not a note: {s:?}"),
            }
        }

        fn note(name: &str) -> Step {
            Step::Pitch(hz(name), StepParams::default())
        }

        /// `name` gliding in over `ticks` ticks (`PSL`, ADR 0025).
        fn psl(name: &str, ticks: u8) -> Step {
            Step::Pitch(
                hz(name),
                StepParams {
                    cmd: Some(StepCommand {
                        kind: CommandType::Psl,
                        value: ticks,
                    }),
                    ..Default::default()
                },
            )
        }

        fn loud(name: &str, volume: f32) -> Step {
            Step::Pitch(
                hz(name),
                StepParams {
                    volume: Some(volume),
                    ..Default::default()
                },
            )
        }

        /// A held sine an octave up and a held saw a fifth down detuned
        /// 10 cents.
        fn two_parts(volume: f32) -> InstrumentOpts {
            let held = sustaining().parts[0].unwrap();
            InstrumentOpts {
                volume: Some(volume),
                parts: [
                    Some(PartOpts {
                        transpose: Some(12.0),
                        ..held
                    }),
                    Some(PartOpts {
                        model: Some(2),
                        transpose: Some(-7.0),
                        detune: Some(10.0),
                        ..held
                    }),
                ],
                ..Default::default()
            }
        }

        /// `two_parts` with its second part pinned to 1 kHz.
        fn pinned_second() -> InstrumentOpts {
            let mut patch = two_parts(0.5);
            patch.parts[1].as_mut().unwrap().pin_hz = Some(1000.0);
            patch
        }

        fn play_steps(steps: Vec<Step>, patch: InstrumentOpts) -> PatternHandle {
            let mut tracks = BTreeMap::new();
            tracks.insert("lead".to_string(), steps);
            let mut patches = BTreeMap::new();
            patches.insert("lead".to_string(), patch);
            let pattern = compile_multi_track_pattern_with_steps(
                &tracks,
                60.0,
                1.0,
                &patches,
                false,
                Bus::Music,
            )
            .unwrap();
            let h = compile_and_add(pattern);
            assert!(play(h));
            h
        }

        /// Pattern `id`'s held voices: each one's id and the pitch of each
        /// of its sounding parts.
        fn parts_held(id: u64) -> Vec<(u32, Vec<f32>)> {
            engine()
                .held_parts()
                .into_iter()
                .filter(|(owner, _, _)| *owner == id)
                .map(|(_, voice, parts)| (voice, parts))
                .collect()
        }

        /// Asserts pattern `id` holds one voice whose parts sound at
        /// `want`; returns its voice id.
        fn assert_pitches(id: u64, want: &[f32], what: &str) -> u32 {
            let got = parts_held(id);
            assert_eq!(got.len(), 1, "{what}: one voice, got {got:?}");
            let (voice, parts) = &got[0];
            let ok = parts.len() == want.len()
                && parts
                    .iter()
                    .zip(want)
                    .all(|(g, w)| (g - w).abs() < w * 0.001);
            assert!(ok, "{what}: parts at {parts:?} Hz, want {want:?}");
            *voice
        }

        /// `semis` semitones from `hz`.
        fn moved(hz: f32, semis: f32) -> f32 {
            hz * 2f32.powf(semis / 12.0)
        }

        #[test]
        fn a_step_volume_scales_both_parts_of_an_instrument() {
            let _guard = lock_engine_for_test();
            reset();
            // ADR 0020: instrument volume 0.8 x step volume 0.5 plays as
            // an instrument at 0.4 does.
            let h = play_steps(vec![loud("C4", 0.5)], two_parts(0.8));
            let (scaled, _) = run(STEP / 2);
            assert!(stop(h));
            reset();
            let h = play_steps(vec![note("C4")], two_parts(0.4));
            let (want, _) = run(STEP / 2);
            assert!(stop(h));
            assert!(want.iter().any(|s| s.abs() > 0.05), "it sounds");
            assert!(
                scaled.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-6),
                "both parts scale with the step volume"
            );
            reset();
        }

        #[test]
        fn a_psl_glide_moves_both_unpinned_parts_and_keeps_their_offsets() {
            let _guard = lock_engine_for_test();
            reset();
            // Three ticks at 60 bpm, a step a beat: 500 ms.
            let h = play_steps(vec![note("C4"), psl("E4", 3)], two_parts(0.5));
            let c4 = hz("C4");
            let _ = run(1);
            assert_pitches(h.id(), &[moved(c4, 12.0), moved(c4, -6.9)], "C4");
            // Half way through the glide, two of the four semitones from
            // C4 to E4 are left.
            let _ = run(STEP + STEP / 4 - 1);
            assert_pitches(h.id(), &[moved(c4, 14.0), moved(c4, -4.9)], "mid-glide");
            let _ = run(STEP / 4 + STEP / 10);
            let e4 = hz("E4");
            assert_pitches(h.id(), &[moved(e4, 12.0), moved(e4, -6.9)], "E4");
            reset();
        }

        #[test]
        fn a_pinned_part_does_not_glide() {
            let _guard = lock_engine_for_test();
            reset();
            let h = play_steps(vec![note("C4"), psl("E4", 3)], pinned_second());
            let _ = run(STEP + STEP / 4);
            let c4 = hz("C4");
            assert_pitches(h.id(), &[moved(c4, 14.0), 1000.0], "mid-glide");
            reset();
        }

        #[test]
        fn a_rest_releases_the_whole_instrument() {
            let _guard = lock_engine_for_test();
            reset();
            let h = play_steps(vec![note("C4"), Step::REST, note("E4")], two_parts(0.5));
            let _ = run(1);
            assert_eq!(parts_held(h.id()).len(), 1);
            // Past the rest's start and the parts' 5 ms release.
            let (mix, _) = run(STEP + STEP / 10);
            assert!(parts_held(h.id()).is_empty(), "released");
            assert!(
                mix[STEP + STEP / 20..].iter().all(|s| *s == 0.0),
                "both parts are silent"
            );
            assert!(
                !engine().active_owners().contains(&h.id()),
                "the voice is free"
            );
            reset();
        }
    }

    #[test]
    fn unknown_handles_get_sane_defaults() {
        let _guard = lock_engine_for_test();
        reset();
        let unknown = PatternHandle::new(u64::MAX >> 30);
        assert_eq!(current_step(unknown), 0);
        assert!(!stop(unknown));
        assert!(!play(unknown));
        set_paused(unknown, true);
        reset();
    }
}
