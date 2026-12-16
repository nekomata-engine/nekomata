//! Hi-hat (`synth.HI_HAT`): metallic noise, from an 808's six detuned
//! square waves (main) or three ring-modulated oscillator pairs (aux),
//! band-passed, blended with clocked noise, and shaped by a fast decay.
//! Struck on every note-on, it decays on its own.
//!
//! Ported from `plaits/dsp/engine/hi_hat_engine.{h,cc}`,
//! `plaits/dsp/drums/hi_hat.h` and the square and saw shapes of
//! `plaits/dsp/oscillator/oscillator.h`. Copyright 2016 Emilie Gillet. MIT
//! licence; see the notice in [`crate::plaits`].

use super::dsp::{
    ParameterInterpolator, SAMPLE_RATE_HZ, constrain, flush_denormal, next_blep_sample,
    note_to_frequency, semitones_to_ratio, this_blep_sample,
};
use super::filter::{Approximation, Svf};
use super::oscillator::MAX_FREQUENCY;
use super::random::Random;
use super::{BlockParams, MAX_BLOCK_SIZE, ModelDsp, WorkAllocator, WorkBuffer, trigger};

/// The slowest an [`Oscillator`] runs, in cycles per sample.
const MIN_FREQUENCY: f32 = 0.000001;

/// A band-limited square or saw: the shapes of Plaits' `Oscillator` the
/// hi-hat uses.
#[derive(Debug, Clone, Copy)]
struct Oscillator {
    phase: f32,
    next_sample: f32,
    high: bool,
    frequency: f32,
    pw: f32,
}

impl Oscillator {
    fn new() -> Self {
        Self {
            phase: 0.5,
            next_sample: 0.0,
            high: true,
            frequency: 0.001,
            pw: 0.5,
        }
    }

    /// Renders a square (`SQUARE`) or a saw at `frequency`, a square's
    /// pulse width `pw`.
    fn render<const SQUARE: bool>(&mut self, frequency: f32, pw: f32, out: &mut [f32]) {
        let frequency = constrain(frequency, MIN_FREQUENCY, MAX_FREQUENCY);
        let pw = constrain(pw, frequency.abs() * 2.0, 1.0 - 2.0 * frequency.abs());
        let size = out.len();
        let mut fm = ParameterInterpolator::new(self.frequency, frequency, size);
        let mut pwm = ParameterInterpolator::new(self.pw, pw, size);
        let mut next_sample = self.next_sample;
        for o in out.iter_mut() {
            let mut this_sample = next_sample;
            next_sample = 0.0;
            let frequency = fm.next();
            let pw = pwm.next();
            self.phase += frequency;
            if SQUARE {
                if self.high ^ (self.phase >= pw) {
                    let t = (self.phase - pw) / frequency;
                    this_sample += this_blep_sample(t);
                    next_sample += next_blep_sample(t);
                    self.high = self.phase >= pw;
                }
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                    let t = self.phase / frequency;
                    this_sample -= this_blep_sample(t);
                    next_sample -= next_blep_sample(t);
                    self.high = false;
                }
                next_sample += if self.phase < pw { 0.0 } else { 1.0 };
                *o = 2.0 * this_sample - 1.0;
            } else {
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                    let t = self.phase / frequency;
                    this_sample -= this_blep_sample(t);
                    next_sample -= next_blep_sample(t);
                }
                next_sample += self.phase;
                *o = 2.0 * this_sample - 1.0;
            }
        }
        self.next_sample = next_sample;
        self.frequency = fm.value();
        self.pw = pwm.value();
    }
}

/// Where a hi-hat's metallic noise comes from.
trait MetallicNoise {
    fn new() -> Self;
    fn render(&mut self, f0: f32, out: &mut [f32]);
}

/// The 808's metallic noise: six square waves at inharmonic ratios,
/// summed.
struct SquareNoise {
    phase: [u32; 6],
}

impl MetallicNoise for SquareNoise {
    fn new() -> Self {
        Self { phase: [0; 6] }
    }

    fn render(&mut self, f0: f32, out: &mut [f32]) {
        // Nominal f0: 414 Hz.
        const RATIOS: [f32; 6] = [1.0, 1.304, 1.466, 1.787, 1.932, 2.536];
        let mut increment = [0u32; 6];
        for (inc, ratio) in increment.iter_mut().zip(RATIOS) {
            let mut f = f0 * ratio;
            if f >= 0.499 {
                f = 0.499;
            }
            *inc = (f * 4_294_967_296.0) as u32;
        }
        let mut phase = self.phase;
        for o in out.iter_mut() {
            let mut noise = 0u32;
            for (p, inc) in phase.iter_mut().zip(increment) {
                *p = p.wrapping_add(inc);
                noise += *p >> 31;
            }
            *o = 0.33 * noise as f32 - 1.0;
        }
        self.phase = phase;
    }
}

/// Three pairs of a square and a saw, each pair ring-modulated, summed.
struct RingModNoise {
    oscillator: [Oscillator; 6],
}

impl MetallicNoise for RingModNoise {
    fn new() -> Self {
        Self {
            oscillator: [Oscillator::new(); 6],
        }
    }

    fn render(&mut self, f0: f32, out: &mut [f32]) {
        let ratio = f0 / (0.01 + f0);
        let f1a = 200.0 / SAMPLE_RATE_HZ * ratio;
        let f1b = 7530.0 / SAMPLE_RATE_HZ * ratio;
        let f2a = 510.0 / SAMPLE_RATE_HZ * ratio;
        let f2b = 8075.0 / SAMPLE_RATE_HZ * ratio;
        let f3a = 730.0 / SAMPLE_RATE_HZ * ratio;
        let f3b = 10500.0 / SAMPLE_RATE_HZ * ratio;
        let f = [[f1a, f1b], [f2a, f2b], [f3a, f3b]];

        let size = out.len();
        let mut temp_1 = [0.0; MAX_BLOCK_SIZE];
        let mut temp_2 = [0.0; MAX_BLOCK_SIZE];
        let (temp_1, temp_2) = (&mut temp_1[..size], &mut temp_2[..size]);
        out.fill(0.0);
        let (pairs, _) = self.oscillator.as_chunks_mut::<2>();
        for ([square, saw], f) in pairs.iter_mut().zip(f) {
            square.render::<true>(f[0], 0.5, temp_1);
            saw.render::<false>(f[1], 0.5, temp_2);
            for ((o, a), b) in out.iter_mut().zip(temp_1.iter()).zip(temp_2.iter()) {
                *o += *a * *b;
            }
        }
    }
}

/// How a hi-hat's envelope shapes its noise.
trait Vca {
    fn apply(s: f32, gain: f32) -> f32;
}

/// The 808's VCA, which distorts as it amplifies.
struct SwingVca;

impl Vca for SwingVca {
    fn apply(s: f32, gain: f32) -> f32 {
        let s = s * if s > 0.0 { 4.0 } else { 0.1 };
        let s = s / (1.0 + s.abs());
        (s + 0.1) * gain
    }
}

struct LinearVca;

impl Vca for LinearVca {
    fn apply(s: f32, gain: f32) -> f32 {
        s * gain
    }
}

/// A hi-hat voice: metallic noise `N` through a band-pass (resonant with
/// `RESONANCE`), clocked noise blended in, a VCA `V` on a decay that drops
/// faster below half level with `TWO_STAGE_ENVELOPE`, and a high-pass.
struct HiHat<N, V, const RESONANCE: bool, const TWO_STAGE_ENVELOPE: bool> {
    envelope: f32,
    noise_clock: f32,
    noise_sample: f32,
    sustain_gain: f32,
    metallic_noise: N,
    noise_coloration_svf: Svf,
    hpf: Svf,
    vca: std::marker::PhantomData<V>,
}

impl<N: MetallicNoise, V: Vca, const RESONANCE: bool, const TWO_STAGE_ENVELOPE: bool>
    HiHat<N, V, RESONANCE, TWO_STAGE_ENVELOPE>
{
    fn new() -> Self {
        Self {
            envelope: 0.0,
            noise_clock: 0.0,
            noise_sample: 0.0,
            sustain_gain: 0.0,
            metallic_noise: N::new(),
            noise_coloration_svf: Svf::new(),
            hpf: Svf::new(),
            vca: std::marker::PhantomData,
        }
    }

    #[expect(clippy::too_many_arguments, reason = "mirrors Plaits' HiHat::Render")]
    fn render(
        &mut self,
        sustain: bool,
        trigger: bool,
        accent: f32,
        f0: f32,
        tone: f32,
        decay: f32,
        noisiness: f32,
        random: &mut Random,
        out: &mut [f32],
    ) {
        let envelope_decay = 1.0 - 0.003 * semitones_to_ratio(-decay * 84.0);
        let cut_decay = 1.0 - 0.0025 * semitones_to_ratio(-decay * 36.0);

        if trigger {
            self.envelope = (1.5 + 0.5 * (1.0 - decay)) * (0.3 + 0.7 * accent);
        }

        // The metallic noise.
        self.metallic_noise.render(2.0 * f0, out);

        // Band-passed.
        let cutoff = constrain(
            150.0 / SAMPLE_RATE_HZ * semitones_to_ratio(tone * 72.0),
            0.0,
            16000.0 / SAMPLE_RATE_HZ,
        );
        self.noise_coloration_svf.set_f_q(
            Approximation::Accurate,
            cutoff,
            if RESONANCE { 3.0 + 3.0 * tone } else { 1.0 },
        );
        for o in out.iter_mut() {
            *o = self.noise_coloration_svf.band_pass(*o);
        }

        // Not part of the 808: some clocked noise blended in, for variety.
        let noisiness = noisiness * noisiness;
        let noise_f = constrain(f0 * (16.0 + 16.0 * (1.0 - noisiness)), 0.0, 0.5);
        for o in out.iter_mut() {
            self.noise_clock += noise_f;
            if self.noise_clock >= 1.0 {
                self.noise_clock -= 1.0;
                self.noise_sample = random.get_float() - 0.5;
            }
            *o += noisiness * (self.noise_sample - *o);
        }

        // The VCA.
        let mut sustain_gain =
            ParameterInterpolator::new(self.sustain_gain, accent * decay, out.len());
        for o in out.iter_mut() {
            self.envelope *= if self.envelope > 0.5 || !TWO_STAGE_ENVELOPE {
                envelope_decay
            } else {
                cut_decay
            };
            *o = V::apply(
                *o,
                if sustain {
                    sustain_gain.next()
                } else {
                    self.envelope
                },
            );
        }
        self.sustain_gain = sustain_gain.value();

        self.hpf.set_f_q(Approximation::Accurate, cutoff, 0.5);
        for o in out.iter_mut() {
            *o = self.hpf.high_pass(*o);
        }

        self.envelope = flush_denormal(self.envelope);
        self.noise_coloration_svf.flush_denormals();
        self.hpf.flush_denormals();
    }
}

pub(super) struct HiHatModel {
    hi_hat_1: HiHat<SquareNoise, SwingVca, true, false>,
    hi_hat_2: HiHat<RingModNoise, LinearVca, false, true>,
    random: Random,
}

impl ModelDsp for HiHatModel {
    const OUT_GAIN: f32 = 0.8;
    const AUX_GAIN: f32 = 0.8;

    fn new(_work: &mut WorkAllocator) -> Self {
        Self {
            hi_hat_1: HiHat::new(),
            hi_hat_2: HiHat::new(),
            random: Random::new(),
        }
    }

    fn render(
        &mut self,
        params: &BlockParams,
        out: &mut [f32],
        aux: &mut [f32],
        _work: &mut WorkBuffer,
    ) {
        let c = &params.controls;
        let f0 = note_to_frequency(c.note);
        // A part's trigger is always patched: the hat never free-runs.
        let sustain = false;
        let strike = params.trigger & trigger::RISING_EDGE != 0;

        self.hi_hat_1.render(
            sustain,
            strike,
            c.accent,
            f0,
            c.timbre,
            c.morph,
            c.harmonics,
            &mut self.random,
            out,
        );
        self.hi_hat_2.render(
            sustain,
            strike,
            c.accent,
            f0,
            c.timbre,
            c.morph,
            c.harmonics,
            &mut self.random,
            aux,
        );
    }
}
