//! The synth's delay **send** (ADR 0027): one shared stereo delay every
//! synth voice feeds by its instrument's `delay_send` level, in parallel
//! with the reverb.
//!
//! Two lines of the same length, one per side, with a one-pole low-pass
//! in the feedback path so each echo comes back darker than the one
//! before. `width` sets how the echoes travel: at `0` each side of the
//! voices feeds its own line and each line feeds itself, so a voice echoes
//! from where it is panned (ADR 0032); at `1` the voices feed the left line only, both sides
//! at once, and each line feeds the other, so the echoes ping-pong left,
//! right, left whatever the pan.
//!
//! A new echo time doesn't jump: the read head glides to it at up to
//! half a sample per sample, so echoes in the lines bend in pitch on the
//! way (as a tape delay's do) rather than click.
//!
//! The delay skips its work while nothing feeds it and its echoes have
//! died out: [`Delay::next`] then returns silence without touching the
//! lines, which it cleared as the last echo went quiet.

use super::dsp::{flush_denormal, unit};
use crate::synth::SAMPLE_RATE;

/// The longest echo time, in ms: what the lines are allocated for.
pub const MAX_TIME_MS: f32 = 2000.0;
/// The shortest echo time, in ms.
pub const MIN_TIME_MS: f32 = 1.0;

/// Samples each line holds: the longest echo time, the sample after it
/// (read between the two) and the one being written.
const LINE: usize = (MAX_TIME_MS as usize * SAMPLE_RATE as usize / 1000) + 2;

/// How fast the echo time glides to a new one, in samples per sample.
const TIME_GLIDE: f32 = 0.5;

/// An echo falls quiet below this level (-80 dB)...
const QUIET_LEVEL: f32 = 1e-4;
/// ...and once the lines have returned nothing louder for one echo time
/// and this much more, unfed, everything left in them is quieter still.
const QUIET_MARGIN_MS: f32 = 10.0;

/// The delay's settings. A project sets them once for its whole run (ADR
/// 0027); without a setting the engine's defaults ([`Default`]) apply.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DelaySettings {
    /// The time between echoes, in ms, `1.0..=`[`MAX_TIME_MS`].
    pub time_ms: f32,
    /// How much of each echo comes back as the next, `0.0..=1.0`: one
    /// echo at `0`, a long trail at `1` (which still dies out).
    pub feedback: f32,
    /// How bright the echoes stay, `0.0..=1.0`: the feedback low-pass,
    /// darkest at `0`, open at `1`.
    pub tone: f32,
    /// How the echoes spread, `0.0..=1.0`: from each voice's own side at
    /// `0`, ping-pong at `1`.
    pub width: f32,
    /// How loud the echoes return over the dry mix, `0.0..=1.0`.
    pub level: f32,
}

impl Default for DelaySettings {
    fn default() -> Self {
        Self {
            time_ms: 300.0,
            feedback: 0.4,
            tone: 0.5,
            width: 1.0,
            level: 0.5,
        }
    }
}

impl DelaySettings {
    /// The echo time in samples, `1..LINE - 1`.
    fn time_samples(&self) -> f32 {
        let ms = if self.time_ms.is_finite() {
            self.time_ms.clamp(MIN_TIME_MS, MAX_TIME_MS)
        } else {
            DelaySettings::default().time_ms
        };
        (ms * SAMPLE_RATE as f32 / 1000.0)
            .round()
            .clamp(1.0, (LINE - 2) as f32)
    }

    /// The loop's gain for `feedback`, short of ringing forever.
    fn feedback_gain(&self) -> f32 {
        0.95 * unit(self.feedback)
    }

    /// The feedback low-pass coefficient for `tone`: about 400 Hz at `0`,
    /// open at `1`.
    fn low_pass(&self) -> f32 {
        0.05 * 20.0f32.powf(unit(self.tone))
    }
}

/// The delay: its two lines, write head and feedback filters. Allocated
/// once, before the mixer runs; [`next`](Self::next) and
/// [`clear`](Self::clear) never allocate.
pub struct Delay {
    left: Box<[f32]>,
    right: Box<[f32]>,
    write: usize,
    /// The feedback low-passes' state, left and right.
    lp: [f32; 2],
    settings: DelaySettings,
    /// The echo time now, in samples: the settings' own, or gliding to it.
    time: f32,
    /// Whether echoes are still sounding: while false, [`Delay::next`]
    /// does no work until it is fed.
    ringing: bool,
    /// Samples the lines have returned nothing audible, unfed.
    quiet: usize,
}

impl Delay {
    /// A silent delay at the engine's default settings.
    pub fn new() -> Self {
        Self {
            left: vec![0.0; LINE].into_boxed_slice(),
            right: vec![0.0; LINE].into_boxed_slice(),
            write: 0,
            lp: [0.0; 2],
            settings: DelaySettings::default(),
            time: DelaySettings::default().time_samples(),
            ringing: false,
            quiet: 0,
        }
    }

    /// Whether the delay is working: fed, or its echoes still sounding.
    #[cfg(test)]
    pub fn is_ringing(&self) -> bool {
        self.ringing
    }

    /// The delay's settings.
    #[cfg(test)]
    pub fn settings(&self) -> DelaySettings {
        self.settings
    }

    /// Takes new settings; echoes already in the lines carry on under
    /// them, gliding to a new echo time. Idle, the delay takes a new time
    /// at once.
    pub fn set_settings(&mut self, settings: DelaySettings) {
        self.settings = settings;
        if !self.ringing {
            self.time = settings.time_samples();
        }
    }

    /// Silences the echoes at once (a reset). Doesn't allocate.
    pub fn clear(&mut self) {
        self.left.fill(0.0);
        self.right.fill(0.0);
        self.lp = [0.0; 2];
        self.ringing = false;
        self.quiet = 0;
        self.time = self.settings.time_samples();
    }

    /// Feeds `input`, the voices' summed left and right sends, and returns the next left
    /// and right return. Does no work, returning silence, while unfed and
    /// quiet.
    #[inline]
    pub fn next(&mut self, input: (f32, f32)) -> (f32, f32) {
        if input == (0.0, 0.0) && !self.ringing {
            return (0.0, 0.0);
        }
        self.ringing = true;
        let target = self.settings.time_samples();
        self.time += (target - self.time).clamp(-TIME_GLIDE, TIME_GLIDE);
        let (left, right) = self.process(input);
        if input == (0.0, 0.0) && left.abs() < QUIET_LEVEL && right.abs() < QUIET_LEVEL {
            self.quiet += 1;
            let time = self.time.max(target).ceil() as usize;
            if self.quiet >= time + (QUIET_MARGIN_MS * SAMPLE_RATE as f32 / 1000.0) as usize {
                // A whole echo time has come back quiet, so what the lines
                // still hold is quieter yet; clearing it means a later note
                // echoes in empty lines.
                self.clear();
            }
        } else {
            self.quiet = 0;
        }
        let gain = unit(self.settings.level);
        (left * gain, right * gain)
    }

    /// One sample through the lines, the echo time long: the echoes
    /// returning now, before the level. A time between two samples reads
    /// between them.
    fn process(&mut self, input: (f32, f32)) -> (f32, f32) {
        let whole = self.time as usize;
        let frac = self.time - whole as f32;
        let read = (self.write + LINE - whole) % LINE;
        let older = (read + LINE - 1) % LINE;
        let left = self.left[read] + frac * (self.left[older] - self.left[read]);
        let right = self.right[read] + frac * (self.right[older] - self.right[read]);

        let k = self.settings.low_pass();
        let [mut lp_l, mut lp_r] = self.lp;
        lp_l += k * (left - lp_l);
        lp_r += k * (right - lp_r);
        self.lp = [flush_denormal(lp_l), flush_denormal(lp_r)];

        let width = unit(self.settings.width);
        let feedback = self.settings.feedback_gain();
        // The left line takes more of both sides as the width opens, the
        // right line less of its own, and each line more of the other's
        // echo. In middle and side, so a centred input (no side) feeds the
        // lines the same to the bit as when the delay took it in mono:
        // the left line's (1 - w)·L/2 + w·(L + R)/2.
        let (in_left, in_right) = input;
        let mid = (in_left + in_right) * 0.5;
        let side = (in_left - in_right) * 0.5;
        let to_left = 0.5 + 0.5 * width;
        let to_right = 1.0 - to_left;
        let back_left = feedback * (width * lp_r + (1.0 - width) * lp_l);
        let back_right = feedback * (width * lp_l + (1.0 - width) * lp_r);
        self.left[self.write] = flush_denormal(mid * to_left + side * to_right + back_left);
        self.right[self.write] = flush_denormal(in_right * to_right + back_right);
        self.write = (self.write + 1) % LINE;
        (left, right)
    }
}

impl Default for Delay {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The largest step between neighbouring samples of `x`.
    fn largest_step(x: &[f32]) -> f32 {
        x.windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn a_time_change_glides_the_echo_to_its_new_time_without_a_click() {
        let mut delay = Delay::new();
        delay.set_settings(DelaySettings {
            time_ms: 300.0,
            feedback: 0.0,
            width: 0.0,
            level: 1.0,
            ..DelaySettings::default()
        });
        let w = std::f32::consts::TAU * 220.0 / SAMPLE_RATE as f32;
        let mut n = 0;
        let mut run = |delay: &mut Delay, ms: usize| -> Vec<f32> {
            (0..ms * SAMPLE_RATE as usize / 1000)
                .map(|_| {
                    n += 1;
                    let s = 0.5 * (w * n as f32).sin();
                    delay.next((s, s)).0
                })
                .collect()
        };
        // The echo of a steady tone, once it is coming back.
        let steady = run(&mut delay, 600)[SAMPLE_RATE as usize * 4 / 10..].to_vec();
        assert!(largest_step(&steady) > 0.0, "the echo sounds");

        delay.set_settings(DelaySettings {
            time_ms: 101.0,
            ..delay.settings
        });
        // From the last sample before the change on.
        let mut changed = vec![steady[steady.len() - 1]];
        changed.extend(run(&mut delay, 1000));
        assert!(
            largest_step(&changed) < 2.0 * largest_step(&steady),
            "no jump: {} against {}",
            largest_step(&changed),
            largest_step(&steady)
        );

        // Once there, the echo comes back at the new time: an impulse
        // returns 101 ms later.
        let mut impulse = Delay::new();
        impulse.set_settings(delay.settings);
        impulse.next((1.0, 1.0));
        let at = (1..SAMPLE_RATE as usize)
            .find(|_| impulse.next((0.0, 0.0)).0 != 0.0)
            .unwrap();
        assert_eq!(at, 101 * SAMPLE_RATE as usize / 1000);
    }

    #[test]
    fn a_centred_input_feeds_the_lines_what_a_mono_one_did_to_the_bit() {
        for width in [0.0, 0.3, 0.5, 1.0] {
            let mut delay = Delay::new();
            delay.set_settings(DelaySettings {
                time_ms: 10.0,
                feedback: 0.0,
                width,
                level: 1.0,
                ..DelaySettings::default()
            });
            delay.clear();
            let time = 10 * SAMPLE_RATE as usize / 1000;
            let sent: Vec<f32> = (1..=time).map(|n| (0.37 * n as f32).sin()).collect();
            for &s in &sent {
                delay.next((s, s));
            }
            let to_left = 0.5 + 0.5 * width;
            for (n, &s) in sent.iter().enumerate() {
                assert_eq!(
                    delay.next((0.0, 0.0)),
                    (s * to_left, s * (1.0 - to_left)),
                    "width {width}, sample {n}"
                );
            }
        }
    }

    #[test]
    fn width_blends_each_sides_own_echo_into_one_ping_pong_from_the_left() {
        for (left, right) in [(1.0, 0.0), (0.0, 1.0), (0.8, -0.3)] {
            for width in [0.0, 0.25, 0.5, 1.0] {
                let mut delay = Delay::new();
                delay.set_settings(DelaySettings {
                    time_ms: 10.0,
                    feedback: 0.0,
                    width,
                    level: 1.0,
                    ..DelaySettings::default()
                });
                delay.clear();
                delay.next((left, right));
                let (l, r) = (0..SAMPLE_RATE)
                    .map(|_| delay.next((0.0, 0.0)))
                    .find(|echo| *echo != (0.0, 0.0))
                    .unwrap();
                let want_l = (1.0 - width) * left / 2.0 + width * (left + right) / 2.0;
                let want_r = (1.0 - width) * right / 2.0;
                assert!(
                    (l - want_l).abs() < 1e-6 && (r - want_r).abs() < 1e-6,
                    "({left}, {right}) at width {width}: ({l}, {r}), want ({want_l}, {want_r})"
                );
            }
        }
    }
}
