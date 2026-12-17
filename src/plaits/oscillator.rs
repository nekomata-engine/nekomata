//! Plaits' band-limited oscillators the models share.
//!
//! Ported from `plaits/dsp/oscillator/{oscillator,variable_shape_oscillator,
//! variable_saw_oscillator}.h`. Copyright 2016 Emilie Gillet. MIT licence;
//! see the notice in [`crate::plaits`].

use super::dsp::{
    ParameterInterpolator, constrain, max, next_blep_sample, next_integrated_blep_sample,
    this_blep_sample, this_integrated_blep_sample,
};

/// Highest frequency an oscillator plays, in cycles per sample.
pub(super) const MAX_FREQUENCY: f32 = 0.25;

/// Pulse width an oscillator's frequency allows: clamped away from the
/// edges so a cycle always has room for both transitions.
#[inline]
fn limit_pw(pw: f32, frequency: f32) -> f32 {
    if frequency >= 0.25 {
        0.5
    } else {
        constrain(pw, frequency * 2.0, 1.0 - 2.0 * frequency)
    }
}

/// A waveform that morphs from triangle through saw to square, with a
/// variable slope or pulse width, optionally hard-synced to a master
/// frequency. Plaits' `VariableShapeOscillator`.
pub(super) struct VariableShapeOscillator {
    master_phase: f32,
    slave_phase: f32,
    next_sample: f32,
    previous_pw: f32,
    high: bool,

    master_frequency: f32,
    slave_frequency: f32,
    pw: f32,
    waveshape: f32,
    phase_modulation: f32,
}

impl VariableShapeOscillator {
    pub(super) fn new() -> Self {
        Self {
            master_phase: 0.0,
            slave_phase: 0.0,
            next_sample: 0.0,
            previous_pw: 0.5,
            high: false,
            master_frequency: 0.0,
            slave_frequency: 0.01,
            pw: 0.5,
            waveshape: 0.0,
            phase_modulation: 0.0,
        }
    }

    pub(super) fn set_master_phase(&mut self, phase: f32) {
        self.master_phase = phase;
    }

    /// Renders `out.len()` samples at `frequency`, its phase reset at every
    /// cycle of `master_frequency` (both in cycles per sample). `waveshape`
    /// goes triangle (0), saw (0.5), square (1); `pw` is the pulse width or
    /// slope. Plaits' `Render<true, false>`.
    pub(super) fn render_synced(
        &mut self,
        master_frequency: f32,
        frequency: f32,
        pw: f32,
        waveshape: f32,
        out: &mut [f32],
    ) {
        self.render_impl::<true, false>(master_frequency, frequency, pw, waveshape, 0.0, out);
    }

    /// Renders `out.len()` samples at `frequency`, free-running: as
    /// [`render_synced`](Self::render_synced) without the sync. Plaits'
    /// `Render<false, false>`.
    pub(super) fn render(&mut self, frequency: f32, pw: f32, waveshape: f32, out: &mut [f32]) {
        self.render_impl::<false, false>(0.0, frequency, pw, waveshape, 0.0, out);
    }

    /// Renders `out.len()` samples of a phase for a phase-distortion
    /// oscillator to read a sine with: a phasor at `master_frequency` bent
    /// by `phase_modulation_amount` of this waveshape at `frequency`, its
    /// phase reset by the master when `SYNC`. Plaits' `Render<SYNC, true>`.
    pub(super) fn render_phase<const SYNC: bool>(
        &mut self,
        master_frequency: f32,
        frequency: f32,
        pw: f32,
        waveshape: f32,
        phase_modulation_amount: f32,
        out: &mut [f32],
    ) {
        self.render_impl::<SYNC, true>(
            master_frequency,
            frequency,
            pw,
            waveshape,
            phase_modulation_amount,
            out,
        );
    }

    fn render_impl<const SYNC: bool, const OUTPUT_PHASE: bool>(
        &mut self,
        master_frequency: f32,
        frequency: f32,
        pw: f32,
        waveshape: f32,
        phase_modulation_amount: f32,
        out: &mut [f32],
    ) {
        let master_frequency = if master_frequency >= MAX_FREQUENCY {
            MAX_FREQUENCY
        } else {
            master_frequency
        };
        let frequency = if frequency >= MAX_FREQUENCY {
            MAX_FREQUENCY
        } else {
            frequency
        };
        let pw = limit_pw(pw, frequency);

        let size = out.len();
        let mut master_fm =
            ParameterInterpolator::new(self.master_frequency, master_frequency, size);
        let mut fm = ParameterInterpolator::new(self.slave_frequency, frequency, size);
        let mut pwm = ParameterInterpolator::new(self.pw, pw, size);
        let mut waveshape_modulation = ParameterInterpolator::new(self.waveshape, waveshape, size);
        let mut phase_modulation =
            ParameterInterpolator::new(self.phase_modulation, phase_modulation_amount, size);

        let mut next_sample = self.next_sample;

        for o in out.iter_mut() {
            let mut reset = false;
            let mut transition_during_reset = false;
            let mut reset_time = 0.0;

            let mut this_sample = next_sample;
            next_sample = 0.0;

            let master_frequency = master_fm.next();
            let slave_frequency = fm.next();
            let pw = pwm.next();
            let waveshape = waveshape_modulation.next();

            let square_amount = max(waveshape - 0.5, 0.0) * 2.0;
            let triangle_amount = max(1.0 - waveshape * 2.0, 0.0);

            let slope_up = 1.0 / pw;
            let slope_down = 1.0 / (1.0 - pw);

            if SYNC {
                self.master_phase += master_frequency;
                if self.master_phase >= 1.0 {
                    self.master_phase -= 1.0;
                    reset_time = self.master_phase / master_frequency;

                    let mut slave_phase_at_reset =
                        self.slave_phase + (1.0 - reset_time) * slave_frequency;
                    reset = true;
                    if slave_phase_at_reset >= 1.0 {
                        slave_phase_at_reset -= 1.0;
                        transition_during_reset = true;
                    }
                    if !self.high && slave_phase_at_reset >= pw {
                        transition_during_reset = true;
                    }
                    let value = naive_shape_sample(
                        slave_phase_at_reset,
                        pw,
                        slope_up,
                        slope_down,
                        triangle_amount,
                        square_amount,
                    );
                    this_sample -= value * this_blep_sample(reset_time);
                    next_sample -= value * next_blep_sample(reset_time);
                }
            } else if OUTPUT_PHASE {
                self.master_phase += master_frequency;
                if self.master_phase >= 1.0 {
                    self.master_phase -= 1.0;
                }
            }

            self.slave_phase += slave_frequency;
            // Plaits' `while (transition_during_reset || !reset)`: the
            // condition never changes inside, so it runs until a `break`.
            if transition_during_reset || !reset {
                loop {
                    if !self.high {
                        if self.slave_phase < pw {
                            break;
                        }
                        let t = (self.slave_phase - pw) / (self.previous_pw - pw + slave_frequency);
                        let mut triangle_step = (slope_up + slope_down) * slave_frequency;
                        triangle_step *= triangle_amount;

                        this_sample += square_amount * this_blep_sample(t);
                        next_sample += square_amount * next_blep_sample(t);
                        this_sample -= triangle_step * this_integrated_blep_sample(t);
                        next_sample -= triangle_step * next_integrated_blep_sample(t);
                        self.high = true;
                    }

                    if self.high {
                        if self.slave_phase < 1.0 {
                            break;
                        }
                        self.slave_phase -= 1.0;
                        let t = self.slave_phase / slave_frequency;
                        let mut triangle_step = (slope_up + slope_down) * slave_frequency;
                        triangle_step *= triangle_amount;

                        this_sample -= (1.0 - triangle_amount) * this_blep_sample(t);
                        next_sample -= (1.0 - triangle_amount) * next_blep_sample(t);
                        this_sample += triangle_step * this_integrated_blep_sample(t);
                        next_sample += triangle_step * next_integrated_blep_sample(t);
                        self.high = false;
                    }
                }
            }

            if SYNC && reset {
                self.slave_phase = reset_time * slave_frequency;
                self.high = false;
            }

            next_sample += naive_shape_sample(
                self.slave_phase,
                pw,
                slope_up,
                slope_down,
                triangle_amount,
                square_amount,
            );
            self.previous_pw = pw;

            if OUTPUT_PHASE {
                let mut phasor = self.master_phase;
                if SYNC {
                    // A trick to prevent discontinuities when the phase
                    // wraps around.
                    let w = 4.0 * (1.0 - self.master_phase) * self.master_phase;
                    this_sample *= w * (2.0 - w);

                    // Some asymmetry on the main phasor too.
                    let p2 = phasor * phasor;
                    phasor += (p2 * p2 - phasor) * (pw - 0.5).abs() * 2.0;
                }
                *o = phasor + phase_modulation.next() * this_sample;
            } else {
                *o = 2.0 * this_sample - 1.0;
            }
        }

        self.next_sample = next_sample;
        self.master_frequency = master_fm.value();
        self.slave_frequency = fm.value();
        self.pw = pwm.value();
        self.waveshape = waveshape_modulation.value();
        self.phase_modulation = phase_modulation.value();
    }
}

#[inline]
fn naive_shape_sample(
    phase: f32,
    pw: f32,
    slope_up: f32,
    slope_down: f32,
    triangle_amount: f32,
    square_amount: f32,
) -> f32 {
    let mut saw = phase;
    let square = if phase < pw { 0.0 } else { 1.0 };
    let triangle = if phase < pw {
        phase * slope_up
    } else {
        1.0 - (phase - pw) * slope_down
    };
    saw += (square - saw) * square_amount;
    saw += (triangle - saw) * triangle_amount;
    saw
}

/// Depth of the notch a [`VariableSawOscillator`] cuts into its saw.
const VARIABLE_SAW_NOTCH_DEPTH: f32 = 0.2;

/// A saw with a notch at a variable position, morphing into a triangle.
/// Plaits' `VariableSawOscillator`.
pub(super) struct VariableSawOscillator {
    phase: f32,
    next_sample: f32,
    previous_pw: f32,
    high: bool,

    frequency: f32,
    pw: f32,
    waveshape: f32,
}

impl VariableSawOscillator {
    pub(super) fn new() -> Self {
        Self {
            phase: 0.0,
            next_sample: 0.0,
            previous_pw: 0.5,
            high: false,
            frequency: 0.01,
            pw: 0.5,
            waveshape: 0.0,
        }
    }

    /// Renders `out.len()` samples at `frequency` (cycles per sample), the
    /// notch at `pw`, `waveshape` from notched saw (0) to triangle (1).
    pub(super) fn render(&mut self, frequency: f32, pw: f32, waveshape: f32, out: &mut [f32]) {
        let frequency = if frequency >= MAX_FREQUENCY {
            MAX_FREQUENCY
        } else {
            frequency
        };
        let pw = limit_pw(pw, frequency);

        let size = out.len();
        let mut fm = ParameterInterpolator::new(self.frequency, frequency, size);
        let mut pwm = ParameterInterpolator::new(self.pw, pw, size);
        let mut waveshape_modulation = ParameterInterpolator::new(self.waveshape, waveshape, size);

        let mut next_sample = self.next_sample;

        for o in out.iter_mut() {
            let mut this_sample = next_sample;
            next_sample = 0.0;

            let frequency = fm.next();
            let pw = pwm.next();
            let waveshape = waveshape_modulation.next();
            let triangle_amount = waveshape;
            let notch_amount = 1.0 - waveshape;
            let slope_up = 1.0 / pw;
            let slope_down = 1.0 / (1.0 - pw);

            self.phase += frequency;

            if !self.high && self.phase >= pw {
                let triangle_step = (slope_up + slope_down) * frequency * triangle_amount;
                let notch = (VARIABLE_SAW_NOTCH_DEPTH + 1.0 - pw) * notch_amount;
                let t = (self.phase - pw) / (self.previous_pw - pw + frequency);
                this_sample += notch * this_blep_sample(t);
                next_sample += notch * next_blep_sample(t);
                this_sample -= triangle_step * this_integrated_blep_sample(t);
                next_sample -= triangle_step * next_integrated_blep_sample(t);
                self.high = true;
            } else if self.phase >= 1.0 {
                self.phase -= 1.0;
                let triangle_step = (slope_up + slope_down) * frequency * triangle_amount;
                let notch = (VARIABLE_SAW_NOTCH_DEPTH + 1.0) * notch_amount;
                let t = self.phase / frequency;
                this_sample -= notch * this_blep_sample(t);
                next_sample -= notch * next_blep_sample(t);
                this_sample += triangle_step * this_integrated_blep_sample(t);
                next_sample += triangle_step * next_integrated_blep_sample(t);
                self.high = false;
            }

            next_sample += naive_saw_sample(
                self.phase,
                pw,
                slope_up,
                slope_down,
                triangle_amount,
                notch_amount,
            );
            self.previous_pw = pw;

            *o = (2.0 * this_sample - 1.0) / (1.0 + VARIABLE_SAW_NOTCH_DEPTH);
        }

        self.next_sample = next_sample;
        self.frequency = fm.value();
        self.pw = pwm.value();
        self.waveshape = waveshape_modulation.value();
    }
}

#[inline]
fn naive_saw_sample(
    phase: f32,
    pw: f32,
    slope_up: f32,
    slope_down: f32,
    triangle_amount: f32,
    notch_amount: f32,
) -> f32 {
    let notch_saw = if phase < pw {
        phase
    } else {
        1.0 + VARIABLE_SAW_NOTCH_DEPTH
    };
    let triangle = if phase < pw {
        phase * slope_up
    } else {
        1.0 - (phase - pw) * slope_down
    };
    notch_saw * notch_amount + triangle * triangle_amount
}

/// Lowest frequency an [`Oscillator`] plays, in cycles per sample.
const MIN_FREQUENCY: f32 = 0.000_001;

/// The waveforms an [`Oscillator`] renders (the ones the ported models
/// use).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OscillatorShape {
    /// A band-limited pulse once a cycle.
    ImpulseTrain,
    /// A triangle whose rising part takes `pw` of the cycle.
    Slope,
    /// A pulse, high for the `pw` end of the cycle.
    Square,
    /// A rising ramp.
    Saw,
}

/// A single band-limited waveform with a pulse width, without external FM.
/// Plaits' `Oscillator`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Oscillator {
    phase: f32,
    next_sample: f32,
    lp_state: f32,
    hp_state: f32,
    high: bool,

    frequency: f32,
    pw: f32,
}

impl Oscillator {
    pub(super) fn new() -> Self {
        Self {
            phase: 0.5,
            next_sample: 0.0,
            lp_state: 1.0,
            hp_state: 0.0,
            high: true,
            frequency: 0.001,
            pw: 0.5,
        }
    }

    /// Renders `out.len()` samples of `shape`, ramping frequency and pulse
    /// width from the last block's.
    pub(super) fn render(
        &mut self,
        shape: OscillatorShape,
        frequency: f32,
        pw: f32,
        out: &mut [f32],
    ) {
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

            match shape {
                OscillatorShape::ImpulseTrain => {
                    if self.phase >= 1.0 {
                        self.phase -= 1.0;
                        let t = self.phase / frequency;
                        this_sample -= this_blep_sample(t);
                        next_sample -= next_blep_sample(t);
                    }
                    next_sample += self.phase;
                    self.lp_state += 0.25 * ((self.hp_state - this_sample) - self.lp_state);
                    *o = 4.0 * self.lp_state;
                    self.hp_state = this_sample;
                }
                OscillatorShape::Slope => {
                    let slope_up = 1.0 / pw;
                    let slope_down = 1.0 / (1.0 - pw);
                    if self.high ^ (self.phase < pw) {
                        let t = (self.phase - pw) / frequency;
                        let discontinuity = (slope_up + slope_down) * frequency;
                        this_sample -= this_integrated_blep_sample(t) * discontinuity;
                        next_sample -= next_integrated_blep_sample(t) * discontinuity;
                        self.high = self.phase < pw;
                    }
                    if self.phase >= 1.0 {
                        self.phase -= 1.0;
                        let t = self.phase / frequency;
                        let discontinuity = (slope_up + slope_down) * frequency;
                        this_sample += this_integrated_blep_sample(t) * discontinuity;
                        next_sample += next_integrated_blep_sample(t) * discontinuity;
                        self.high = true;
                    }
                    next_sample += if self.high {
                        self.phase * slope_up
                    } else {
                        1.0 - (self.phase - pw) * slope_down
                    };
                    *o = 2.0 * this_sample - 1.0;
                }
                OscillatorShape::Square => {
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
                }
                OscillatorShape::Saw => {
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
        }
        self.next_sample = next_sample;
        self.frequency = fm.value();
        self.pw = pwm.value();
    }
}
