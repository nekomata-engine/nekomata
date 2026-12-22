//! Inharmonic string (`synth.STRING`): a plucked string modelled as a
//! delay line with damping, struck by a burst of noise on every note-on.
//! Three strings take turns, so a new note lets the last one ring. The
//! main output is the strings; the aux output is the noise bursts that
//! strike them.
//!
//! Ported from `plaits/dsp/engine/string_engine.{h,cc}` and
//! `plaits/dsp/physical_modelling/{string,string_voice}.{h,cc}`. Copyright
//! 2016 Emilie Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::delay_line::DelayLine;
use super::dsp::{
    ParameterInterpolator, SAMPLE_RATE_HZ, constrain, interpolate, min, note_to_frequency,
    semitones_to_ratio,
};
use super::filter::{Approximation, DcBlocker, Svf};
use super::random::Random;
use super::resources::LUT_SVF_SHIFT;
use super::{BlockParams, MAX_BLOCK_SIZE, ModelDsp, WorkAllocator, WorkBuffer, WorkSlice, trigger};

const NUM_STRINGS: usize = 3;
/// The string's delay line: its lowest pitch is about 47 Hz.
const DELAY_LINE_SIZE: usize = 1024;
const STRETCH_SIZE: usize = DELAY_LINE_SIZE / 4;

/// The string itself: a delay line with damping and either a curved
/// bridge (buzzing) or dispersion (stiffness), Karplus-Strong style.
struct KarplusString {
    /// The string's line, then the dispersion all-pass's.
    lines: WorkSlice,
    string: DelayLine<DELAY_LINE_SIZE>,
    stretch: DelayLine<STRETCH_SIZE>,
    iir_damping_filter: Svf,
    dc_blocker: DcBlocker,
    delay: f32,
    dispersion_noise: f32,
    curved_bridge: f32,
    /// Linear upsampling for pitches too low for the delay line.
    src_phase: f32,
    out_sample: [f32; 2],
}

impl KarplusString {
    fn new(work: &mut WorkAllocator) -> Self {
        Self {
            lines: work.allocate(DELAY_LINE_SIZE + STRETCH_SIZE),
            string: DelayLine::new(),
            stretch: DelayLine::new(),
            iir_damping_filter: Svf::new(),
            dc_blocker: DcBlocker::new(1.0 - 20.0 / SAMPLE_RATE_HZ),
            delay: 100.0,
            dispersion_noise: 0.0,
            curved_bridge: 0.0,
            src_phase: 0.0,
            out_sample: [0.0; 2],
        }
    }

    #[expect(clippy::too_many_arguments, reason = "mirrors Plaits' String::Process")]
    fn process(
        &mut self,
        f0: f32,
        non_linearity_amount: f32,
        brightness: f32,
        damping: f32,
        input: &[f32],
        out: &mut [f32],
        random: &mut Random,
        work: &mut WorkBuffer,
    ) {
        if non_linearity_amount <= 0.0 {
            self.process_internal::<false>(
                f0,
                -non_linearity_amount,
                brightness,
                damping,
                input,
                out,
                random,
                work,
            );
        } else {
            self.process_internal::<true>(
                f0,
                non_linearity_amount,
                brightness,
                damping,
                input,
                out,
                random,
                work,
            );
        }
        self.dc_blocker.flush_denormals();
    }

    /// `DISPERSION` picks dispersion over the curved bridge.
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors Plaits' String::ProcessInternal"
    )]
    fn process_internal<const DISPERSION: bool>(
        &mut self,
        f0: f32,
        non_linearity_amount: f32,
        mut brightness: f32,
        damping: f32,
        input: &[f32],
        out: &mut [f32],
        random: &mut Random,
        work: &mut WorkBuffer,
    ) {
        let (string_line, stretch_line) = work.get_mut(self.lines).split_at_mut(DELAY_LINE_SIZE);

        let delay = constrain(1.0 / f0, 4.0, DELAY_LINE_SIZE as f32 - 4.0);

        // Below about 11.7 Hz the line is too short: play its lowest note
        // and upsample, crudely. Above, the upsampler stays out of the way.
        let mut src_ratio = delay * f0;
        if src_ratio >= 0.9999 {
            self.src_phase = 1.0;
            src_ratio = 1.0;
        }

        let mut damping_cutoff = min(12.0 + damping * damping * 60.0 + brightness * 24.0, 84.0);
        let mut damping_f = min(f0 * semitones_to_ratio(damping_cutoff), 0.499);

        // Crossfade to infinite decay.
        if damping >= 0.95 {
            let to_infinite = 20.0 * (damping - 0.95);
            brightness += to_infinite * (1.0 - brightness);
            damping_f += to_infinite * (0.4999 - damping_f);
            damping_cutoff += to_infinite * (128.0 - damping_cutoff);
        }

        self.iir_damping_filter
            .set_f_q(Approximation::Fast, damping_f, 0.5);

        let damping_compensation = interpolate(&LUT_SVF_SHIFT, damping_cutoff, 1.0);

        let mut delay_modulation =
            ParameterInterpolator::new(self.delay, delay * damping_compensation, out.len());

        let stretch_point = non_linearity_amount * (2.0 - non_linearity_amount) * 0.225;
        let stretch_correction = constrain((160.0 / SAMPLE_RATE_HZ) * delay, 1.0, 2.1);

        let noise_amount_sqrt = if non_linearity_amount > 0.75 {
            4.0 * (non_linearity_amount - 0.75)
        } else {
            0.0
        };
        let noise_amount = noise_amount_sqrt * noise_amount_sqrt * 0.1;
        let noise_filter = 0.06 + 0.94 * brightness * brightness;

        let bridge_curving_sqrt = non_linearity_amount;
        let bridge_curving = bridge_curving_sqrt * bridge_curving_sqrt * 0.01;

        let ap_gain = -0.618 * non_linearity_amount / (0.15 + non_linearity_amount.abs());

        for (o, i) in out.iter_mut().zip(input) {
            self.src_phase += src_ratio;
            if self.src_phase > 1.0 {
                self.src_phase -= 1.0;

                let mut delay = delay_modulation.next();
                let mut s;

                if DISPERSION {
                    let noise = random.get_float() - 0.5;
                    self.dispersion_noise += noise_filter * (noise - self.dispersion_noise);
                    delay *= 1.0 + self.dispersion_noise * noise_amount;
                } else {
                    delay *= 1.0 - self.curved_bridge * bridge_curving;
                }

                if DISPERSION {
                    let ap_delay = delay * stretch_point;
                    let main_delay =
                        delay - ap_delay * (0.408 - stretch_point * 0.308) * stretch_correction;
                    if ap_delay >= 4.0 && main_delay >= 4.0 {
                        s = self.string.read(string_line, main_delay);
                        s = self
                            .stretch
                            .allpass(stretch_line, s, ap_delay as usize, ap_gain);
                    } else {
                        s = self.string.read_hermite(string_line, delay);
                    }
                } else {
                    s = self.string.read_hermite(string_line, delay);
                }

                if !DISPERSION {
                    let value = s.abs() - 0.025;
                    let sign = if s > 0.0 { 1.0 } else { -1.5 };
                    self.curved_bridge = (value.abs() + value) * sign;
                }

                s += *i;
                s = constrain(s, -20.0, 20.0);

                s = self.dc_blocker.process(s);

                s = self.iir_damping_filter.low_pass(s);
                self.string.write(string_line, s);

                self.out_sample[1] = self.out_sample[0];
                self.out_sample[0] = s;
            }
            *o += self.out_sample[1] + (self.out_sample[0] - self.out_sample[1]) * self.src_phase;
        }
        self.delay = delay_modulation.value();
    }
}

/// One string and the noise burst (or, free-running, the dust) that
/// excites it.
struct StringVoice {
    excitation_filter: Svf,
    string: KarplusString,
    remaining_noise_samples: usize,
}

impl StringVoice {
    fn new(work: &mut WorkAllocator) -> Self {
        Self {
            excitation_filter: Svf::new(),
            string: KarplusString::new(work),
            remaining_noise_samples: 0,
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors Plaits' StringVoice::Render"
    )]
    fn render(
        &mut self,
        sustain: bool,
        trigger: bool,
        accent: f32,
        f0: f32,
        structure: f32,
        mut brightness: f32,
        mut damping: f32,
        out: &mut [f32],
        aux: &mut [f32],
        random: &mut Random,
        work: &mut WorkBuffer,
    ) {
        let size = out.len();
        let density = brightness * brightness;

        brightness += 0.25 * accent * (1.0 - brightness);
        damping += 0.25 * accent * (1.0 - damping);

        // Synthesize the excitation.
        if trigger || sustain {
            let range = 72.0;
            let f = 4.0 * f0;
            let cutoff = min(
                f * semitones_to_ratio((brightness * (2.0 - brightness) - 0.5) * range),
                0.499,
            );
            let q = if sustain { 1.0 } else { 0.5 };
            self.remaining_noise_samples = (1.0 / f0) as usize;
            self.excitation_filter
                .set_f_q(Approximation::Dirty, cutoff, q);
        }

        let mut excitation = [0.0; MAX_BLOCK_SIZE];
        let excitation = &mut excitation[..size];
        // Whether the excitation filter gets input this block: a held
        // note's dust, or what is left of a strike's noise burst.
        let struck_this_block = sustain || self.remaining_noise_samples > 0;
        if sustain {
            let dust_f = 0.00005 + 0.99995 * density * density;
            for e in excitation.iter_mut() {
                *e = random.dust(dust_f) * (8.0 - dust_f * 6.0) * accent;
            }
        } else if self.remaining_noise_samples > 0 {
            let noise_samples = self.remaining_noise_samples.min(size);
            self.remaining_noise_samples -= noise_samples;
            for e in &mut excitation[..noise_samples] {
                *e = 2.0 * random.get_float() - 1.0;
            }
        }
        // Between strikes the filter rests at zero and filters silence
        // (`excitation` starts zeroed): its output would be zero, so skip it.
        if struck_this_block || !self.excitation_filter.is_at_rest() {
            for e in excitation.iter_mut() {
                *e = self.excitation_filter.low_pass(*e);
            }
            for (a, e) in aux.iter_mut().zip(excitation.iter()) {
                *a += *e;
            }
        }

        let non_linearity = if structure < 0.24 {
            (structure - 0.24) * 4.166
        } else if structure > 0.26 {
            (structure - 0.26) * 1.35135
        } else {
            0.0
        };
        self.string.process(
            f0,
            non_linearity,
            brightness,
            damping,
            excitation,
            out,
            random,
            work,
        );
    }
}

pub(super) struct InharmonicString {
    voices: [StringVoice; NUM_STRINGS],
    f0: [f32; NUM_STRINGS],
    /// Recent pitches: a new note's string takes over from the last one
    /// at the pitch it had a moment ago.
    f0_delay: DelayLine<16>,
    f0_delay_line: [f32; 16],
    active_string: usize,
    random: Random,
}

impl ModelDsp for InharmonicString {
    const OUT_GAIN: f32 = -1.0;
    const AUX_GAIN: f32 = 0.8;
    const ALREADY_ENVELOPED: bool = true;

    fn new(work: &mut WorkAllocator) -> Self {
        Self {
            voices: std::array::from_fn(|_| StringVoice::new(work)),
            f0: [0.01; NUM_STRINGS],
            f0_delay: DelayLine::new(),
            f0_delay_line: [0.0; 16],
            active_string: NUM_STRINGS - 1,
            random: Random::new(),
        }
    }

    fn render(
        &mut self,
        params: &BlockParams,
        out: &mut [f32],
        aux: &mut [f32],
        work: &mut WorkBuffer,
    ) {
        let c = &params.controls;
        let rising_edge = params.trigger & trigger::RISING_EDGE != 0;
        if rising_edge {
            // Plaits reads 14 samples back (8 in its first firmware) to
            // dodge MIDI interfaces that change pitch just after the gate.
            self.f0[self.active_string] = self.f0_delay.read(&self.f0_delay_line, 14.0);
            self.active_string = (self.active_string + 1) % NUM_STRINGS;
        }

        let f0 = note_to_frequency(c.note);
        self.f0[self.active_string] = f0;
        self.f0_delay.write(&mut self.f0_delay_line, f0);

        out.fill(0.0);
        aux.fill(0.0);

        for (i, voice) in self.voices.iter_mut().enumerate() {
            voice.render(
                // A part's trigger is always patched: no free-running string.
                false,
                rising_edge && i == self.active_string,
                c.accent,
                self.f0[i],
                c.harmonics,
                c.timbre * c.timbre,
                c.morph,
                out,
                aux,
                &mut self.random,
                work,
            );
        }
    }
}
