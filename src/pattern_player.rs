//! One playing pattern, on the audio side: its [`PatternClock`] and what
//! each track remembers between steps. The mixer ticks it once per output
//! sample, so a step's notes start on the exact sample the step does (ADR
//! 0017), and a step command's tick-timed actions on the exact sample of
//! their tick (ADR 0023).
//!
//! Pure and allocation-free once built: it reads the pattern it's given and
//! reports what to sound as [`Action`]s. The main thread builds it (that's
//! where its per-track memory is allocated) and hands it to the mixer.
//!
//! Every step command acts from one place, [`tick_track`]: one arm per
//! command type, called on each of a step's six ticks. What a command must
//! remember past its step goes in [`TrackPlayback`], a field (or a small
//! struct of them) per command.

use crate::audio_engine::{PitchMotion, SoundControl};
use crate::effect::Xorshift32;
use crate::pattern::{NoteOn, Pattern, PatternClock, PitchGlide, Step, TICKS_PER_STEP};
use crate::step_command::{CommandType, StepCommand};

/// What a step asks of the voices.
// A note-on carries its patch, modulator slots and all; the mixer hands
// actions over on the audio thread, where boxing one would allocate.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Copy, PartialEq)]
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
    /// Stop `voice` dead, release and all: a `KIL` step command.
    Kill { voice: u32 },
    /// Set one sound control of `voice` to `value` on every part, or back
    /// to the part's own value with `None`: a sound step command (ADR 0024).
    SetSound {
        voice: u32,
        control: SoundControl,
        value: Option<f32>,
    },
    /// Start or stop a bend or vibrato on `voice`: a `PBN` or `PVB` step
    /// command, or a note that continues the voice stopping them.
    PitchMotion { voice: u32, motion: PitchMotion },
    /// Glide into `note`, which carries its glide, from the held voice
    /// `from`: a `PSL` step command (ADR 0025). Legato while `from` still
    /// sounds: that voice moves to the note, with no new attack, and is
    /// `voice` from then on. Once it has ended, `note` starts on `voice`
    /// and glides from the old pitch.
    GlideNote { from: u32, note: NoteOn, voice: u32 },
}

/// What one track of a playing pattern remembers between steps.
#[derive(Debug, Default, Clone, Copy)]
struct TrackPlayback {
    /// The voice the track is sounding or holding.
    voice: Option<u32>,
    /// The voice the track last released, which may still sound its
    /// release: a `KIL` on a rest cuts it.
    released: Option<u32>,
    /// The pitch the track last played in this playback; rests keep it. A
    /// sliding note glides from here (ADR 0016).
    prev_pitch: Option<f32>,
    /// A sliding tie has sent `voice` gliding to this pitch. The next note
    /// continues the voice if it is that pitch; any other (after a seek)
    /// retriggers.
    legato_to: Option<f32>,
    /// The step the track is in, which its ticks act on.
    now: TrackStep,
    /// The voice a sound command last moved: a note that continues it
    /// puts its sound back to the instrument's.
    sound_moved: Option<u32>,
    /// The arpeggio an `ARP` set on the held voice, which goes on through
    /// the ties after it.
    arp: Option<Arp>,
    /// The voice a `PBN` or `PVB` last moved: a note that continues it
    /// stops the bend and vibrato.
    pitch_moved: Option<u32>,
    /// Where `HOP`s have sent the track.
    hop: Hop,
    /// The track's dice for `CHA`.
    chance: Chance,
    /// The step is a `CHA` the dice skipped: the track holds through it.
    skipping: bool,
}

/// An `ARPxy` playing on a held voice: its pitch, then +x, then +y
/// semitones, one per tick.
#[derive(Debug, Clone, Copy)]
struct Arp {
    voice: u32,
    /// The voice's own pitch, in Hz.
    base: f32,
    /// The three offsets in semitones, the first 0.
    offsets: [u8; 3],
    /// The offset the voice sounds now.
    at: u8,
}

/// Where `HOP`s have sent a track: from a `HOP`'s target on it plays its
/// own steps, one a step, instead of the pattern's shared step.
#[derive(Debug, Default, Clone, Copy)]
struct Hop {
    /// The step a `HOP` on the step just played sends the track to.
    to: Option<usize>,
    /// The track's own step since a `HOP`; `None` while it follows the
    /// shared step.
    at: Option<usize>,
}

impl Hop {
    /// The step `track` plays when the pattern starts shared step `step`
    /// (wrapped in loop mode), moving on from the one before.
    fn step_at(&mut self, pattern: &Pattern, track: usize, step: usize) -> TrackStep {
        self.at = match self.to.take() {
            Some(to) => Some(to),
            // A looping pattern starting over brings every track back to
            // its shared step, so each pass plays the same.
            None if pattern.looping && step == 0 => None,
            None => self.at.map(|at| at + 1),
        };
        let Some(at) = self.at else {
            return TrackStep {
                idx: step,
                step: pattern.track_step(track, step),
            };
        };
        // An edit may have shortened the track since.
        let steps = &pattern.tracks[track].steps;
        let at = if pattern.looping {
            at % steps.len().max(1)
        } else {
            at.min(steps.len())
        };
        self.at = Some(at);
        TrackStep {
            idx: at,
            step: steps.get(at).copied(),
        }
    }
}

/// A track's dice for `CHA`, seeded afresh for every playback.
#[derive(Debug, Clone, Copy)]
struct Chance(Xorshift32);

impl Default for Chance {
    fn default() -> Self {
        Self(Xorshift32::new(1))
    }
}

impl Chance {
    /// Whether a `CHA` step with `value` plays: with chance value/FF, so
    /// `CHAFF` always plays and `CHA00` never does.
    fn plays(&mut self, value: u8) -> bool {
        // 0 to 254, evenly: the generator never yields 0.
        let roll = (u64::from(self.0.next_u32()) * 255) >> 32;
        roll < u64::from(value)
    }
}

/// A seed no other playback is likely to share: the clock, a count of
/// playbacks, and the pattern's id.
fn fresh_seed(id: u64) -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static PLAYBACKS: AtomicU32 = AtomicU32::new(0);
    let clock = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos() ^ d.as_secs() as u32);
    let count = PLAYBACKS.fetch_add(1, Ordering::Relaxed);
    clock ^ count.wrapping_mul(0x9E37_79B9) ^ (id as u32) ^ ((id >> 32) as u32)
}

/// The step a track is in: its index in the track, and the step (`None`
/// once a one-shot track has run out). A copy, so an edit swapped in
/// mid-step changes the next step, not this one.
#[derive(Debug, Default, Clone, Copy)]
struct TrackStep {
    idx: usize,
    step: Option<Step>,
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
    /// a one-shot has run out. A step starts on its first tick, even when
    /// a `DEL` holds back what it plays.
    current_step: usize,
    finished: bool,
}

/// Where a track's steps sound: the owner its voices carry, the tempo
/// their synced LFOs take, fresh voice ids, and the actions out.
struct Out<'a, N, E> {
    owner: u64,
    tempo_bpm: f32,
    next_voice: &'a mut N,
    emit: &'a mut E,
}

impl<N: FnMut() -> u32, E: FnMut(Action)> Out<'_, N, E> {
    /// A step's length in ms at the current tempo, which a `TPO` may have
    /// changed from the pattern's.
    fn step_ms(&self, pattern: &Pattern) -> f32 {
        60_000.0 / (self.tempo_bpm * pattern.steps_per_beat)
    }

    /// Releases the track's voice, if it holds one.
    fn release(&mut self, state: &mut TrackPlayback) {
        if let Some(voice) = state.voice.take() {
            (self.emit)(Action::NoteOff { voice });
            state.released = Some(voice);
        }
    }
}

impl PatternPlayer {
    /// A player for `pattern`, about to start step `from`. Allocates: build
    /// it on the main thread.
    pub fn new(id: u64, pattern: &Pattern, from: usize) -> Self {
        let mut clock = PatternClock::new(pattern);
        clock.seek(from as u64);
        let mut player = Self {
            id,
            clock,
            tracks: vec![TrackPlayback::default(); pattern.tracks.len()],
            paused: false,
            current_step: from,
            finished: false,
        };
        // `CHA` is random on every playback (ADR 0023).
        player.seed_tracks(fresh_seed(id));
        player
    }

    /// Seeds every track's `CHA` dice from `seed`.
    fn seed_tracks(&mut self, seed: u32) {
        let mut seeds = Xorshift32::new(seed);
        for track in &mut self.tracks {
            track.chance = Chance(Xorshift32::new(seeds.next_u32()));
        }
    }

    /// Makes `CHA` draw the same steps for the same `seed`: tests only;
    /// games and the editor get a fresh draw every playback.
    #[cfg(test)]
    fn seed_chance(&mut self, seed: u32) {
        self.seed_tracks(seed);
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
            track.arp = None;
            track.hop = Hop::default();
        }
    }

    /// Advances one output sample. If a step or one of its ticks starts on
    /// it, plays that tick on every track, sending what to sound to `emit`.
    /// `next_voice` hands out fresh voice ids. Doesn't allocate.
    pub fn tick(
        &mut self,
        pattern: &Pattern,
        next_voice: &mut impl FnMut() -> u32,
        emit: &mut impl FnMut(Action),
    ) {
        if self.paused || self.finished {
            return;
        }
        let Some(at) = self.clock.tick() else {
            return;
        };
        let mut out = Out {
            owner: self.id,
            tempo_bpm: self.clock.bpm(),
            next_voice,
            emit,
        };
        if at.tick == 0 {
            self.start_step(pattern, at.step as usize, &mut out);
            return;
        }
        for (track, state) in self.tracks.iter_mut().enumerate() {
            if track < pattern.tracks.len() {
                tick_track(pattern, track, state, at.tick, &mut out);
            }
        }
    }

    /// Starts shared step `step` (unwrapped) on every track: its tick 0.
    fn start_step(
        &mut self,
        pattern: &Pattern,
        step: usize,
        out: &mut Out<impl FnMut() -> u32, impl FnMut(Action)>,
    ) {
        let len = pattern.max_track_len();
        if len == 0 {
            // Nothing left to play: release what still sounds.
            for state in &mut self.tracks {
                state.now = TrackStep::default();
                out.release(state);
            }
            self.finished = !pattern.looping;
            return;
        }
        let step = if pattern.looping { step % len } else { step };
        let mut playing = false;
        for (track, state) in self.tracks.iter_mut().enumerate() {
            if track < pattern.tracks.len() {
                state.now = state.hop.step_at(pattern, track, step);
                playing |= state.now.step.is_some();
            }
        }
        // A `TPO` sets the tempo before any track plays, so the step's
        // notes all take it; the rightmost wins.
        if let Some(bpm) = self.tracks[..pattern.tracks.len().min(self.tracks.len())]
            .iter()
            .rev()
            .find_map(|state| step_tempo(state.now))
        {
            self.clock.set_bpm(bpm);
            out.tempo_bpm = bpm;
        }
        for (track, state) in self.tracks.iter_mut().enumerate() {
            if track < pattern.tracks.len() {
                tick_track(pattern, track, state, 0, out);
            }
        }
        // A one-shot plays on past its length while a `HOP` keeps a track
        // going.
        self.current_step = if playing { step } else { step.min(len) };
        self.finished = !pattern.looping && !playing;
    }
}

/// The tempo a step's `TPO` sets, in bpm: none for `TPO00`.
fn step_tempo(now: TrackStep) -> Option<f32> {
    let cmd = now.step?.cmd()?;
    (cmd.kind == CommandType::Tpo && cmd.value > 0).then(|| f32::from(cmd.value))
}

/// Tick `tick` (0 to 5; 0 is the start) of `track`'s step: the one place
/// a step command acts (ADR 0023). A step without one plays on its start.
/// Ticks stop at the next step, so a command value reaching it does
/// nothing: a `DEL06` step never plays, a `KIL06` never kills.
fn tick_track(
    pattern: &Pattern,
    track: usize,
    state: &mut TrackPlayback,
    tick: u8,
    out: &mut Out<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    let now = state.now;
    // A `CHA` step the dice skip isn't there: the track holds, as through
    // a tie, so an arpeggio, sound or bend on its voice goes on.
    if tick == 0 {
        state.skipping = now
            .step
            .and_then(|step| step.cmd())
            .is_some_and(|cmd| cmd.kind == CommandType::Cha && !state.chance.plays(cmd.value));
    }
    if state.skipping {
        let held = TrackStep {
            step: Some(Step::TIE),
            ..now
        };
        return arpeggiate(held, state, tick, out);
    }
    arpeggiate(now, state, tick, out);
    let Some(cmd) = now.step.and_then(|step| step.cmd()) else {
        if tick == 0 {
            play_step(pattern, track, now, state, out);
        }
        return;
    };
    match cmd.kind {
        // The whole step waits: on a note or tie the release before it
        // too, on a rest its release.
        CommandType::Del => {
            if tick == cmd.value {
                play_step(pattern, track, now, state, out);
            }
        }
        // The held voice, or on a rest the one it released, stops dead.
        CommandType::Kil => {
            if tick == 0 {
                play_step(pattern, track, now, state, out);
            }
            if tick == cmd.value
                && let Some(voice) = state.voice.take().or(state.released.take())
            {
                (out.emit)(Action::Kill { voice });
            }
        }
        CommandType::Off => {
            if tick == 0 {
                play_step(pattern, track, now, state, out);
            }
            if tick == cmd.value {
                out.release(state);
            }
        }
        CommandType::Psl => {
            if tick == 0 {
                glide_into_note(pattern, track, now, state, cmd.value, out);
            }
        }
        // The note it starts, the voice a tie holds, or the one a rest
        // released takes the value; the next note's fresh voice starts
        // from the instrument's again (ADR 0024).
        CommandType::Har
        | CommandType::Tbr
        | CommandType::Mor
        | CommandType::Cut
        | CommandType::Res
        | CommandType::Aux => {
            if tick == 0 {
                play_step(pattern, track, now, state, out);
                if let Some(voice) = state.voice.or(state.released)
                    && let Some(control) = sound_control(cmd.kind)
                {
                    (out.emit)(Action::SetSound {
                        voice,
                        control,
                        value: Some(f32::from(cmd.value) / 255.0),
                    });
                    state.sound_moved = Some(voice);
                }
            }
        }
        // The note it starts, or the voice a tie holds, bends or swings
        // until the next note (whose fresh voice starts still).
        CommandType::Pbn | CommandType::Pvb => {
            if tick == 0 {
                play_step(pattern, track, now, state, out);
                if let Some(voice) = state.voice
                    && let Some(motion) = pitch_motion(out.step_ms(pattern), cmd)
                {
                    (out.emit)(Action::PitchMotion { voice, motion });
                    state.pitch_moved = Some(voice);
                }
            }
        }
        // The step plays at its start, at the tempo `start_step` has
        // already set from it: the clock has to know before any track
        // plays (ADR 0026).
        CommandType::Tpo => {
            if tick == 0 {
                play_step(pattern, track, now, state, out);
            }
        }
        // From the next tick on, `arpeggiate` steps through the offsets.
        CommandType::Arp => {
            if tick == 0 {
                play_step(pattern, track, now, state, out);
                start_arp(now, cmd.value, state);
            }
        }
        // The note again every y ticks, its volume moved by x each time;
        // with y = 0, once on tick x.
        CommandType::Ret => {
            let (x, y) = (cmd.value >> 4, cmd.value & 0xF);
            let nth = match y {
                _ if tick == 0 => Some(0),
                0 => (x > 0 && tick == x).then_some(0),
                y => tick.is_multiple_of(y).then_some(tick / y),
            };
            if let Some(nth) = nth {
                let mut step = now.step;
                if let Some(Step::Pitch(freq, mut params)) = step
                    && nth > 0
                {
                    // x 0-7 lowers by x sixteenths, 8-F raises by 1-8.
                    let by = if x < 8 {
                        -f32::from(x)
                    } else {
                        f32::from(x - 7)
                    };
                    let volume = params.volume.unwrap_or(1.0) + f32::from(nth) * by / 16.0;
                    params.volume = Some(volume.clamp(0.0, 1.0));
                    step = Some(Step::Pitch(freq, params));
                }
                play_step(pattern, track, TrackStep { step, ..now }, state, out);
            }
        }
        // xx is signed: 80-FF transpose down.
        CommandType::Pit => {
            if tick == 0 {
                let mut now = now;
                if let Some(Step::Pitch(freq, params)) = now.step {
                    let by = f32::from(cmd.value as i8);
                    now.step = Some(Step::Pitch(freq * 2f32.powf(by / 12.0), params));
                }
                play_step(pattern, track, now, state, out);
            }
        }
        // The dice have already rolled at the top: this step plays.
        CommandType::Cha => {
            if tick == 0 {
                play_step(pattern, track, now, state, out);
            }
        }
        // After this step the track goes to step xx; past its end, nowhere.
        CommandType::Hop => {
            if tick == 0 {
                play_step(pattern, track, now, state, out);
                let to = usize::from(cmd.value);
                if to < pattern.tracks[track].steps.len() {
                    state.hop.to = Some(to);
                }
            }
        }
    }
}

/// Sets the arpeggio an `ARPxy` step starts on the voice it holds, once
/// the step has played: a note's own pitch, or a tie's held one. `ARP00`
/// stops one.
fn start_arp(now: TrackStep, value: u8, state: &mut TrackPlayback) {
    let base = match now.step {
        Some(Step::Pitch(freq, _)) => Some(freq),
        _ => state.prev_pitch,
    };
    state.arp = match (state.voice, base) {
        (Some(voice), Some(base)) if value != 0 => Some(Arp {
            voice,
            base,
            offsets: [0, value >> 4, value & 0xF],
            at: 0,
        }),
        _ => None,
    };
}

/// Moves the track's arpeggio, if one plays, to tick `tick`'s pitch. It
/// goes on through ties until the next note or rest, or until its voice
/// goes (ADR 0023). A step has six ticks, so every tie starts it over
/// from the base pitch.
fn arpeggiate(
    now: TrackStep,
    state: &mut TrackPlayback,
    tick: u8,
    out: &mut Out<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    if tick == 0 && !matches!(now.step, Some(Step::Tie { .. })) {
        state.arp = None;
    }
    let Some(arp) = &mut state.arp else {
        return;
    };
    if state.voice != Some(arp.voice) {
        state.arp = None;
        return;
    }
    let at = arp.offsets[usize::from(tick % 3)];
    if at != arp.at {
        arp.at = at;
        (out.emit)(Action::Glide {
            voice: arp.voice,
            freq_hz: arp.base * 2f32.powf(f32::from(at) / 12.0),
            glide_ms: 0.0,
        });
    }
}

/// The control a sound command sets; `None` for any other type.
fn sound_control(kind: CommandType) -> Option<SoundControl> {
    Some(match kind {
        CommandType::Har => SoundControl::Harmonics,
        CommandType::Tbr => SoundControl::Timbre,
        CommandType::Mor => SoundControl::Morph,
        CommandType::Cut => SoundControl::Cutoff,
        CommandType::Res => SoundControl::Resonance,
        CommandType::Aux => SoundControl::Aux,
        _ => return None,
    })
}

/// What a `PBN` or `PVB` asks of the voice at a step of `step_ms`; `None`
/// for one that does nothing (no rate, speed or depth) and any other type.
/// `PBNxx`: a signed bend of xx sixteenths of a semitone a tick, 00-7F up,
/// 80-FF down. `PVBxy`: a cycle every 64/x ticks, y eighths of a semitone
/// either side.
fn pitch_motion(step_ms: f32, cmd: StepCommand) -> Option<PitchMotion> {
    let ticks_per_second = TICKS_PER_STEP as f32 * 1000.0 / step_ms;
    match cmd.kind {
        CommandType::Pbn if cmd.value != 0 => Some(PitchMotion::Bend {
            semitones_per_second: f32::from(cmd.value as i8) / 16.0 * ticks_per_second,
        }),
        CommandType::Pvb if cmd.value >> 4 != 0 && cmd.value & 0xF != 0 => {
            Some(PitchMotion::Vibrato {
                hz: f32::from(cmd.value >> 4) * ticks_per_second / 64.0,
                semitones: f32::from(cmd.value & 0xF) / 8.0,
            })
        }
        _ => None,
    }
}

/// Stops the bend and vibrato on `voice` if a `PBN` or `PVB` started one:
/// a note that continues a held voice starts on its own pitch all the
/// same (ADR 0023).
fn reset_pitch(
    voice: u32,
    state: &mut TrackPlayback,
    out: &mut Out<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    if state.pitch_moved.take() == Some(voice) {
        (out.emit)(Action::PitchMotion {
            voice,
            motion: PitchMotion::Reset,
        });
    }
}

/// Puts every sound control of `voice` back to its instrument's value if
/// a sound command moved it: a note that continues a held voice instead
/// of starting a fresh one starts from the instrument's sound all the same
/// (ADR 0023).
fn reset_sound(
    voice: u32,
    state: &mut TrackPlayback,
    out: &mut Out<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    if state.sound_moved.take() != Some(voice) {
        return;
    }
    for control in SoundControl::ALL {
        (out.emit)(Action::SetSound {
            voice,
            control,
            value: None,
        });
    }
}

/// Plays a `PSL` note: it glides over `ticks` ticks from the pitch the
/// track last played in this playback, across rests, ties and the loop
/// wrap (ADR 0025). The mixer picks the kind: legato while the track's
/// voice still sounds, else a new voice from the old pitch. With nothing
/// to glide from, or `PSL00`, it is a plain note.
fn glide_into_note(
    pattern: &Pattern,
    track: usize,
    now: TrackStep,
    state: &mut TrackPlayback,
    ticks: u8,
    out: &mut Out<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    let (Some(Step::Pitch(freq, params)), Some(prev), true) =
        (now.step, state.prev_pitch, ticks > 0)
    else {
        return play_step(pattern, track, now, state, out);
    };
    if state.legato_to == Some(freq) {
        // A sliding tie already glided the held voice here.
        return play_step(pattern, track, now, state, out);
    }
    let mut note = pattern.note_on(track, freq, params, out.owner);
    note.tempo_bpm = out.tempo_bpm;
    note.glide = Some(PitchGlide {
        from_semitones: 12.0 * (prev / freq).log2(),
        // Ticks at the current tempo, which a `TPO` may have changed.
        ms: f32::from(ticks) * out.step_ms(pattern) / crate::pattern::TICKS_PER_STEP as f32,
    });
    let voice = (out.next_voice)();
    match state.voice.replace(voice) {
        Some(from) => {
            // If it has ended the mixer releases it: it's the track's
            // released voice either way.
            state.released = Some(from);
            let sound_moved = state.sound_moved == Some(from);
            (out.emit)(Action::GlideNote { from, note, voice });
            // A legato glide continues `from` as `voice`: it starts from
            // the instrument's sound like any note. A fresh voice already
            // does, so the reset changes nothing there.
            if sound_moved {
                state.sound_moved = Some(voice);
                reset_sound(voice, state, out);
            }
        }
        None => (out.emit)(Action::NoteOn { note, voice }),
    }
    state.legato_to = None;
    state.prev_pitch = Some(freq);
}

/// Plays one track's step: what it sounds, releases, or glides, given what
/// the track did before (ADR 0016).
fn play_step(
    pattern: &Pattern,
    track: usize,
    now: TrackStep,
    state: &mut TrackPlayback,
    out: &mut Out<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    match now.step {
        Some(Step::Pitch(freq, params)) => {
            if state.legato_to == Some(freq)
                && let Some(voice) = state.voice
            {
                // A sliding tie already glided the held voice here.
                reset_sound(voice, state, out);
                reset_pitch(voice, state, out);
                if let Some(step_volume) = params.volume {
                    let volume = pattern.tracks[track].voice_volume(step_volume);
                    (out.emit)(Action::SetVolume { voice, volume });
                }
            } else {
                out.release(state);
                let mut note = pattern.note_on(track, freq, params, out.owner);
                note.tempo_bpm = out.tempo_bpm;
                if params.slide == Some(true)
                    && let Some(prev) = state.prev_pitch
                {
                    let patch = pattern.tracks[track].patch;
                    note.glide = Some(PitchGlide {
                        from_semitones: 12.0 * (prev / freq).log2(),
                        ms: patch.resolve(0, pattern.bus).slide_ms,
                    });
                }
                let voice = (out.next_voice)();
                state.voice = Some(voice);
                (out.emit)(Action::NoteOn { note, voice });
            }
            state.legato_to = None;
            state.prev_pitch = Some(freq);
        }
        Some(Step::Tie { slide, volume, .. }) => {
            if let (Some(voice), Some(step_volume)) = (state.voice, volume) {
                let volume = pattern.tracks[track].voice_volume(step_volume);
                (out.emit)(Action::SetVolume { voice, volume });
            }
            if slide
                && state.legato_to.is_none()
                && let (Some(voice), Some(to)) = (state.voice, pattern.next_pitch(track, now.idx))
            {
                let glide_ms = out.step_ms(pattern);
                (out.emit)(Action::Glide {
                    voice,
                    freq_hz: to,
                    glide_ms,
                });
                state.legato_to = Some(to);
            }
        }
        Some(Step::Rest { .. }) | None => {
            out.release(state);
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
                    cmd: None,
                },
            )
        }

        fn tie() -> Step {
            Step::Tie {
                slide: false,
                volume: None,
                cmd: None,
            }
        }

        fn slide_tie() -> Step {
            Step::Tie {
                slide: true,
                volume: None,
                cmd: None,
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
                vec![note("C4"), Step::REST, slide("E4")],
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
                    cmd: None,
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
                vec![note("C4"), slide_tie(), Step::REST, note("E4")],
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
                cmd: None,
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
                    cmd: None,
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
                vec![note("C4"), Step::REST, tie_with_volume(false)],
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

    /// Step commands that act on ticks (ADR 0023). One step = 1 s, so a
    /// tick is exactly 8 000 samples.
    mod tick_commands {
        use super::*;
        use crate::step_command::{StepCommand, StepKind};

        const TICK: u64 = STEP / 6;

        fn cmd(text: &str, kind: StepKind) -> Option<StepCommand> {
            Some(StepCommand::parse(text, kind).unwrap())
        }

        fn note(name: &str) -> Step {
            parse_note_token(name).unwrap()
        }

        fn note_with(name: &str, text: &str) -> Step {
            Step::Pitch(
                hz(name),
                StepParams {
                    cmd: cmd(text, StepKind::Note),
                    ..StepParams::default()
                },
            )
        }

        fn tie_with(text: &str, volume: Option<f32>) -> Step {
            Step::Tie {
                slide: false,
                volume,
                cmd: cmd(text, StepKind::Tie),
            }
        }

        fn rest_with(text: &str) -> Step {
            Step::Rest {
                cmd: cmd(text, StepKind::Rest),
            }
        }

        fn sustaining() -> InstrumentOpts {
            let mut patch = default_patch();
            let part = patch.parts[0].as_mut().unwrap();
            part.shape = Some(1); // ADSR
            part.sustain = Some(0.8);
            patch
        }

        impl Playing {
            /// Runs `samples` samples: what was asked of the voices, each
            /// with the sample (from now) it was asked on.
            fn run_timed(&mut self, samples: u64) -> Vec<(u64, Action)> {
                let mut out = Vec::new();
                let voices = &mut self.voices;
                for n in 0..samples {
                    self.player.tick(
                        &self.pattern,
                        &mut || {
                            *voices += 1;
                            *voices
                        },
                        &mut |a| out.push((n, a)),
                    );
                }
                out
            }
        }

        /// What `steps` ask of the voices over their length, looped once,
        /// with the sample each is asked on.
        fn timed(steps: Vec<Step>) -> Vec<(u64, Action)> {
            let len = steps.len() as u64;
            one_track(steps, sustaining(), false).run_timed(len * STEP + 1)
        }

        /// The one note-on among `actions`, by pitch, at the sample it starts.
        fn note_on_at(actions: &[(u64, Action)], name: &str) -> Vec<u64> {
            actions
                .iter()
                .filter_map(|(n, a)| match a {
                    Action::NoteOn { note, .. } if note.patch.freq_hz == Some(hz(name)) => Some(*n),
                    _ => None,
                })
                .collect()
        }

        /// `PSL` (ADR 0025): a note glides from the track's last pitch.
        /// A tick is 1/6 s here, so `PSL03` glides over 500 ms.
        mod psl {
            use super::*;

            /// What was asked of the voices on sample `at`.
            fn at(actions: &[(u64, Action)], at: u64) -> Vec<Action> {
                actions
                    .iter()
                    .filter(|(n, _)| *n == at)
                    .map(|(_, a)| *a)
                    .collect()
            }

            fn assert_glide(glide: Option<PitchGlide>, from_semitones: f32, ms: f32) {
                let g = glide.expect("expected a glide");
                assert!(
                    (g.from_semitones - from_semitones).abs() < 0.01 && (g.ms - ms).abs() < 0.01,
                    "glide {g:?}, want from {from_semitones} st over {ms} ms"
                );
            }

            /// The one glided note asked at `n`: the voice it glides from,
            /// the note, and the voice it sounds on.
            fn glide_note_at(actions: &[(u64, Action)], n: u64) -> (u32, NoteOn, u32) {
                match at(actions, n)[..] {
                    [Action::GlideNote { from, note, voice }] => (from, note, voice),
                    ref other => panic!("expected one glided note at {n}: {other:?}"),
                }
            }

            #[test]
            fn a_held_voice_glides_into_the_note_over_its_ticks() {
                let actions = timed(vec![note("C4"), note_with("E4", "PSL03")]);
                let (from, note, voice) = glide_note_at(&actions, STEP);
                assert_eq!((from, voice), (1, 2));
                assert_eq!(note.patch.freq_hz, Some(hz("E4")));
                // C4 -> E4 is 4 semitones up, so the glide starts 4 below E4.
                assert_glide(note.glide, -4.0, 500.0);
            }

            #[test]
            fn after_a_tie_the_held_voice_glides() {
                let actions = timed(vec![note("C4"), Step::TIE, note_with("E4", "PSL06")]);
                let (from, note, _) = glide_note_at(&actions, 2 * STEP);
                assert_eq!(from, 1);
                assert_glide(note.glide, -4.0, 1000.0);
            }

            #[test]
            fn after_a_rest_a_new_voice_glides_from_the_note_before_it() {
                let actions = timed(vec![note("G4"), Step::REST, note_with("E4", "PSL01")]);
                match at(&actions, 2 * STEP)[..] {
                    [Action::NoteOn { note, voice: 2 }] => {
                        assert_eq!(note.patch.freq_hz, Some(hz("E4")));
                        assert_glide(note.glide, 3.0, 1000.0 / 6.0);
                    }
                    ref other => panic!("expected a gliding note-on: {other:?}"),
                }
            }

            #[test]
            fn a_playbacks_first_note_plays_plain_and_glides_on_the_loop_wrap() {
                let mut p = one_track(
                    vec![note_with("C4", "PSL02"), note("E4")],
                    sustaining(),
                    true,
                );
                let actions = p.run_timed(2 * STEP + 1);
                assert!(
                    matches!(actions[0], (0, Action::NoteOn { note, .. }) if note.glide.is_none())
                );
                let (from, note, _) = glide_note_at(&actions, 2 * STEP);
                assert_eq!(from, 2, "E4's voice");
                assert_glide(note.glide, 4.0, 1000.0 / 3.0);

                // A new playback has nothing to glide from.
                p.player = PatternPlayer::new(8, &p.pattern, 0);
                assert_eq!(note_ons(&p.run(1))[0].glide, None);
            }

            #[test]
            fn after_a_seek_the_note_plays_plain() {
                let mut p = one_track(
                    vec![note("C4"), note("G4"), note_with("E4", "PSL02")],
                    sustaining(),
                    false,
                );
                let _ = p.run(STEP + 1);
                p.player.seek(2);
                let seeked = p.run(1);
                assert_eq!(seeked[0], Action::NoteOff { voice: 2 });
                assert_eq!(note_ons(&seeked)[0].glide, None);
            }

            #[test]
            fn psl00_plays_a_plain_note() {
                assert_eq!(
                    timed(vec![note("C4"), note_with("E4", "PSL00")]),
                    timed(vec![note("C4"), note("E4")])
                );
            }

            #[test]
            fn the_glided_note_takes_its_step_volume_and_holds_its_new_voice() {
                let loud_e4 = Step::Pitch(
                    hz("E4"),
                    StepParams {
                        volume: Some(0.9),
                        cmd: cmd("PSL03", StepKind::Note),
                        ..StepParams::default()
                    },
                );
                let actions = timed(vec![note("C4"), loud_e4, Step::REST]);
                let (_, note, voice) = glide_note_at(&actions, STEP);
                assert_eq!(note.patch.volume, Some(0.45), "patch 0.5 × step 0.9");
                assert_eq!(at(&actions, 2 * STEP), vec![Action::NoteOff { voice }]);
            }
        }

        #[test]
        fn del_on_a_note_delays_the_note_and_the_release_before_it() {
            let actions = timed(vec![note("C4"), note_with("E4", "DEL03")]);
            assert_eq!(note_on_at(&actions, "E4"), vec![STEP + 3 * TICK]);
            assert!(
                actions.contains(&(STEP + 3 * TICK, Action::NoteOff { voice: 1 })),
                "{actions:?}"
            );
        }

        #[test]
        fn del00_plays_as_if_it_were_not_there() {
            assert_eq!(
                timed(vec![note("C4"), note_with("E4", "DEL00"), Step::REST]),
                timed(vec![note("C4"), note("E4"), Step::REST])
            );
        }

        #[test]
        fn del_on_a_tie_delays_its_volume_change() {
            let actions = timed(vec![note("C4"), tie_with("DEL02", Some(0.5))]);
            assert_eq!(
                actions,
                vec![
                    (0, actions[0].1),
                    (
                        STEP + 2 * TICK,
                        Action::SetVolume {
                            voice: 1,
                            volume: 0.25
                        }
                    ),
                    (2 * STEP, Action::NoteOff { voice: 1 }),
                ]
            );
        }

        #[test]
        fn del_on_a_rest_delays_the_release() {
            let actions = timed(vec![note("C4"), rest_with("DEL04")]);
            assert_eq!(
                actions[1..],
                [(STEP + 4 * TICK, Action::NoteOff { voice: 1 })]
            );
        }

        #[test]
        fn a_delay_that_reaches_the_next_step_never_plays() {
            let actions = timed(vec![note("C4"), note_with("E4", "DEL06"), Step::REST]);
            assert!(note_on_at(&actions, "E4").is_empty(), "{actions:?}");
            assert_eq!(actions[1..], [(2 * STEP, Action::NoteOff { voice: 1 })]);
        }

        #[test]
        fn the_playhead_reports_a_delayed_step_from_its_start() {
            let mut p = one_track(
                vec![note("C4"), note_with("E4", "DEL03")],
                sustaining(),
                true,
            );
            let _ = p.run(STEP + 1);
            assert_eq!(p.player.current_step(), 1);
        }

        #[test]
        fn kil_on_a_note_stops_its_voice_dead_on_the_tick() {
            let actions = timed(vec![note_with("C4", "KIL02"), Step::REST]);
            assert_eq!(
                actions[1..],
                [(2 * TICK, Action::Kill { voice: 1 })],
                "the rest has nothing left to release"
            );
        }

        #[test]
        fn kil_on_a_tie_stops_the_held_voice() {
            let actions = timed(vec![note("C4"), tie_with("KIL01", None), Step::TIE]);
            assert_eq!(actions[1..], [(STEP + TICK, Action::Kill { voice: 1 })]);
        }

        #[test]
        fn kil_on_a_rest_cuts_the_releasing_tail() {
            let actions = timed(vec![note("C4"), rest_with("KIL03")]);
            assert_eq!(
                actions[1..],
                [
                    (STEP, Action::NoteOff { voice: 1 }),
                    (STEP + 3 * TICK, Action::Kill { voice: 1 }),
                ]
            );
        }

        #[test]
        fn off_on_a_note_releases_it_on_the_tick() {
            let actions = timed(vec![note_with("C4", "OFF04"), Step::TIE, Step::REST]);
            assert_eq!(actions[1..], [(4 * TICK, Action::NoteOff { voice: 1 })]);
        }

        #[test]
        fn off_on_a_tie_releases_the_held_voice() {
            let actions = timed(vec![note("C4"), tie_with("OFF05", None)]);
            assert_eq!(
                actions[1..],
                [(STEP + 5 * TICK, Action::NoteOff { voice: 1 })]
            );
        }

        #[test]
        fn a_kill_or_release_that_reaches_the_next_step_does_nothing() {
            let actions = timed(vec![note_with("C4", "KIL06"), note_with("E4", "OFFFF")]);
            assert_eq!(
                actions.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
                vec![0, STEP, STEP, 2 * STEP],
                "{actions:?}"
            );
        }

        #[test]
        fn values_that_do_nothing_play_as_if_the_command_were_not_there() {
            // ADR 0023: PSL00, DEL00 and TPO00 do nothing.
            assert_eq!(
                timed(vec![
                    note_with("C4", "PSL00"),
                    tie_with("DEL00", Some(0.5)),
                    rest_with("TPO00")
                ]),
                timed(vec![
                    note("C4"),
                    Step::Tie {
                        slide: false,
                        volume: Some(0.5),
                        cmd: None
                    },
                    Step::REST
                ]),
            );
        }

        /// Sound commands (ADR 0024): `HAR` `TBR` `MOR` `CUT` `RES` `AUX`.
        mod sound {
            use super::*;
            use crate::audio_engine::SoundControl;

            fn set(voice: u32, control: SoundControl, value: u8) -> Action {
                Action::SetSound {
                    voice,
                    control,
                    value: Some(f32::from(value) / 255.0),
                }
            }

            #[test]
            fn each_sound_command_sets_its_control_on_the_note_it_starts() {
                for (text, control) in [
                    ("HAR10", SoundControl::Harmonics),
                    ("TBR80", SoundControl::Timbre),
                    ("MORFF", SoundControl::Morph),
                    ("CUT00", SoundControl::Cutoff),
                    ("RES40", SoundControl::Resonance),
                    ("AUXC0", SoundControl::Aux),
                ] {
                    let actions = timed(vec![note_with("C4", text)]);
                    let value = u8::from_str_radix(&text[3..], 16).unwrap();
                    assert!(
                        matches!(actions[0], (0, Action::NoteOn { voice: 1, .. })),
                        "{actions:?}"
                    );
                    assert_eq!(actions[1], (0, set(1, control, value)), "{text}");
                }
            }

            #[test]
            fn tbr80_sets_timbre_to_about_a_half() {
                let actions = timed(vec![note_with("C4", "TBR80")]);
                let Action::SetSound {
                    value: Some(value), ..
                } = actions[1].1
                else {
                    panic!("{actions:?}");
                };
                assert!((value - 0.5).abs() < 0.01, "{value}");
            }

            #[test]
            fn on_a_tie_it_changes_the_held_voice_from_that_step() {
                let actions = timed(vec![note("C4"), tie_with("CUT20", None), Step::TIE]);
                assert_eq!(
                    actions[1..],
                    [
                        (STEP, set(1, SoundControl::Cutoff, 0x20)),
                        (3 * STEP, Action::NoteOff { voice: 1 }),
                    ],
                    "the tie after it changes nothing more"
                );
            }

            #[test]
            fn on_a_rest_it_shapes_the_release_of_the_note_the_rest_released() {
                let actions = timed(vec![note("C4"), rest_with("RESF0")]);
                assert_eq!(
                    actions[1..],
                    [
                        (STEP, Action::NoteOff { voice: 1 }),
                        (STEP, set(1, SoundControl::Resonance, 0xF0)),
                    ]
                );
            }

            #[test]
            fn the_next_note_starts_from_the_instruments_values() {
                let actions = timed(vec![note_with("C4", "MOR33"), Step::TIE, note("E4")]);
                assert_eq!(
                    actions[2..],
                    [
                        (2 * STEP, Action::NoteOff { voice: 1 }),
                        (2 * STEP, actions[3].1),
                        (3 * STEP, Action::NoteOff { voice: 2 }),
                    ],
                    "a fresh voice, nothing set on it"
                );
                assert!(matches!(actions[3].1, Action::NoteOn { voice: 2, .. }));
            }

            #[test]
            fn a_note_that_continues_a_held_voice_resets_its_sound() {
                // A sliding tie glides the voice into the note, which
                // continues it rather than starting a fresh one.
                let actions = timed(vec![
                    note("C4"),
                    Step::Tie {
                        slide: true,
                        volume: None,
                        cmd: cmd("TBR10", StepKind::Tie),
                    },
                    note("E4"),
                ]);
                let resets: Vec<_> = actions
                    .iter()
                    .filter(|(n, a)| *n == 2 * STEP && matches!(a, Action::SetSound { .. }))
                    .map(|(_, a)| *a)
                    .collect();
                assert_eq!(
                    resets,
                    SoundControl::ALL
                        .map(|control| Action::SetSound {
                            voice: 1,
                            control,
                            value: None
                        })
                        .to_vec()
                );
            }

            #[test]
            fn a_legato_psl_note_resets_the_sound_of_the_voice_it_continues() {
                let actions = timed(vec![note_with("C4", "TBR10"), note_with("E4", "PSL03")]);
                let at_step: Vec<_> = actions
                    .iter()
                    .filter(|(n, _)| *n == STEP)
                    .map(|(_, a)| *a)
                    .collect();
                assert!(
                    matches!(
                        at_step[0],
                        Action::GlideNote {
                            from: 1,
                            voice: 2,
                            ..
                        }
                    ),
                    "{at_step:?}"
                );
                // Voice 1 goes on as voice 2 when the glide is legato.
                assert_eq!(
                    at_step[1..],
                    SoundControl::ALL.map(|control| Action::SetSound {
                        voice: 2,
                        control,
                        value: None
                    })
                );
            }

            #[test]
            fn a_psl_note_after_an_unmoved_voice_resets_nothing() {
                let actions = timed(vec![note("C4"), note_with("E4", "PSL03")]);
                assert!(
                    !actions
                        .iter()
                        .any(|(_, a)| matches!(a, Action::SetSound { .. })),
                    "{actions:?}"
                );
            }

            #[test]
            fn a_tie_or_rest_with_no_voice_sets_nothing() {
                let actions = timed(vec![
                    Step::REST,
                    tie_with("HAR40", None),
                    rest_with("AUX40"),
                ]);
                assert_eq!(actions, []);
            }
        }

        /// `ARP`, `RET` and `PIT`: commands that shape a note's pitch and
        /// onsets.
        mod shaping {
            use super::*;

            fn semitones(name: &str, by: f32) -> f32 {
                hz(name) * 2f32.powf(by / 12.0)
            }

            fn assert_hz(got: f32, want: f32) {
                assert!((got - want).abs() < 0.01, "{got} Hz, want {want} Hz");
            }

            /// The pitch glides among `actions`: sample, voice, Hz.
            fn jumps(actions: &[(u64, Action)]) -> Vec<(u64, u32, f32)> {
                actions
                    .iter()
                    .filter_map(|(n, a)| match a {
                        Action::Glide {
                            voice,
                            freq_hz,
                            glide_ms,
                        } => {
                            assert_eq!(*glide_ms, 0.0, "an arpeggio jumps");
                            Some((*n, *voice, *freq_hz))
                        }
                        _ => None,
                    })
                    .collect()
            }

            fn assert_jumps(actions: &[(u64, Action)], want: &[(u64, u32, f32)]) {
                let got = jumps(actions);
                assert_eq!(got.len(), want.len(), "{got:?}");
                for (g, w) in got.iter().zip(want) {
                    assert_eq!((g.0, g.1), (w.0, w.1), "{got:?}");
                    assert_hz(g.2, w.2);
                }
            }

            /// Each note-on among `actions`: sample, voice, volume.
            fn onsets(actions: &[(u64, Action)]) -> Vec<(u64, u32, f32)> {
                actions
                    .iter()
                    .filter_map(|(n, a)| match a {
                        Action::NoteOn { note, voice } => {
                            Some((*n, *voice, note.patch.volume.unwrap()))
                        }
                        _ => None,
                    })
                    .collect()
            }

            fn note_at(name: &str, volume: f32, text: &str) -> Step {
                Step::Pitch(
                    hz(name),
                    StepParams {
                        volume: Some(volume),
                        cmd: cmd(text, StepKind::Note),
                        ..StepParams::default()
                    },
                )
            }

            #[test]
            fn arp_on_a_note_steps_through_the_note_x_and_y_one_per_tick() {
                let actions = timed(vec![note_with("C4", "ARP37"), Step::REST]);
                let (c, up3, up7) = (hz("C4"), semitones("C4", 3.0), semitones("C4", 7.0));
                assert_eq!(note_on_at(&actions, "C4"), vec![0]);
                assert_jumps(
                    &actions,
                    &[
                        (TICK, 1, up3),
                        (2 * TICK, 1, up7),
                        (3 * TICK, 1, c),
                        (4 * TICK, 1, up3),
                        (5 * TICK, 1, up7),
                    ],
                );
                assert_eq!(actions.last(), Some(&(STEP, Action::NoteOff { voice: 1 })));
            }

            #[test]
            fn an_arpeggio_goes_on_through_the_ties_after_its_note() {
                let actions = timed(vec![note_with("C4", "ARP47"), Step::TIE, Step::REST]);
                let c = hz("C4");
                let up4 = semitones("C4", 4.0);
                let up7 = semitones("C4", 7.0);
                let pass = |at: u64| {
                    [
                        (at, 1, c),
                        (at + TICK, 1, up4),
                        (at + 2 * TICK, 1, up7),
                        (at + 3 * TICK, 1, c),
                        (at + 4 * TICK, 1, up4),
                        (at + 5 * TICK, 1, up7),
                    ]
                };
                let mut want = pass(0)[1..].to_vec();
                want.extend(pass(STEP));
                assert_jumps(&actions, &want);
            }

            #[test]
            fn a_psl_note_stops_the_arpeggio_even_when_it_continues_the_voice() {
                let actions = timed(vec![
                    note_with("C4", "ARP47"),
                    note_with("E4", "PSL03"),
                    Step::TIE,
                ]);
                assert!(
                    matches!(
                        actions.iter().find(|(n, _)| *n == STEP),
                        Some((_, Action::GlideNote { from: 1, .. }))
                    ),
                    "{actions:?}"
                );
                let late: Vec<_> = jumps(&actions)
                    .into_iter()
                    .filter(|(n, ..)| *n >= STEP)
                    .collect();
                assert_eq!(late, [], "nothing arpeggiates the glided note");
            }

            #[test]
            fn a_bend_or_vibrato_on_a_tie_leaves_the_arpeggio_running() {
                use crate::audio_engine::PitchMotion;
                for text in ["PBN10", "PVB44"] {
                    let actions = timed(vec![
                        note_with("C4", "ARP47"),
                        tie_with(text, None),
                        Step::REST,
                    ]);
                    let up4 = semitones("C4", 4.0);
                    let up7 = semitones("C4", 7.0);
                    let late: Vec<_> = jumps(&actions)
                        .into_iter()
                        .filter(|(n, ..)| *n >= STEP)
                        .collect();
                    assert_eq!(late.len(), 6, "{text}: {late:?}");
                    assert_hz(late[1].2, up4);
                    assert_hz(late[2].2, up7);
                    let motions: Vec<_> = actions
                        .iter()
                        .filter_map(|(n, a)| match a {
                            Action::PitchMotion { voice: 1, motion } => Some((*n, *motion)),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(motions.len(), 1, "{text}: {motions:?}");
                    assert_eq!(motions[0].0, STEP);
                    assert_ne!(motions[0].1, PitchMotion::Reset, "{text}");
                }
            }

            #[test]
            fn arp_on_a_tie_arpeggiates_the_held_voice() {
                let actions = timed(vec![note("E4"), tie_with("ARP0C", None), Step::REST]);
                assert_eq!(note_on_at(&actions, "E4"), vec![0]);
                assert_jumps(
                    &actions,
                    &[
                        (STEP + 2 * TICK, 1, semitones("E4", 12.0)),
                        (STEP + 3 * TICK, 1, hz("E4")),
                        (STEP + 5 * TICK, 1, semitones("E4", 12.0)),
                    ],
                );
            }

            #[test]
            fn arp_on_a_tie_after_a_rest_has_no_voice_to_arpeggiate() {
                let actions = timed(vec![note("E4"), Step::REST, tie_with("ARP37", None)]);
                assert!(jumps(&actions).is_empty(), "{actions:?}");
            }

            #[test]
            fn arp00_on_a_tie_stops_the_arpeggio_on_the_note() {
                let actions = timed(vec![
                    note_with("C4", "ARP37"),
                    tie_with("ARP00", None),
                    Step::TIE,
                ]);
                let after: Vec<_> = jumps(&actions)
                    .into_iter()
                    .filter(|(n, ..)| *n >= STEP)
                    .collect();
                assert_eq!(after.len(), 1, "{after:?}");
                assert_eq!((after[0].0, after[0].1), (STEP, 1));
                assert_hz(after[0].2, hz("C4"));
            }

            #[test]
            fn the_next_note_ends_the_arpeggio() {
                let actions = timed(vec![note_with("C4", "ARP37"), note("E4"), Step::TIE]);
                assert!(
                    jumps(&actions).iter().all(|(n, ..)| *n < STEP),
                    "{actions:?}"
                );
            }

            #[test]
            fn an_arpeggio_stops_when_its_voice_is_released() {
                let actions = timed(vec![
                    note("C4"),
                    tie_with("ARP37", None),
                    tie_with("OFF02", None),
                    Step::TIE,
                ]);
                let jumps = jumps(&actions);
                assert_eq!(jumps.len(), 8, "{actions:?}");
                assert_eq!(jumps[7].0, 2 * STEP + 2 * TICK);
            }

            #[test]
            fn ret_retriggers_the_note_every_y_ticks() {
                let actions = timed(vec![note_with("C4", "RET02"), Step::REST]);
                assert_eq!(
                    onsets(&actions),
                    vec![(0, 1, 0.5), (2 * TICK, 2, 0.5), (4 * TICK, 3, 0.5)]
                );
                assert!(actions.contains(&(2 * TICK, Action::NoteOff { voice: 1 })));
                assert!(actions.contains(&(4 * TICK, Action::NoteOff { voice: 2 })));
                assert_eq!(actions.last(), Some(&(STEP, Action::NoteOff { voice: 3 })));
            }

            #[test]
            fn ret_x_0_to_7_lowers_the_volume_by_x_sixteenths_each_time() {
                let actions = timed(vec![note_at("C4", 1.0, "RET42"), Step::REST]);
                // The patch volume is 0.5: each retrigger is 4/16 quieter.
                assert_eq!(
                    onsets(&actions),
                    vec![(0, 1, 0.5), (2 * TICK, 2, 0.375), (4 * TICK, 3, 0.25)]
                );
            }

            #[test]
            fn ret_x_8_to_f_raises_the_volume_and_stops_at_full() {
                // 8 raises by 1/16, F by 8/16.
                let actions = timed(vec![note_at("C4", 0.5, "RET81"), Step::REST]);
                let volumes: Vec<f32> = onsets(&actions).iter().map(|o| o.2).collect();
                assert_eq!(
                    volumes,
                    [8.0, 9.0, 10.0, 11.0, 12.0, 13.0].map(|v| 0.5 * v / 16.0)
                );
                let actions = timed(vec![note_at("C4", 0.5, "RETF2"), Step::REST]);
                let volumes: Vec<f32> = onsets(&actions).iter().map(|o| o.2).collect();
                assert_eq!(volumes, [0.25, 0.5, 0.5]);
            }

            #[test]
            fn ret_with_y_0_retriggers_once_after_x_ticks() {
                let actions = timed(vec![note_at("C4", 0.5, "RET30"), Step::REST]);
                assert_eq!(onsets(&actions), vec![(0, 1, 0.25), (3 * TICK, 2, 0.25)]);
            }

            #[test]
            fn a_retrigger_that_reaches_the_next_step_does_nothing() {
                for text in ["RET06", "RET60", "RET00"] {
                    assert_eq!(
                        timed(vec![note_with("C4", text), Step::REST]),
                        timed(vec![note("C4"), Step::REST]),
                        "{text}"
                    );
                }
            }

            #[test]
            fn pit_transposes_the_note_up() {
                let actions = timed(vec![note_with("C4", "PIT07"), Step::REST]);
                let freqs = freqs(&actions.iter().map(|(_, a)| *a).collect::<Vec<_>>());
                assert_eq!(freqs.len(), 1);
                assert_hz(freqs[0], hz("G4"));
            }

            #[test]
            fn pit_with_a_negative_value_transposes_down() {
                for (text, want) in [("PITFF", "B3"), ("PITF4", "C3"), ("PIT80", "C4")] {
                    let actions = timed(vec![note_with("C4", text), Step::REST]);
                    let freqs = freqs(&actions.iter().map(|(_, a)| *a).collect::<Vec<_>>());
                    let want = if text == "PIT80" {
                        semitones("C4", -128.0)
                    } else {
                        hz(want)
                    };
                    assert_hz(freqs[0], want);
                }
            }

            #[test]
            fn arp00_and_pit00_play_a_plain_note() {
                for text in ["ARP00", "PIT00"] {
                    assert_eq!(
                        timed(vec![note_with("C4", text), Step::TIE, Step::REST]),
                        timed(vec![note("C4"), Step::TIE, Step::REST]),
                        "{text}"
                    );
                }
            }
        }

        /// What a skipped `CHA` holds and a `HOP` doesn't change.
        mod chance_and_hop {
            use super::*;

            #[test]
            fn a_skipped_cha_note_lets_the_arpeggio_run_on() {
                let actions = timed(vec![
                    note_with("C4", "ARP47"),
                    note_with("E4", "CHA00"),
                    Step::REST,
                ]);
                let jumps: Vec<_> = actions
                    .iter()
                    .filter(|(n, a)| {
                        (STEP..2 * STEP).contains(n) && matches!(a, Action::Glide { voice: 1, .. })
                    })
                    .collect();
                assert_eq!(jumps.len(), 6, "a jump every tick: {actions:?}");
                assert!(note_on_at(&actions, "E4").is_empty(), "the dice skip E4");
            }

            #[test]
            fn a_skipped_cha_note_leaves_the_sound_and_bend_alone() {
                for text in ["TBR10", "PBN10", "PVB44"] {
                    let actions = timed(vec![note_with("C4", text), note_with("E4", "CHA00")]);
                    let at_step: Vec<_> = actions.iter().filter(|(n, _)| *n == STEP).collect();
                    assert!(at_step.is_empty(), "{text}: the voice holds: {actions:?}");
                }
            }

            #[test]
            fn the_note_a_hop_lands_on_still_ends_the_arpeggio() {
                let actions = timed(vec![
                    note("E4"),
                    note_with("C4", "ARP47"),
                    tie_with("HOP00", None),
                    Step::TIE,
                ]);
                // The HOP plays step 0, E4, after the tie.
                assert_eq!(note_on_at(&actions, "E4"), [0, 3 * STEP]);
                assert!(
                    !actions
                        .iter()
                        .any(|(n, a)| *n >= 3 * STEP && matches!(a, Action::Glide { .. })),
                    "{actions:?}"
                );
            }

            #[test]
            fn a_legato_note_a_hop_lands_on_still_resets_the_sound() {
                use crate::audio_engine::SoundControl;
                let actions = timed(vec![
                    note_with("E4", "PSL03"),
                    note_with("C4", "TBR10"),
                    tie_with("HOP00", None),
                    Step::TIE,
                ]);
                let at_hop: Vec<_> = actions
                    .iter()
                    .filter(|(n, _)| *n == 3 * STEP)
                    .map(|(_, a)| *a)
                    .collect();
                assert!(
                    matches!(
                        at_hop[0],
                        Action::GlideNote {
                            from: 2,
                            voice: 3,
                            ..
                        }
                    ),
                    "{at_hop:?}"
                );
                assert_eq!(
                    at_hop[1..],
                    SoundControl::ALL.map(|control| Action::SetSound {
                        voice: 3,
                        control,
                        value: None
                    })
                );
            }
        }

        /// Pitch commands that last until the next note: `PBN` and `PVB`.
        mod pitch {
            use super::*;
            use crate::audio_engine::PitchMotion;

            fn motion(voice: u32, motion: PitchMotion) -> Action {
                Action::PitchMotion { voice, motion }
            }

            /// What `steps` ask of the voices besides note-ons and offs.
            fn motions(steps: Vec<Step>) -> Vec<(u64, Action)> {
                timed(steps)
                    .into_iter()
                    .filter(|(_, a)| matches!(a, Action::PitchMotion { .. }))
                    .collect()
            }

            // At 60 bpm, a step a beat, a tick is a sixth of a second.

            #[test]
            fn pbn_bends_the_note_it_starts_up_a_sixteenth_of_a_semitone_a_tick() {
                let actions = timed(vec![note_with("C4", "PBN10")]);
                assert!(
                    matches!(actions[0], (0, Action::NoteOn { voice: 1, .. })),
                    "{actions:?}"
                );
                assert_eq!(
                    actions[1],
                    (
                        0,
                        motion(
                            1,
                            PitchMotion::Bend {
                                semitones_per_second: 6.0
                            }
                        )
                    ),
                    "PBN10: a semitone a tick"
                );
            }

            #[test]
            fn pbn_80_to_ff_bends_down() {
                for (text, rate) in [("PBNFF", -6.0 / 16.0), ("PBNF0", -6.0), ("PBN80", -48.0)] {
                    assert_eq!(
                        motions(vec![note_with("C4", text)]),
                        [(
                            0,
                            motion(
                                1,
                                PitchMotion::Bend {
                                    semitones_per_second: rate
                                }
                            )
                        )],
                        "{text}"
                    );
                }
            }

            #[test]
            fn pvb_adds_vibrato_x_speed_y_depth() {
                // Speed x: a cycle every 64/x ticks; depth y: y/8 semitone.
                assert_eq!(
                    motions(vec![note_with("C4", "PVB84")]),
                    [(
                        0,
                        motion(
                            1,
                            PitchMotion::Vibrato {
                                hz: 0.75,
                                semitones: 0.5
                            }
                        )
                    )]
                );
            }

            #[test]
            fn the_rate_follows_a_tpo() {
                // TPO78: 120 bpm, twice the pattern's.
                assert_eq!(
                    motions(vec![note_with("C4", "TPO78"), tie_with("PBN10", None)]),
                    [(
                        STEP / 2,
                        motion(
                            1,
                            PitchMotion::Bend {
                                semitones_per_second: 12.0
                            }
                        )
                    )]
                );
            }

            #[test]
            fn on_a_tie_either_starts_on_the_held_voice_from_that_step() {
                assert_eq!(
                    motions(vec![
                        note("C4"),
                        tie_with("PBN08", None),
                        tie_with("PVB11", None),
                        Step::TIE
                    ]),
                    [
                        (
                            STEP,
                            motion(
                                1,
                                PitchMotion::Bend {
                                    semitones_per_second: 3.0
                                }
                            )
                        ),
                        (
                            2 * STEP,
                            motion(
                                1,
                                PitchMotion::Vibrato {
                                    hz: 6.0 / 64.0,
                                    semitones: 0.125
                                }
                            )
                        ),
                    ]
                );
            }

            #[test]
            fn the_next_note_starts_a_fresh_voice_with_no_bend_or_vibrato() {
                let actions = timed(vec![
                    note_with("C4", "PBN10"),
                    tie_with("PVB44", None),
                    note("E4"),
                ]);
                assert_eq!(
                    actions[3..],
                    [
                        (2 * STEP, Action::NoteOff { voice: 1 }),
                        (2 * STEP, actions[4].1),
                        (3 * STEP, Action::NoteOff { voice: 2 }),
                    ],
                    "a fresh voice, no motion on it"
                );
                assert!(matches!(actions[4].1, Action::NoteOn { voice: 2, .. }));
            }

            #[test]
            fn a_note_that_continues_a_held_voice_stops_its_bend_and_vibrato() {
                // A sliding tie glides the voice into the note, which
                // continues it rather than starting a fresh one.
                let actions = motions(vec![
                    note_with("C4", "PVB44"),
                    Step::Tie {
                        slide: true,
                        volume: None,
                        cmd: cmd("PBN04", StepKind::Tie),
                    },
                    note("E4"),
                ]);
                assert_eq!(actions[2], (2 * STEP, motion(1, PitchMotion::Reset)));
                assert_eq!(actions.len(), 3, "{actions:?}");
            }

            #[test]
            fn a_continued_voice_nothing_moved_gets_no_reset() {
                let actions = motions(vec![
                    note("C4"),
                    Step::Tie {
                        slide: true,
                        volume: None,
                        cmd: None,
                    },
                    note("E4"),
                ]);
                assert_eq!(actions, []);
            }

            #[test]
            fn pbn00_and_pvb00_do_nothing() {
                // ADR 0023: a value that does nothing does nothing, so on a
                // tie they leave the bend and vibrato running.
                assert_eq!(
                    timed(vec![note_with("C4", "PBN00"), tie_with("PVB00", Some(0.5))]),
                    timed(vec![
                        note("C4"),
                        Step::Tie {
                            slide: false,
                            volume: Some(0.5),
                            cmd: None
                        }
                    ]),
                );
            }

            #[test]
            fn a_vibrato_with_no_speed_or_no_depth_does_nothing() {
                assert_eq!(
                    motions(vec![note_with("C4", "PVB08"), tie_with("PVB80", None)]),
                    []
                );
            }

            #[test]
            fn a_tie_with_no_voice_moves_nothing() {
                assert_eq!(
                    timed(vec![
                        Step::REST,
                        tie_with("PBN10", None),
                        tie_with("PVB44", None)
                    ]),
                    []
                );
            }
        }
    }

    /// `TPO`: the pattern's tempo from the start of its step (ADR 0026).
    mod tempo_command {
        use super::*;
        use crate::step_command::StepCommand;

        /// A step at 120 bpm, one step a beat: half a 60 bpm one.
        const FAST: u64 = STEP / 2;

        fn with(step: Step, text: &str) -> Step {
            let kind = step.kind();
            let cmd = Some(StepCommand::parse(text, kind).unwrap());
            match step {
                Step::Pitch(freq, params) => Step::Pitch(freq, StepParams { cmd, ..params }),
                Step::Tie { slide, volume, .. } => Step::Tie { slide, volume, cmd },
                Step::Rest { .. } => Step::Rest { cmd },
            }
        }

        fn note(name: &str) -> Step {
            parse_note_token(name).unwrap()
        }

        /// Tracks named `a`, `b`, … left to right, at 60 bpm, one step a beat.
        fn tracks(tracks: Vec<Vec<Step>>, looping: bool) -> Playing {
            let names = ["a", "b", "c"].map(String::from);
            let steps: BTreeMap<_, _> = names.iter().cloned().zip(tracks).collect();
            let patches = steps.keys().map(|n| (n.clone(), default_patch())).collect();
            Playing::new(
                crate::pattern::compile_multi_track_pattern_with_steps(
                    &steps,
                    60.0,
                    1.0,
                    &patches,
                    looping,
                    Bus::Music,
                )
                .unwrap(),
            )
        }

        impl Playing {
            /// Runs `samples` samples: the samples (from now) notes start
            /// on, with their pitch and the tempo their synced LFOs take.
            fn note_ons_timed(&mut self, samples: u64) -> Vec<(u64, f32, f32)> {
                let mut out = Vec::new();
                let voices = &mut self.voices;
                for n in 0..samples {
                    self.player.tick(
                        &self.pattern,
                        &mut || {
                            *voices += 1;
                            *voices
                        },
                        &mut |a| {
                            if let Action::NoteOn { note, .. } = a {
                                out.push((n, note.patch.freq_hz.unwrap(), note.tempo_bpm));
                            }
                        },
                    );
                }
                out
            }
        }

        fn starts(notes: &[(u64, f32, f32)]) -> Vec<u64> {
            notes.iter().map(|(n, ..)| *n).collect()
        }

        #[test]
        fn steps_after_a_tpo_start_at_its_tempo() {
            let mut playing = tracks(
                vec![vec![
                    note("C4"),
                    with(note("E4"), "TPO78"),
                    note("G4"),
                    note("C5"),
                ]],
                false,
            );
            let notes = playing.note_ons_timed(STEP + 2 * FAST + 1);
            assert_eq!(starts(&notes), vec![0, STEP, STEP + FAST, STEP + 2 * FAST]);
        }

        #[test]
        fn a_tpo_on_a_tie_or_a_rest_sets_the_tempo_too() {
            for step in [Step::TIE, Step::REST] {
                let mut playing = tracks(
                    vec![vec![
                        note("C4"),
                        with(step, "TPO78"),
                        note("G4"),
                        note("C5"),
                    ]],
                    false,
                );
                let notes = playing.note_ons_timed(STEP + 2 * FAST + 1);
                assert_eq!(starts(&notes), vec![0, STEP + FAST, STEP + 2 * FAST]);
            }
        }

        #[test]
        fn the_rightmost_tpo_on_a_step_wins() {
            // 0x78 is 120 bpm, 0x1E 30 bpm: a step of two seconds.
            let mut playing = tracks(
                vec![
                    vec![note("C4"), with(note("E4"), "TPO1E"), note("G4")],
                    vec![Step::REST, with(Step::REST, "TPO78"), Step::REST],
                ],
                false,
            );
            let notes = playing.note_ons_timed(STEP + FAST + 1);
            assert_eq!(starts(&notes), vec![0, STEP, STEP + FAST]);
        }

        #[test]
        fn tpo00_does_nothing() {
            let mut playing = tracks(
                vec![vec![note("C4"), with(note("E4"), "TPO00"), note("G4")]],
                false,
            );
            let notes = playing.note_ons_timed(2 * STEP + 1);
            assert_eq!(starts(&notes), vec![0, STEP, 2 * STEP]);
        }

        #[test]
        fn the_tempo_holds_when_the_pattern_loops() {
            let mut playing = tracks(vec![vec![note("C4"), with(note("E4"), "TPO78")]], true);
            let notes = playing.note_ons_timed(STEP + 3 * FAST + 1);
            assert_eq!(
                starts(&notes),
                vec![0, STEP, STEP + FAST, STEP + 2 * FAST, STEP + 3 * FAST]
            );
        }

        #[test]
        fn a_replay_starts_at_the_files_bpm() {
            let mut playing = tracks(vec![vec![note("C4"), with(note("E4"), "TPO78")]], true);
            let _ = playing.note_ons_timed(2 * STEP);
            playing.player = PatternPlayer::new(7, &playing.pattern, 0);
            let notes = playing.note_ons_timed(STEP + 1);
            assert_eq!(starts(&notes), vec![0, STEP]);
        }

        #[test]
        fn notes_from_the_tpos_step_on_take_its_tempo_for_their_synced_lfos() {
            // The left track's note starts before the right track's TPO is
            // read, on the same sample: it still takes the new tempo.
            let mut playing = tracks(
                vec![
                    vec![note("C4"), note("E4"), note("G4")],
                    vec![Step::REST, with(Step::REST, "TPO78"), Step::REST],
                ],
                false,
            );
            let tempos: Vec<f32> = playing
                .note_ons_timed(STEP + FAST + 1)
                .iter()
                .map(|(_, _, bpm)| *bpm)
                .collect();
            assert_eq!(tempos, vec![60.0, 120.0, 120.0]);
        }

        #[test]
        fn the_current_step_stays_right_across_a_tempo_change() {
            let mut playing = tracks(
                vec![vec![
                    note("C4"),
                    with(note("E4"), "TPO78"),
                    note("G4"),
                    note("C5"),
                ]],
                false,
            );
            let _ = playing.run(STEP + FAST);
            assert_eq!(playing.player.current_step(), 1, "step 2 not started yet");
            let _ = playing.run(1);
            assert_eq!(playing.player.current_step(), 2);
            let _ = playing.run(FAST);
            assert_eq!(playing.player.current_step(), 3);
        }

        #[test]
        fn a_psl_after_a_tpo_glides_over_ticks_of_its_tempo() {
            let mut playing = tracks(
                vec![vec![with(note("C4"), "TPO78"), with(note("E4"), "PSL03")]],
                false,
            );
            let glides: Vec<_> = playing
                .run(2 * FAST)
                .into_iter()
                .filter_map(|a| match a {
                    Action::GlideNote { note, .. } => Some((note.glide, note.tempo_bpm)),
                    _ => None,
                })
                .collect();
            let [(Some(glide), tempo)] = glides[..] else {
                panic!("expected one glided note: {glides:?}");
            };
            assert_eq!(glide.ms, 250.0, "half a step at 120 bpm, not 60");
            assert_eq!(tempo, 120.0, "its synced LFOs take the new tempo too");
        }

        #[test]
        fn a_sliding_tie_after_a_tpo_glides_over_a_step_of_its_tempo() {
            let mut playing = tracks(
                vec![vec![
                    with(note("C4"), "TPO78"),
                    Step::Tie {
                        slide: true,
                        volume: None,
                        cmd: None,
                    },
                    note("E4"),
                ]],
                false,
            );
            let glides: Vec<_> = playing
                .run(3 * FAST)
                .into_iter()
                .filter_map(|a| match a {
                    Action::Glide { glide_ms, .. } => Some(glide_ms),
                    _ => None,
                })
                .collect();
            assert_eq!(glides, vec![500.0], "a step at 120 bpm, not 60");
        }
    }

    /// `CHA` and `HOP`: whether a step plays, and which step a track plays
    /// next (ADR 0023).
    mod sequencer_commands {
        use super::*;
        use crate::step_command::StepCommand;

        fn note(name: &str) -> Step {
            parse_note_token(name).unwrap()
        }

        fn with(step: Step, text: &str) -> Step {
            let cmd = Some(StepCommand::parse(text, step.kind()).unwrap());
            match step {
                Step::Pitch(freq, params) => Step::Pitch(freq, StepParams { cmd, ..params }),
                Step::Tie { slide, volume, .. } => Step::Tie { slide, volume, cmd },
                Step::Rest { .. } => Step::Rest { cmd },
            }
        }

        /// Tracks named `t0`, `t1`, … left to right, at 60 bpm, one step a beat.
        fn tracks(tracks: Vec<Vec<Step>>, looping: bool) -> Playing {
            let steps: BTreeMap<_, _> = tracks
                .into_iter()
                .enumerate()
                .map(|(i, steps)| (format!("t{i}"), steps))
                .collect();
            let patches = steps.keys().map(|n| (n.clone(), default_patch())).collect();
            Playing::new(
                crate::pattern::compile_multi_track_pattern_with_steps(
                    &steps,
                    60.0,
                    1.0,
                    &patches,
                    looping,
                    Bus::Music,
                )
                .unwrap(),
            )
        }

        /// The pitches each of the next `steps` steps starts, sorted.
        fn heard(playing: &mut Playing, steps: usize) -> Vec<Vec<f32>> {
            (0..steps)
                .map(|_| {
                    let mut f = freqs(&playing.run(1));
                    f.sort_by(f32::total_cmp);
                    let _ = playing.run(STEP - 1);
                    f
                })
                .collect()
        }

        fn hzs(names: &[&str]) -> Vec<f32> {
            let mut f: Vec<f32> = names.iter().map(|n| hz(n)).collect();
            f.sort_by(f32::total_cmp);
            f
        }

        /// Which of `steps` looped `CHA` notes play, with the chance source
        /// seeded with `seed`.
        fn chance_plays(text: &str, steps: usize, seed: u32) -> Vec<bool> {
            let mut playing = tracks(vec![vec![with(note("C4"), text)]], true);
            playing.player.seed_chance(seed);
            heard(&mut playing, steps)
                .iter()
                .map(|f| !f.is_empty())
                .collect()
        }

        #[test]
        fn chaff_always_plays_and_cha00_never_does() {
            assert!(chance_plays("CHAFF", 300, 1).iter().all(|&p| p));
            assert!(chance_plays("CHA00", 300, 1).iter().all(|&p| !p));
        }

        #[test]
        fn a_seeded_cha_plays_the_same_steps_every_time() {
            let plays = chance_plays("CHA80", 400, 42);
            assert_eq!(plays, chance_plays("CHA80", 400, 42));
            assert_ne!(plays, chance_plays("CHA80", 400, 43));
            // 0x80/0xFF: about half of them.
            let played = plays.iter().filter(|&&p| p).count();
            assert!((160..240).contains(&played), "{played} of 400 played");
        }

        #[test]
        fn cha_plays_about_its_chance() {
            let played = chance_plays("CHA40", 1000, 7)
                .iter()
                .filter(|&&p| p)
                .count();
            // 0x40/0xFF ≈ 25 %.
            assert!((200..300).contains(&played), "{played} of 1000 played");
        }

        #[test]
        fn every_playback_draws_its_own_chances() {
            let pattern = tracks(vec![vec![with(note("C4"), "CHA80")]], true).pattern;
            let runs: Vec<Vec<bool>> = (0..3)
                .map(|_| {
                    let mut playing = Playing::new(pattern.clone());
                    heard(&mut playing, 64)
                        .iter()
                        .map(|f| !f.is_empty())
                        .collect()
                })
                .collect();
            assert!(
                runs[0] != runs[1] || runs[1] != runs[2],
                "three playbacks chose the same 64 steps"
            );
        }

        #[test]
        fn a_step_cha_skips_holds_the_track() {
            let mut playing = tracks(
                vec![vec![note("C4"), with(note("E4"), "CHA00"), Step::REST]],
                false,
            );
            assert_eq!(freqs(&playing.run(1)), vec![hz("C4")]);
            assert!(playing.run(STEP).is_empty(), "no note-off, no note-on");
            assert_eq!(playing.run(STEP), vec![Action::NoteOff { voice: 1 }]);
        }

        #[test]
        fn hop_sends_only_its_own_track_to_its_step() {
            let mut playing = tracks(
                vec![
                    vec![
                        note("C4"),
                        with(note("D4"), "HOP00"),
                        note("E4"),
                        note("F4"),
                    ],
                    vec![note("A2"), note("B2"), note("C3"), note("D3")],
                ],
                false,
            );
            assert_eq!(
                heard(&mut playing, 4),
                vec![
                    hzs(&["C4", "A2"]),
                    hzs(&["D4", "B2"]),
                    hzs(&["C4", "C3"]),
                    hzs(&["D4", "D3"]),
                ]
            );
        }

        #[test]
        fn after_a_hop_the_track_plays_on_from_its_step() {
            let mut playing = tracks(
                vec![vec![
                    note("C4"),
                    note("D4"),
                    with(note("E4"), "HOP01"),
                    note("F4"),
                    note("G4"),
                    note("A4"),
                ]],
                false,
            );
            assert_eq!(
                heard(&mut playing, 6),
                ["C4", "D4", "E4", "D4", "E4", "D4"].map(|n| vec![hz(n)])
            );
        }

        #[test]
        fn a_hop_on_a_tie_or_a_rest_jumps_too() {
            for step in [Step::TIE, Step::REST] {
                let mut playing = tracks(
                    vec![vec![
                        note("C4"),
                        with(step, "HOP03"),
                        note("E4"),
                        note("F4"),
                    ]],
                    false,
                );
                let heard = heard(&mut playing, 3);
                assert_eq!(heard[2], vec![hz("F4")], "{step:?}");
            }
        }

        #[test]
        fn a_hop_past_the_tracks_end_does_nothing() {
            let mut playing = tracks(
                vec![vec![note("C4"), with(note("D4"), "HOP03"), note("E4")]],
                true,
            );
            assert_eq!(
                heard(&mut playing, 4),
                ["C4", "D4", "E4", "C4"].map(|n| vec![hz(n)])
            );
        }

        #[test]
        fn a_looping_track_rejoins_the_pattern_when_it_wraps() {
            let mut playing = tracks(
                vec![
                    vec![note("C4"), note("D4"), with(note("E4"), "HOP01")],
                    vec![note("A2"), note("B2"), note("C3"), note("D3")],
                ],
                true,
            );
            // The pattern is four steps; the first track loops D4, E4 from
            // its step 2 until the pattern starts over.
            let heard = heard(&mut playing, 6);
            let first: Vec<f32> = heard.iter().map(|f| f[1]).collect();
            assert_eq!(first, ["C4", "D4", "E4", "D4", "C4", "D4"].map(hz));
        }

        #[test]
        fn a_hop_on_the_last_step_jumps_across_the_wrap() {
            let mut playing = tracks(
                vec![vec![note("C4"), note("D4"), with(note("E4"), "HOP01")]],
                true,
            );
            assert_eq!(
                heard(&mut playing, 5),
                ["C4", "D4", "E4", "D4", "E4"].map(|n| vec![hz(n)])
            );
        }

        #[test]
        fn a_one_shot_kept_going_by_a_hop_plays_on_and_reports_its_step() {
            let mut playing = tracks(
                vec![
                    vec![note("C4"), with(note("D4"), "HOP00")],
                    vec![note("A2"), note("B2"), note("C3")],
                ],
                false,
            );
            let heard = heard(&mut playing, 6);
            assert_eq!(heard[3], vec![hz("D4")], "the other track has ended");
            assert_eq!(heard[5], vec![hz("D4")]);
            assert!(!playing.player.is_finished());
            assert_eq!(playing.player.current_step(), 5);
        }

        #[test]
        fn a_one_shot_ends_when_its_tracks_run_out_after_a_hop() {
            let mut playing = tracks(
                vec![vec![with(note("C4"), "HOP02"), note("D4"), note("E4")]],
                false,
            );
            assert_eq!(heard(&mut playing, 2), ["C4", "E4"].map(|n| vec![hz(n)]));
            assert!(!playing.player.is_finished());
            assert_eq!(playing.run(1), vec![Action::NoteOff { voice: 2 }]);
            assert!(playing.player.is_finished());
        }

        #[test]
        fn the_step_reports_the_shared_step_after_a_hop() {
            let mut playing = tracks(
                vec![vec![note("C4"), with(note("D4"), "HOP00"), note("E4")]],
                true,
            );
            let steps: Vec<usize> = (0..5)
                .map(|_| {
                    let _ = playing.run(1);
                    let step = playing.player.current_step();
                    let _ = playing.run(STEP - 1);
                    step
                })
                .collect();
            assert_eq!(steps, vec![0, 1, 2, 0, 1]);
        }

        #[test]
        fn a_seek_drops_a_pending_hop() {
            let mut playing = tracks(
                vec![vec![note("C4"), with(note("D4"), "HOP00"), note("E4")]],
                true,
            );
            let _ = playing.run(STEP + 1);
            playing.player.seek(2);
            assert_eq!(freqs(&playing.run(1)), vec![hz("E4")]);
        }
    }
}
