//! Modulators for the callback mixer. Pure DSP (no heap, no locks, no
//! panic), ticked per sample on the audio thread.
//!
//! A part has [`MOD_SLOTS`] modulator slots ([`ModSlots`], resolved and
//! `Copy`, so a note-on carries them). Each slot aims a contour at one part
//! parameter ([`ModDest`]) with an amount. At note-on the slots become a
//! running [`Modulators`], whose [`tick`](Modulators::tick) gives the
//! part's level and its parameter offsets for the sample. Today every slot
//! is an [`Envelope`]; the LFO is to join it as another [`ModKind`].
//!
//! [`Envelope::tick`] returns the current contour `0.0..=1.0`.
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
//! (a pitch sweep finishes after note-off). A hold of `math.huge` ms holds
//! forever, so `AHD` with an infinite hold is a ramp that stays up.
//!
//! Times are authored in ms and converted to sample counts at construction, so
//! `tick` does only integer compares and a couple of multiplies.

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
        Self::LUA_CONSTS
            .iter()
            .find(|(_, n, _)| *n == v)
            .map(|(_, _, s)| *s)
            .unwrap_or(ModShape::Ahd)
    }

    /// The variant for a Lua constant's value, or `None` when no constant
    /// has it (unlike [`Self::from_i32`], which falls back).
    pub(crate) fn from_lua_value(v: i32) -> Option<Self> {
        Self::LUA_CONSTS
            .iter()
            .find(|(_, n, _)| *n == v)
            .map(|(_, _, s)| *s)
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
        // A gate drop before Release cuts to release from the last level.
        if !gate && !matches!(self.stage, Stage::Release | Stage::Done) {
            self.enter_release();
        }

        let gain = match self.stage {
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
        };

        self.level = gain;
        self.advance();
        gain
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
                if self.t >= self.hold {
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
}

impl ModDest {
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
    ];

    /// How many destinations there are.
    const COUNT: usize = Self::LUA_CONSTS.len();

    /// The variant for a Lua constant's value, or `None` when no
    /// destination has it.
    pub fn from_lua_value(v: i32) -> Option<Self> {
        Self::LUA_CONSTS
            .iter()
            .find(|(_, n, _)| *n == v)
            .map(|(_, _, d)| *d)
    }

    fn index(self) -> usize {
        self as usize
    }

    /// The range an amount aimed here is clamped to.
    fn amount_range(self) -> (f32, f32) {
        match self {
            ModDest::Level => (0.0, 1.0),
            ModDest::Pitch => (-120.0, 120.0),
            ModDest::Harmonics
            | ModDest::Timbre
            | ModDest::Morph
            | ModDest::Cutoff
            | ModDest::Resonance
            | ModDest::Aux => (-1.0, 1.0),
        }
    }
}

/// What a modulator slot plays: its contour and how it is timed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ModKind {
    /// An AHD, ADSR or DRUM envelope, timed in ms.
    Envelope { shape: ModShape, env: EnvSpec },
}

/// One resolved modulator slot: a contour aimed at a destination.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModSpec {
    pub kind: ModKind,
    pub dest: ModDest,
    /// How far the contour moves the destination.
    pub amount: f32,
}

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
        }
    }
}

/// A part's modulator slots, filled in order. `Copy`, so it rides a
/// note-on.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ModSlots([Option<ModSpec>; MOD_SLOTS]);

impl ModSlots {
    /// The slots a flat patch's envelope and slide fill: the envelope aimed
    /// at the level at full amount, then, if the slide moves (`slide_ms >
    /// 0`, `slide_semitones != 0`), an AHD ramp of `slide_ms` with an
    /// infinite hold aimed at the pitch, which holds through note-off.
    pub fn flat(shape: ModShape, env: EnvSpec, slide_semitones: f32, slide_ms: f32) -> Self {
        let mut slots = Self::default();
        slots.push(ModSpec::envelope(shape, env, ModDest::Level, 1.0));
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
}

/// One running modulator slot.
#[derive(Debug, Clone, Copy)]
struct Modulator {
    env: Envelope,
    /// Whether a gate drop releases it (see the module doc).
    follows_gate: bool,
    dest: ModDest,
    amount: f32,
}

impl Modulator {
    /// Whether this slot running out silences the part for good.
    fn ends_part(&self) -> bool {
        self.dest == ModDest::Level && self.amount >= 1.0
    }
}

/// What a part's modulators say for one sample.
#[derive(Debug, Clone, Copy)]
pub struct ModValues {
    /// The part's level, `0..=1`.
    pub level: f32,
    offsets: [f32; ModDest::COUNT],
}

impl ModValues {
    /// The summed offset for `dest` (semitones for pitch); `0` for
    /// [`ModDest::Level`], which [`level`](Self::level) carries.
    pub fn offset(&self, dest: ModDest) -> f32 {
        self.offsets[dest.index()]
    }
}

/// How long a part with no full-amount level envelope takes to fade out
/// after note-off.
const UNSHAPED_RELEASE_MS: f32 = 5.0;

/// A part's running modulators. A part's lifetime follows its level: it
/// ends once a level envelope at full amount has run out (its level is
/// then zero for good). A part with no such envelope plays until note-off,
/// then fades out over [`UNSHAPED_RELEASE_MS`].
#[derive(Debug, Clone, Copy)]
pub struct Modulators {
    slots: [Option<Modulator>; MOD_SLOTS],
    /// The note-off fade of a part no level envelope ends.
    fade: Option<Envelope>,
    /// The level from the most recent tick.
    level: f32,
}

impl Modulators {
    /// Finished modulators for an inactive voice slot.
    pub const fn silent() -> Self {
        Self {
            slots: [None; MOD_SLOTS],
            fade: Some(Envelope::silent()),
            level: 0.0,
        }
    }

    /// Starts every slot from the top, as a note-on does.
    pub fn new(slots: &ModSlots) -> Self {
        let mut running = [None; MOD_SLOTS];
        for (r, m) in running.iter_mut().zip(slots.0.iter()) {
            *r = m.map(|m| match m.kind {
                ModKind::Envelope { shape, env } => Modulator {
                    env: Envelope::new(
                        shape,
                        env.attack_ms,
                        env.hold_ms,
                        env.decay_ms,
                        env.sustain,
                        env.release_ms,
                    ),
                    follows_gate: shape == ModShape::Adsr || m.dest == ModDest::Level,
                    dest: m.dest,
                    amount: m.amount,
                },
            });
        }
        let ends_itself = running.iter().flatten().any(Modulator::ends_part);
        Self {
            slots: running,
            fade: (!ends_itself)
                .then(|| Envelope::new(ModShape::Adsr, 0.0, 0.0, 0.0, 1.0, UNSHAPED_RELEASE_MS)),
            level: 0.0,
        }
    }

    /// Advances every slot one sample; `gate` is whether the note is held.
    pub fn tick(&mut self, gate: bool) -> ModValues {
        let mut level = 1.0;
        let mut offsets = [0.0; ModDest::COUNT];
        for m in self.slots.iter_mut().flatten() {
            let c = m.env.tick(gate || !m.follows_gate);
            if m.dest == ModDest::Level {
                level *= 1.0 - m.amount + m.amount * c;
            } else {
                offsets[m.dest.index()] += m.amount * c;
            }
        }
        if let Some(fade) = &mut self.fade {
            level *= fade.tick(gate);
        }
        self.level = level;
        ModValues { level, offsets }
    }

    /// The level from the most recent tick (`0` before the first); the
    /// mixer steals the quietest voice.
    pub fn level(&self) -> f32 {
        self.level
    }

    /// True once the part is silent for good.
    pub fn is_done(&self) -> bool {
        match &self.fade {
            Some(fade) => fade.is_done(),
            None => self
                .slots
                .iter()
                .flatten()
                .any(|m| m.ends_part() && m.env.is_done()),
        }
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
        // Regression: AHD/DRUM ignore `sustain`, so a Patch carrying the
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
