use crate::pattern::{NoteOn, Pattern, PatternClock, PatternHandle};
use std::collections::HashMap;
use std::sync::Mutex;

lazy_static::lazy_static! {
    static ref PATTERN_REGISTRY: Mutex<PatternRegistry> = Mutex::new(PatternRegistry::new());
}

struct PatternRegistry {
    clocks: HashMap<u64, PatternClock>,
    next_id: u64,
    last_step: HashMap<u64, usize>,
    track_voices: HashMap<(u64, u64), u32>,
}

#[allow(dead_code)]
impl PatternRegistry {
    fn new() -> Self {
        Self {
            clocks: HashMap::new(),
            next_id: 1,
            last_step: HashMap::new(),
            track_voices: HashMap::new(),
        }
    }

    fn next_handle(&mut self) -> PatternHandle {
        let id = self.next_id;
        self.next_id += 1;
        PatternHandle::new(id)
    }

    fn add(&mut self, pattern: Pattern) -> PatternHandle {
        let handle = self.next_handle();
        self.clocks.insert(handle.id(), PatternClock::new(pattern));
        // Sentinel, not 0: notes fire on step change and the clock starts at 0,
        // so seeding 0 would drop step 0's note on the first advance.
        self.last_step.insert(handle.id(), usize::MAX);
        handle
    }

    fn play(&mut self, handle: PatternHandle) -> bool {
        if let Some(clock) = self.clocks.get_mut(&handle.id()) {
            clock.paused = false;
            true
        } else {
            false
        }
    }

    fn stop(&mut self, handle: PatternHandle) -> bool {
        let pattern_id = handle.id();
        let existed = self.clocks.remove(&pattern_id).is_some();
        self.last_step.remove(&pattern_id);
        self.track_voices.retain(|k, _| k.0 != pattern_id);
        existed
    }

    fn stop_all(&mut self) -> Vec<u64> {
        let ids = self.clocks.keys().copied().collect();
        self.clocks.clear();
        self.last_step.clear();
        self.track_voices.clear();
        ids
    }

    fn advance(&mut self, dt: f32) -> (Vec<(u64, NoteOn)>, Vec<u64>) {
        use crate::pattern::StepType;
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut to_remove = Vec::new();
        let mut note_ons = Vec::new();
        let mut voice_stops = Vec::new();
        let mut ended = Vec::new();

        for (id, clock) in self.clocks.iter_mut() {
            clock.advance(dt);

            let prev_step = self.last_step[id];
            if clock.current_step != prev_step {
                let step_types = clock.current_step_types();

                for (track_name, step_type) in step_types {
                    let mut hasher = DefaultHasher::new();
                    track_name.hash(&mut hasher);
                    let track_hash = hasher.finish();

                    match step_type {
                        StepType::Pitch => {
                            if let Some(&old_voice_id) = self.track_voices.get(&(*id, track_hash)) {
                                voice_stops.push((*id, old_voice_id));
                            }
                        }
                        StepType::Rest => {
                            if let Some(&old_voice_id) = self.track_voices.get(&(*id, track_hash)) {
                                voice_stops.push((*id, old_voice_id));
                                self.track_voices.remove(&(*id, track_hash));
                            }
                        }
                        StepType::Tie => {}
                        StepType::Silent => {
                            if let Some(&old_voice_id) = self.track_voices.get(&(*id, track_hash)) {
                                voice_stops.push((*id, old_voice_id));
                                self.track_voices.remove(&(*id, track_hash));
                            }
                        }
                    }
                }

                for note in clock.current_note_ons(*id) {
                    note_ons.push((*id, note));
                }
            }

            self.last_step.insert(*id, clock.current_step);

            if clock.is_finished() {
                to_remove.push(*id);
                ended.push(*id);
            }
        }

        for id in to_remove {
            self.clocks.remove(&id);
            self.last_step.remove(&id);
            self.track_voices.retain(|k, _| k.0 != id);
        }

        for (_id, voice_id) in voice_stops {
            use crate::audio_engine::engine;
            engine().post(crate::audio_engine::Event::NoteOff { id: voice_id });
        }

        // Audio dispatch: allocate voice ids, resolve patches, and post events
        {
            use crate::audio_engine::engine;

            for (pattern_id, note_on) in &note_ons {
                let voice_id = engine().next_id();
                self.register_track_voice(*pattern_id, note_on.track_name_hash, voice_id);
                let mut patch = note_on.patch.resolve(voice_id, note_on.bus);
                // Tag the voice with its owning pattern so StopOwner (stop /
                // stop_all / end-of-pattern) can release it; resolve() leaves
                // owner at 0.
                patch.owner = *pattern_id;
                engine().post(crate::audio_engine::Event::NoteOn(patch));
            }

            for pattern_id in &ended {
                engine().post(crate::audio_engine::Event::StopOwner { owner: *pattern_id });
            }
        }

        (note_ons, ended)
    }

    fn current_step(&self, handle: PatternHandle) -> usize {
        self.clocks
            .get(&handle.id())
            .map(|c| c.current_step)
            .unwrap_or(0)
    }

    fn set_paused(&mut self, handle: PatternHandle, paused: bool) {
        if let Some(clock) = self.clocks.get_mut(&handle.id()) {
            clock.paused = paused;
        }
    }

    fn set_paused_all(&mut self, paused: bool) {
        for clock in self.clocks.values_mut() {
            clock.paused = paused;
        }
    }

    #[cfg(desktop)]
    fn seek(&mut self, handle: PatternHandle, step: usize) {
        let Some(clock) = self.clocks.get_mut(&handle.id()) else {
            return;
        };
        // A hair into the step, so rounding can't land on the one before.
        clock.elapsed_seconds = (step as f32 + 1e-3) * clock.pattern.step_duration_seconds();
        clock.current_step = step;
        self.last_step.insert(handle.id(), usize::MAX);
    }

    /// The named track of a playing pattern.
    #[cfg(desktop)]
    fn track_mut(
        &mut self,
        handle: PatternHandle,
        track: &str,
    ) -> Option<&mut crate::pattern::Track> {
        let clock = self.clocks.get_mut(&handle.id())?;
        clock.pattern.tracks.iter_mut().find(|t| t.name == track)
    }

    #[cfg(desktop)]
    fn set_track_patch(
        &mut self,
        handle: PatternHandle,
        track: &str,
        patch: crate::audio_engine::PatchOpts,
    ) -> bool {
        let Some(t) = self.track_mut(handle, track) else {
            return false;
        };
        t.patch = patch;
        true
    }

    #[cfg(desktop)]
    fn set_track_steps(
        &mut self,
        handle: PatternHandle,
        track: &str,
        steps: Vec<crate::pattern::Step>,
    ) -> bool {
        let Some(t) = self.track_mut(handle, track) else {
            return false;
        };
        t.steps = steps;
        true
    }

    fn register_track_voice(&mut self, pattern_id: u64, track_hash: u64, voice_id: u32) {
        self.track_voices.insert((pattern_id, track_hash), voice_id);
    }
}

pub fn compile_and_add(pattern: Pattern) -> PatternHandle {
    PATTERN_REGISTRY.lock().unwrap().add(pattern)
}

pub fn play(handle: PatternHandle) -> bool {
    PATTERN_REGISTRY.lock().unwrap().play(handle)
}

#[allow(dead_code)]
pub fn stop(handle: PatternHandle) -> bool {
    PATTERN_REGISTRY.lock().unwrap().stop(handle)
}

pub fn stop_all() -> Vec<u64> {
    PATTERN_REGISTRY.lock().unwrap().stop_all()
}

pub fn advance(dt: f32) -> (Vec<(u64, NoteOn)>, Vec<u64>) {
    PATTERN_REGISTRY.lock().unwrap().advance(dt)
}

#[allow(dead_code)]
pub fn current_step(handle: PatternHandle) -> usize {
    PATTERN_REGISTRY.lock().unwrap().current_step(handle)
}

#[allow(dead_code)]
pub fn set_paused(handle: PatternHandle, paused: bool) {
    PATTERN_REGISTRY.lock().unwrap().set_paused(handle, paused)
}

pub fn set_paused_all(paused: bool) {
    PATTERN_REGISTRY.lock().unwrap().set_paused_all(paused)
}

/// Moves a pattern's clock to the start of `step`; that step's notes play
/// on the next [`advance`]. Lets the pattern editor play from its cursor.
#[cfg(desktop)]
pub(crate) fn seek(handle: PatternHandle, step: usize) {
    PATTERN_REGISTRY.lock().unwrap().seek(handle, step)
}

/// Replaces the patch one track of a playing pattern sounds with, without
/// stopping it: notes already sounding keep the old patch, the next note-on
/// uses `patch`. Lets the pattern editor pick up a re-saved patch file.
/// False when the handle or the track isn't there.
#[cfg(desktop)]
pub(crate) fn set_track_patch(
    handle: PatternHandle,
    track: &str,
    patch: crate::audio_engine::PatchOpts,
) -> bool {
    PATTERN_REGISTRY
        .lock()
        .unwrap()
        .set_track_patch(handle, track, patch)
}

/// Replaces the steps one track of a playing pattern plays, without
/// stopping it: the next step change plays the new steps. Lets the pattern
/// editor mute and solo tracks in its preview. False when the handle or the
/// track isn't there.
#[cfg(desktop)]
pub(crate) fn set_track_steps(
    handle: PatternHandle,
    track: &str,
    steps: Vec<crate::pattern::Step>,
) -> bool {
    PATTERN_REGISTRY
        .lock()
        .unwrap()
        .set_track_steps(handle, track, steps)
}

/// The pattern a handle plays, as compiled: lets tests check what
/// `pattern.compile` built.
#[cfg(test)]
pub(crate) fn compiled(handle: PatternHandle) -> Option<Pattern> {
    let registry = PATTERN_REGISTRY.lock().unwrap();
    registry
        .clocks
        .get(&handle.id())
        .map(|clock| clock.pattern.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_engine::ENGINE_TEST_LOCK as TEST_GUARD;
    use crate::audio_engine::{Bus, PatchOpts, engine};
    use crate::pattern::compile_pattern;

    fn reset_registry() {
        let _ = stop_all();
    }

    fn default_patch() -> PatchOpts {
        PatchOpts {
            wave: Some(0),
            freq_hz: None,
            volume: Some(0.5),
            param: None,
            shape: None,
            attack_ms: Some(4.0),
            hold_ms: Some(0.0),
            decay_ms: Some(100.0),
            sustain: Some(0.0),
            release_ms: Some(10.0),
            slide_semitones: None,
            slide_ms: None,
        }
    }

    #[test]
    fn advance_reports_step_and_stop_only_affects_one_sequence() {
        let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset_registry();

        let patch = default_patch();
        let looping = compile_pattern("A4, C4, E4", 60.0, 1.0, patch, true, Bus::Music).unwrap();
        let one_shot = compile_pattern("G4, A4, B4", 60.0, 1.0, patch, false, Bus::Music).unwrap();

        let looping_handle = compile_and_add(looping);
        let one_shot_handle = compile_and_add(one_shot);

        assert_eq!(current_step(looping_handle), 0);
        assert_eq!(current_step(one_shot_handle), 0);

        let (note_ons, ended) = advance(1.1);
        assert!(ended.is_empty());
        assert_eq!(current_step(looping_handle), 1);
        assert_eq!(current_step(one_shot_handle), 1);
        assert!(note_ons.iter().any(
            |(owner, note)| *owner == looping_handle.id() && note.owner == looping_handle.id()
        ));
        assert!(
            note_ons
                .iter()
                .any(|(owner, note)| *owner == one_shot_handle.id()
                    && note.owner == one_shot_handle.id())
        );

        assert!(stop(looping_handle));
        assert_eq!(current_step(looping_handle), 0);
        assert_eq!(current_step(one_shot_handle), 1);

        let (_note_ons, ended) = advance(2.1);
        assert!(ended.contains(&one_shot_handle.id()));
        assert_eq!(current_step(one_shot_handle), 0);
        assert_eq!(current_step(looping_handle), 0);

        let _ = stop(one_shot_handle);
        reset_registry();
    }

    #[test]
    fn a_pattern_sought_to_a_step_plays_from_that_step() {
        let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset_registry();

        let patch = default_patch();
        let p = compile_pattern("A4, C4, E4, G4", 60.0, 1.0, patch, true, Bus::Music).unwrap();
        let handle = compile_and_add(p);
        seek(handle, 2);

        let (note_ons, _) = advance(0.016);
        assert_eq!(current_step(handle), 2);
        let e4 = crate::pattern::midi_to_freq(64);
        assert!(
            note_ons
                .iter()
                .any(|(owner, n)| *owner == handle.id() && n.patch.freq_hz == Some(e4)),
            "step 2's note plays at once"
        );
        let _ = advance(1.0);
        assert_eq!(current_step(handle), 3);

        reset_registry();
    }

    #[test]
    fn a_swapped_track_patch_sounds_from_the_next_note_without_stopping() {
        let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset_registry();

        let p =
            compile_pattern("A4, C4, E4", 60.0, 1.0, default_patch(), true, Bus::Music).unwrap();
        let handle = compile_and_add(p);
        let _ = advance(0.5);
        let track = compiled(handle).unwrap().tracks[0].name.clone();
        let louder = PatchOpts {
            volume: Some(0.9),
            ..default_patch()
        };
        assert!(set_track_patch(handle, &track, louder));
        assert!(!set_track_patch(handle, "nope", louder));

        let (note_ons, _) = advance(1.0);
        assert_eq!(current_step(handle), 1, "playback carried on");
        let next = note_ons.iter().find(|(owner, _)| *owner == handle.id());
        assert_eq!(next.unwrap().1.patch.volume, Some(0.9));
        assert_eq!(
            next.unwrap().1.patch.freq_hz,
            Some(crate::pattern::midi_to_freq(60)),
            "the step's own pitch still applies"
        );

        reset_registry();
    }

    #[test]
    fn stop_all_halts_every_sequence_and_resets_step_polling() {
        let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset_registry();

        let patch = default_patch();
        let a = compile_pattern("A4, C4", 60.0, 1.0, patch, true, Bus::Music).unwrap();
        let b = compile_pattern("E4, G4", 60.0, 1.0, patch, true, Bus::Music).unwrap();

        let a_handle = compile_and_add(a);
        let b_handle = compile_and_add(b);

        let (_note_ons, _ended) = advance(1.1);
        assert_eq!(current_step(a_handle), 1);
        assert_eq!(current_step(b_handle), 1);

        let stopped_ids = stop_all();
        assert!(stopped_ids.contains(&a_handle.id()));
        assert!(stopped_ids.contains(&b_handle.id()));
        assert_eq!(current_step(a_handle), 0);
        assert_eq!(current_step(b_handle), 0);

        let (note_ons, ended) = advance(1.1);
        assert!(note_ons.is_empty());
        assert!(ended.is_empty());
        reset_registry();
    }

    #[test]
    fn step_and_stop_on_unknown_or_ended_handles_are_sane_defaults() {
        let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset_registry();

        let patch = default_patch();
        let one_shot = compile_pattern("A4", 60.0, 1.0, patch, false, Bus::Music).unwrap();
        let handle = compile_and_add(one_shot);

        let (_note_ons, ended) = advance(1.1);
        assert!(ended.contains(&handle.id()));
        assert_eq!(current_step(handle), 0);
        assert!(!stop(handle));

        let unknown = crate::pattern::PatternHandle::new(handle.id() + 9_999);
        assert_eq!(current_step(unknown), 0);
        assert!(!stop(unknown));
        reset_registry();
    }

    #[test]
    fn pause_resume_freezes_and_restores_step_for_music_and_sfx_buses() {
        let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset_registry();

        let patch = default_patch();
        let music = compile_pattern("A4, C4, E4", 60.0, 1.0, patch, true, Bus::Music).unwrap();
        let sfx = compile_pattern("G4, B4, D5", 60.0, 1.0, patch, true, Bus::Sfx).unwrap();

        let music_handle = compile_and_add(music);
        let sfx_handle = compile_and_add(sfx);

        let (_note_ons, ended) = advance(1.1);
        assert!(ended.is_empty());
        assert_eq!(current_step(music_handle), 1);
        assert_eq!(current_step(sfx_handle), 1);

        set_paused_all(true);

        let (note_ons_while_paused, ended_while_paused) = advance(1.1);
        assert!(note_ons_while_paused.is_empty());
        assert!(ended_while_paused.is_empty());
        assert_eq!(current_step(music_handle), 1);
        assert_eq!(current_step(sfx_handle), 1);

        set_paused_all(false);

        let (_note_ons_after_resume, ended_after_resume) = advance(1.1);
        assert!(ended_after_resume.is_empty());
        assert_eq!(current_step(music_handle), 2);
        assert_eq!(current_step(sfx_handle), 2);
        reset_registry();
    }

    #[test]
    fn stop_all_before_recompile_prevents_old_sequence_doubling() {
        let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset_registry();

        let patch = default_patch();
        let old_pattern =
            compile_pattern("A4, C4, E4", 60.0, 1.0, patch, true, Bus::Music).unwrap();
        let old_handle = compile_and_add(old_pattern);

        let (_note_ons, ended) = advance(1.1);
        assert!(ended.is_empty());
        assert_eq!(current_step(old_handle), 1);

        let stopped = stop_all();
        assert!(stopped.contains(&old_handle.id()));

        let new_pattern =
            compile_pattern("G4, A4, B4", 60.0, 1.0, patch, true, Bus::Music).unwrap();
        let new_handle = compile_and_add(new_pattern);

        let (note_ons_after_reload, ended_after_reload) = advance(1.1);
        assert!(ended_after_reload.is_empty());
        assert!(!note_ons_after_reload.is_empty());
        assert!(
            note_ons_after_reload
                .iter()
                .all(|(owner, note)| *owner == new_handle.id() && note.owner == new_handle.id())
        );
        assert_eq!(current_step(old_handle), 0);
        assert_eq!(current_step(new_handle), 1);
        reset_registry();
    }

    #[test]
    fn dispatched_voices_carry_owning_pattern_id() {
        // Regression: advance() resolves each NoteOn into a Patch and posts it
        // to the engine. resolve() leaves owner at 0, so the dispatch must tag
        // the voice with its pattern id — otherwise StopOwner (stop /
        // stop_all / end-of-pattern) matches nothing and voices ring forever.
        let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset_registry();
        // Flush any voices left active by earlier tests so we only see ours.
        let _ = engine().active_owners();

        // Sustained ADSR so the voice stays active long enough to inspect.
        let mut patch = default_patch();
        patch.shape = Some(1); // ADSR
        patch.sustain = Some(0.9);
        patch.release_ms = Some(600.0);
        let pattern = compile_pattern("A4", 60.0, 1.0, patch, false, Bus::Music).unwrap();
        let handle = compile_and_add(pattern);

        let (note_ons, _ended) = advance(0.1); // still step 0: fires A4
        assert!(note_ons.iter().any(|(owner, _)| *owner == handle.id()));

        let owners = engine().active_owners();
        assert!(
            owners.contains(&handle.id()),
            "dispatched voice must carry its pattern id (got owners {owners:?})"
        );

        let _ = stop_all();
        reset_registry();
    }

    #[test]
    fn first_step_note_fires_on_initial_advance() {
        // The first advance, still within step 0, must emit step 0's note.
        let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset_registry();

        let patch = default_patch();
        let pattern = compile_pattern("A4, C4, E4", 60.0, 1.0, patch, true, Bus::Music).unwrap();
        let handle = compile_and_add(pattern);

        // dt under one step (1.0s): still on step 0.
        let (note_ons, ended) = advance(0.1);
        assert!(ended.is_empty());
        assert_eq!(current_step(handle), 0);
        assert!(
            note_ons.iter().any(|(owner, note)| *owner == handle.id()
                && note.patch.freq_hz.is_some_and(|f| (f - 440.0).abs() < 0.5)),
            "step 0's note (A4 = 440 Hz) must sound on the first advance, got {:?}",
            note_ons
                .iter()
                .map(|(_, n)| n.patch.freq_hz)
                .collect::<Vec<_>>()
        );
        reset_registry();
    }
}
