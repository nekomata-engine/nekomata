use crate::pattern::{NoteOn, Pattern, PatternClock, PatternHandle, PitchGlide, Step};
use std::collections::HashMap;
use std::sync::Mutex;

lazy_static::lazy_static! {
    static ref PATTERN_REGISTRY: Mutex<PatternRegistry> = Mutex::new(PatternRegistry::new());
}

struct PatternRegistry {
    clocks: HashMap<u64, PatternClock>,
    next_id: u64,
    last_step: HashMap<u64, usize>,
    /// Playback state per (pattern id, track index).
    tracks: HashMap<(u64, usize), TrackPlayback>,
}

/// What one track of a playing pattern remembers between steps.
#[derive(Debug, Default)]
struct TrackPlayback {
    /// The voice the track is sounding or holding.
    voice: Option<u32>,
    /// The pitch the track last played in this playback; rests keep it. A
    /// sliding note glides from here (ADR 0016).
    prev_pitch: Option<f32>,
    /// A sliding tie has sent `voice` gliding to this pitch. The next note
    /// continues the voice if it is that pitch; any other (a step skipped
    /// on a long frame) retriggers.
    legato_to: Option<f32>,
}

/// A legato glide posted to a held voice by a sliding tie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegatoGlide {
    pub voice_id: u32,
    pub freq_hz: f32,
    pub glide_ms: f32,
}

/// Everything one [`advance`] posted to the audio engine, by owning pattern.
#[derive(Debug, Default)]
pub struct Advanced {
    /// Notes started, with the voice id each one got.
    pub note_ons: Vec<(u64, NoteOn, u32)>,
    /// Voices released.
    pub note_offs: Vec<(u64, u32)>,
    /// Held voices sent gliding by a sliding tie.
    pub glides: Vec<(u64, LegatoGlide)>,
    /// Step volumes applied to a voice a note continues after a sliding tie.
    pub volume_changes: Vec<(u64, u32, f32)>,
    /// One-shot patterns that finished.
    pub ended: Vec<u64>,
}

#[allow(dead_code)]
impl PatternRegistry {
    fn new() -> Self {
        Self {
            clocks: HashMap::new(),
            next_id: 1,
            last_step: HashMap::new(),
            tracks: HashMap::new(),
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
        self.tracks.retain(|k, _| k.0 != pattern_id);
        existed
    }

    fn stop_all(&mut self) -> Vec<u64> {
        let ids = self.clocks.keys().copied().collect();
        self.clocks.clear();
        self.last_step.clear();
        self.tracks.clear();
        ids
    }

    fn advance(&mut self, dt: f32) -> Advanced {
        use crate::audio_engine::{Event, engine};

        let mut out = Advanced::default();

        for (id, clock) in self.clocks.iter_mut() {
            clock.advance(dt);

            if clock.current_step != self.last_step[id] {
                let pattern = &clock.pattern;
                let step_idx = clock.current_step;
                for track in 0..pattern.tracks.len() {
                    let state = self.tracks.entry((*id, track)).or_default();
                    play_step(pattern, track, step_idx, *id, state, &mut out);
                }
            }

            self.last_step.insert(*id, clock.current_step);

            if clock.is_finished() {
                out.ended.push(*id);
            }
        }

        for id in &out.ended {
            self.clocks.remove(id);
            self.last_step.remove(id);
            self.tracks.retain(|k, _| k.0 != *id);
        }

        // Audio dispatch, in order: releases, new notes, glides, volumes.
        let engine = engine();
        for &(_, voice_id) in &out.note_offs {
            engine.post(Event::NoteOff { id: voice_id });
        }
        for (pattern_id, note_on, voice_id) in &out.note_ons {
            let mut patch = note_on.patch.resolve(*voice_id, note_on.bus);
            // Tag the voice with its owning pattern so StopOwner (stop /
            // stop_all / end-of-pattern) can release it; resolve() leaves
            // owner at 0.
            patch.owner = *pattern_id;
            if let Some(glide) = note_on.glide {
                patch.glide_from_semitones = glide.from_semitones;
                patch.glide_ms = glide.ms;
            }
            engine.post(Event::NoteOn(patch));
        }
        for &(_, g) in &out.glides {
            engine.post(Event::Glide {
                id: g.voice_id,
                freq_hz: g.freq_hz,
                glide_ms: g.glide_ms,
            });
        }
        for &(_, voice_id, volume) in &out.volume_changes {
            engine.post(Event::SetParam {
                id: voice_id,
                freq_hz: None,
                volume: Some(volume),
            });
        }
        for pattern_id in &out.ended {
            engine.post(Event::StopOwner { owner: *pattern_id });
        }

        out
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
        // The seek breaks any phrase: no glide from before it, no legato
        // continuation. Held voices stay so the next step releases them.
        let id = handle.id();
        for (_, state) in self.tracks.iter_mut().filter(|(k, _)| k.0 == id) {
            state.prev_pitch = None;
            state.legato_to = None;
        }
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
}

/// Plays one track's step: what it sounds, releases, or glides, given what
/// the track did before (ADR 0016).
fn play_step(
    pattern: &Pattern,
    track: usize,
    step_idx: usize,
    owner: u64,
    state: &mut TrackPlayback,
    out: &mut Advanced,
) {
    match pattern.track_step(track, step_idx) {
        Some(Step::Pitch(freq, params)) => {
            if state.legato_to == Some(freq)
                && let Some(voice) = state.voice
            {
                // A sliding tie already glided the held voice here.
                if let Some(volume) = params.volume {
                    out.volume_changes.push((owner, voice, volume));
                }
            } else {
                if let Some(voice) = state.voice.take() {
                    out.note_offs.push((owner, voice));
                }
                let mut note_on = pattern.note_on(track, freq, params, owner);
                if params.slide == Some(true)
                    && let Some(prev) = state.prev_pitch
                {
                    let patch = pattern.tracks[track].patch;
                    note_on.glide = Some(PitchGlide {
                        from_semitones: 12.0 * (prev / freq).log2(),
                        ms: patch.resolve(0, pattern.bus).slide_ms,
                    });
                }
                let voice = crate::audio_engine::engine().next_id();
                state.voice = Some(voice);
                out.note_ons.push((owner, note_on, voice));
            }
            state.legato_to = None;
            state.prev_pitch = Some(freq);
        }
        Some(Step::Tie { slide }) => {
            if slide
                && state.legato_to.is_none()
                && let (Some(voice), Some(to)) = (state.voice, pattern.next_pitch(track, step_idx))
            {
                out.glides.push((
                    owner,
                    LegatoGlide {
                        voice_id: voice,
                        freq_hz: to,
                        glide_ms: pattern.step_duration_seconds() * 1000.0,
                    },
                ));
                state.legato_to = Some(to);
            }
        }
        Some(Step::Rest) | None => {
            if let Some(voice) = state.voice.take() {
                out.note_offs.push((owner, voice));
            }
            state.legato_to = None;
        }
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

pub fn advance(dt: f32) -> Advanced {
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

        let Advanced {
            note_ons, ended, ..
        } = advance(1.1);
        assert!(ended.is_empty());
        assert_eq!(current_step(looping_handle), 1);
        assert_eq!(current_step(one_shot_handle), 1);
        assert!(
            note_ons
                .iter()
                .any(|(owner, note, _)| *owner == looping_handle.id()
                    && note.owner == looping_handle.id())
        );
        assert!(
            note_ons
                .iter()
                .any(|(owner, note, _)| *owner == one_shot_handle.id()
                    && note.owner == one_shot_handle.id())
        );

        assert!(stop(looping_handle));
        assert_eq!(current_step(looping_handle), 0);
        assert_eq!(current_step(one_shot_handle), 1);

        let Advanced {
            note_ons: _note_ons,
            ended,
            ..
        } = advance(2.1);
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

        let note_ons = advance(0.016).note_ons;
        assert_eq!(current_step(handle), 2);
        let e4 = crate::pattern::midi_to_freq(64);
        assert!(
            note_ons
                .iter()
                .any(|(owner, n, _)| *owner == handle.id() && n.patch.freq_hz == Some(e4)),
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

        let note_ons = advance(1.0).note_ons;
        assert_eq!(current_step(handle), 1, "playback carried on");
        let next = note_ons.iter().find(|(owner, _, _)| *owner == handle.id());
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

        let Advanced {
            note_ons: _note_ons,
            ended: _ended,
            ..
        } = advance(1.1);
        assert_eq!(current_step(a_handle), 1);
        assert_eq!(current_step(b_handle), 1);

        let stopped_ids = stop_all();
        assert!(stopped_ids.contains(&a_handle.id()));
        assert!(stopped_ids.contains(&b_handle.id()));
        assert_eq!(current_step(a_handle), 0);
        assert_eq!(current_step(b_handle), 0);

        let Advanced {
            note_ons, ended, ..
        } = advance(1.1);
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

        let Advanced {
            note_ons: _note_ons,
            ended,
            ..
        } = advance(1.1);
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

        let Advanced {
            note_ons: _note_ons,
            ended,
            ..
        } = advance(1.1);
        assert!(ended.is_empty());
        assert_eq!(current_step(music_handle), 1);
        assert_eq!(current_step(sfx_handle), 1);

        set_paused_all(true);

        let Advanced {
            note_ons: note_ons_while_paused,
            ended: ended_while_paused,
            ..
        } = advance(1.1);
        assert!(note_ons_while_paused.is_empty());
        assert!(ended_while_paused.is_empty());
        assert_eq!(current_step(music_handle), 1);
        assert_eq!(current_step(sfx_handle), 1);

        set_paused_all(false);

        let Advanced {
            note_ons: _note_ons_after_resume,
            ended: ended_after_resume,
            ..
        } = advance(1.1);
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

        let Advanced {
            note_ons: _note_ons,
            ended,
            ..
        } = advance(1.1);
        assert!(ended.is_empty());
        assert_eq!(current_step(old_handle), 1);

        let stopped = stop_all();
        assert!(stopped.contains(&old_handle.id()));

        let new_pattern =
            compile_pattern("G4, A4, B4", 60.0, 1.0, patch, true, Bus::Music).unwrap();
        let new_handle = compile_and_add(new_pattern);

        let Advanced {
            note_ons: note_ons_after_reload,
            ended: ended_after_reload,
            ..
        } = advance(1.1);
        assert!(ended_after_reload.is_empty());
        assert!(!note_ons_after_reload.is_empty());
        assert!(
            note_ons_after_reload
                .iter()
                .all(|(owner, note, _)| *owner == new_handle.id() && note.owner == new_handle.id())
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

        let Advanced {
            note_ons,
            ended: _ended,
            ..
        } = advance(0.1); // still step 0: fires A4
        assert!(note_ons.iter().any(|(owner, _, _)| *owner == handle.id()));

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
        let Advanced {
            note_ons, ended, ..
        } = advance(0.1);
        assert!(ended.is_empty());
        assert_eq!(current_step(handle), 0);
        assert!(
            note_ons.iter().any(|(owner, note, _)| *owner == handle.id()
                && note.patch.freq_hz.is_some_and(|f| (f - 440.0).abs() < 0.5)),
            "step 0's note (A4 = 440 Hz) must sound on the first advance, got {:?}",
            note_ons
                .iter()
                .map(|(_, n, _)| n.patch.freq_hz)
                .collect::<Vec<_>>()
        );
        reset_registry();
    }

    /// Per-step slide playback (ADR 0016). One step = 1 s (60 bpm, 1 step
    /// per beat); the default patch's `slide_ms` falls back to its 100 ms decay.
    mod step_slide {
        use super::*;
        use crate::pattern::{PitchGlide, Step, StepParams, parse_note_token};
        use std::collections::BTreeMap;

        fn note(name: &str) -> Step {
            parse_note_token(name).unwrap()
        }

        fn slide(name: &str) -> Step {
            match note(name) {
                Step::Pitch(f, _) => Step::Pitch(
                    f,
                    StepParams {
                        volume: None,
                        slide: Some(true),
                    },
                ),
                _ => unreachable!(),
            }
        }

        fn tie() -> Step {
            Step::Tie { slide: false }
        }

        fn slide_tie() -> Step {
            Step::Tie { slide: true }
        }

        fn hz(name: &str) -> f32 {
            match note(name) {
                Step::Pitch(f, _) => f,
                _ => unreachable!(),
            }
        }

        fn play(steps: Vec<Step>, patch: PatchOpts, looping: bool) -> PatternHandle {
            let mut tracks = BTreeMap::new();
            tracks.insert("lead".to_string(), steps);
            let mut patches = BTreeMap::new();
            patches.insert("lead".to_string(), patch);
            let pattern = crate::pattern::compile_multi_track_pattern_with_steps(
                &tracks,
                60.0,
                1.0,
                &patches,
                looping,
                Bus::Music,
            )
            .unwrap();
            compile_and_add(pattern)
        }

        fn sustaining() -> PatchOpts {
            let mut patch = default_patch();
            patch.shape = Some(1); // ADSR
            patch.sustain = Some(0.8);
            patch
        }

        /// The glide on the one note-on this advance fired for `handle`.
        fn glide_of(step: &Advanced, handle: PatternHandle) -> Option<PitchGlide> {
            let ons: Vec<_> = step
                .note_ons
                .iter()
                .filter(|(owner, _, _)| *owner == handle.id())
                .collect();
            assert_eq!(ons.len(), 1, "expected one note-on, got {ons:?}");
            ons[0].1.glide
        }

        fn assert_glide(glide: Option<PitchGlide>, from_semitones: f32, ms: f32) {
            let g = glide.expect("expected a glide");
            assert!(
                (g.from_semitones - from_semitones).abs() < 0.01 && (g.ms - ms).abs() < 0.01,
                "glide {g:?}, want from {from_semitones} st over {ms} ms"
            );
        }

        #[test]
        fn a_sliding_note_glides_from_the_previous_note_over_the_patch_slide_ms() {
            let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
            reset_registry();
            let mut patch = default_patch();
            patch.slide_ms = Some(40.0);
            let h = play(vec![note("C4"), slide("E4")], patch, false);
            assert_eq!(glide_of(&advance(0.1), h), None);
            // C4 -> E4 is 4 semitones up, so the glide starts 4 below E4.
            assert_glide(glide_of(&advance(1.0), h), -4.0, 40.0);
            reset_registry();
        }

        #[test]
        fn the_glide_time_falls_back_to_the_patch_decay() {
            let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
            reset_registry();
            let h = play(vec![note("C4"), slide("E4")], default_patch(), false);
            let _ = advance(0.1);
            assert_glide(glide_of(&advance(1.0), h), -4.0, 100.0);
            reset_registry();
        }

        #[test]
        fn a_sliding_first_step_plays_plain_then_glides_on_loop_wrap() {
            let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
            reset_registry();
            let h = play(vec![slide("C4"), note("E4")], default_patch(), true);
            assert_eq!(glide_of(&advance(0.1), h), None, "first pass");
            assert_eq!(glide_of(&advance(1.0), h), None, "plain E4");
            assert_glide(glide_of(&advance(1.0), h), 4.0, 100.0);
            reset_registry();
        }

        #[test]
        fn a_sliding_note_after_a_rest_glides_from_the_note_before_it() {
            let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
            reset_registry();
            let h = play(
                vec![note("C4"), Step::Rest, slide("E4")],
                default_patch(),
                false,
            );
            let _ = advance(0.1);
            let _ = advance(1.0);
            assert_glide(glide_of(&advance(1.0), h), -4.0, 100.0);
            reset_registry();
        }

        #[test]
        fn a_sliding_note_after_a_plain_tie_glides_from_the_held_note() {
            let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
            reset_registry();
            let h = play(vec![note("C4"), tie(), slide("E4")], sustaining(), false);
            let _ = advance(0.1);
            let _ = advance(1.0);
            assert_glide(glide_of(&advance(1.0), h), -4.0, 100.0);
            reset_registry();
        }

        #[test]
        fn a_sliding_tie_glides_the_held_voice_and_the_next_note_continues_it() {
            let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
            reset_registry();
            let h = play(
                vec![note("C4"), slide_tie(), note("E4")],
                sustaining(),
                false,
            );
            let first = advance(0.1);
            let held_voice = first.note_ons[0].2;

            let tie_step = advance(1.0);
            assert!(tie_step.note_ons.is_empty() && tie_step.note_offs.is_empty());
            assert_eq!(tie_step.glides.len(), 1, "{:?}", tie_step.glides);
            let (owner, g) = tie_step.glides[0];
            assert_eq!(owner, h.id());
            assert_eq!(g.voice_id, held_voice);
            assert!((g.freq_hz - hz("E4")).abs() < 0.01, "to E4: {g:?}");
            assert!((g.glide_ms - 1000.0).abs() < 0.01, "one step: {g:?}");

            let landing = advance(1.0);
            assert!(
                landing.note_ons.is_empty() && landing.note_offs.is_empty(),
                "E4 continues the held voice: {landing:?}"
            );
            reset_registry();
        }

        #[test]
        fn a_note_other_than_the_glide_target_retriggers_after_a_skipped_step() {
            // A long frame skips the landing E4 and lands on G4: G4 isn't
            // where the held voice glided, so it must start its own voice.
            let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
            reset_registry();
            let h = play(
                vec![note("C4"), slide_tie(), note("E4"), note("G4")],
                sustaining(),
                false,
            );
            let _ = advance(0.1);
            assert_eq!(advance(1.0).glides.len(), 1);
            let skipped = advance(2.0);
            assert_eq!(glide_of(&skipped, h), None);
            assert_eq!(skipped.note_offs.len(), 1, "the held voice is released");
            reset_registry();
        }

        #[test]
        fn a_sliding_tie_with_no_next_note_holds() {
            let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
            reset_registry();
            let _ = play(
                vec![note("C4"), slide_tie(), Step::Rest, note("E4")],
                sustaining(),
                true,
            );
            let _ = play(vec![note("C4"), slide_tie()], sustaining(), false);
            let _ = advance(0.1);
            let tie_step = advance(1.0);
            assert!(tie_step.glides.is_empty(), "{:?}", tie_step.glides);
            reset_registry();
        }

        #[test]
        fn a_sliding_tie_on_the_last_step_glides_to_the_first_note_on_loop_wrap() {
            let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
            reset_registry();
            let _ = play(
                vec![note("C4"), note("E4"), slide_tie()],
                sustaining(),
                true,
            );
            let _ = advance(0.1);
            let _ = advance(1.0);
            let tie_step = advance(1.0);
            assert_eq!(tie_step.glides.len(), 1);
            assert!((tie_step.glides[0].1.freq_hz - hz("C4")).abs() < 0.01);
            let wrap = advance(1.0);
            assert!(wrap.note_ons.is_empty(), "C4 continues: {wrap:?}");
            reset_registry();
        }

        #[test]
        fn later_ties_after_a_sliding_tie_hold_the_target() {
            let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
            reset_registry();
            let _ = play(
                vec![note("C4"), slide_tie(), slide_tie(), tie(), note("E4")],
                sustaining(),
                false,
            );
            let _ = advance(0.1);
            assert_eq!(advance(1.0).glides.len(), 1);
            assert!(advance(1.0).glides.is_empty());
            assert!(advance(1.0).glides.is_empty());
            assert!(advance(1.0).note_ons.is_empty(), "E4 continues");
            reset_registry();
        }

        #[test]
        fn a_new_playback_starts_with_no_previous_note() {
            let _guard = TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
            reset_registry();
            let steps = vec![slide("E4"), note("C4")];
            let old = play(steps.clone(), default_patch(), true);
            let _ = advance(0.1);
            let _ = advance(1.0);
            assert!(stop(old));
            let new = play(steps, default_patch(), true);
            assert_eq!(glide_of(&advance(0.1), new), None);
            reset_registry();
        }
    }
}
