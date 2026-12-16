//! Bass drum (`synth.BASS_DRUM`): an 808-style kick, a resonant filter
//! pinged by a pulse with a pitch sweep and optional overdrive (main), and
//! a 909-style one, a swept, distorted sine with a click (aux). Struck on
//! every note-on, it decays on its own.
//!
//! Ported from `plaits/dsp/engine/bass_drum_engine.{h,cc}`,
//! `plaits/dsp/drums/{analog,synthetic}_bass_drum.h` and
//! `plaits/dsp/fx/overdrive.h`. Copyright 2016 Emilie Gillet. MIT licence;
//! see the notice in [`crate::plaits`].

use super::dsp::{
    ParameterInterpolator, SAMPLE_RATE_HZ, constrain, flush_denormal, integral_fractional, max,
    min, note_to_frequency, semitones_to_ratio, soft_clip,
};
use super::filter::{Approximation, Svf};
use super::random::Random;
use super::sine_oscillator::{SineOscillator, sine};
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer, trigger};

/// A diode clipping the negative half of the pulse.
#[inline]
fn diode(x: f32) -> f32 {
    if x >= 0.0 {
        x
    } else {
        let x = x * 2.0;
        0.7 * x / (1.0 + x.abs())
    }
}

/// The 808 bass drum: a pulse pings a resonant band-pass, whose pitch the
/// pulse and its own output push up.
struct AnalogBassDrum {
    pulse_remaining_samples: i32,
    fm_pulse_remaining_samples: i32,
    pulse: f32,
    pulse_height: f32,
    pulse_lp: f32,
    fm_pulse_lp: f32,
    retrig_pulse: f32,
    lp_out: f32,
    tone_lp: f32,
    sustain_gain: f32,
    resonator: Svf,
    /// Replaces the resonator when free-running.
    oscillator: SineOscillator,
}

impl AnalogBassDrum {
    fn new() -> Self {
        Self {
            pulse_remaining_samples: 0,
            fm_pulse_remaining_samples: 0,
            pulse: 0.0,
            pulse_height: 0.0,
            pulse_lp: 0.0,
            fm_pulse_lp: 0.0,
            retrig_pulse: 0.0,
            lp_out: 0.0,
            tone_lp: 0.0,
            sustain_gain: 0.0,
            resonator: Svf::new(),
            oscillator: SineOscillator::new(),
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors Plaits' AnalogBassDrum::Render"
    )]
    fn render(
        &mut self,
        sustain: bool,
        trigger: bool,
        accent: f32,
        f0: f32,
        tone: f32,
        decay: f32,
        attack_fm_amount: f32,
        self_fm_amount: f32,
        out: &mut [f32],
    ) {
        const TRIGGER_PULSE_DURATION: i32 = (1.0e-3 * SAMPLE_RATE_HZ) as i32;
        const FM_PULSE_DURATION: i32 = (6.0e-3 * SAMPLE_RATE_HZ) as i32;
        const PULSE_DECAY_TIME: f32 = 0.2e-3 * SAMPLE_RATE_HZ;
        const PULSE_FILTER_TIME: f32 = 0.1e-3 * SAMPLE_RATE_HZ;
        const RETRIG_PULSE_DURATION: f32 = 0.05 * SAMPLE_RATE_HZ;

        let scale = 0.001 / f0;
        let q = 1500.0 * semitones_to_ratio(decay * 80.0);
        let tone_f = min(4.0 * f0 * semitones_to_ratio(tone * 108.0), 1.0);
        let exciter_leak = 0.08 * (tone + 0.25);

        if trigger {
            self.pulse_remaining_samples = TRIGGER_PULSE_DURATION;
            self.fm_pulse_remaining_samples = FM_PULSE_DURATION;
            self.pulse_height = 3.0 + 7.0 * accent;
            self.lp_out = 0.0;
        }

        let mut sustain_gain =
            ParameterInterpolator::new(self.sustain_gain, accent * decay, out.len());
        for o in out.iter_mut() {
            // Q39 / Q40
            let mut pulse;
            if self.pulse_remaining_samples != 0 {
                self.pulse_remaining_samples -= 1;
                pulse = if self.pulse_remaining_samples != 0 {
                    self.pulse_height
                } else {
                    self.pulse_height - 1.0
                };
                self.pulse = pulse;
            } else {
                self.pulse *= 1.0 - 1.0 / PULSE_DECAY_TIME;
                pulse = self.pulse;
            }
            if sustain {
                pulse = 0.0;
            }

            // C40 / R163 / R162 / D83
            self.pulse_lp += (1.0 / PULSE_FILTER_TIME) * (pulse - self.pulse_lp);
            pulse = diode((pulse - self.pulse_lp) + pulse * 0.044);

            // Q41 / Q42
            let mut fm_pulse = 0.0;
            if self.fm_pulse_remaining_samples != 0 {
                self.fm_pulse_remaining_samples -= 1;
                fm_pulse = 1.0;
                // C39 / C52
                self.retrig_pulse = if self.fm_pulse_remaining_samples != 0 {
                    0.0
                } else {
                    -0.8
                };
            } else {
                // C39 / R161
                self.retrig_pulse *= 1.0 - 1.0 / RETRIG_PULSE_DURATION;
            }
            if sustain {
                fm_pulse = 0.0;
            }
            self.fm_pulse_lp += (1.0 / PULSE_FILTER_TIME) * (fm_pulse - self.fm_pulse_lp);

            // Q43 and R170 leakage
            let punch = 0.7 + diode(10.0 * self.lp_out - 1.0);

            // Q43 / R165
            let attack_fm = self.fm_pulse_lp * 1.7 * attack_fm_amount;
            let self_fm = punch * 0.08 * self_fm_amount;
            let f = constrain(f0 * (1.0 + attack_fm + self_fm), 0.0, 0.4);

            let resonator_out;
            if sustain {
                let (sin, cos) = self.oscillator.next_quadrature(f, sustain_gain.next());
                resonator_out = sin;
                self.lp_out = cos;
            } else {
                self.resonator.set_f_q(Approximation::Dirty, f, 1.0 + q * f);
                let y = self
                    .resonator
                    .process((pulse - self.retrig_pulse * 0.2) * scale);
                resonator_out = y.bp;
                self.lp_out = y.lp;
            }

            self.tone_lp += tone_f * (pulse * exciter_leak + resonator_out - self.tone_lp);
            *o = self.tone_lp;
        }
        self.sustain_gain = sustain_gain.value();
        self.pulse = flush_denormal(self.pulse);
        self.pulse_lp = flush_denormal(self.pulse_lp);
        self.fm_pulse_lp = flush_denormal(self.fm_pulse_lp);
        self.retrig_pulse = flush_denormal(self.retrig_pulse);
        self.lp_out = flush_denormal(self.lp_out);
        self.tone_lp = flush_denormal(self.tone_lp);
        self.resonator.flush_denormals();
    }
}

/// Soft clipping with a gain that keeps the level steady as drive rises.
struct Overdrive {
    pre_gain: f32,
    post_gain: f32,
}

impl Overdrive {
    fn new() -> Self {
        Self {
            pre_gain: 0.0,
            post_gain: 0.0,
        }
    }

    fn process(&mut self, drive: f32, in_out: &mut [f32]) {
        let drive_2 = drive * drive;
        let pre_gain_a = drive * 0.5;
        let pre_gain_b = drive_2 * drive_2 * drive * 24.0;
        let pre_gain = pre_gain_a + (pre_gain_b - pre_gain_a) * drive_2;
        let drive_squashed = drive * (2.0 - drive);
        let post_gain = 1.0 / soft_clip(0.33 + drive_squashed * (pre_gain - 0.33));

        let size = in_out.len();
        let mut pre_gain_modulation = ParameterInterpolator::new(self.pre_gain, pre_gain, size);
        let mut post_gain_modulation = ParameterInterpolator::new(self.post_gain, post_gain, size);
        for x in in_out.iter_mut() {
            let pre = pre_gain_modulation.next() * *x;
            *x = soft_clip(pre) * post_gain_modulation.next();
        }
        self.pre_gain = pre_gain_modulation.value();
        self.post_gain = post_gain_modulation.value();
    }
}

/// The 909's click: a slewed step through a band-limiting filter.
struct SyntheticBassDrumClick {
    lp: f32,
    hp: f32,
    filter: Svf,
}

impl SyntheticBassDrumClick {
    fn new() -> Self {
        let mut filter = Svf::new();
        filter.set_f_q(Approximation::Fast, 5000.0 / SAMPLE_RATE_HZ, 2.0);
        Self {
            lp: 0.0,
            hp: 0.0,
            filter,
        }
    }

    fn process(&mut self, input: f32) -> f32 {
        let error = input - self.lp;
        self.lp += if error > 0.0 { 0.5 } else { 0.1 } * error;
        self.hp += 0.04 * (self.lp - self.hp);
        self.filter.low_pass(self.lp - self.hp)
    }

    fn flush_denormals(&mut self) {
        self.lp = flush_denormal(self.lp);
        self.hp = flush_denormal(self.hp);
        self.filter.flush_denormals();
    }
}

/// Band-passed noise for the 909's attack.
struct SyntheticBassDrumAttackNoise {
    lp: f32,
    hp: f32,
}

impl SyntheticBassDrumAttackNoise {
    fn new() -> Self {
        Self { lp: 0.0, hp: 0.0 }
    }

    fn render(&mut self, random: &mut Random) -> f32 {
        let sample = random.get_float();
        self.lp += 0.05 * (sample - self.lp);
        self.hp += 0.005 * (self.lp - self.hp);
        self.lp - self.hp
    }
}

/// The 909 bass drum: a sine bent toward a triangle, swept down from a
/// high pitch, with a click and a burst of noise.
struct SyntheticBassDrum {
    f0: f32,
    phase: f32,
    phase_noise: f32,
    fm: f32,
    fm_lp: f32,
    body_env: f32,
    body_env_lp: f32,
    transient_env: f32,
    transient_env_lp: f32,
    sustain_gain: f32,
    tone_lp: f32,
    click: SyntheticBassDrumClick,
    noise: SyntheticBassDrumAttackNoise,
    body_env_pulse_width: i32,
    fm_pulse_width: i32,
}

impl SyntheticBassDrum {
    fn new() -> Self {
        Self {
            f0: 0.0,
            phase: 0.0,
            phase_noise: 0.0,
            fm: 0.0,
            fm_lp: 0.0,
            body_env: 0.0,
            body_env_lp: 0.0,
            // Plaits leaves these two unset until the first strike sets
            // `transient_env`; they start at zero here.
            transient_env: 0.0,
            transient_env_lp: 0.0,
            sustain_gain: 0.0,
            tone_lp: 0.0,
            click: SyntheticBassDrumClick::new(),
            noise: SyntheticBassDrumAttackNoise::new(),
            body_env_pulse_width: 0,
            fm_pulse_width: 0,
        }
    }

    fn distorted_sine(phase: f32, phase_noise: f32, dirtiness: f32) -> f32 {
        let phase = phase + phase_noise * dirtiness;
        let (_, phase) = integral_fractional(phase);
        let triangle = (if phase < 0.5 { phase } else { 1.0 - phase }) * 4.0 - 1.0;
        let sine_like = 2.0 * triangle / (1.0 + triangle.abs());
        let clean_sine = sine(phase + 0.75);
        sine_like + (1.0 - dirtiness) * (clean_sine - sine_like)
    }

    fn transistor_vca(s: f32, gain: f32) -> f32 {
        let s = (s - 0.6) * gain;
        3.0 * s / (2.0 + s.abs()) + gain * 0.3
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors Plaits' SyntheticBassDrum::Render"
    )]
    fn render(
        &mut self,
        sustain: bool,
        trigger: bool,
        accent: f32,
        f0: f32,
        tone: f32,
        decay: f32,
        dirtiness: f32,
        fm_envelope_amount: f32,
        fm_envelope_decay: f32,
        random: &mut Random,
        out: &mut [f32],
    ) {
        let size = out.len();
        let decay = decay * decay;
        let fm_envelope_decay = fm_envelope_decay * fm_envelope_decay;

        let mut f0_mod = ParameterInterpolator::new(self.f0, f0, size);

        let dirtiness = dirtiness * max(1.0 - 8.0 * f0, 0.0);

        let fm_decay = 1.0 - 1.0 / (0.008 * (1.0 + fm_envelope_decay * 4.0) * SAMPLE_RATE_HZ);

        let body_env_decay =
            1.0 - 1.0 / (0.02 * SAMPLE_RATE_HZ) * semitones_to_ratio(-decay * 60.0);
        let transient_env_decay = 1.0 - 1.0 / (0.005 * SAMPLE_RATE_HZ);
        let tone_f = min(4.0 * f0 * semitones_to_ratio(tone * 108.0), 1.0);
        let transient_level = tone;

        if trigger {
            self.fm = 1.0;
            self.body_env = 0.3 + 0.7 * accent;
            self.transient_env = self.body_env;
            self.body_env_pulse_width = (SAMPLE_RATE_HZ * 0.001) as i32;
            self.fm_pulse_width = (SAMPLE_RATE_HZ * 0.0013) as i32;
        }

        let mut sustain_gain = ParameterInterpolator::new(self.sustain_gain, accent * decay, size);

        for o in out.iter_mut() {
            self.phase_noise += 0.002 * (random.get_float() - 0.5 - self.phase_noise);

            let mut mix = 0.0;

            if sustain {
                self.phase += f0_mod.next();
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                }
                let body = Self::distorted_sine(self.phase, self.phase_noise, dirtiness);
                mix -= Self::transistor_vca(body, sustain_gain.next());
            } else {
                if self.fm_pulse_width != 0 {
                    self.fm_pulse_width -= 1;
                    self.phase = 0.25;
                } else {
                    self.fm *= fm_decay;
                    let fm = 1.0 + fm_envelope_amount * 3.5 * self.fm_lp;
                    self.phase += min(f0_mod.next() * fm, 0.5);
                    if self.phase >= 1.0 {
                        self.phase -= 1.0;
                    }
                }

                if self.body_env_pulse_width != 0 {
                    self.body_env_pulse_width -= 1;
                } else {
                    self.body_env *= body_env_decay;
                    self.transient_env *= transient_env_decay;
                }

                let envelope_lp_f = 0.1;
                self.body_env_lp += envelope_lp_f * (self.body_env - self.body_env_lp);
                self.transient_env_lp +=
                    envelope_lp_f * (self.transient_env - self.transient_env_lp);
                self.fm_lp += envelope_lp_f * (self.fm - self.fm_lp);

                let body = Self::distorted_sine(self.phase, self.phase_noise, dirtiness);
                let transient = self.click.process(if self.body_env_pulse_width != 0 {
                    0.0
                } else {
                    1.0
                }) + self.noise.render(random);

                mix -= Self::transistor_vca(body, self.body_env_lp);
                mix -= transient * self.transient_env_lp * transient_level;
            }

            self.tone_lp += tone_f * (mix - self.tone_lp);
            *o = self.tone_lp;
        }
        self.f0 = f0_mod.value();
        self.sustain_gain = sustain_gain.value();
        self.fm = flush_denormal(self.fm);
        self.fm_lp = flush_denormal(self.fm_lp);
        self.body_env = flush_denormal(self.body_env);
        self.body_env_lp = flush_denormal(self.body_env_lp);
        self.transient_env = flush_denormal(self.transient_env);
        self.transient_env_lp = flush_denormal(self.transient_env_lp);
        self.tone_lp = flush_denormal(self.tone_lp);
        self.click.flush_denormals();
    }
}

pub(super) struct BassDrum {
    analog: AnalogBassDrum,
    synthetic: SyntheticBassDrum,
    overdrive: Overdrive,
    random: Random,
}

impl ModelDsp for BassDrum {
    const OUT_GAIN: f32 = 0.8;
    const AUX_GAIN: f32 = 0.8;

    fn new(_work: &mut WorkAllocator) -> Self {
        Self {
            analog: AnalogBassDrum::new(),
            synthetic: SyntheticBassDrum::new(),
            overdrive: Overdrive::new(),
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

        let attack_fm_amount = min(c.harmonics * 4.0, 1.0);
        let self_fm_amount = max(min(c.harmonics * 4.0 - 1.0, 1.0), 0.0);
        let drive = max(c.harmonics * 2.0 - 1.0, 0.0) * max(1.0 - 16.0 * f0, 0.0);

        // A part's trigger is always patched: the drum never free-runs.
        let sustain = false;
        let strike = params.trigger & trigger::RISING_EDGE != 0;

        self.analog.render(
            sustain,
            strike,
            c.accent,
            f0,
            c.timbre,
            c.morph,
            attack_fm_amount,
            self_fm_amount,
            out,
        );
        self.overdrive.process(0.5 + 0.5 * drive, out);
        self.synthetic.render(
            sustain,
            strike,
            c.accent,
            f0,
            c.timbre,
            c.morph,
            if sustain {
                c.harmonics
            } else {
                0.4 - 0.25 * c.morph * c.morph
            },
            min(c.harmonics * 2.0, 1.0),
            max(c.harmonics * 2.0 - 1.0, 0.0),
            &mut self.random,
            aux,
        );
    }
}
