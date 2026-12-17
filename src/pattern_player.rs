//! One playing pattern, on the audio side: its [`PatternClock`] and what
//! each track remembers between steps. The mixer ticks it once per output
//! sample, so a step's notes start on the exact sample the step does (ADR
//! 0017).
//!
//! Pure and allocation-free once built: it reads the pattern it's given and
//! reports what to sound as [`Action`]s. The main thread builds it (that's
//! where its per-track memory is allocated) and hands it to the mixer.

use crate::pattern::{NoteOn, Pattern, PatternClock, PitchGlide, Step};

/// What a step asks of the voices.
// A note-on carries its patch, modulator slots and all; the mixer hands
// actions over on the audio thread, where boxing one would allocate.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[expect(
    clippy::large_enum_variant,
    reason = "a note-on carries its whole instrument; actions are made on the audio thread, which can't box"
)]
pub enum Action {
    /// Start `voice` playing `note`.
    NoteOn { note: NoteOn, voice: u32 },
    /// Release `voice`.
    NoteOff { voice: u32 },
    /// Glide the held `voice` to `freq_hz` over `glide_ms`: a sliding tie
    /// (ADR 0016).
    Glide {
        voice: u32,
        freq_hz: f32,
        glide_ms: f32,
    },
    /// Set the held `voice`'s volume: its patch volume × a tie's step
    /// volume, or a note's when the note continues a voice a sliding tie
    /// glided to it.
    SetVolume { voice: u32, volume: f32 },
}

/// What one track of a playing pattern remembers between steps.
#[derive(Debug, Default, Clone, Copy)]
struct TrackPlayback {
    /// The voice the track is sounding or holding.
    voice: Option<u32>,
    /// The pitch the track last played in this playback; rests keep it. A
    /// sliding note glides from here (ADR 0016).
    prev_pitch: Option<f32>,
    /// A sliding tie has sent `voice` gliding to this pitch. The next note
    /// continues the voice if it is that pitch; any other (after a seek)
    /// retriggers.
    legato_to: Option<f32>,
}

/// A playing pattern's clock and track memory.
#[derive(Debug)]
pub struct PatternPlayer {
    /// The pattern's handle id; voices it starts carry it as their owner.
    id: u64,
    clock: PatternClock,
    /// One per track of the pattern it was built for.
    tracks: Vec<TrackPlayback>,
    paused: bool,
    /// The step last started: wrapped in loop mode, the track length once
    /// a one-shot has run out.
    current_step: usize,
    finished: bool,
}

impl PatternPlayer {
    /// A player for `pattern`, about to start step `from`. Allocates: build
    /// it on the main thread.
    pub fn new(id: u64, pattern: &Pattern, from: usize) -> Self {
        let mut clock = PatternClock::new(pattern);
        clock.seek(from as u64);
        Self {
            id,
            clock,
            tracks: vec![TrackPlayback::default(); pattern.tracks.len()],
            paused: false,
            current_step: from,
            finished: false,
        }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn current_step(&self) -> usize {
        self.current_step
    }

    /// A one-shot pattern that has played its last step.
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// A paused player's clock stands still.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Moves to the start of `step`: the next tick plays it. The seek
    /// breaks any phrase: no glide from before it, no legato continuation.
    /// Held voices stay, so the step releases them.
    #[cfg(any(desktop, test))]
    pub fn seek(&mut self, step: usize) {
        self.clock.seek(step as u64);
        self.current_step = step;
        for track in &mut self.tracks {
            track.prev_pitch = None;
            track.legato_to = None;
        }
    }

    /// Advances one output sample. If a step starts on it, plays the step
    /// on every track first, sending what to sound to `emit`. `next_voice`
    /// hands out fresh voice ids. Doesn't allocate.
    pub fn tick(
        &mut self,
        pattern: &Pattern,
        next_voice: &mut impl FnMut() -> u32,
        emit: &mut impl FnMut(Action),
    ) {
        if self.paused || self.finished {
            return;
        }
        let Some(step) = self.clock.tick() else {
            return;
        };
        let len = pattern.max_track_len();
        if len == 0 {
            // Nothing left to play: release what still sounds.
            for state in &mut self.tracks {
                if let Some(voice) = state.voice.take() {
                    emit(Action::NoteOff { voice });
                }
            }
            self.finished = !pattern.looping;
            return;
        }
        let step = step as usize;
        let step = if pattern.looping {
            step % len
        } else {
            step.min(len)
        };
        self.current_step = step;
        for (track, state) in self.tracks.iter_mut().enumerate() {
            if track < pattern.tracks.len() {
                play_step(pattern, track, step, self.id, state, next_voice, emit);
            }
        }
        self.finished = !pattern.looping && step >= len;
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
    next_voice: &mut impl FnMut() -> u32,
    emit: &mut impl FnMut(Action),
) {
    match pattern.track_step(track, step_idx) {
        Some(Step::Pitch(freq, params)) => {
            if state.legato_to == Some(freq)
                && let Some(voice) = state.voice
            {
                // A sliding tie already glided the held voice here.
                if let Some(step_volume) = params.volume {
                    let volume = pattern.tracks[track].voice_volume(step_volume);
                    emit(Action::SetVolume { voice, volume });
                }
            } else {
                if let Some(voice) = state.voice.take() {
                    emit(Action::NoteOff { voice });
                }
                let mut note = pattern.note_on(track, freq, params, owner);
                if params.slide == Some(true)
                    && let Some(prev) = state.prev_pitch
                {
                    let patch = pattern.tracks[track].patch;
                    note.glide = Some(PitchGlide {
                        from_semitones: 12.0 * (prev / freq).log2(),
                        ms: patch.resolve(0, pattern.bus).slide_ms,
                    });
                }
                let voice = next_voice();
                state.voice = Some(voice);
                emit(Action::NoteOn { note, voice });
            }
            state.legato_to = None;
            state.prev_pitch = Some(freq);
        }
        Some(Step::Tie { slide, volume }) => {
            if let (Some(voice), Some(step_volume)) = (state.voice, volume) {
                let volume = pattern.tracks[track].voice_volume(step_volume);
                emit(Action::SetVolume { voice, volume });
            }
            if slide
                && state.legato_to.is_none()
                && let (Some(voice), Some(to)) = (state.voice, pattern.next_pitch(track, step_idx))
            {
                emit(Action::Glide {
                    voice,
                    freq_hz: to,
                    glide_ms: pattern.step_duration_seconds() * 1000.0,
                });
                state.legato_to = Some(to);
            }
        }
        Some(Step::Rest) | None => {
            if let Some(voice) = state.voice.take() {
                emit(Action::NoteOff { voice });
            }
            state.legato_to = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_engine::{Bus, InstrumentOpts, PartOpts};
    use crate::pattern::{StepParams, compile_pattern, parse_note_token};
    use std::collections::BTreeMap;

    /// Samples in one step at 60 bpm, one step a beat.
    const STEP: u64 = crate::synth::SAMPLE_RATE as u64;

    fn default_patch() -> InstrumentOpts {
        InstrumentOpts {
            volume: Some(0.5),
            ..PartOpts {
                model: Some(0),
                attack_ms: Some(4.0),
                hold_ms: Some(0.0),
                decay_ms: Some(100.0),
                sustain: Some(0.0),
                release_ms: Some(10.0),
                ..Default::default()
            }
            .into()
        }
    }

    /// A player and the pattern it plays.
    struct Playing {
        pattern: Pattern,
        player: PatternPlayer,
        voices: u32,
    }

    impl Playing {
        fn new(pattern: Pattern) -> Self {
            let player = PatternPlayer::new(7, &pattern, 0);
            Self {
                pattern,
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
                    &self.pattern,
                    &mut || {
                        *voices += 1;
                        *voices
                    },
                    &mut |a| out.push(a),
                );
            }
            out
        }

        /// Runs through the start of the next step: what it asked.
        fn step(&mut self) -> Vec<Action> {
            self.run(STEP)
        }
    }

    fn one_track(steps: Vec<Step>, patch: InstrumentOpts, looping: bool) -> Playing {
        let mut tracks = BTreeMap::new();
        tracks.insert("lead".to_string(), steps);
        let mut patches = BTreeMap::new();
        patches.insert("lead".to_string(), patch);
        Playing::new(
            crate::pattern::compile_multi_track_pattern_with_steps(
                &tracks,
                60.0,
                1.0,
                &patches,
                looping,
                Bus::Music,
            )
            .unwrap(),
        )
    }

    fn note_ons(actions: &[Action]) -> Vec<NoteOn> {
        actions
            .iter()
            .filter_map(|a| match a {
                Action::NoteOn { note, .. } => Some(*note),
                _ => None,
            })
            .collect()
    }

    fn freqs(actions: &[Action]) -> Vec<f32> {
        note_ons(actions)
            .iter()
            .filter_map(|n| n.patch.freq_hz)
            .collect()
    }

    fn hz(name: &str) -> f32 {
        match parse_note_token(name).unwrap() {
            Step::Pitch(f, _) => f,
            _ => unreachable!(),
        }
    }

    #[test]
    fn step_zero_plays_on_the_first_sample() {
        let p = compile_pattern("A4, C4", 60.0, 1.0, default_patch(), true, Bus::Music).unwrap();
        let mut playing = Playing::new(p);
        assert_eq!(freqs(&playing.run(1)), vec![hz("A4")]);
        assert!(playing.run(STEP - 1).is_empty(), "nothing until step 1");
        assert_eq!(freqs(&playing.run(1)), vec![hz("C4")]);
        assert_eq!(playing.player.current_step(), 1);
    }

    #[test]
    fn notes_carry_their_pattern_as_owner() {
        let p = compile_pattern("A4", 60.0, 1.0, default_patch(), true, Bus::Music).unwrap();
        let mut playing = Playing::new(p);
        assert_eq!(note_ons(&playing.run(1))[0].owner, 7);
    }

    #[test]
    fn a_looping_pattern_wraps_its_step() {
        let p = compile_pattern("A4, C4", 60.0, 1.0, default_patch(), true, Bus::Music).unwrap();
        let mut playing = Playing::new(p);
        let _ = playing.run(2 * STEP);
        assert_eq!(freqs(&playing.run(1)), vec![hz("A4")]);
        assert_eq!(playing.player.current_step(), 0);
        assert!(!playing.player.is_finished());
    }

    #[test]
    fn a_one_shot_releases_its_voices_and_finishes_after_its_last_step() {
        let mut patch = default_patch();
        patch.parts[0].as_mut().unwrap().shape = Some(1); // ADSR: held until released
        let p = compile_pattern("A4, C4", 60.0, 1.0, patch, false, Bus::Music).unwrap();
        let mut playing = Playing::new(p);
        let _ = playing.run(2 * STEP);
        assert!(!playing.player.is_finished());
        assert_eq!(playing.run(1), vec![Action::NoteOff { voice: 2 }]);
        assert!(playing.player.is_finished());
        assert_eq!(playing.player.current_step(), 2);
        assert!(
            playing.run(5 * STEP).is_empty(),
            "a finished pattern is silent"
        );
    }

    #[test]
    fn a_paused_player_stands_still() {
        let p = compile_pattern("A4, C4", 60.0, 1.0, default_patch(), true, Bus::Music).unwrap();
        let mut playing = Playing::new(p);
        let _ = playing.run(STEP / 2);
        playing.player.set_paused(true);
        assert!(playing.run(3 * STEP).is_empty());
        playing.player.set_paused(false);
        assert!(playing.run(STEP / 2).is_empty(), "half a step was left");
        assert_eq!(freqs(&playing.run(1)), vec![hz("C4")]);
    }

    #[test]
    fn a_player_built_from_a_step_starts_there() {
        let p =
            compile_pattern("A4, C4, E4", 60.0, 1.0, default_patch(), true, Bus::Music).unwrap();
        let mut playing = Playing::new(p.clone());
        playing.player = PatternPlayer::new(7, &p, 2);
        assert_eq!(playing.player.current_step(), 2);
        assert_eq!(freqs(&playing.run(1)), vec![hz("E4")]);
    }

    #[test]
    fn a_seek_plays_that_step_on_the_next_sample() {
        let p = compile_pattern(
            "A4, C4, E4, G4",
            60.0,
            1.0,
            default_patch(),
            true,
            Bus::Music,
        )
        .unwrap();
        let mut playing = Playing::new(p);
        let _ = playing.run(10);
        playing.player.seek(2);
        assert_eq!(freqs(&playing.run(1)), vec![hz("E4")]);
        assert_eq!(freqs(&playing.run(STEP)), vec![hz("G4")]);
    }

    #[test]
    fn a_track_emptied_while_playing_falls_silent() {
        // The mixer must never panic: an edit can leave a track with no steps.
        let mut tracks = BTreeMap::new();
        tracks.insert("bass".to_string(), "A2, C3".to_string());
        tracks.insert("lead".to_string(), "E4, G4".to_string());
        let mut patches = BTreeMap::new();
        patches.insert("bass".to_string(), default_patch());
        patches.insert("lead".to_string(), default_patch());
        let p = crate::pattern::compile_multi_track_pattern(
            &tracks,
            60.0,
            1.0,
            &patches,
            true,
            Bus::Music,
        )
        .unwrap();
        let mut playing = Playing::new(p);
        let _ = playing.run(1); // bass is voice 1, lead voice 2
        let lead = playing.pattern.tracks.iter().position(|t| t.name == "lead");
        playing.pattern.tracks[lead.unwrap()].steps.clear();
        let step = playing.run(STEP);
        assert!(step.contains(&Action::NoteOff { voice: 2 }), "{step:?}");
        assert_eq!(freqs(&step), vec![hz("C3")], "bass plays on");

        // With every track empty, the last voice is released too.
        for track in &mut playing.pattern.tracks {
            track.steps.clear();
        }
        assert_eq!(playing.run(STEP), vec![Action::NoteOff { voice: 3 }]);
    }

    #[test]
    fn every_track_plays_on_the_same_sample() {
        let mut tracks = BTreeMap::new();
        tracks.insert("bass".to_string(), "A2, C3".to_string());
        tracks.insert("lead".to_string(), "E4, G4, B4".to_string());
        let mut patches = BTreeMap::new();
        patches.insert("bass".to_string(), default_patch());
        patches.insert("lead".to_string(), default_patch());
        let p = crate::pattern::compile_multi_track_pattern(
            &tracks,
            60.0,
            1.0,
            &patches,
            true,
            Bus::Music,
        )
        .unwrap();
        let mut playing = Playing::new(p);
        let _ = playing.run(2 * STEP);
        // Step 2: bass wraps to its own step 0, lead plays its third note.
        let mut heard = freqs(&playing.run(1));
        heard.sort_by(f32::total_cmp);
        assert_eq!(heard, vec![hz("A2"), hz("B4")]);
    }

    /// Per-step slide playback (ADR 0016). One step = 1 s (60 bpm, 1 step
    /// per beat); the default patch's `slide_ms` falls back to its 100 ms decay.
    mod step_slide {
        use super::*;

        fn note(name: &str) -> Step {
            parse_note_token(name).unwrap()
        }

        fn slide(name: &str) -> Step {
            Step::Pitch(
                hz(name),
                StepParams {
                    volume: None,
                    slide: Some(true),
                },
            )
        }

        fn tie() -> Step {
            Step::Tie {
                slide: false,
                volume: None,
            }
        }

        fn slide_tie() -> Step {
            Step::Tie {
                slide: true,
                volume: None,
            }
        }

        fn sustaining() -> InstrumentOpts {
            let mut patch = default_patch();
            let part = patch.parts[0].as_mut().unwrap();
            part.shape = Some(1); // ADSR
            part.sustain = Some(0.8);
            patch
        }

        /// The glide on the one note-on these actions hold.
        fn glide_of(actions: &[Action]) -> Option<PitchGlide> {
            let ons = note_ons(actions);
            assert_eq!(ons.len(), 1, "expected one note-on, got {ons:?}");
            ons[0].glide
        }

        fn glides(actions: &[Action]) -> Vec<(u32, f32, f32)> {
            actions
                .iter()
                .filter_map(|a| match *a {
                    Action::Glide {
                        voice,
                        freq_hz,
                        glide_ms,
                    } => Some((voice, freq_hz, glide_ms)),
                    _ => None,
                })
                .collect()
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
            let mut patch = default_patch();
            patch.parts[0].as_mut().unwrap().slide_ms = Some(40.0);
            let mut p = one_track(vec![note("C4"), slide("E4")], patch, false);
            assert_eq!(glide_of(&p.run(1)), None);
            // C4 -> E4 is 4 semitones up, so the glide starts 4 below E4.
            assert_glide(glide_of(&p.step()), -4.0, 40.0);
        }

        #[test]
        fn a_sliding_note_glides_over_the_instruments_slide_ms_not_its_parts() {
            let part = |slide_ms| PartOpts {
                slide_ms: Some(slide_ms),
                ..default_patch().parts[0].unwrap()
            };
            let instrument = InstrumentOpts {
                slide_ms: Some(25.0),
                parts: [Some(part(40.0)), Some(part(70.0))],
                ..default_patch()
            };
            let mut p = one_track(vec![note("C4"), slide("E4")], instrument, false);
            let _ = p.run(1);
            assert_glide(glide_of(&p.step()), -4.0, 25.0);
        }

        #[test]
        fn the_glide_time_falls_back_to_the_patch_decay() {
            let mut p = one_track(vec![note("C4"), slide("E4")], default_patch(), false);
            let _ = p.run(1);
            assert_glide(glide_of(&p.step()), -4.0, 100.0);
        }

        #[test]
        fn a_sliding_first_step_plays_plain_then_glides_on_loop_wrap() {
            let mut p = one_track(vec![slide("C4"), note("E4")], default_patch(), true);
            assert_eq!(glide_of(&p.run(1)), None, "first pass");
            assert_eq!(glide_of(&p.step()), None, "plain E4");
            assert_glide(glide_of(&p.step()), 4.0, 100.0);
        }

        #[test]
        fn a_sliding_note_after_a_rest_glides_from_the_note_before_it() {
            let mut p = one_track(
                vec![note("C4"), Step::Rest, slide("E4")],
                default_patch(),
                false,
            );
            let _ = p.run(1);
            let _ = p.step();
            assert_glide(glide_of(&p.step()), -4.0, 100.0);
        }

        #[test]
        fn a_sliding_note_after_a_plain_tie_glides_from_the_held_note() {
            let mut p = one_track(vec![note("C4"), tie(), slide("E4")], sustaining(), false);
            let _ = p.run(1);
            let _ = p.step();
            assert_glide(glide_of(&p.step()), -4.0, 100.0);
        }

        #[test]
        fn a_sliding_tie_glides_the_held_voice_and_the_next_note_continues_it() {
            let mut p = one_track(
                vec![note("C4"), slide_tie(), note("E4")],
                sustaining(),
                false,
            );
            let first = p.run(1);
            let Action::NoteOn {
                voice: held_voice, ..
            } = first[0]
            else {
                panic!("C4 starts a voice: {first:?}");
            };

            let tie_step = p.step();
            let g = glides(&tie_step);
            assert_eq!(tie_step.len(), 1, "only the glide: {tie_step:?}");
            assert_eq!(g[0].0, held_voice);
            assert!((g[0].1 - hz("E4")).abs() < 0.01, "to E4: {g:?}");
            assert!((g[0].2 - 1000.0).abs() < 0.01, "one step: {g:?}");

            let landing = p.step();
            assert!(
                landing.is_empty(),
                "E4 continues the held voice: {landing:?}"
            );
        }

        #[test]
        fn a_continued_note_takes_its_step_volume() {
            let loud_e4 = Step::Pitch(
                hz("E4"),
                StepParams {
                    volume: Some(0.9),
                    slide: None,
                },
            );
            let mut p = one_track(vec![note("C4"), slide_tie(), loud_e4], sustaining(), false);
            let _ = p.run(1);
            let _ = p.step();
            assert_eq!(
                p.step(),
                vec![Action::SetVolume {
                    voice: 1,
                    volume: 0.45
                }],
                "patch volume 0.5 × step volume 0.9"
            );
        }

        #[test]
        fn a_note_other_than_the_glide_target_retriggers_after_a_seek() {
            // A seek skips the landing E4 to G4: G4 isn't where the held
            // voice glided, so it must start its own voice.
            let mut p = one_track(
                vec![note("C4"), slide_tie(), note("E4"), note("G4")],
                sustaining(),
                false,
            );
            let _ = p.run(1);
            assert_eq!(glides(&p.step()).len(), 1);
            p.player.seek(3);
            let skipped = p.run(1);
            assert_eq!(glide_of(&skipped), None);
            assert_eq!(
                skipped[0],
                Action::NoteOff { voice: 1 },
                "the held voice is released"
            );
        }

        #[test]
        fn a_sliding_tie_with_no_next_note_holds() {
            let mut p = one_track(vec![note("C4"), slide_tie()], sustaining(), false);
            let _ = p.run(1);
            assert!(glides(&p.step()).is_empty());
            let mut q = one_track(
                vec![note("C4"), slide_tie(), Step::Rest, note("E4")],
                sustaining(),
                true,
            );
            let _ = q.run(1);
            assert!(glides(&q.step()).is_empty(), "a rest comes first");
        }

        #[test]
        fn a_sliding_tie_on_the_last_step_glides_to_the_first_note_on_loop_wrap() {
            let mut p = one_track(
                vec![note("C4"), note("E4"), slide_tie()],
                sustaining(),
                true,
            );
            let _ = p.run(1);
            let _ = p.step();
            let g = glides(&p.step());
            assert_eq!(g.len(), 1);
            assert!((g[0].1 - hz("C4")).abs() < 0.01);
            assert!(note_ons(&p.step()).is_empty(), "C4 continues");
        }

        #[test]
        fn later_ties_after_a_sliding_tie_hold_the_target() {
            let mut p = one_track(
                vec![note("C4"), slide_tie(), slide_tie(), tie(), note("E4")],
                sustaining(),
                false,
            );
            let _ = p.run(1);
            assert_eq!(glides(&p.step()).len(), 1);
            assert!(glides(&p.step()).is_empty());
            assert!(glides(&p.step()).is_empty());
            assert!(note_ons(&p.step()).is_empty(), "E4 continues");
        }

        fn tie_with_volume(slide: bool) -> Step {
            Step::Tie {
                slide,
                volume: Some(0.25),
            }
        }

        #[test]
        fn a_tie_with_a_volume_sets_the_held_voice_volume_and_leaves_the_pitch() {
            let mut p = one_track(
                vec![note("C4"), tie_with_volume(false)],
                sustaining(),
                false,
            );
            let _ = p.run(1);
            assert_eq!(
                p.step(),
                vec![Action::SetVolume {
                    voice: 1,
                    volume: 0.125
                }],
                "patch volume 0.5 × step volume 0.25"
            );
        }

        #[test]
        fn a_note_plays_at_its_patch_volume_times_its_step_volume() {
            let quiet_c4 = Step::Pitch(
                hz("C4"),
                StepParams {
                    volume: Some(0.5),
                    slide: None,
                },
            );
            let mut p = one_track(vec![quiet_c4, note("E4")], default_patch(), false);
            let volume = |actions: &[Action]| note_ons(actions)[0].patch.volume;
            assert_eq!(volume(&p.run(1)), Some(0.25), "0.5 × 0.5");
            assert_eq!(
                volume(&p.step()),
                Some(0.5),
                "a bare note plays at the patch volume"
            );
        }

        #[test]
        fn a_tie_with_a_volume_and_no_held_voice_sends_nothing() {
            let mut first = one_track(
                vec![tie_with_volume(false), note("C4")],
                sustaining(),
                false,
            );
            assert!(first.run(1).is_empty(), "a tie on the first step");
            let mut after_rest = one_track(
                vec![note("C4"), Step::Rest, tie_with_volume(false)],
                sustaining(),
                false,
            );
            let _ = after_rest.run(1);
            let _ = after_rest.step();
            assert!(after_rest.step().is_empty(), "a tie after a rest");
        }

        #[test]
        fn a_sliding_tie_with_a_volume_glides_and_sets_the_volume() {
            let mut p = one_track(
                vec![note("C4"), tie_with_volume(true), note("E4")],
                sustaining(),
                false,
            );
            let _ = p.run(1);
            let tie_step = p.step();
            assert_eq!(glides(&tie_step).len(), 1, "{tie_step:?}");
            assert!(
                tie_step.contains(&Action::SetVolume {
                    voice: 1,
                    volume: 0.125
                }),
                "{tie_step:?}"
            );
            assert!(p.step().is_empty(), "E4 continues the held voice");
        }

        #[test]
        fn a_new_playback_starts_with_no_previous_note() {
            let mut p = one_track(vec![slide("E4"), note("C4")], default_patch(), true);
            let _ = p.run(1);
            let _ = p.step();
            p.player = PatternPlayer::new(8, &p.pattern, 0);
            assert_eq!(glide_of(&p.run(1)), None);
        }
    }
}
