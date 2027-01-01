//! Modulators for the callback mixer. Pure DSP (no heap, no locks, no
//! panic), ticked per sample on the audio thread.
//!
//! A part's [`Modulators`] advance their contours a block of
//! [`MOD_BLOCK`] samples at a time and ramp what they give linearly
//! across it, so a contour costs once a block, not once a sample. A gate
//! change starts a new block at that sample, so a note-off still releases
//! on the sample it lands on.
//!
//! A part has [`MOD_SLOTS`] modulator slots ([`ModSlots`], resolved and
//! `Copy`, so a note-on carries them). Each slot aims a contour at one part
//! parameter ([`ModDest`]) with an amount. At note-on the slots become a
//! running [`Modulators`], whose [`tick`](Modulators::tick) gives the
//! part's level and its parameter offsets for the sample. A slot is an
//! [`Envelope`] or an LFO ([`ModKind`]).
//!
//! [`Envelope::tick`] returns the current contour `0.0..=1.0`. An LFO
//! repeats a [`LfoShape`] swinging `-1.0..=1.0` (`0.0..=1.0` aimed at the
//! level, so it dips from full) at a rate in Hz or a beat division
//! ([`LfoRate`]). A synced LFO keeps the tempo its note-on carries: its
//! song's, or [`DEFAULT_TEMPO_BPM`] for a sound effect. An LFO never
//! ends its part.
//!
//! Three shapes:
//!
//! - AHD: Attack, Hold, Decay to zero. A timed one-shot, ignores hold length.
//!   For fire-and-forget sfx (jump, shoot).
//! - ADSR: Attack, Decay to Sustain (held while gated), Release. Gate drop
//!   drives the release. For sustained / looping voices.
//! - DRUM: percussive one-shot, fast attack, curved decay to zero. AHD but
//!   punchier.
//!
//! An envelope that follows the gate honours an early gate drop: it cuts to
//! release from the current level, so a stopped voice fades instead of
//! clicking. ADSR envelopes, and every envelope aimed at the level, follow
//! the gate; an AHD or DRUM envelope aimed at anything else runs its course
//! (a pitch sweep finishes after note-off). A hold of [`FOREVER`]
//! (`synth.FOREVER`, `math.huge` ms) holds forever, so `AHD` with an
//! infinite hold is a ramp that stays up.
//!
//! Times are authored in ms and converted to sample counts at construction, so
//! a contour does only integer compares and a couple of multiplies.

use crate::synth::SAMPLE_RATE;

/// Envelope shape selector. Integer reprs mirror the Lua constants
/// (`AHD=0`, `ADSR=1`, `DRUM=2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModShape {
    Ahd,
    Adsr,
    Drum,
}

impl ModShape {
    /// Single source of truth for (name, int, variant) tuples. Used for Lua API
    /// registration and `from_i32` derivation.
    pub const LUA_CONSTS: &'static [(&'static str, i32, ModShape)] = &[
        ("AHD", 0, ModShape::Ahd),
        ("ADSR", 1, ModShape::Adsr),
        ("DRUM", 2, ModShape::Drum),
    ];

    /// Maps the Lua integer constant to a variant; out-of-range falls back to
    /// `Ahd` (a safe self-terminating default).
    pub fn from_i32(v: i32) -> Self {
        Self::from_lua_value(v).unwrap_or(ModShape::Ahd)
    }

    /// The variant for a Lua constant's value, or `None` when no constant
    /// has it (unlike [`Self::from_i32`], which falls back).
    pub(crate) fn from_lua_value(v: i32) -> Option<Self> {
        by_lua_value(Self::LUA_CONSTS, v)
    }

    /// The variant's Lua constant: its name under `synth.` and its value.
    #[cfg(desktop)]
    pub(crate) fn lua_const(self) -> (&'static str, i32) {
        Self::LUA_CONSTS
            .iter()
            .find(|(_, _, s)| *s == self)
            .map(|(name, v, _)| (*name, *v))
            .expect("every shape has a Lua constant")
    }
}

/// Which segment of the envelope a voice is currently in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Attack,
    Hold,
    Decay,
    /// ADSR only: holds `sustain` until the gate drops.
    Sustain,
    Release,
    Done,
}

/// A per-voice amplitude envelope. Construct at note-on, then
/// [`tick`](Envelope::tick) once per sample. `Copy`, stack-resident.
/// Stage durations are sample counts; `0` is an instant transition.
#[derive(Debug, Clone, Copy)]
pub struct Envelope {
    shape: ModShape,
    attack: u32,
    hold: u32,
    decay: u32,
    /// Sustain level in `0.0..=1.0` (ADSR only).
    sustain: f32,
    release: u32,

    stage: Stage,
    /// Samples elapsed in the current stage.
    t: u32,
    /// Gain from the previous tick; the start level for an early release.
    level: f32,
    /// Level captured when Release was entered, so release lerps from there.
    release_from: f32,
}

impl Envelope {
    /// Builds an envelope from ms times and a sustain level. `sustain` is
    /// clamped (ADSR only); times are clamped non-negative, rounded to samples.
    pub fn new(
        shape: ModShape,
        attack_ms: f32,
        hold_ms: f32,
        decay_ms: f32,
        sustain: f32,
        release_ms: f32,
    ) -> Self {
        Self {
            shape,
            attack: ms_to_samples(attack_ms),
            hold: ms_to_samples(hold_ms),
            decay: ms_to_samples(decay_ms),
            sustain: sustain.clamp(0.0, 1.0),
            release: ms_to_samples(release_ms),
            stage: Stage::Attack,
            t: 0,
            level: 0.0,
            release_from: 0.0,
        }
    }

    /// [`Self::new`] from `env`'s times and sustain.
    fn from_spec(shape: ModShape, env: EnvSpec) -> Self {
        Self::new(
            shape,
            env.attack_ms,
            env.hold_ms,
            env.decay_ms,
            env.sustain,
            env.release_ms,
        )
    }

    /// A ramp-and-hold contour: rises linearly `0 -> 1` over `attack_ms`, then
    /// holds at `1.0` indefinitely. An ADSR with no decay and full sustain, so
    /// it never self-terminates; callers tick it with `gate = true` so it never
    /// enters release. The pitch-slide shape: bend over a window, then hold.
    pub fn ramp_hold(attack_ms: f32) -> Self {
        Self::new(ModShape::Adsr, attack_ms, 0.0, 0.0, 1.0, 0.0)
    }

    /// A finished envelope for an inactive voice slot. `const` for
    /// compile-time array init; overwritten by [`new`](Envelope::new) on claim.
    pub const fn silent() -> Self {
        Self {
            shape: ModShape::Ahd,
            attack: 0,
            hold: 0,
            decay: 0,
            sustain: 0.0,
            release: 0,
            stage: Stage::Done,
            t: 0,
            level: 0.0,
            release_from: 0.0,
        }
    }

    /// The gain from the most recent [`tick`](Envelope::tick) (`0.0` before the
    /// first). Used by the mixer to steal the quietest voice.
    pub fn current_gain(&self) -> f32 {
        self.level
    }

    /// True once the envelope has run out; its voice can be reclaimed.
    pub fn is_done(&self) -> bool {
        self.stage == Stage::Done
    }

    /// Advances one sample and returns the gain `0.0..=1.0`. A `gate` drop
    /// (note-off) moves into Release from wherever it is; AHD/DRUM self-
    /// terminate regardless, ADSR waits in Sustain until the gate drops.
    pub fn tick(&mut self, gate: bool) -> f32 {
        self.follow_gate(gate);
        let gain = self.gain();
        self.level = gain;
        self.advance();
        gain
    }

    /// Advances `n` samples as `n` [`tick`](Self::tick)s with `gate` would,
    /// a stage at a time, and returns the gain the next tick would give,
    /// which becomes [`current_gain`](Self::current_gain).
    fn skip(&mut self, gate: bool, mut n: u32) -> f32 {
        self.follow_gate(gate);
        while n > 0 {
            let len = match self.stage {
                Stage::Attack => self.attack,
                Stage::Hold if self.hold != ENDLESS => self.hold,
                Stage::Decay => self.decay,
                Stage::Release => self.release,
                Stage::Hold | Stage::Sustain | Stage::Done => {
                    self.t = self.t.saturating_add(n);
                    break;
                }
            };
            // Ticks until `advance` moves on: a zero-length stage still
            // plays one sample.
            let left = len.saturating_sub(self.t).max(1);
            if n < left {
                self.t += n;
                break;
            }
            n -= left;
            self.t += left - 1;
            self.advance();
        }
        self.level = self.gain();
        self.level
    }

    /// A gate drop before Release cuts to release from the last level.
    fn follow_gate(&mut self, gate: bool) {
        if !gate && !matches!(self.stage, Stage::Release | Stage::Done) {
            self.enter_release();
        }
    }

    /// The gain at the current sample, without advancing.
    fn gain(&self) -> f32 {
        match self.stage {
            Stage::Attack => ramp_up(self.t, self.attack),
            Stage::Hold => 1.0,
            Stage::Decay => {
                // ADSR rests at `sustain`; AHD/DRUM decay to zero (a non-zero
                // floor here would hard-cut to silence and click). DRUM squares
                // the fall for a punchier tail.
                let floor = if self.shape == ModShape::Adsr {
                    self.sustain
                } else {
                    0.0
                };
                let lin = ramp_down(self.t, self.decay);
                let shaped = if self.shape == ModShape::Drum {
                    lin * lin
                } else {
                    lin
                };
                floor + (1.0 - floor) * shaped
            }
            Stage::Sustain => self.sustain,
            Stage::Release => {
                let lin = ramp_down(self.t, self.release);
                self.release_from * lin
            }
            Stage::Done => 0.0,
        }
    }

    /// Moves to the next stage when the current one's duration elapses.
    /// Called after the gain for the current `t` has been emitted.
    fn advance(&mut self) {
        // Saturates: an infinite hold or a long sustain never overflows.
        self.t = self.t.saturating_add(1);
        match self.stage {
            Stage::Attack => {
                if self.t >= self.attack {
                    self.goto(Stage::Hold);
                    // Zero-length hold falls straight through to decay.
                    if self.hold == 0 {
                        self.goto(Stage::Decay);
                    }
                }
            }
            Stage::Hold => {
                if self.hold != ENDLESS && self.t >= self.hold {
                    self.goto(Stage::Decay);
                }
            }
            Stage::Decay => {
                if self.t >= self.decay {
                    // ADSR rests at the sustain level until note-off;
                    // AHD/DRUM have decayed to zero and are finished.
                    if self.shape == ModShape::Adsr {
                        self.goto(Stage::Sustain);
                    } else {
                        self.goto(Stage::Done);
                    }
                }
            }
            // Sustain is left only by a gate drop (handled in `tick`).
            Stage::Sustain => {}
            Stage::Release => {
                if self.t >= self.release {
                    self.goto(Stage::Done);
                }
            }
            Stage::Done => {}
        }
    }

    fn goto(&mut self, stage: Stage) {
        self.stage = stage;
        self.t = 0;
    }

    /// Enters Release, capturing the current level so the fade starts from
    /// wherever the voice is (full sustain or a partial attack).
    fn enter_release(&mut self) {
        self.release_from = self.level;
        self.goto(Stage::Release);
    }
}

/// Converts milliseconds to a whole sample count at the engine rate.
/// The name of the Lua constant for an endless hold, `synth.FOREVER`, and
/// its value in ms: `math.huge`.
pub const FOREVER: (&str, f32) = ("FOREVER", f32::INFINITY);

/// A stage length that never runs out: what a hold of [`FOREVER`] (or a
/// day or more) becomes.
const ENDLESS: u32 = u32::MAX;

/// Negative inputs clamp to `0` (instant).
fn ms_to_samples(ms: f32) -> u32 {
    if ms <= 0.0 {
        0
    } else {
        (ms / 1000.0 * SAMPLE_RATE as f32).round() as u32
    }
}

/// Linear `0 -> 1` ramp over `len` samples. `len == 0` is instant (returns
/// `1.0`); the final sample of the ramp also returns `1.0`.
fn ramp_up(t: u32, len: u32) -> f32 {
    if len == 0 {
        1.0
    } else {
        (t as f32 / len as f32).min(1.0)
    }
}

/// Linear `1 -> 0` ramp over `len` samples. `len == 0` is instant (returns
/// `0.0`).
fn ramp_down(t: u32, len: u32) -> f32 {
    if len == 0 {
        0.0
    } else {
        (1.0 - t as f32 / len as f32).clamp(0.0, 1.0)
    }
}

/// Envelope times in ms and a sustain level, as authored.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvSpec {
    pub attack_ms: f32,
    pub hold_ms: f32,
    pub decay_ms: f32,
    pub sustain: f32,
    pub release_ms: f32,
}

impl EnvSpec {
    /// Default AHD shape: attack 4ms, hold 0ms, decay 120ms (percussive blip),
    /// sustain 1.0, release 30ms.
    pub fn default_ahd() -> Self {
        Self {
            attack_ms: 4.0,
            hold_ms: 0.0,
            decay_ms: 120.0,
            sustain: 1.0,
            release_ms: 30.0,
        }
    }

    /// The envelope whose times `get` reads by their Lua key (`attack`,
    /// `hold`, `decay`, `sustain`, `release`), each it leaves unset as
    /// [`Self::default_ahd`] has it. The one place a short form's envelope, a
    /// `mods` entry and a migrated patch take their defaults.
    pub fn read<E>(mut get: impl FnMut(&'static str) -> Result<Option<f32>, E>) -> Result<Self, E> {
        let d = Self::default_ahd();
        Ok(Self {
            attack_ms: get("attack")?.unwrap_or(d.attack_ms),
            hold_ms: get("hold")?.unwrap_or(d.hold_ms),
            decay_ms: get("decay")?.unwrap_or(d.decay_ms),
            sustain: get("sustain")?.unwrap_or(d.sustain),
            release_ms: get("release")?.unwrap_or(d.release_ms),
        })
    }

    /// [`Self::read`] from times that are already at hand.
    pub fn with_defaults(mut get: impl FnMut(&'static str) -> Option<f32>) -> Self {
        match Self::read(|key| Ok::<_, std::convert::Infallible>(get(key))) {
            Ok(env) => env,
            Err(never) => match never {},
        }
    }

    /// Default for a model that shapes its own decay (an ADSR): full
    /// level at once, held while the note is, so the model's own decay is
    /// what you hear; a note-off fades it over a second, long enough not
    /// to cut a drum's tail and short enough to stop a string that rings
    /// on.
    pub fn self_shaped() -> Self {
        Self {
            attack_ms: 0.0,
            hold_ms: 0.0,
            decay_ms: 0.0,
            sustain: 1.0,
            release_ms: 1000.0,
        }
    }

    /// What a part with no full-amount level envelope plays (an ADSR):
    /// full level while the note is held, then a fade over
    /// [`UNSHAPED_RELEASE_MS`].
    fn unshaped() -> Self {
        Self {
            release_ms: UNSHAPED_RELEASE_MS,
            ..Self::self_shaped()
        }
    }
}

/// Modulator slots a part has.
pub const MOD_SLOTS: usize = 4;

/// The part parameter a modulator moves. Integer reprs mirror the Lua
/// constants. A new destination joins here, with a Lua constant, an amount
/// range, and a reader of [`ModValues::offset`] where the part renders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModDest {
    /// The part's level: scaled by `1 - amount + amount * contour`, amount
    /// `0..=1`. Several level modulators multiply.
    Level,
    /// The part's pitch, by `amount * contour` semitones.
    Pitch,
    /// A model control, offset by `amount * contour` (amount `-1..=1`) and
    /// clamped to `0..=1`.
    Harmonics,
    /// As [`ModDest::Harmonics`].
    Timbre,
    /// As [`ModDest::Harmonics`].
    Morph,
    /// A tone control: the filter's cutoff, as [`ModDest::Harmonics`].
    Cutoff,
    /// The filter's resonance, as [`ModDest::Harmonics`].
    Resonance,
    /// The crossfade to the model's aux output, as [`ModDest::Harmonics`].
    Aux,
    /// The part's degrade, as [`ModDest::Harmonics`].
    Degrade,
    /// A sample part's start, as a fraction of its sample: offset by
    /// `amount * contour` (amount `-1..=1`), the sum clamped to `0..=1`.
    Start,
    /// A sample part's loop start, as [`ModDest::Start`].
    LoopStart,
    /// A sample part's length, as [`ModDest::Start`].
    Length,
    /// The part's pan (ADR 0032): offset by `amount * contour` (amount
    /// `-1..=1`) from where the instrument, the part and the voice place
    /// it, the sum clamped to `-1..=1`. Several pan modulators add.
    Pan,
}

impl ModDest {
    /// Whether a modulator aimed here moves anything on a sample part
    /// (`sample_part`) or a model part: a sample part has no model
    /// controls and no aux output, a model part no sample controls.
    #[cfg(desktop)]
    pub(crate) fn moves(self, sample_part: bool) -> bool {
        use ModDest::*;
        if sample_part {
            !matches!(self, Harmonics | Timbre | Morph | Aux)
        } else {
            !matches!(self, Start | LoopStart | Length)
        }
    }

    /// Every destination: (Lua name, Lua value, variant).
    pub const LUA_CONSTS: &'static [(&'static str, i32, ModDest)] = &[
        ("LEVEL", 0, ModDest::Level),
        ("PITCH", 1, ModDest::Pitch),
        ("HARMONICS", 2, ModDest::Harmonics),
        ("TIMBRE", 3, ModDest::Timbre),
        ("MORPH", 4, ModDest::Morph),
        ("CUTOFF", 5, ModDest::Cutoff),
        ("RESONANCE", 6, ModDest::Resonance),
        ("AUX", 7, ModDest::Aux),
        ("DEGRADE", 8, ModDest::Degrade),
        ("START", 9, ModDest::Start),
        ("LOOP_START", 10, ModDest::LoopStart),
        ("LENGTH", 11, ModDest::Length),
        ("PAN", 12, ModDest::Pan),
    ];

    /// How many destinations there are.
    const COUNT: usize = Self::LUA_CONSTS.len();

    /// The variant for a Lua constant's value, or `None` when no
    /// destination has it.
    pub fn from_lua_value(v: i32) -> Option<Self> {
        by_lua_value(Self::LUA_CONSTS, v)
    }

    fn index(self) -> usize {
        self as usize
    }

    /// The range an amount aimed here is clamped to.
    pub(crate) fn amount_range(self) -> (f32, f32) {
        match self {
            ModDest::Level => (0.0, 1.0),
            ModDest::Pitch => (-120.0, 120.0),
            ModDest::Harmonics
            | ModDest::Timbre
            | ModDest::Morph
            | ModDest::Cutoff
            | ModDest::Resonance
            | ModDest::Aux
            | ModDest::Degrade
            | ModDest::Start
            | ModDest::LoopStart
            | ModDest::Length
            | ModDest::Pan => (-1.0, 1.0),
        }
    }
}

/// What a modulator slot plays: its contour and how it is timed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ModKind {
    /// An AHD, ADSR or DRUM envelope, timed in ms.
    Envelope { shape: ModShape, env: EnvSpec },
    /// An LFO repeating `shape` at `rate`.
    Lfo { shape: LfoShape, rate: LfoRate },
}

/// The contour an LFO repeats. Integer reprs mirror the Lua constants.
/// Every shape starts its cycle at the note-on and swings `-1..=1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LfoShape {
    /// Rises from 0 to 1, falls to -1, rises back to 0.
    Triangle,
    /// A sine starting at 0, rising.
    Sine,
    /// Rises from -1 to 1, then jumps back.
    RampUp,
    /// Falls from 1 to -1, then jumps back.
    RampDown,
    /// 1 for the first half of the cycle, -1 for the second.
    Square,
}

impl LfoShape {
    /// Every shape: (Lua name, Lua value, variant).
    pub const LUA_CONSTS: &'static [(&'static str, i32, LfoShape)] = &[
        ("LFO_TRIANGLE", 0, LfoShape::Triangle),
        ("LFO_SINE", 1, LfoShape::Sine),
        ("LFO_RAMP_UP", 2, LfoShape::RampUp),
        ("LFO_RAMP_DOWN", 3, LfoShape::RampDown),
        ("LFO_SQUARE", 4, LfoShape::Square),
    ];

    /// The variant for a Lua constant's value, or `None` when no shape
    /// has it.
    pub fn from_lua_value(v: i32) -> Option<Self> {
        by_lua_value(Self::LUA_CONSTS, v)
    }

    /// The contour at `phase` (`0..1` through the cycle).
    pub(crate) fn at(self, phase: f32) -> f32 {
        match self {
            LfoShape::Triangle => {
                if phase < 0.25 {
                    4.0 * phase
                } else if phase < 0.75 {
                    2.0 - 4.0 * phase
                } else {
                    4.0 * phase - 4.0
                }
            }
            LfoShape::Sine => (std::f32::consts::TAU * phase).sin(),
            LfoShape::RampUp => 2.0 * phase - 1.0,
            LfoShape::RampDown => 1.0 - 2.0 * phase,
            LfoShape::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
        }
    }
}

/// How fast an LFO cycles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LfoRate {
    /// Cycles a second.
    Hz(f32),
    /// Beats a cycle lasts, synced to the tempo the note plays at: its
    /// song's, or [`DEFAULT_TEMPO_BPM`] for a sound effect.
    Beats(f32),
}

/// The tempo a synced LFO keeps when its note has no song clock (a
/// sound effect).
pub const DEFAULT_TEMPO_BPM: f32 = 120.0;

/// The rate an LFO takes when its slot sets none, in Hz.
pub const DEFAULT_LFO_HZ: f32 = 1.0;

/// The beat divisions a synced LFO's cycle can last, named as note values
/// in 4/4 (`SYNC_1_4` is a quarter note: one beat; a `T` is a triplet):
/// (Lua name, Lua value, beats).
pub const LFO_SYNC_CONSTS: &[(&str, i32, f32)] = &[
    ("SYNC_4_1", 0, 16.0),
    ("SYNC_2_1", 1, 8.0),
    ("SYNC_1_1", 2, 4.0),
    ("SYNC_1_2", 3, 2.0),
    ("SYNC_1_4", 4, 1.0),
    ("SYNC_1_8", 5, 0.5),
    ("SYNC_1_16", 6, 0.25),
    ("SYNC_1_32", 7, 0.125),
    ("SYNC_1_4T", 8, 2.0 / 3.0),
    ("SYNC_1_8T", 9, 1.0 / 3.0),
    ("SYNC_1_16T", 10, 1.0 / 6.0),
];

/// The beats a `synth.SYNC_*` value's cycle lasts, or `None` when no
/// constant has it.
pub fn lfo_sync_beats(v: i32) -> Option<f32> {
    by_lua_value(LFO_SYNC_CONSTS, v)
}

/// What a `(Lua name, Lua value, what)` table holds for the Lua value `v`,
/// or `None` when no entry has it.
fn by_lua_value<T: Copy>(consts: &[(&str, i32, T)], v: i32) -> Option<T> {
    consts.iter().find(|(_, n, _)| *n == v).map(|(_, _, t)| *t)
}

/// Fastest LFO rate, in Hz.
const MAX_LFO_HZ: f32 = 1000.0;

/// A running LFO: its shape and where it is in its cycle.
#[derive(Debug, Clone, Copy)]
struct Lfo {
    shape: LfoShape,
    /// Through the cycle, `0..1`. `f64`, so a synced LFO stays on the
    /// beat over a long note.
    phase: f64,
    /// How far each sample moves `phase`.
    step: f64,
}

impl Lfo {
    /// Starts an LFO at the top of its cycle; a synced one cycles at
    /// `tempo_bpm`. A rate that isn't a number stands still.
    fn new(shape: LfoShape, rate: LfoRate, tempo_bpm: f32) -> Self {
        let hz = match rate {
            LfoRate::Hz(hz) => f64::from(hz),
            LfoRate::Beats(beats) => f64::from(tempo_bpm) / 60.0 / f64::from(beats),
        };
        let hz = if hz.is_nan() {
            0.0
        } else {
            hz.clamp(0.0, f64::from(MAX_LFO_HZ))
        };
        Self {
            shape,
            phase: 0.0,
            step: hz / f64::from(SAMPLE_RATE),
        }
    }

    /// The contour at the current sample, `-1..=1`.
    fn value(&self) -> f32 {
        self.shape.at(self.phase as f32)
    }

    /// Advances `n` samples.
    fn skip(&mut self, n: u32) {
        self.phase += self.step * f64::from(n);
        self.phase -= self.phase.floor();
    }
}

/// What a running modulator slot plays.
#[derive(Debug, Clone, Copy)]
enum Contour {
    Envelope(Envelope),
    Lfo(Lfo),
}

/// One resolved modulator slot: a contour aimed at a destination.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModSpec {
    pub kind: ModKind,
    pub dest: ModDest,
    /// How far the contour moves the destination.
    pub amount: f32,
    /// On a level envelope: how long after the part starts its model's gate
    /// closes, in ms, if note-off doesn't close it first. `None` leaves it
    /// to the note.
    pub model_gate_ms: Option<f32>,
}

/// How long a self-shaped part with no envelope of its own (a drum, a
/// string, a DX7 voice, a gated part) holds its model's gate before
/// releasing it: an instrument plays as a sound effect that ends without
/// a `synth.stop`. To hold longer, give the part an ADSR.
const SELF_SHAPED_GATE_MS: f32 = 1000.0;

impl ModSpec {
    /// An envelope aimed at `dest`, moving it by up to `amount`, clamped
    /// to the destination's range (a NaN reads as `0`).
    pub fn envelope(shape: ModShape, env: EnvSpec, dest: ModDest, amount: f32) -> Self {
        let (lo, hi) = dest.amount_range();
        let amount = if amount.is_nan() { 0.0 } else { amount };
        Self {
            kind: ModKind::Envelope { shape, env },
            dest,
            amount: amount.clamp(lo, hi),
            model_gate_ms: None,
        }
    }

    /// The level envelope a part takes when something else shapes its
    /// level and it sets none: [`EnvSpec::self_shaped`] at full amount, its
    /// model's gate closing after [`SELF_SHAPED_GATE_MS`], so that a
    /// sustaining model releases and the part ends once silent.
    pub(crate) fn self_shaped() -> Self {
        Self {
            model_gate_ms: Some(SELF_SHAPED_GATE_MS),
            ..Self::envelope(ModShape::Adsr, EnvSpec::self_shaped(), ModDest::Level, 1.0)
        }
    }

    /// The level envelope a part with none plays as if it had: open while
    /// the note is held, then the fade of [`UNSHAPED_RELEASE_MS`].
    #[cfg(desktop)]
    pub(crate) fn unshaped() -> Self {
        Self::envelope(ModShape::Adsr, EnvSpec::unshaped(), ModDest::Level, 1.0)
    }

    /// Whether it is a **level envelope**: an envelope, not an LFO, aimed
    /// at the level, at any amount.
    #[cfg(desktop)]
    pub(crate) fn is_level_envelope(&self) -> bool {
        self.dest == ModDest::Level && matches!(self.kind, ModKind::Envelope { .. })
    }

    /// Whether it is a **pitch envelope**: an envelope, not an LFO, aimed
    /// at the pitch, at any amount.
    #[cfg(desktop)]
    pub(crate) fn is_pitch_envelope(&self) -> bool {
        self.dest == ModDest::Pitch && matches!(self.kind, ModKind::Envelope { .. })
    }

    /// An LFO aimed at `dest`, swinging it by up to `amount` either way,
    /// clamped to the destination's range (a NaN reads as `0`). Aimed at
    /// the level, it dips the level from full by up to `amount`.
    pub fn lfo(shape: LfoShape, rate: LfoRate, dest: ModDest, amount: f32) -> Self {
        Self {
            kind: ModKind::Lfo { shape, rate },
            ..Self::envelope(ModShape::Ahd, EnvSpec::default_ahd(), dest, amount)
        }
    }
}

/// A part's modulator slots, filled in order. `Copy`, so it rides a
/// note-on.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ModSlots([Option<ModSpec>; MOD_SLOTS]);

impl ModSlots {
    /// The slots a part's **short form** fills: its envelope, `level`,
    /// then, if the slide moves (`slide_ms > 0`, `slide_semitones != 0`), an
    /// AHD ramp of `slide_ms` with an infinite hold aimed at the pitch,
    /// which holds through note-off.
    pub fn short_form(level: ModSpec, slide_semitones: f32, slide_ms: f32) -> Self {
        let mut slots = Self::default();
        slots.push(level);
        if slide_ms > 0.0 && slide_semitones != 0.0 {
            slots.push(ModSpec::envelope(
                ModShape::Ahd,
                EnvSpec {
                    attack_ms: slide_ms,
                    hold_ms: f32::INFINITY,
                    decay_ms: 0.0,
                    sustain: 0.0,
                    release_ms: 0.0,
                },
                ModDest::Pitch,
                slide_semitones,
            ));
        }
        slots
    }

    /// Whether a filled slot aims at `dest` with an amount that moves it.
    pub fn moves(&self, dest: ModDest) -> bool {
        self.0
            .iter()
            .flatten()
            .any(|m| m.dest == dest && m.amount != 0.0)
    }

    /// When the part's model's gate closes by itself
    /// ([`ModSpec::model_gate_ms`]): the earliest time a slot sets.
    pub(crate) fn model_gate_ms(&self) -> Option<f32> {
        let set = self.0.iter().flatten().filter_map(|m| m.model_gate_ms);
        set.reduce(f32::min)
    }

    /// The filled slots, in order.
    #[cfg(any(desktop, test))]
    pub fn iter(&self) -> impl Iterator<Item = &ModSpec> {
        self.0.iter().flatten()
    }

    /// Fills the next free slot; `false` (and no change) when all
    /// [`MOD_SLOTS`] are taken.
    pub fn push(&mut self, m: ModSpec) -> bool {
        match self.0.iter_mut().find(|s| s.is_none()) {
            Some(slot) => {
                *slot = Some(m);
                true
            }
            None => false,
        }
    }

    /// How many slots are filled.
    #[cfg(any(desktop, test))]
    pub fn count(&self) -> usize {
        self.iter().count()
    }

    /// The modulator in filled slot `i`, to change in place.
    #[cfg(any(desktop, test))]
    pub fn get_mut(&mut self, i: usize) -> Option<&mut ModSpec> {
        self.0.iter_mut().flatten().nth(i)
    }

    /// Empties filled slot `i`; the slots after it move up.
    #[cfg(any(desktop, test))]
    pub fn remove(&mut self, i: usize) {
        let mut kept: Vec<ModSpec> = self.iter().copied().collect();
        if i < kept.len() {
            kept.remove(i);
            *self = Self::default();
            for m in kept {
                self.push(m);
            }
        }
    }
}

/// One running modulator slot.
#[derive(Debug, Clone, Copy)]
struct Modulator {
    contour: Contour,
    /// Whether a gate drop releases it (see the module doc).
    follows_gate: bool,
    dest: ModDest,
    amount: f32,
}

impl Modulator {
    /// Whether this slot running out silences the part for good.
    fn ends_part(&self) -> bool {
        matches!(self.contour, Contour::Envelope(_))
            && self.dest == ModDest::Level
            && self.amount >= 1.0
    }

    /// Whether its contour has run out (an LFO never does).
    fn is_done(&self) -> bool {
        match &self.contour {
            Contour::Envelope(env) => env.is_done(),
            Contour::Lfo(_) => false,
        }
    }

    /// Advances `n` samples with the note's `gate`, and returns the
    /// contour at the sample it reaches: an envelope's `0..=1` or an LFO's
    /// `-1..=1`, but `0..=1` for an LFO aimed at the level, so it dips
    /// from full.
    fn skip(&mut self, gate: bool, n: u32) -> f32 {
        match &mut self.contour {
            Contour::Envelope(env) => env.skip(gate || !self.follows_gate, n),
            Contour::Lfo(lfo) => {
                lfo.skip(n);
                let c = lfo.value();
                if self.dest == ModDest::Level {
                    0.5 + 0.5 * c
                } else {
                    c
                }
            }
        }
    }
}

/// Samples a block of the modulators lasts: their contours advance once a
/// block, and what they give ramps across it. Plaits' block, so the
/// controls it reads at a block's start move as often as they can.
pub const MOD_BLOCK: u32 = crate::plaits::BLOCK_SIZE as u32;

/// The level and the summed offsets at one sample, indexed by
/// [`ModDest::index`]; the level stands where [`ModDest::Level`]'s offset
/// would.
type Contours = [f32; ModDest::COUNT];

/// What a part's modulators say for one sample.
#[derive(Debug, Clone, Copy)]
pub struct ModValues {
    /// The part's level, `0..=1`.
    pub level: f32,
    /// The block's values at its start, and how far each moves a sample.
    from: Contours,
    step: Contours,
    /// Samples into the block.
    at: f32,
}

impl ModValues {
    /// The summed offset for `dest` (semitones for pitch); `0` for
    /// [`ModDest::Level`], which [`level`](Self::level) carries.
    pub fn offset(&self, dest: ModDest) -> f32 {
        if dest == ModDest::Level {
            0.0
        } else {
            let i = dest.index();
            self.from[i] + self.step[i] * self.at
        }
    }
}

/// How long a part with no full-amount level envelope takes to fade out
/// after note-off.
const UNSHAPED_RELEASE_MS: f32 = 5.0;

/// A part's running modulators. A part's lifetime follows its level: it
/// ends once a level envelope at full amount has run out (its level is
/// then zero for good). A part with no such envelope plays until note-off,
/// then fades out over [`UNSHAPED_RELEASE_MS`].
///
/// They run a block of [`MOD_BLOCK`] samples at a time: at a block's start
/// the contours jump to its end, and each sample of the block ramps from
/// the values at its start to those at its end.
#[derive(Debug, Clone, Copy)]
pub struct Modulators {
    /// The contours, at the end of the current block.
    run: Running,
    /// The contours as the current block began, so a gate change partway
    /// through it can play up to that sample and start a new block there.
    began: Running,
    /// The gate the current block plays with.
    gate: bool,
    /// Samples of the current block played.
    played: u32,
    /// The values at the current block's start and end.
    from: Contours,
    to: Contours,
    /// How far each value moves a sample across the block.
    step: Contours,
    /// The level from the most recent tick.
    level: f32,
    /// Whether the part was silent for good as the current block began.
    done: bool,
}

/// A part's running contours.
#[derive(Debug, Clone, Copy)]
struct Running {
    slots: [Option<Modulator>; MOD_SLOTS],
    /// The note-off fade of a part no level envelope ends.
    fade: Option<Envelope>,
}

impl Running {
    /// Advances every contour `n` samples with the note's `gate`, and
    /// returns the values at the sample it reaches.
    fn skip(&mut self, gate: bool, n: u32) -> Contours {
        let mut v = [0.0; ModDest::COUNT];
        v[ModDest::Level.index()] = 1.0;
        for m in self.slots.iter_mut().flatten() {
            let c = m.skip(gate, n);
            if m.dest == ModDest::Level {
                v[ModDest::Level.index()] *= 1.0 - m.amount + m.amount * c;
            } else {
                v[m.dest.index()] += m.amount * c;
            }
        }
        if let Some(fade) = &mut self.fade {
            v[ModDest::Level.index()] *= fade.skip(gate, n);
        }
        v
    }

    /// True once the part is silent for good.
    fn is_done(&self) -> bool {
        match &self.fade {
            Some(fade) => fade.is_done(),
            None => self
                .slots
                .iter()
                .flatten()
                .any(|m| m.ends_part() && m.is_done()),
        }
    }
}

impl Modulators {
    /// Finished modulators for an inactive voice slot.
    pub const fn silent() -> Self {
        let run = Running {
            slots: [None; MOD_SLOTS],
            fade: Some(Envelope::silent()),
        };
        Self {
            run,
            began: run,
            gate: false,
            played: MOD_BLOCK,
            from: [0.0; ModDest::COUNT],
            to: [0.0; ModDest::COUNT],
            step: [0.0; ModDest::COUNT],
            level: 0.0,
            done: true,
        }
    }

    /// Starts every slot from the top, as a note-on does; synced LFOs
    /// cycle at `tempo_bpm`.
    pub fn new(slots: &ModSlots, tempo_bpm: f32) -> Self {
        let mut running = [None; MOD_SLOTS];
        for (r, m) in running.iter_mut().zip(slots.0.iter()) {
            *r = m.map(|m| match m.kind {
                ModKind::Envelope { shape, env } => Modulator {
                    contour: Contour::Envelope(Envelope::from_spec(shape, env)),
                    follows_gate: shape == ModShape::Adsr || m.dest == ModDest::Level,
                    dest: m.dest,
                    amount: m.amount,
                },
                ModKind::Lfo { shape, rate } => Modulator {
                    contour: Contour::Lfo(Lfo::new(shape, rate, tempo_bpm)),
                    follows_gate: false,
                    dest: m.dest,
                    amount: m.amount,
                },
            });
        }
        let ends_itself = running.iter().flatten().any(Modulator::ends_part);
        let mut run = Running {
            slots: running,
            fade: (!ends_itself).then(|| Envelope::from_spec(ModShape::Adsr, EnvSpec::unshaped())),
        };
        // The values at the note-on: the first block ramps from them.
        let to = run.skip(true, 0);
        Self {
            run,
            began: run,
            gate: true,
            played: MOD_BLOCK,
            from: to,
            to,
            step: [0.0; ModDest::COUNT],
            level: 0.0,
            done: false,
        }
    }

    /// Advances one sample; `gate` is whether the note is held.
    #[inline]
    pub fn tick(&mut self, gate: bool) -> ModValues {
        if self.played == MOD_BLOCK || gate != self.gate {
            self.start_block(gate);
        }
        let at = self.played as f32;
        self.played += 1;
        let l = ModDest::Level.index();
        self.level = self.from[l] + self.step[l] * at;
        ModValues {
            level: self.level,
            from: self.from,
            step: self.step,
            at,
        }
    }

    /// Starts a block at this sample with `gate`. After a whole block the
    /// contours are already here; a gate change partway through one plays
    /// the contours from the block's start up to this sample first.
    fn start_block(&mut self, gate: bool) {
        if self.played < MOD_BLOCK {
            self.run = self.began;
            self.to = self.run.skip(self.gate, self.played);
        }
        self.from = self.to;
        self.done = self.run.is_done();
        self.began = self.run;
        self.to = self.run.skip(gate, MOD_BLOCK);
        let per_sample = 1.0 / MOD_BLOCK as f32;
        for ((step, to), from) in self.step.iter_mut().zip(&self.to).zip(&self.from) {
            *step = (to - from) * per_sample;
        }
        self.gate = gate;
        self.played = 0;
    }

    /// The level from the most recent tick (`0` before the first); the
    /// mixer steals the quietest voice.
    pub fn level(&self) -> f32 {
        self.level
    }

    /// True once the part is silent for good: checked as each block
    /// starts.
    pub fn is_done(&self) -> bool {
        self.done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Samples in `ms` milliseconds.
    fn ms(ms: u32) -> u32 {
        ms * SAMPLE_RATE / 1000
    }

    fn run(env: &mut Envelope, gate: bool, n: u32) -> f32 {
        let mut g = 0.0;
        for _ in 0..n {
            g = env.tick(gate);
        }
        g
    }

    #[test]
    fn an_infinite_hold_never_ends_even_once_its_sample_count_saturates() {
        let mut env = Envelope::new(ModShape::Ahd, 0.0, f32::INFINITY, 10.0, 0.0, 0.0);
        assert_eq!(run(&mut env, true, ms(100)), 1.0);
        // Past where a sample count saturates (a day at 48 kHz).
        env.t = u32::MAX - 1;
        assert_eq!(run(&mut env, true, ms(100)), 1.0);
        assert!(!env.is_done());
    }

    #[test]
    fn shape_from_i32_maps_and_defaults() {
        assert_eq!(ModShape::from_i32(0), ModShape::Ahd);
        assert_eq!(ModShape::from_i32(1), ModShape::Adsr);
        assert_eq!(ModShape::from_i32(2), ModShape::Drum);
        assert_eq!(ModShape::from_i32(99), ModShape::Ahd);
    }

    #[test]
    fn ahd_rises_holds_then_decays_to_zero_ignoring_gate() {
        // 10ms attack, 10ms hold, 10ms decay.
        let mut env = Envelope::new(ModShape::Ahd, 10.0, 10.0, 10.0, 0.0, 0.0);
        // Attack: first sample near 0, climbing.
        let first = env.tick(true);
        assert!(first < 0.1);
        // Reach the hold plateau (gate held, but AHD ignores it anyway).
        let peak = run(&mut env, true, ms(10));
        assert!((peak - 1.0).abs() < 0.02);
        // Through hold + decay it returns to zero and reports done.
        run(&mut env, true, ms(20) + 2);
        assert!(env.is_done());
        assert_eq!(env.tick(true), 0.0);
    }

    #[test]
    fn ahd_decays_to_zero_even_with_a_nonzero_sustain_field() {
        // Regression: AHD/DRUM ignore `sustain`, so a Instrument carrying the
        // ADSR default (1.0) must not pin them at full amplitude and then
        // hard-cut to silence (an audible click). Decay must reach ~0.
        let mut env = Envelope::new(ModShape::Ahd, 1.0, 0.0, 20.0, 1.0, 0.0);
        run(&mut env, true, ms(1)); // through the 1ms attack
        let near_start = env.tick(true);
        let near_end = run(&mut env, true, ms(23)); // past the 20ms decay
        assert!(near_end < near_start, "decay must descend, not hold flat");
        assert!(near_end < 0.05, "decay must reach ~0, was {near_end}");
        assert!(env.is_done());
    }

    #[test]
    fn ahd_self_terminates_even_while_gated() {
        let mut env = Envelope::new(ModShape::Ahd, 1.0, 1.0, 1.0, 0.0, 0.0);
        // Hold the gate the whole time; AHD must still finish on its own.
        run(&mut env, true, ms(1000));
        assert!(env.is_done());
    }

    #[test]
    fn adsr_holds_sustain_while_gated_then_releases() {
        // 5ms A, (no hold), 5ms D to 0.5 sustain, 5ms R.
        let mut env = Envelope::new(ModShape::Adsr, 5.0, 0.0, 5.0, 0.5, 5.0);
        // After attack+decay, gated -> parks at sustain indefinitely.
        let s = run(&mut env, true, ms(10) + 10);
        assert!((s - 0.5).abs() < 0.02);
        // Still gated far later -> still sustaining, not done.
        let s2 = run(&mut env, true, ms(1000));
        assert!((s2 - 0.5).abs() < 0.02);
        assert!(!env.is_done());
        // Drop the gate -> release from sustain to zero.
        run(&mut env, false, ms(5) + 2);
        assert!(env.is_done());
    }

    #[test]
    fn early_gate_drop_releases_from_current_level_no_click() {
        // Long attack; drop the gate partway up so we release from a
        // partial level, not from 1.0.
        let mut env = Envelope::new(ModShape::Adsr, 100.0, 0.0, 10.0, 0.8, 10.0);
        let mid = run(&mut env, true, ms(50)); // ~50ms into a 100ms attack
        assert!(mid > 0.3 && mid < 0.7, "mid level was {mid}");
        // One ungated tick enters release; the gain should not jump up.
        let after = env.tick(false);
        assert!(after <= mid + 0.01, "release jumped: {mid} -> {after}");
        // And it winds down to done.
        run(&mut env, false, ms(10) + 2);
        assert!(env.is_done());
    }

    #[test]
    fn drum_decays_faster_at_the_start_than_linear() {
        // DRUM uses a squared decay: at the midpoint of decay it should be
        // below the 0.5 a linear decay would give (faster initial fall).
        let mut env = Envelope::new(ModShape::Drum, 0.0, 0.0, 100.0, 0.0, 0.0);
        let half = run(&mut env, true, ms(50)); // ~50ms into 100ms decay
        assert!(half < 0.45, "drum midpoint {half} not below linear 0.5");
        assert!(half > 0.0);
        run(&mut env, true, ms(52));
        assert!(env.is_done());
    }

    #[test]
    fn zero_length_stages_do_not_divide_by_zero() {
        // All-instant envelope: attack 0 -> immediate peak, decay 0 ->
        // immediate done. Must not panic or NaN.
        let mut env = Envelope::new(ModShape::Ahd, 0.0, 0.0, 0.0, 0.0, 0.0);
        let g = env.tick(true);
        assert!(g.is_finite());
        run(&mut env, true, 4);
        assert!(env.is_done());
    }

    #[test]
    fn ramp_hold_rises_then_holds_full_ignoring_gate() {
        // 10ms ramp, then hold at 1.0 forever.
        let mut env = Envelope::ramp_hold(10.0);
        let first = env.tick(true);
        assert!(first < 0.1, "starts near 0");
        let mid = run(&mut env, true, ms(5)); // ~halfway up the ramp
        assert!(mid > 0.4 && mid < 0.6, "ramps linearly: {mid}");
        // Held gated (as the mixer ticks it), it stays at full indefinitely.
        let held = run(&mut env, true, ms(1000));
        assert!((held - 1.0).abs() < 1e-3, "holds at full: {held}");
        assert!(!env.is_done());
    }

    #[test]
    fn each_lfo_shape_traces_its_contour_through_a_cycle() {
        // A 1 Hz LFO at the pitch, amount 1: its offset at each eighth of
        // the cycle, and again a cycle later. Read a block past each
        // eighth, since a jump (the square's, a ramp's wrap) ramps across
        // the block it lands in.
        let eighths = |shape| {
            let mut slots = ModSlots::default();
            slots.push(ModSpec::lfo(shape, LfoRate::Hz(1.0), ModDest::Pitch, 1.0));
            let mut mods = Modulators::new(&slots, DEFAULT_TEMPO_BPM);
            let mut out = Vec::new();
            for i in 0..SAMPLE_RATE * 2 {
                let v = mods.tick(true).offset(ModDest::Pitch);
                if i % (SAMPLE_RATE / 8) == MOD_BLOCK {
                    out.push(v);
                }
            }
            out
        };
        let s = std::f32::consts::FRAC_1_SQRT_2;
        for (shape, cycle) in [
            (
                LfoShape::Triangle,
                [0.0, 0.5, 1.0, 0.5, 0.0, -0.5, -1.0, -0.5],
            ),
            (LfoShape::Sine, [0.0, s, 1.0, s, 0.0, -s, -1.0, -s]),
            (
                LfoShape::RampUp,
                [-1.0, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75],
            ),
            (
                LfoShape::RampDown,
                [1.0, 0.75, 0.5, 0.25, 0.0, -0.25, -0.5, -0.75],
            ),
            (
                LfoShape::Square,
                [1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0],
            ),
        ] {
            let got = eighths(shape);
            for (i, (g, w)) in got.iter().zip(cycle.iter().cycle()).enumerate() {
                assert!(
                    (g - w).abs() < 0.01,
                    "{shape:?} at eighth {i}: {g}, want {w}"
                );
            }
        }
    }

    #[test]
    fn skipping_samples_lands_where_ticking_them_does() {
        let envs = [
            Envelope::new(ModShape::Ahd, 1.0, 0.5, 2.0, 0.0, 0.0),
            Envelope::new(ModShape::Adsr, 0.0, 0.0, 0.3, 0.6, 0.2),
            Envelope::new(ModShape::Drum, 0.1, 0.0, 1.0, 0.0, 0.0),
            Envelope::new(ModShape::Ahd, 0.2, f32::INFINITY, 1.0, 0.0, 0.0),
            Envelope::new(ModShape::Adsr, 0.0, 0.0, 0.0, 1.0, 0.0),
        ];
        for env in envs {
            for n in 0..40 {
                for gate_off in [None, Some(0), Some(n / 2)] {
                    let (mut ticked, mut skipped) = (env, env);
                    // Up to the gate drop with the gate held, then the rest
                    // with it dropped.
                    let split = gate_off.unwrap_or(n).min(n);
                    for _ in 0..split {
                        ticked.tick(true);
                    }
                    skipped.skip(true, split);
                    let at = split;
                    let mut got = skipped.gain();
                    if at < n {
                        for _ in at..n {
                            ticked.tick(gate_off.is_none());
                        }
                        got = skipped.skip(gate_off.is_none(), n - at);
                    }
                    let want = ticked.gain();
                    let state = |e: &Envelope| (e.stage, e.t);
                    assert_eq!(state(&skipped), state(&ticked), "{env:?} after {n}");
                    // A gate drop releases from the gain at its sample, where
                    // a tick releases from the one before.
                    if gate_off.is_none() {
                        assert_eq!(got, want, "{env:?} after {n}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_level_follows_its_envelope_and_a_note_off_releases_on_its_sample() {
        let env = EnvSpec {
            attack_ms: 2.0,
            hold_ms: 1.0,
            decay_ms: 3.0,
            sustain: 0.5,
            release_ms: 2.0,
        };
        let mut slots = ModSlots::default();
        slots.push(ModSpec::envelope(ModShape::Adsr, env, ModDest::Level, 1.0));
        let mut mods = Modulators::new(&slots, DEFAULT_TEMPO_BPM);
        let mut reference = Envelope::new(ModShape::Adsr, 2.0, 1.0, 3.0, 0.5, 2.0);
        // Mid-block, so the note-off starts a block of its own.
        let off = 30 * MOD_BLOCK + 5;
        for i in 0..off + ms(3) {
            let gate = i < off;
            let got = mods.tick(gate).level;
            let want = reference.tick(gate);
            assert!((got - want).abs() < 0.01, "sample {i}: {got}, want {want}");
            if i == off {
                assert_eq!(got, 0.5, "the release starts from the sustain");
            }
            if i == off + 1 {
                assert!(got < 0.5, "and falls from the note-off's sample");
            }
        }
        assert!(mods.is_done());
    }

    #[test]
    fn gain_stays_in_unit_range_across_a_full_adsr_life() {
        let mut env = Envelope::new(ModShape::Adsr, 7.0, 3.0, 11.0, 0.6, 9.0);
        for i in 0..4000 {
            let gate = i < 2000; // release halfway through
            let g = env.tick(gate);
            assert!((0.0..=1.0).contains(&g), "gain {g} out of range at {i}");
        }
        assert!(env.is_done());
    }
}
