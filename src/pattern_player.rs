//! One playing pattern (a song's phrase on one track: see `song_player`),
//! on the audio side: its [`PatternClock`] and what
//! each track remembers between steps. The mixer ticks it once per output
//! sample, so a step's notes start on the exact sample the step does (ADR
//! 0017), and a step command's tick-timed actions on the exact sample of
//! their tick (ADR 0023).
//!
//! Pure and allocation-free once built: it reads the pattern it's given and
//! reports what to sound as [`Action`]s. The main thread builds it (that's
//! where its per-track memory is allocated) and hands it to the mixer.
//!
//! Step commands act in [`tick_track`]: one arm per command type, called
//! on each of a step's six ticks. Two act before it: [`PatternPlayer`]'s
//! step start reads every track's `TPO` first, so all tracks play at the
//! new tempo, and a `PSL` note plays through [`glide_into_note`]. What a
//! command must remember past its step goes in [`TrackPlayback`], a field
//! (or a small struct of them) per command.

use crate::audio_engine::{InstrumentOpts, PitchMotion, SoundControl};
use crate::effect::Xorshift32;
use crate::pattern::{
    InstrumentIndex, NoteOn, Pattern, PatternClock, PitchGlide, Step, TICKS_PER_STEP, voice_volume,
};
use crate::step_command::{ArpShape, CommandType, HOP_STOP, PVX_TIMES, StepCommand, StepCommands};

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
    /// Glide the held `voice` to `freq_hz` over `glide_ms`: an `ARP`'s
    /// next note.
    Glide {
        voice: u32,
        freq_hz: f32,
        glide_ms: f32,
    },
    /// Set the held `voice`'s volume: its patch volume × a tie's step
    /// volume.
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
    /// `PSL` note glides from here (ADR 0025).
    prev_pitch: Option<f32>,
    /// The step the track is in, which its ticks act on, and its row.
    now: TrackStep,
    /// The voice a sound command last moved: a note that continues it
    /// puts its sound back to the instrument's.
    sound_moved: Option<u32>,
    /// The arpeggio an `ARP` set on the held voice, which goes on through
    /// the ties after it.
    arp: Option<Arp>,
    /// How the arpeggio plays: what the last `ARC` set, until the next
    /// note or rest (ADR 0030).
    arp_shape: ArpShape,
    /// The voice a `PBN` or `PVB` last moved: a note that continues it
    /// stops the bend and vibrato.
    pitch_moved: Option<u32>,
    /// Where `HOP`s have sent the track.
    hop: Hop,
    /// The track's dice for `CHA`.
    chance: Chance,
    /// The step is a `CHA` the dice skipped: the track holds through it.
    skipping: bool,
    /// The instrument the track's last note started its voice on, itself
    /// rather than an index into the phrase's instruments, so it still
    /// holds when a song moves on to the next phrase: a tie's step volume
    /// scales its volume, and a `PSL` glides legato only within it.
    instrument: Option<InstrumentOpts>,
}

/// An `ARPxy` playing on a held voice: its pitch, then +x, then +y
/// semitones, walked as the track's `ARC` shapes it.
#[derive(Debug, Clone, Copy)]
struct Arp {
    voice: u32,
    /// The voice's own pitch, in Hz.
    base: f32,
    /// The three offsets in semitones, the first 0.
    offsets: [u8; 3],
    /// The offset the voice sounds now.
    sounding: u8,
    /// Ticks since it started, or since an `ARC` reshaped it.
    elapsed: u32,
}

/// How a song's phrase ends once a `HOP` or its last step has played: see
/// [`PatternPlayer::ends_next`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhraseEnd {
    /// The track goes on to its next phrase, starting at step `from` (0
    /// where the next phrase is shorter).
    Next { from: usize },
    /// A `HOPFF`: the track falls silent until its row ends (ADR 0036).
    Stop,
}

/// Where `HOP`s send a track. In a song's phrase a `HOP` ends the phrase
/// (ADR 0035): its track plays no step of it after. In a pattern, the
/// retired multi-track unit `nekomata migrate` still checks its songs
/// against, a `HOP` sends the track to a step of its own (ADR 0023), and
/// from there it plays its own steps, one a step, instead of the
/// pattern's shared step.
#[derive(Debug, Default, Clone, Copy)]
struct Hop {
    /// The value of the `HOP` on the step just played.
    to: Option<u8>,
    /// A pattern's track's own step since a `HOP`; `None` while it follows
    /// the shared step.
    own_step: Option<usize>,
}

impl Hop {
    /// The step `track` plays when the pattern starts shared step `step`
    /// (wrapped in loop mode), moving on from the one before. In a
    /// `phrase`, none once a `HOP` has ended it.
    fn step_at(&mut self, pattern: &Pattern, track: usize, step: usize, phrase: bool) -> TrackStep {
        if phrase {
            return match self.to {
                Some(_) => TrackStep::default(),
                None => {
                    let row = pattern.track_row(track, step);
                    TrackStep {
                        row,
                        step: row.map(|row| pattern.tracks[track].steps[row]),
                    }
                }
            };
        }
        // Past the track's end, a pattern's `HOP` goes nowhere.
        let len = pattern.tracks[track].steps.len();
        self.own_step = match self.to.take().map(usize::from).filter(|to| *to < len) {
            Some(to) => Some(to),
            // A looping pattern starting over brings every track back to
            // its shared step, so each pass plays the same.
            None if pattern.looping && step == 0 => None,
            None => self.own_step.map(|at| at + 1),
        };
        let Some(at) = self.own_step else {
            let row = pattern.track_row(track, step);
            return TrackStep {
                row,
                step: row.map(|row| pattern.tracks[track].steps[row]),
            };
        };
        // An edit may have shortened the track since.
        let steps = &pattern.tracks[track].steps;
        let at = if pattern.looping {
            at % steps.len().max(1)
        } else {
            at.min(steps.len())
        };
        self.own_step = Some(at);
        let step = steps.get(at).copied();
        TrackStep {
            row: step.is_some().then_some(at),
            step,
        }
    }
}

/// A track's dice for `CHA`, seeded afresh for every playback but a
/// **bounce**'s (ADR 0038).
#[derive(Debug, Clone, Copy)]
struct Chance(Xorshift32);

impl Default for Chance {
    fn default() -> Self {
        Self(Xorshift32::new(1))
    }
}

impl Chance {
    /// Whether the dice skip `step`: a `CHA` in any of its columns that
    /// doesn't play. Rolls only for a step with a `CHA`.
    fn skips(&mut self, step: Option<Step>) -> bool {
        step.and_then(|s| s.cmds().get(CommandType::Cha))
            .is_some_and(|cha| !self.plays(cha.value))
    }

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

/// The step a track is in, and its row: both `None` once a one-shot track
/// has run out. The step is a copy, so an edit swapped in mid-step changes
/// the next step, not this one.
#[derive(Debug, Default, Clone, Copy)]
struct TrackStep {
    row: Option<usize>,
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
    /// The shared step last started: wrapped in loop mode and in a one-shot
    /// a `HOP` keeps playing, the track length once a one-shot has run out.
    /// Each track's own row is in its [`TrackStep`]. A step starts on its first tick, even when
    /// a `DEL` holds back what it plays.
    current_step: usize,
    finished: bool,
    /// A song's phrase: the song reads every track's `TPO` and sets the
    /// tempo (ADR 0028), so the player doesn't read its own, and a `HOP`
    /// ends it (ADR 0035).
    phrase: bool,
}

/// Where a track's steps sound: the owner its voices carry, the tempo
/// their synced LFOs take, fresh voice ids, and the actions out.
struct Emitter<'a, N, E> {
    owner: u64,
    tempo_bpm: f32,
    next_voice: &'a mut N,
    emit: &'a mut E,
}

impl<N: FnMut() -> u32, E: FnMut(Action)> Emitter<'_, N, E> {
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
            current_step: from,
            finished: false,
            phrase: false,
        };
        // `CHA` is random on every playback (ADR 0023).
        player.seed_tracks(fresh_seed(id));
        player
    }

    /// Seeds every track's `CHA` dice from `seed`. A **bounce** (ADR 0038)
    /// and tests seed them to draw the same steps every time; games and the
    /// editor get a fresh draw every playback.
    pub fn seed_tracks(&mut self, seed: u32) {
        let mut seeds = Xorshift32::new(seed);
        for track in &mut self.tracks {
            track.chance = Chance(Xorshift32::new(seeds.next_u32()));
        }
    }

    /// A player for a song's phrase, about to start its step 0. The song
    /// sets its tempo ([`PatternPlayer::tempo_due`], [`PatternPlayer::retime`]):
    /// its own `TPO`s don't. Allocates: build it on the main thread.
    pub fn for_phrase(id: u64, phrase: &Pattern) -> Self {
        Self {
            phrase: true,
            ..Self::new(id, phrase, 0)
        }
    }

    /// The tempo a `TPO` on the step starting on the next sample sets, the
    /// rightmost track's, and the exact sample that step starts on. Reads
    /// the step as [`PatternPlayer::tick`] will play it. Doesn't allocate.
    pub fn tempo_due(&self, pattern: &Pattern) -> Option<(f32, f64)> {
        if self.finished {
            return None;
        }
        let at = self.clock.peek().filter(|at| at.tick == 0)?;
        let len = pattern.max_track_len();
        if len == 0 {
            return None;
        }
        let step = at.step as usize;
        let step = if pattern.looping { step % len } else { step };
        let bpm = self
            .tracks
            .iter()
            .enumerate()
            .take(pattern.tracks.len())
            .rev()
            .find_map(|(track, state)| {
                let mut hop = state.hop;
                let now = hop.step_at(pattern, track, step, self.phrase).step;
                // The same roll `start_step` will make: a skipped `CHA`
                // step's `TPO` doesn't apply.
                let mut chance = state.chance;
                step_tempo(now).filter(|_| !chance.skips(now))
            })?;
        Some((bpm, self.clock.next_tick_at()))
    }

    /// Sets the tempo from exact sample `at`, part-way through a step or
    /// at its start: see [`PatternClock::retime`]. Doesn't allocate.
    pub fn retime(&mut self, bpm: f32, at: f64) {
        self.clock.retime(bpm, at);
    }

    pub fn current_step(&self) -> usize {
        self.current_step
    }

    /// The row `track` plays, its own after a `HOP`: `None` once a one-shot
    /// track has run out, and for a track the pattern doesn't have.
    pub fn track_row(&self, track: usize) -> Option<usize> {
        self.tracks.get(track)?.now.row
    }

    /// A one-shot pattern that has played its last step.
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// How song phrase `pattern` ends on the next sample, if it does: that
    /// sample starts a step past its end, or the step after a `HOP` (ADR
    /// 0035). A `HOPxx` goes on to the next phrase's step xx, a `HOPFF`
    /// silences the track until its row ends. The song moves the track on
    /// ([`PatternPlayer::continue_into`]); left alone, the phrase plays no
    /// more and finishes.
    pub fn ends_next(&self, pattern: &Pattern) -> Option<PhraseEnd> {
        if self.finished || pattern.looping {
            return None;
        }
        let at = self.clock.peek().filter(|at| at.tick == 0)?;
        let ended = self
            .tracks
            .iter()
            .enumerate()
            .take(pattern.tracks.len())
            .all(|(track, state)| {
                let mut hop = state.hop;
                hop.step_at(pattern, track, at.step as usize, self.phrase)
                    .step
                    .is_none()
            });
        if !ended {
            return None;
        }
        Some(match self.tracks.iter().find_map(|state| state.hop.to) {
            Some(HOP_STOP) => PhraseEnd::Stop,
            Some(to) => PhraseEnd::Next {
                from: usize::from(to),
            },
            None => PhraseEnd::Next { from: 0 },
        })
    }

    /// Plays on into `pattern` from the step about to start, which is its
    /// step `from` (0 if `pattern` is shorter): at the clock's tempo and
    /// `pattern`'s step rate, without a sample's drift (see
    /// [`PatternClock::restart`]). Unlike a fresh player, held voices, the
    /// last pitch, the held voice's instrument and an arpeggio go on, so a
    /// tie or a `PSL` on the first step continues from before. `pattern`
    /// has as many tracks as the one before. Doesn't allocate.
    pub fn continue_into(&mut self, pattern: &Pattern, from: usize) {
        let from = self.begin_at(pattern, from);
        self.clock.restart(pattern.steps_per_beat, from as u64);
    }

    /// Moves to `pattern`'s step `from` (0 if `pattern` is shorter), every
    /// track's `HOP` forgotten, and returns the step: what
    /// [`PatternPlayer::continue_into`] and [`PatternPlayer::start_at`]
    /// share before they set the clock.
    fn begin_at(&mut self, pattern: &Pattern, from: usize) -> usize {
        let from = if from < pattern.max_track_len() {
            from
        } else {
            0
        };
        self.current_step = from;
        for track in &mut self.tracks {
            track.hop = Hop::default();
        }
        from
    }

    /// Cuts a song's phrase off where it is: releases what its tracks
    /// hold, and it plays no more, until [`PatternPlayer::start_at`].
    /// Doesn't allocate.
    pub fn cut(&mut self, emit: &mut impl FnMut(Action)) {
        for state in &mut self.tracks {
            state.now = TrackStep::default();
            state.arp = None;
            if let Some(voice) = state.voice.take() {
                emit(Action::NoteOff { voice });
                state.released = Some(voice);
            }
        }
        self.finished = true;
    }

    /// The exact sample the next tick starts on: where a song's row ends
    /// when its longest chain's pass ends on it (ADR 0036).
    pub fn next_tick_at(&self) -> f64 {
        self.clock.next_tick_at()
    }

    /// How many of the next [`tick`](Self::tick)s sound nothing and move
    /// nothing: every one, once finished.
    pub fn quiet_samples(&self) -> u64 {
        if self.finished {
            u64::MAX
        } else {
            self.clock.quiet_samples()
        }
    }

    /// Moves on `samples` samples, every one of them
    /// [quiet](Self::quiet_samples).
    #[cfg(desktop)]
    pub fn skip(&mut self, samples: u64) {
        self.clock.skip(samples);
    }

    /// Plays `pattern` from its step `from` (0 if `pattern` is shorter)
    /// at `bpm`, starting at exact sample `at`, `now` being the next
    /// sample [`PatternPlayer::tick`] counts: see [`PatternClock::start_at`].
    /// Plays on from a cut or finished player too. Held voices, the last
    /// pitch and the held voice's instrument go on, as through
    /// [`PatternPlayer::continue_into`]. Doesn't allocate.
    pub fn start_at(&mut self, pattern: &Pattern, from: usize, bpm: f32, at: f64, now: u64) {
        let from = self.begin_at(pattern, from);
        self.clock
            .start_at(bpm, pattern.steps_per_beat, from as u64, at, now);
        self.finished = false;
    }

    /// Advances one output sample. If a step or one of its ticks starts on
    /// it, plays that tick on every track, sending what to sound to `emit`.
    /// `next_voice` hands out fresh voice ids. True when a step started, so
    /// the current step and the tracks' rows moved. Doesn't allocate.
    pub fn tick(
        &mut self,
        pattern: &Pattern,
        next_voice: &mut impl FnMut() -> u32,
        emit: &mut impl FnMut(Action),
    ) -> bool {
        if self.finished {
            return false;
        }
        let Some(at) = self.clock.tick() else {
            return false;
        };
        let mut out = Emitter {
            owner: self.id,
            tempo_bpm: self.clock.bpm(),
            next_voice,
            emit,
        };
        if at.tick == 0 {
            self.start_step(pattern, at.step as usize, &mut out);
            return true;
        }
        for (track, state) in self.tracks.iter_mut().enumerate() {
            if track < pattern.tracks.len() {
                tick_track(pattern, track, state, at.tick, &mut out);
            }
        }
        false
    }

    /// Starts shared step `step` (unwrapped) on every track: its tick 0.
    fn start_step(
        &mut self,
        pattern: &Pattern,
        step: usize,
        out: &mut Emitter<impl FnMut() -> u32, impl FnMut(Action)>,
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
                state.now = state.hop.step_at(pattern, track, step, self.phrase);
                playing |= state.now.step.is_some();
                // A `CHA` step the dice skip isn't there, `TPO` and all.
                state.skipping = state.chance.skips(state.now.step);
            }
        }
        // A `TPO` sets the tempo before any track plays, so the step's
        // notes all take it; the rightmost wins.
        // A song's phrase leaves it to the song, which has set it already.
        if let Some(bpm) = self.tracks[..pattern.tracks.len().min(self.tracks.len())]
            .iter()
            .rev()
            .filter(|state| !state.skipping)
            .find_map(|state| step_tempo(state.now.step))
            .filter(|_| !self.phrase)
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
        // going; its step counts round the pattern meanwhile.
        self.current_step = if playing { step % len } else { step.min(len) };
        self.finished = !pattern.looping && !playing;
    }
}

/// The tempo a step's `TPO` sets, in bpm: none for `TPO00`.
fn step_tempo(step: Option<Step>) -> Option<f32> {
    let cmd = step?.cmds().get(CommandType::Tpo)?;
    (cmd.value > 0).then(|| f32::from(cmd.value))
}

/// The last of a step's ticks.
const LAST_TICK: u8 = TICKS_PER_STEP as u8 - 1;

/// Tick `tick` (0 to 5; 0 is the start) of `track`'s step: where its step
/// commands act (ADR 0023), apart from a `TPO`, which `start_step` reads
/// first. Commands of different types all apply, the shadowed one of two
/// of a type doesn't (ADR 0030). The step's note plays first, with its
/// `PIT` and `PSL`, and the rest act on it. A `CHA` or `DEL` in any
/// column acts on the whole step, and the other commands count their
/// ticks from where a `DEL` starts it. Ticks stop at the next step, so a
/// tick value reaching it does nothing (a `KIL06` never kills), except a
/// `DEL`'s, which plays on the last tick.
fn tick_track(
    pattern: &Pattern,
    track: usize,
    state: &mut TrackPlayback,
    tick: u8,
    out: &mut Emitter<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    let now = state.now.step;
    let cmds = now.map_or(StepCommands::NONE, |step| step.cmds());
    // A `CHA` step the dice skipped (`start_step` rolled them) isn't
    // there: the track holds, as through a tie, so an arpeggio, sound or
    // bend on its voice goes on.
    if state.skipping {
        return advance_arp(state, out);
    }
    // The whole step waits: on a note or tie the release before it too,
    // on a rest its release. A step or more waits to the last tick, so
    // the step always plays. Until then the step before goes on.
    let delay = cmds
        .get(CommandType::Del)
        .map_or(0, |cmd| cmd.value.min(LAST_TICK));
    let Some(tick) = tick.checked_sub(delay) else {
        return advance_arp(state, out);
    };
    if tick == 0 {
        start_arp_step(now, cmds, state, out);
    } else {
        advance_arp(state, out);
    }
    // xx is signed: 80-FF transpose down.
    let mut step = now;
    if let Some(pit) = cmds.get(CommandType::Pit)
        && let Some(Step::Pitch(freq, params)) = step
    {
        let by = f32::from(pit.value as i8);
        step = Some(Step::Pitch(freq * 2f32.powf(by / 12.0), params));
    }
    if tick == 0 {
        match cmds.get(CommandType::Psl) {
            Some(psl) => glide_into_note(pattern, track, step, state, psl.value, out),
            None => play_step(pattern, track, step, state, out),
        }
        act_on_voice(pattern, cmds, state, out);
        if let Some(arp) = cmds.get(CommandType::Arp) {
            start_arp(step, arp.value, state, out);
        }
        // After this step the phrase ends, or the pattern's track goes to
        // step xx: see `Hop`.
        if let Some(hop) = cmds.get(CommandType::Hop) {
            state.hop.to = Some(hop.value);
        }
    }
    // The note again every y ticks, its volume moved by x each time; with
    // y = 0, once on tick x. The fresh voice takes the step's other
    // commands too.
    if let Some(ret) = cmds.get(CommandType::Ret)
        && tick > 0
    {
        let (x, y) = (ret.value >> 4, ret.value & 0xF);
        let nth = match y {
            0 => (tick == x).then_some(0),
            y => tick.is_multiple_of(y).then_some(tick / y),
        };
        if let Some(nth) = nth {
            let mut again = step;
            if let Some(Step::Pitch(freq, mut params)) = again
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
                again = Some(Step::Pitch(freq, params));
            }
            play_step(pattern, track, again, state, out);
            act_on_voice(pattern, cmds, state, out);
            follow_with_arp(state, out);
        }
    }
    // The held voice, or on a rest the one it released, stops dead.
    if let Some(kil) = cmds.get(CommandType::Kil)
        && tick == kil.value
        && let Some(voice) = state.voice.take().or(state.released.take())
    {
        (out.emit)(Action::Kill { voice });
    }
    if let Some(off) = cmds.get(CommandType::Off)
        && tick == off.value
    {
        out.release(state);
    }
}

/// What a step's sound, bend and vibrato commands do to the voice it has
/// just played. The note it starts, the voice a tie holds, or the one a
/// rest released takes a sound value; the next note's fresh voice starts
/// from the instrument's again (ADR 0024). The note it starts, or the
/// voice a tie holds, bends or swings until the next note.
fn act_on_voice(
    pattern: &Pattern,
    cmds: StepCommands,
    state: &mut TrackPlayback,
    out: &mut Emitter<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    for cmd in cmds.playing() {
        if let Some(control) = cmd.kind.sound_control() {
            if let Some(voice) = state.voice.or(state.released) {
                (out.emit)(Action::SetSound {
                    voice,
                    control,
                    value: Some(control.value_of_byte(cmd.value)),
                });
                state.sound_moved = Some(voice);
            }
        } else if let Some(voice) = state.voice
            && let Some(motion) = pitch_motion(out.step_ms(pattern), cmd)
        {
            (out.emit)(Action::PitchMotion { voice, motion });
            state.pitch_moved = Some(voice);
        }
    }
}

/// At the start of a step, before it plays: a note or rest ends the
/// arpeggio, and its `ARC` (or none, the plain shape) shapes the next one.
/// A tie's `ARC` reshapes the arpeggio running from its first note; a tie
/// without one moves it on.
fn start_arp_step(
    step: Option<Step>,
    cmds: StepCommands,
    state: &mut TrackPlayback,
    out: &mut Emitter<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    let arc = cmds
        .get(CommandType::Arc)
        .map(|c| ArpShape::from_arc(c.value));
    if !matches!(step, Some(Step::Tie { .. })) {
        state.arp = None;
        state.arp_shape = arc.unwrap_or_default();
        return;
    }
    let Some(arc) = arc else {
        // A tie's own `ARP` starts afresh once the tie plays; `ARP00`
        // stops the arpeggio back on the note.
        if cmds.get(CommandType::Arp).is_none_or(|arp| arp.value == 0) {
            advance_arp(state, out);
        }
        return;
    };
    state.arp_shape = arc;
    if let Some(arp) = &mut state.arp {
        arp.elapsed = 0;
    }
    sound_arp(state, out);
}

/// Sets the arpeggio an `ARPxy` step starts on the voice it holds, once
/// the step has played: a note's own pitch, or a tie's held one, in the
/// shape the track's `ARC` set. `ARP00` stops one.
fn start_arp(
    step: Option<Step>,
    value: u8,
    state: &mut TrackPlayback,
    out: &mut Emitter<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    let base = match step {
        Some(Step::Pitch(freq, _)) => Some(freq),
        _ => state.prev_pitch,
    };
    state.arp = match (state.voice, base) {
        (Some(voice), Some(base)) if value != 0 => Some(Arp {
            voice,
            base,
            offsets: [0, value >> 4, value & 0xF],
            sounding: 0,
            elapsed: 0,
        }),
        _ => None,
    };
    // A downward arpeggio starts on its top note.
    sound_arp(state, out);
}

/// Moves the track's arpeggio, if one plays, on a tick. It goes on through
/// ties until the next note or rest, or until its voice goes (ADR 0023).
fn advance_arp(
    state: &mut TrackPlayback,
    out: &mut Emitter<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    if let Some(arp) = &mut state.arp {
        arp.elapsed += 1;
    }
    sound_arp(state, out);
}

/// Moves the arpeggio onto the voice a `RET` has just started, from its
/// base pitch, which the fresh voice sounds.
fn follow_with_arp(
    state: &mut TrackPlayback,
    out: &mut Emitter<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    if let (Some(arp), Some(voice)) = (&mut state.arp, state.voice) {
        arp.voice = voice;
        arp.sounding = 0;
    }
    sound_arp(state, out);
}

/// Glides the arpeggio's voice to the note it is on, if it isn't there.
fn sound_arp(
    state: &mut TrackPlayback,
    out: &mut Emitter<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    let Some(arp) = &mut state.arp else {
        return;
    };
    if state.voice != Some(arp.voice) {
        state.arp = None;
        return;
    }
    let nth = arp.elapsed / u32::from(state.arp_shape.rate);
    let offset = state.arp_shape.offset(arp.offsets, nth);
    if offset != arp.sounding {
        arp.sounding = offset;
        (out.emit)(Action::Glide {
            voice: arp.voice,
            freq_hz: arp.base * 2f32.powf(f32::from(offset) / 12.0),
            glide_ms: 0.0,
        });
    }
}

/// What a `PBN`, `PVB` or `PVX` asks of the voice at a step of `step_ms`;
/// `None` for one that does nothing (no rate, speed or depth) and any other
/// type. `PBNxx`: a signed bend of xx sixteenths of a semitone a tick,
/// 00-7F up, 80-FF down. `PVBxy`: a cycle every 64/x ticks, y eighths of a
/// semitone either side; `PVXxy` 4× as fast and as deep (ADR 0030).
fn pitch_motion(step_ms: f32, cmd: StepCommand) -> Option<PitchMotion> {
    let ticks_per_second = TICKS_PER_STEP as f32 * 1000.0 / step_ms;
    let (x, y) = (cmd.value >> 4, cmd.value & 0xF);
    let vibrato = |times: f32| {
        Some(PitchMotion::Vibrato {
            hz: f32::from(x) * ticks_per_second / 64.0 * times,
            semitones: f32::from(y) / 8.0 * times,
        })
    };
    match cmd.kind {
        CommandType::Pbn if cmd.value != 0 => Some(PitchMotion::Bend {
            semitones_per_second: f32::from(cmd.value as i8) / 16.0 * ticks_per_second,
        }),
        CommandType::Pvb if x != 0 && y != 0 => vibrato(1.0),
        CommandType::Pvx if x != 0 && y != 0 => vibrato(PVX_TIMES),
        _ => None,
    }
}

/// Stops the bend and vibrato on `voice` if a `PBN` or `PVB` started one:
/// a note that continues a held voice starts on its own pitch all the
/// same (ADR 0023).
fn reset_pitch(
    voice: u32,
    state: &mut TrackPlayback,
    out: &mut Emitter<impl FnMut() -> u32, impl FnMut(Action)>,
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
    out: &mut Emitter<impl FnMut() -> u32, impl FnMut(Action)>,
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
    step: Option<Step>,
    state: &mut TrackPlayback,
    ticks: u8,
    out: &mut Emitter<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    let (Some(Step::Pitch(freq, params)), Some(prev), true) = (step, state.prev_pitch, ticks > 0)
    else {
        return play_step(pattern, track, step, state, out);
    };
    let instrument = instrument_now(pattern, track, state);
    let patch = *pattern.tracks[track].instrument(instrument);
    // A legato glide keeps the held voice's sound: into another instrument
    // the glide starts a fresh voice from the old pitch instead.
    if state.instrument != Some(patch) {
        out.release(state);
    }
    state.instrument = Some(patch);
    let mut note = pattern.note_on(track, instrument, freq, params, out.owner);
    note.tempo_bpm = out.tempo_bpm;
    note.glide = Some(PitchGlide {
        from_semitones: 12.0 * (prev / freq).log2(),
        // Ticks at the current tempo, which a `TPO` may have changed.
        ms: f32::from(ticks) * out.step_ms(pattern) / TICKS_PER_STEP as f32,
    });
    let voice = (out.next_voice)();
    match state.voice.replace(voice) {
        Some(from) => {
            // If it has ended the mixer releases it: it's the track's
            // released voice either way.
            state.released = Some(from);
            let sound_moved = state.sound_moved == Some(from);
            let pitch_moved = state.pitch_moved == Some(from);
            (out.emit)(Action::GlideNote { from, note, voice });
            // A legato glide continues `from` as `voice`: it starts from
            // the instrument's sound, with no bend or vibrato, like any
            // note. A fresh voice already does, so the resets change
            // nothing there.
            if sound_moved {
                state.sound_moved = Some(voice);
                reset_sound(voice, state, out);
            }
            if pitch_moved {
                state.pitch_moved = Some(voice);
                reset_pitch(voice, state, out);
            }
        }
        None => (out.emit)(Action::NoteOn { note, voice }),
    }
    state.prev_pitch = Some(freq);
}

/// The instrument `track` plays at the row it is in (ADR 0028).
fn instrument_now(pattern: &Pattern, track: usize, state: &TrackPlayback) -> InstrumentIndex {
    state.now.row.map_or_else(InstrumentIndex::default, |row| {
        pattern.tracks[track].instrument_at(row)
    })
}

/// Plays one track's step: what it sounds, holds or releases, given what
/// the track did before.
fn play_step(
    pattern: &Pattern,
    track: usize,
    step: Option<Step>,
    state: &mut TrackPlayback,
    out: &mut Emitter<impl FnMut() -> u32, impl FnMut(Action)>,
) {
    match step {
        Some(Step::Pitch(freq, params)) => {
            out.release(state);
            let instrument = instrument_now(pattern, track, state);
            state.instrument = Some(*pattern.tracks[track].instrument(instrument));
            let mut note = pattern.note_on(track, instrument, freq, params, out.owner);
            note.tempo_bpm = out.tempo_bpm;
            let voice = (out.next_voice)();
            state.voice = Some(voice);
            (out.emit)(Action::NoteOn { note, voice });
            state.prev_pitch = Some(freq);
        }
        Some(Step::Tie { volume, .. }) => {
            if let (Some(voice), Some(instrument), Some(step_volume)) =
                (state.voice, state.instrument, volume)
            {
                let volume = voice_volume(&instrument, step_volume);
                (out.emit)(Action::SetVolume { voice, volume });
            }
        }
        Some(Step::Rest { .. }) | None => out.release(state),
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
    fn a_player_built_from_a_step_starts_there() {
        let p =
            compile_pattern("A4, C4, E4", 60.0, 1.0, default_patch(), true, Bus::Music).unwrap();
        let mut playing = Playing::new(p.clone());
        playing.player = PatternPlayer::new(7, &p, 2);
        assert_eq!(playing.player.current_step(), 2);
        assert_eq!(freqs(&playing.run(1)), vec![hz("E4")]);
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

    /// Step volumes on notes and ties (ADR 0018, ADR 0020), and what a
    /// playback remembers. One step = 1 s (60 bpm, 1 step per beat).
    mod step_volume {
        use super::*;

        fn note(name: &str) -> Step {
            parse_note_token(name).unwrap()
        }

        fn sustaining() -> InstrumentOpts {
            let mut patch = default_patch();
            let part = patch.parts[0].as_mut().unwrap();
            part.shape = Some(1); // ADSR
            part.sustain = Some(0.8);
            patch
        }

        fn quiet_tie() -> Step {
            Step::Tie {
                cmds: crate::step_command::StepCommands::NONE,
                volume: Some(0.25),
            }
        }

        #[test]
        fn a_tie_with_a_volume_sets_the_held_voice_volume_and_leaves_the_pitch() {
            let mut p = one_track(vec![note("C4"), quiet_tie()], sustaining(), false);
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
                    cmds: crate::step_command::StepCommands::NONE,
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
            let mut first = one_track(vec![quiet_tie(), note("C4")], sustaining(), false);
            assert!(first.run(1).is_empty(), "a tie on the first step");
            let mut after_rest = one_track(
                vec![note("C4"), Step::REST, quiet_tie()],
                sustaining(),
                false,
            );
            let _ = after_rest.run(1);
            let _ = after_rest.step();
            assert!(after_rest.step().is_empty(), "a tie after a rest");
        }

        #[test]
        fn a_new_playback_starts_with_no_previous_note() {
            let psl_e4 = Step::Pitch(
                hz("E4"),
                StepParams {
                    volume: None,
                    cmds: crate::step_command::StepCommands::one(Some(
                        crate::step_command::StepCommand::parse(
                            "PSL06",
                            crate::step_command::StepKind::Note,
                        )
                        .unwrap(),
                    )),
                },
            );
            let mut p = one_track(vec![psl_e4, note("C4")], default_patch(), true);
            let _ = p.run(1);
            let _ = p.step();
            p.player = PatternPlayer::new(8, &p.pattern, 0);
            let ons = note_ons(&p.run(1));
            assert_eq!(ons.len(), 1, "{ons:?}");
            assert_eq!(ons[0].glide, None);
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
                    cmds: crate::step_command::StepCommands::one(cmd(text, StepKind::Note)),
                    ..StepParams::default()
                },
            )
        }

        fn tie_with(text: &str, volume: Option<f32>) -> Step {
            Step::Tie {
                volume,
                cmds: crate::step_command::StepCommands::one(cmd(text, StepKind::Tie)),
            }
        }

        fn rest_with(text: &str) -> Step {
            Step::Rest {
                cmds: crate::step_command::StepCommands::one(cmd(text, StepKind::Rest)),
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
                        cmds: crate::step_command::StepCommands::one(cmd("PSL03", StepKind::Note)),
                    },
                );
                let actions = timed(vec![note("C4"), loud_e4, Step::REST]);
                let (_, note, voice) = glide_note_at(&actions, STEP);
                assert_eq!(note.patch.volume, Some(0.45), "patch 0.5 × step 0.9");
                assert_eq!(at(&actions, 2 * STEP), vec![Action::NoteOff { voice }]);
            }

            #[test]
            fn a_legato_note_takes_its_own_step_volume_not_the_ties_before_it() {
                // The tie quietens the held voice; the note gliding on from
                // it plays at its own (default) step volume again.
                let actions = timed(vec![
                    note("C4"),
                    Step::Tie {
                        volume: Some(0.5),
                        cmds: crate::step_command::StepCommands::NONE,
                    },
                    note_with("E4", "PSL03"),
                ]);
                assert!(
                    actions.contains(&(
                        STEP,
                        Action::SetVolume {
                            voice: 1,
                            volume: 0.25
                        }
                    )),
                    "{actions:?}"
                );
                let (from, note, _) = glide_note_at(&actions, 2 * STEP);
                assert_eq!(from, 1, "it continues the held voice");
                assert_eq!(note.patch.volume, Some(0.5), "patch 0.5 × step 1");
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
        fn a_delay_of_a_step_or_more_plays_on_the_last_tick() {
            let del05 = timed(vec![note("C4"), note_with("E4", "DEL05"), Step::REST]);
            assert_eq!(note_on_at(&del05, "E4"), vec![STEP + 5 * TICK]);
            for text in ["DEL06", "DELFF"] {
                let actions = timed(vec![note("C4"), note_with("E4", text), Step::REST]);
                assert_eq!(actions, del05, "{text}");
            }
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
                        volume: Some(0.5),
                        cmds: crate::step_command::StepCommands::NONE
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

        /// Send commands: `SRV` and `SDL` set the step's voice's reverb and
        /// delay send levels, by the sound commands' rules.
        mod sends {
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
            fn srv_and_sdl_set_the_send_levels_of_the_note_they_start() {
                let actions = timed(vec![note_with("C4", "SRV40")]);
                assert_eq!(actions[1], (0, set(1, SoundControl::ReverbSend, 0x40)));
                let actions = timed(vec![note_with("C4", "SDLFF")]);
                assert_eq!(
                    actions[1],
                    (0, set(1, SoundControl::DelaySend, 0xFF)),
                    "SDLFF feeds the delay in full"
                );
            }

            #[test]
            fn a_notes_send_level_holds_through_its_ties() {
                let actions = timed(vec![note_with("C4", "SRV40"), Step::TIE, Step::TIE]);
                assert_eq!(
                    actions[1..],
                    [
                        (0, set(1, SoundControl::ReverbSend, 0x40)),
                        (3 * STEP, Action::NoteOff { voice: 1 }),
                    ],
                    "the ties set nothing more"
                );
            }

            #[test]
            fn on_a_tie_they_change_the_held_voices_sends_from_that_step() {
                let actions = timed(vec![note("C4"), tie_with("SDL80", None), Step::TIE]);
                assert_eq!(
                    actions[1..],
                    [
                        (STEP, set(1, SoundControl::DelaySend, 0x80)),
                        (3 * STEP, Action::NoteOff { voice: 1 }),
                    ]
                );
            }

            #[test]
            fn on_a_rest_they_shape_what_the_released_note_sends() {
                let actions = timed(vec![note("C4"), rest_with("SRVFF")]);
                assert_eq!(
                    actions[1..],
                    [
                        (STEP, Action::NoteOff { voice: 1 }),
                        (STEP, set(1, SoundControl::ReverbSend, 0xFF)),
                    ]
                );
            }

            #[test]
            fn the_next_note_sends_at_its_instruments_levels() {
                let actions = timed(vec![note_with("C4", "SRV10"), Step::TIE, note("E4")]);
                assert!(matches!(actions[3].1, Action::NoteOn { voice: 2, .. }));
                assert!(
                    !actions[4..]
                        .iter()
                        .any(|(_, a)| matches!(a, Action::SetSound { .. })),
                    "a fresh voice, no send set on it: {actions:?}"
                );
                // A legato PSL note goes on in the voice SDL moved: it puts
                // the sends back.
                let actions = timed(vec![note_with("C4", "SDL10"), note_with("E4", "PSL03")]);
                for control in [SoundControl::ReverbSend, SoundControl::DelaySend] {
                    assert!(
                        actions.contains(&(
                            STEP,
                            Action::SetSound {
                                voice: 2,
                                control,
                                value: None
                            }
                        )),
                        "{control:?} back to the instrument's: {actions:?}"
                    );
                }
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
                        cmds: crate::step_command::StepCommands::one(cmd(text, StepKind::Note)),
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

        /// Three command columns on a step (ADR 0030): different types all
        /// apply, the rightmost of a type plays, `CHA` and `DEL` act on
        /// the whole step, and `ARC` shapes the `ARP`.
        mod columns {
            use super::*;
            use crate::audio_engine::{PitchMotion, SoundControl};
            use crate::step_command::StepCommands;

            /// `step` with `texts` in its three command columns.
            fn with_columns(step: Step, texts: [Option<&str>; 3]) -> Step {
                let kind = step.kind();
                step.with_cmds(StepCommands(texts.map(|t| cmd(t?, kind))))
            }

            fn note_cols(name: &str, texts: [Option<&str>; 3]) -> Step {
                with_columns(note(name), texts)
            }

            #[test]
            fn of_two_commands_of_a_type_only_the_rightmost_plays() {
                let actions = timed(vec![note_cols("C4", [Some("TBR20"), None, Some("TBR80")])]);
                let timbre: Vec<_> = actions
                    .iter()
                    .filter_map(|(_, a)| match a {
                        Action::SetSound {
                            control: SoundControl::Timbre,
                            value,
                            ..
                        } => Some(*value),
                        _ => None,
                    })
                    .collect();
                assert_eq!(timbre, [Some(128.0 / 255.0)], "{actions:?}");
            }

            /// The vibratos `step` starts.
            fn vibratos(step: Step) -> Vec<PitchMotion> {
                timed(vec![step])
                    .into_iter()
                    .filter_map(|(_, a)| match a {
                        Action::PitchMotion { motion, .. } => Some(motion),
                        _ => None,
                    })
                    .collect()
            }

            #[test]
            fn pvb_and_pvx_count_as_one_type() {
                let pvx = PitchMotion::Vibrato {
                    hz: 3.0,
                    semitones: 2.0,
                };
                let pvb = PitchMotion::Vibrato {
                    hz: 0.75,
                    semitones: 0.5,
                };
                assert_eq!(
                    vibratos(note_cols("C4", [Some("PVB84"), None, Some("PVX84")])),
                    [pvx]
                );
                assert_eq!(
                    vibratos(note_cols("C4", [Some("PVX84"), Some("PVB84"), None])),
                    [pvb]
                );
            }

            #[test]
            fn pvx_swings_four_times_as_fast_and_as_deep_as_pvb() {
                for digits in ["84", "13", "F1"] {
                    let [
                        PitchMotion::Vibrato {
                            hz: pvb_hz,
                            semitones: pvb_depth,
                        },
                    ] = vibratos(note_with("C4", &format!("PVB{digits}")))[..]
                    else {
                        panic!("PVB{digits} swings");
                    };
                    let [PitchMotion::Vibrato { hz, semitones }] =
                        vibratos(note_with("C4", &format!("PVX{digits}")))[..]
                    else {
                        panic!("PVX{digits} swings");
                    };
                    assert_eq!((hz, semitones), (4.0 * pvb_hz, 4.0 * pvb_depth), "{digits}");
                }
            }

            #[test]
            fn commands_of_different_types_all_apply() {
                let actions = timed(vec![note_cols(
                    "C4",
                    [Some("TBR80"), Some("PBN10"), Some("KIL02")],
                )]);
                assert!(actions.iter().any(|(n, a)| *n == 0
                    && matches!(
                        a,
                        Action::SetSound {
                            control: SoundControl::Timbre,
                            ..
                        }
                    )));
                assert!(actions.iter().any(|(n, a)| *n == 0
                    && matches!(
                        a,
                        Action::PitchMotion {
                            motion: PitchMotion::Bend { .. },
                            ..
                        }
                    )));
                assert!(
                    actions.contains(&(2 * TICK, Action::Kill { voice: 1 })),
                    "{actions:?}"
                );
            }

            #[test]
            fn a_skipped_cha_applies_none_of_its_steps_commands_wherever_it_sits() {
                for column in 0..3 {
                    let mut texts = [Some("TBR10"), Some("ARP37"), Some("PBN10")];
                    texts[column] = Some("CHA00");
                    let actions = timed(vec![note("C4"), note_cols("E4", texts), Step::TIE]);
                    let in_step: Vec<_> = actions
                        .iter()
                        .filter(|(n, _)| (STEP..3 * STEP).contains(n))
                        .collect();
                    assert_eq!(in_step, [] as [&(u64, Action); 0], "CHA in column {column}");
                    texts[column] = Some("CHAFF");
                    let actions = timed(vec![note("C4"), note_cols("E4", texts)]);
                    assert_eq!(
                        note_on_at(&actions, "E4"),
                        [STEP],
                        "CHAFF in column {column}"
                    );
                }
            }

            #[test]
            fn del_delays_the_whole_step_and_the_other_commands_count_from_there() {
                for (del, ret) in [(0, 1), (1, 0)] {
                    let mut texts = [None; 3];
                    texts[del] = Some("DEL02");
                    texts[ret] = Some("RET02");
                    let actions = timed(vec![note_cols("C4", texts), Step::REST]);
                    // On tick 2, then every 2 ticks from there: tick 4. Its
                    // tick 6 would be the next step's, where ticks stop.
                    assert_eq!(note_on_at(&actions, "C4"), [2 * TICK, 4 * TICK]);
                }
                let actions = timed(vec![note_cols("C4", [Some("KIL02"), None, Some("DEL02")])]);
                assert!(
                    actions.contains(&(4 * TICK, Action::Kill { voice: 1 })),
                    "{actions:?}"
                );
            }

            /// The semitones above C4 the arpeggio sounds on each of the
            /// first `ticks` ticks of `steps`.
            fn arp_ticks(steps: Vec<Step>, ticks: u64) -> Vec<i32> {
                let actions = timed(steps);
                let mut sounding = 0;
                (0..ticks)
                    .map(|tick| {
                        for (n, a) in &actions {
                            if *n == tick * TICK
                                && let Action::Glide { freq_hz, .. } = a
                            {
                                sounding = (12.0 * (freq_hz / hz("C4")).log2()).round() as i32;
                            }
                        }
                        sounding
                    })
                    .collect()
            }

            /// `ARP37` on C4 shaped by `ARC<arc>`, then ties.
            fn shaped(arc: &str) -> Vec<i32> {
                let arc = format!("ARC{arc}");
                arp_ticks(
                    vec![
                        note_cols("C4", [Some("ARP37"), Some(&arc), None]),
                        Step::TIE,
                    ],
                    9,
                )
            }

            #[test]
            fn arc_sets_the_arpeggios_direction_and_octaves() {
                assert_eq!(shaped("00"), [0, 3, 7, 0, 3, 7, 0, 3, 7], "up");
                assert_eq!(shaped("10"), [7, 3, 0, 7, 3, 0, 7, 3, 0], "down");
                assert_eq!(shaped("20"), [0, 3, 7, 3, 0, 3, 7, 3, 0], "up and down");
                assert_eq!(
                    shaped("30"),
                    [0, 3, 7, 12, 15, 19, 0, 3, 7],
                    "up, +1 octave"
                );
                assert_eq!(
                    shaped("40"),
                    [19, 15, 12, 7, 3, 0, 19, 15, 12],
                    "down, +1 octave"
                );
                assert_eq!(
                    shaped("50"),
                    [0, 3, 7, 12, 15, 19, 15, 12, 7],
                    "up and down, +1 octave"
                );
            }

            #[test]
            fn arc_y_holds_each_arpeggio_note_y_ticks() {
                assert_eq!(shaped("02"), [0, 0, 3, 3, 7, 7, 0, 0, 3], "up");
                assert_eq!(shaped("12"), [7, 7, 3, 3, 0, 0, 7, 7, 3], "down");
                assert_eq!(shaped("22"), [0, 0, 3, 3, 7, 7, 3, 3, 0], "up and down");
                assert_eq!(
                    shaped("32"),
                    [0, 0, 3, 3, 7, 7, 12, 12, 15],
                    "up, +1 octave"
                );
                assert_eq!(
                    shaped("42"),
                    [19, 19, 15, 15, 12, 12, 7, 7, 3],
                    "down, +1 octave"
                );
                assert_eq!(
                    shaped("52"),
                    [0, 0, 3, 3, 7, 7, 12, 12, 15],
                    "up and down, +1 octave"
                );
            }

            #[test]
            fn arc_alone_does_nothing() {
                let actions = timed(vec![
                    note_cols("C4", [None, Some("ARC52"), None]),
                    Step::TIE,
                ]);
                assert!(
                    !actions
                        .iter()
                        .any(|(_, a)| matches!(a, Action::Glide { .. })),
                    "{actions:?}"
                );
            }

            #[test]
            fn arc_on_a_tie_reshapes_the_running_arpeggio() {
                let ticks = arp_ticks(
                    vec![
                        note_with("C4", "ARP37"),
                        with_columns(Step::TIE, [None, None, Some("ARC10")]),
                        Step::TIE,
                    ],
                    15,
                );
                assert_eq!(ticks, [0, 3, 7, 0, 3, 7, 7, 3, 0, 7, 3, 0, 7, 3, 0]);
            }

            #[test]
            fn an_arc_on_a_note_shapes_an_arp_on_a_tie_after_it() {
                let ticks = arp_ticks(
                    vec![
                        note_cols("C4", [Some("ARC10"), None, None]),
                        tie_with("ARP37", None),
                    ],
                    9,
                );
                assert_eq!(ticks, [0, 0, 0, 0, 0, 0, 7, 3, 0]);
            }

            #[test]
            fn arp_with_psl_glides_into_the_note_then_arpeggiates_it() {
                let actions = timed(vec![
                    note("C4"),
                    note_cols("E4", [Some("ARP37"), None, Some("PSL03")]),
                    Step::TIE,
                ]);
                assert!(
                    matches!(
                        actions.iter().find(|(n, _)| *n == STEP),
                        Some((
                            _,
                            Action::GlideNote {
                                from: 1,
                                voice: 2,
                                ..
                            }
                        ))
                    ),
                    "{actions:?}"
                );
                let e = hz("E4");
                let up3 = e * 2f32.powf(3.0 / 12.0);
                assert!(
                    actions.iter().any(|(n, a)| *n == STEP + TICK
                        && matches!(a, Action::Glide { voice: 2, freq_hz, .. } if (freq_hz - up3).abs() < 0.01)),
                    "{actions:?}"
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
            fn a_legato_psl_note_stops_the_bend_and_vibrato_of_the_voice_it_continues() {
                // The held voice glides into the note, which continues it
                // as voice 2 rather than starting a fresh one.
                let actions = motions(vec![
                    note_with("C4", "PVB44"),
                    tie_with("PBN04", None),
                    note_with("E4", "PSL03"),
                ]);
                assert_eq!(actions[2], (2 * STEP, motion(2, PitchMotion::Reset)));
                assert_eq!(actions.len(), 3, "{actions:?}");
            }

            #[test]
            fn a_continued_voice_nothing_moved_gets_no_reset() {
                let actions = motions(vec![note("C4"), Step::TIE, note_with("E4", "PSL03")]);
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
                            volume: Some(0.5),
                            cmds: crate::step_command::StepCommands::NONE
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
            step.with_cmds(crate::step_command::StepCommands::one(cmd))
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
        fn a_tpo_on_a_step_cha_skips_sets_no_tempo() {
            use crate::step_command::{StepCommands, StepKind};
            let cmd = |text| Some(StepCommand::parse(text, StepKind::Note).unwrap());
            for (cha, want) in [("CHA00", 2 * STEP), ("CHAFF", STEP + FAST)] {
                let skipped = note("E4").with_cmds(StepCommands([cmd("TPO78"), None, cmd(cha)]));
                let mut playing = tracks(vec![vec![note("C4"), skipped, note("G4")]], false);
                let notes = playing.note_ons_timed(2 * STEP + 1);
                assert_eq!(starts(&notes).last(), Some(&want), "{cha}");
            }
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
            step.with_cmds(crate::step_command::StepCommands::one(cmd))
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
            playing.player.seed_tracks(seed);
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
        fn a_one_shot_kept_going_by_a_hop_plays_on() {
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

        /// For each of the next `steps` steps: the shared step, then the
        /// row each track plays.
        fn steps_and_rows(playing: &mut Playing, steps: usize) -> Vec<(usize, Vec<Option<usize>>)> {
            (0..steps)
                .map(|_| {
                    let _ = playing.run(1);
                    let tracks = playing.player.tracks.len();
                    let rows = (0..tracks).map(|t| playing.player.track_row(t)).collect();
                    let _ = playing.run(STEP - 1);
                    (playing.player.current_step(), rows)
                })
                .collect()
        }

        #[test]
        fn the_step_stays_shared_while_each_track_reports_its_own_row_after_a_hop() {
            let mut playing = tracks(
                vec![
                    vec![note("C4"), with(note("D4"), "HOP00"), note("E4")],
                    vec![note("A2"), note("B2"), note("C3")],
                ],
                true,
            );
            assert_eq!(
                steps_and_rows(&mut playing, 5),
                vec![
                    (0, vec![Some(0), Some(0)]),
                    (1, vec![Some(1), Some(1)]),
                    (2, vec![Some(0), Some(2)]),
                    (0, vec![Some(0), Some(0)]),
                    (1, vec![Some(1), Some(1)]),
                ]
            );
        }

        #[test]
        fn a_one_shot_a_hop_keeps_playing_wraps_its_step_within_the_pattern() {
            let mut playing = tracks(
                vec![
                    vec![note("C4"), with(note("D4"), "HOP00")],
                    vec![note("A2"), note("B2"), note("C3")],
                ],
                false,
            );
            assert_eq!(
                steps_and_rows(&mut playing, 6),
                vec![
                    (0, vec![Some(0), Some(0)]),
                    (1, vec![Some(1), Some(1)]),
                    (2, vec![Some(0), Some(2)]),
                    (0, vec![Some(1), None]),
                    (1, vec![Some(0), None]),
                    (2, vec![Some(1), None]),
                ]
            );
            assert!(!playing.player.is_finished());
        }
    }
}
