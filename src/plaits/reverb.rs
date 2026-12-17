//! The synth's reverb **send** (ADR 0027): one shared room every synth
//! voice feeds by its instrument's `reverb` level, returning decorrelated
//! left and right tails.
//!
//! Mutable Instruments' reverb from Rings and Elements: the Griesinger
//! topology Dattorro describes, four all-passes diffusing the input into a
//! loop of two halves, each two all-passes and a delay, with a low-pass in
//! the loop. The first diffuser's all-pass is smeared by an LFO and the
//! loop's long delays swing slowly, for a gentle chorus in the tail. The
//! left output taps one half of the loop and the right the other, so the
//! two tails differ while the input is mono. Ported from
//! `rings/dsp/fx/reverb.h` on stmlib's `fx_engine.h`, which
//! [`super::diffuser`] ports part of, with the delay memory in `f32`
//! (stmlib's `FORMAT_32_BIT`). Copyright 2014 Emilie Gillet. MIT licence;
//! see the notice in [`crate::plaits`].
//!
//! The reverb skips its work while nothing feeds it and its tail has died
//! out: [`Reverb::next`] then returns silence without touching the
//! memory, which it cleared as the tail went quiet.

use super::cosine_oscillator::CosineOscillator;
use super::dsp::{flush_denormal, integral_fractional, unit};
use crate::synth::SAMPLE_RATE;

/// Words of delay memory: a power of two holding every line.
const SIZE: i32 = 1 << 15;
const MASK: i32 = SIZE - 1;

/// The delay lines' lengths, in memory order: four input all-passes, then
/// each loop half's two all-passes and delay.
const LENGTHS: [i32; 10] = [113, 162, 241, 399, 1653, 2038, 3411, 1913, 1663, 4782];

/// Where each delay line starts: one word past the end of the one before.
const BASES: [i32; 10] = {
    let mut bases = [0; 10];
    let mut i = 1;
    while i < 10 {
        bases[i] = bases[i - 1] + LENGTHS[i - 1] + 1;
        i += 1;
    }
    bases
};

const AP1: usize = 0;
const AP2: usize = 1;
const AP3: usize = 2;
const AP4: usize = 3;
const DAP1A: usize = 4;
const DAP1B: usize = 5;
const DEL1: usize = 6;
const DAP2A: usize = 7;
const DAP2B: usize = 8;
const DEL2: usize = 9;

/// How much of the voices' send reaches the reverb's input (Rings' input
/// gain).
const INPUT_GAIN: f32 = 0.2;
/// The all-passes' diffusion.
const DIFFUSION: f32 = 0.625;

/// The return falls quiet below this level (-80 dB)...
const QUIET_LEVEL: f32 = 1e-4;
/// ...and once it has stayed there this long, unfed, the tail is over:
/// longer than a lap of the loop, so a tail between echoes isn't cut.
const QUIET_MS: f32 = 250.0;
const QUIET_SAMPLES: u32 = (QUIET_MS * SAMPLE_RATE as f32 / 1000.0) as u32;

/// The reverb's settings, each `0.0..=1.0` (one that is no number counts
/// as `0`). A project sets them once for
/// its whole run (ADR 0027); without a setting the engine's defaults
/// ([`Default`]) apply.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReverbSettings {
    /// How long the tail rings: the loop's feedback.
    pub decay: f32,
    /// How bright the tail stays: the loop's low-pass, dark at `0`.
    pub tone: f32,
    /// How loud the tail returns over the dry mix.
    pub level: f32,
}

impl Default for ReverbSettings {
    fn default() -> Self {
        Self {
            decay: 0.5,
            tone: 0.5,
            level: 0.5,
        }
    }
}

impl ReverbSettings {
    /// The loop's feedback for `decay`: a short room to a long hall,
    /// short of ringing forever.
    fn reverb_time(&self) -> f32 {
        0.5 + 0.48 * unit(self.decay)
    }

    /// The loop's low-pass coefficient for `tone`.
    fn low_pass(&self) -> f32 {
        0.3 + 0.6 * unit(self.tone)
    }

    /// How much of the tail returns: `level`, made up for the reverb's
    /// quiet input gain.
    fn return_gain(&self) -> f32 {
        2.0 * unit(self.level)
    }
}

/// The reverb: its delay memory, write head, LFOs and loop filters.
/// Allocated once, before the mixer runs; [`next`](Self::next) and
/// [`clear`](Self::clear) never allocate.
pub struct Reverb {
    buffer: Box<[f32]>,
    write_ptr: i32,
    lfo: [CosineOscillator; 2],
    lfo_value: [f32; 2],
    lp_decay: [f32; 2],
    settings: ReverbSettings,
    /// Whether the tail is still ringing: while false, [`Reverb::next`]
    /// does no work until it is fed.
    ringing: bool,
    /// Samples the return has stayed quiet and unfed.
    quiet: u32,
}

/// One sample's pass through the delay memory: stmlib's
/// `FxEngine::Context`.
struct Context<'a> {
    buffer: &'a mut [f32],
    write_ptr: i32,
    accumulator: f32,
    previous_read: f32,
}

impl Context<'_> {
    #[inline]
    fn at(&self, line: usize, offset: i32) -> usize {
        ((self.write_ptr + BASES[line] + offset) & MASK) as usize
    }

    #[inline]
    fn load(&mut self, value: f32) {
        self.accumulator = value;
    }

    #[inline]
    fn read_in(&mut self, value: f32, scale: f32) {
        self.accumulator += value * scale;
    }

    /// Adds `scale` times the line's oldest sample.
    #[inline]
    fn read_tail(&mut self, line: usize, scale: f32) {
        let r = self.buffer[self.at(line, LENGTHS[line] - 1)];
        self.previous_read = r;
        self.accumulator += r * scale;
    }

    /// Writes the accumulator `offset` samples into the line, then scales
    /// it.
    #[inline]
    fn write_at(&mut self, line: usize, offset: i32, scale: f32) {
        let i = self.at(line, offset);
        // Flushed: the input all-passes decay into subnormals while the
        // loop still rings, and subnormal math is slow.
        self.buffer[i] = flush_denormal(self.accumulator);
        self.accumulator *= scale;
    }

    /// Writes the accumulator at the line's head, then scales it.
    #[inline]
    fn write(&mut self, line: usize, scale: f32) {
        self.write_at(line, 0, scale);
    }

    #[inline]
    fn write_all_pass(&mut self, line: usize, scale: f32) {
        self.write(line, scale);
        self.accumulator += self.previous_read;
    }

    /// Adds `scale` times the line read `offset` samples in, the offset
    /// swung by `amplitude` times `lfo` (`0.0..=1.0`).
    #[inline]
    fn interpolate(&mut self, line: usize, offset: f32, lfo: f32, amplitude: f32, scale: f32) {
        let (integral, fractional) = integral_fractional(offset + amplitude * lfo);
        let a = self.buffer[self.at(line, integral)];
        let b = self.buffer[self.at(line, integral + 1)];
        let x = a + (b - a) * fractional;
        self.previous_read = x;
        self.accumulator += x * scale;
    }

    #[inline]
    fn lp(&mut self, state: &mut f32, coefficient: f32) {
        *state += coefficient * (self.accumulator - *state);
        self.accumulator = *state;
    }
}

impl Reverb {
    /// A silent reverb at the engine's default settings.
    pub fn new() -> Self {
        Self {
            buffer: vec![0.0; SIZE as usize].into_boxed_slice(),
            write_ptr: 0,
            lfo: [
                CosineOscillator::new(0.5 / SAMPLE_RATE as f32 * 32.0),
                CosineOscillator::new(0.3 / SAMPLE_RATE as f32 * 32.0),
            ],
            lfo_value: [0.5; 2],
            lp_decay: [0.0; 2],
            settings: ReverbSettings::default(),
            ringing: false,
            quiet: 0,
        }
    }

    /// Whether the reverb is working: fed, or its tail still ringing.
    #[cfg(test)]
    pub fn is_ringing(&self) -> bool {
        self.ringing
    }

    /// The reverb's settings.
    #[cfg(test)]
    pub fn settings(&self) -> ReverbSettings {
        self.settings
    }

    /// Takes new settings; a ringing tail carries on under them.
    pub fn set_settings(&mut self, settings: ReverbSettings) {
        self.settings = settings;
    }

    /// Silences the tail at once (a reset). Doesn't allocate.
    pub fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.lp_decay = [0.0; 2];
        self.ringing = false;
        self.quiet = 0;
    }

    /// Feeds `input`, the voices' summed send, and returns the next left
    /// and right return. Does no work, returning silence, while unfed and
    /// quiet.
    #[inline]
    pub fn next(&mut self, input: f32) -> (f32, f32) {
        if input == 0.0 && !self.ringing {
            return (0.0, 0.0);
        }
        self.ringing = true;
        let (left, right) = self.process(input);
        // Measured before the level, so a quiet return doesn't cut the
        // tail short, nor one turned down to 0 wipe the room.
        if input == 0.0 && left.abs() < QUIET_LEVEL && right.abs() < QUIET_LEVEL {
            self.quiet += 1;
            if self.quiet >= QUIET_SAMPLES {
                // What is left lies far under the quiet level; clearing
                // it means a later note starts in a silent room.
                self.clear();
            }
        } else {
            self.quiet = 0;
        }
        let gain = self.settings.return_gain();
        (left * gain, right * gain)
    }

    /// One sample through the room: Rings' `Reverb::Process` with the dry
    /// signal left out (a send returns only its tail), before the level.
    fn process(&mut self, input: f32) -> (f32, f32) {
        let kap = DIFFUSION;
        let klp = self.settings.low_pass();
        let krt = self.settings.reverb_time();

        self.write_ptr -= 1;
        if self.write_ptr < 0 {
            self.write_ptr += SIZE;
        }
        if self.write_ptr & 31 == 0 {
            self.lfo_value = [self.lfo[0].next(), self.lfo[1].next()];
        }
        let [lfo_1, lfo_2] = self.lfo_value;
        let [mut lp_1, mut lp_2] = self.lp_decay;
        let mut c = Context {
            buffer: &mut self.buffer,
            write_ptr: self.write_ptr,
            accumulator: 0.0,
            previous_read: 0.0,
        };

        // Smear the first all-pass inside its own loop.
        c.interpolate(AP1, 10.0, lfo_1, 80.0, 1.0);
        c.write_at(AP1, 100, 0.0);

        c.read_in(input, INPUT_GAIN);
        // Diffuse through four all-passes.
        c.read_tail(AP1, kap);
        c.write_all_pass(AP1, -kap);
        c.read_tail(AP2, kap);
        c.write_all_pass(AP2, -kap);
        c.read_tail(AP3, kap);
        c.write_all_pass(AP3, -kap);
        c.read_tail(AP4, kap);
        c.write_all_pass(AP4, -kap);
        let apout = c.accumulator;

        // The loop's first half, fed from the second's delay: the left tail.
        c.load(apout);
        c.interpolate(DEL2, 4680.0, lfo_2, 100.0, krt);
        c.lp(&mut lp_1, klp);
        c.read_tail(DAP1A, -kap);
        c.write_all_pass(DAP1A, kap);
        c.read_tail(DAP1B, kap);
        c.write_all_pass(DAP1B, -kap);
        c.write(DEL1, 2.0);
        let left = c.accumulator;

        // The second half, fed from the first's: the right tail.
        c.load(apout);
        c.interpolate(DEL1, 3350.0, lfo_1, 50.0, krt);
        c.lp(&mut lp_2, klp);
        c.read_tail(DAP2A, kap);
        c.write_all_pass(DAP2A, -kap);
        c.read_tail(DAP2B, -kap);
        c.write_all_pass(DAP2B, kap);
        c.write(DEL2, 2.0);
        let right = c.accumulator;

        self.lp_decay = [flush_denormal(lp_1), flush_denormal(lp_2)];
        (left, right)
    }
}

impl Default for Reverb {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many samples a reverb at `level` rings on after a 50 ms burst.
    fn ring_samples(level: f32) -> usize {
        let mut reverb = Reverb::new();
        reverb.set_settings(ReverbSettings {
            level,
            ..ReverbSettings::default()
        });
        for n in 0..SAMPLE_RATE as usize / 20 {
            reverb.next(if n % 2 == 0 { 0.5 } else { -0.5 });
        }
        (1..)
            .find(|_| {
                reverb.next(0.0);
                !reverb.is_ringing()
            })
            .unwrap()
    }

    #[test]
    fn the_return_level_doesnt_change_how_long_the_tail_rings() {
        let full = ring_samples(1.0);
        assert!(full > QUIET_SAMPLES as usize * 2, "the tail rings: {full}");
        assert_eq!(ring_samples(0.05), full);
        assert_eq!(ring_samples(0.0), full);
    }
}
