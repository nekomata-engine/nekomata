//! Inharmonic string (`synth.STRING`): a plucked string modelled as a
//! delay line with damping, struck by a burst of noise on every note-on.
//! Three strings take turns, so a new note lets the last one ring. The
//! main output is the strings; the aux output is the noise bursts that
//! strike them.
//!
//! Each block, every string first plans its [`Ticks`] (its delay ramp and
//! dispersion noise, drawing on the shared [`Random`] in Plaits' order),
//! then the three run in one loop when they read alike: their feedback
//! chains are independent, so a slow in-order core overlaps them instead
//! of waiting out each chain in turn.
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

/// How a block's ticks read the string, settled before the block runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    /// The curved bridge: the delay bends with the last sample read, so
    /// each tick works it out as it goes.
    Bridge,
    /// Dispersion, every tick through the all-pass.
    Allpass,
    /// Dispersion with the all-pass too short for every tick: Hermite.
    Hermite,
    /// Dispersion, some ticks through the all-pass and some Hermite.
    Mixed,
}

/// One block of a string's ticks (a tick is a sample the string writes:
/// every sample, unless the pitch is low enough to upsample), worked out
/// before the string runs: the delay ramp and the dispersion noise.
struct Ticks {
    read: Read,
    /// Whether every sample ticks; else the string upsamples by
    /// `src_ratio`.
    every_sample: bool,
    src_ratio: f32,
    /// Each tick's delay: under [`Read::Bridge`], before the bridge
    /// bends it; under dispersion, after its noise.
    delay: [f32; MAX_BLOCK_SIZE],
    /// Each tick's line delay before the all-pass, under dispersion.
    main_delay: [f32; MAX_BLOCK_SIZE],
    /// Each tick's all-pass delay, under dispersion; 0 where the tick
    /// reads Hermite instead.
    ap_delay: [usize; MAX_BLOCK_SIZE],
    bridge_curving: f32,
    ap_gain: f32,
}

/// A string's line, then its dispersion all-pass's. As arrays, so the
/// loops index them without bounds checks: a check is a branch, and a
/// branch stops a compiler interleaving the strings' chains.
type StringLines<'a> = (&'a mut [f32; DELAY_LINE_SIZE], &'a mut [f32; STRETCH_SIZE]);

/// The three strings' lines, from the floats the model reserved: `None`
/// if it got none (its work buffer overflowed).
fn string_lines(floats: &mut [f32]) -> Option<[StringLines<'_>; NUM_STRINGS]> {
    let (a, rest) = floats.split_first_chunk_mut()?;
    let (a_stretch, rest) = rest.split_first_chunk_mut()?;
    let (b, rest) = rest.split_first_chunk_mut()?;
    let (b_stretch, rest) = rest.split_first_chunk_mut()?;
    let (c, rest) = rest.split_first_chunk_mut()?;
    let (c_stretch, _) = rest.split_first_chunk_mut()?;
    Some([(a, a_stretch), (b, b_stretch), (c, c_stretch)])
}

/// The string itself: a delay line with damping and either a curved
/// bridge (buzzing) or dispersion (stiffness), Karplus-Strong style.
/// `Copy`, so a loop can run a copy the compiler keeps in registers: its
/// writes to the lines could otherwise alias the string's own state.
#[derive(Clone, Copy)]
struct KarplusString {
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
    fn new() -> Self {
        Self {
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

    /// Sets the block's filter and works out the ticks of its `size`
    /// samples: the first half of Plaits' `String::ProcessInternal`,
    /// drawing the same random numbers in the same order. A positive
    /// `non_linearity` is dispersion, else the curved bridge.
    fn plan(
        &mut self,
        f0: f32,
        non_linearity: f32,
        mut brightness: f32,
        damping: f32,
        size: usize,
        random: &mut Random,
    ) -> Ticks {
        let dispersion = non_linearity > 0.0;
        let non_linearity_amount = if dispersion {
            non_linearity
        } else {
            -non_linearity
        };

        let delay = constrain(1.0 / f0, 4.0, DELAY_LINE_SIZE as f32 - 4.0);

        // Below about 11.7 Hz the line is too short: play its lowest note
        // and upsample, crudely. Above, the upsampler stays out of the way.
        let mut src_ratio = delay * f0;
        let every_sample = src_ratio >= 0.9999;
        if every_sample {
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
            ParameterInterpolator::new(self.delay, delay * damping_compensation, size);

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

        let mut ticks = Ticks {
            read: Read::Bridge,
            every_sample,
            src_ratio,
            delay: [0.0; MAX_BLOCK_SIZE],
            main_delay: [0.0; MAX_BLOCK_SIZE],
            ap_delay: [0; MAX_BLOCK_SIZE],
            bridge_curving,
            ap_gain,
        };
        let count = if every_sample {
            size
        } else {
            let mut phase = self.src_phase;
            let mut count = 0;
            for _ in 0..size {
                phase += src_ratio;
                if phase > 1.0 {
                    phase -= 1.0;
                    count += 1;
                }
            }
            count
        };

        if dispersion {
            let (mut any_allpass, mut all_allpass) = (false, true);
            for t in 0..count {
                let noise = random.get_float() - 0.5;
                self.dispersion_noise += noise_filter * (noise - self.dispersion_noise);
                let delay = delay_modulation.next() * (1.0 + self.dispersion_noise * noise_amount);
                let ap_delay = delay * stretch_point;
                let main_delay =
                    delay - ap_delay * (0.408 - stretch_point * 0.308) * stretch_correction;
                let allpass = ap_delay >= 4.0 && main_delay >= 4.0;
                ticks.delay[t] = delay;
                ticks.main_delay[t] = main_delay;
                ticks.ap_delay[t] = if allpass { ap_delay as usize } else { 0 };
                any_allpass |= allpass;
                all_allpass &= allpass;
            }
            ticks.read = match (any_allpass, all_allpass) {
                (_, true) => Read::Allpass,
                (false, _) => Read::Hermite,
                _ => Read::Mixed,
            };
        } else {
            for d in &mut ticks.delay[..count] {
                *d = delay_modulation.next();
            }
        }
        self.delay = delay_modulation.value();
        ticks
    }

    /// Runs the block's `t`th tick, `input` exciting the string; returns
    /// what the string wrote. `READ` is a [`Read`].
    #[inline(always)]
    fn tick<const READ: u8>(
        &mut self,
        lines: &mut StringLines,
        ticks: &Ticks,
        t: usize,
        input: f32,
    ) -> f32 {
        let s = self.read::<READ>(lines, ticks, t);
        self.settle(lines, s, input)
    }

    /// The first half of a tick: reads the line (and runs the all-pass).
    #[inline(always)]
    fn read<const READ: u8>(
        &mut self,
        (string_line, stretch_line): &mut StringLines,
        ticks: &Ticks,
        t: usize,
    ) -> f32 {
        if READ == Read::Bridge as u8 {
            let delay = ticks.delay[t] * (1.0 - self.curved_bridge * ticks.bridge_curving);
            let s = self.string.read_hermite(&string_line[..], delay);
            let value = s.abs() - 0.025;
            let sign = if s > 0.0 { 1.0 } else { -1.5 };
            self.curved_bridge = (value.abs() + value) * sign;
            s
        } else if READ == Read::Hermite as u8
            || (READ == Read::Mixed as u8 && ticks.ap_delay[t] == 0)
        {
            self.string.read_hermite(&string_line[..], ticks.delay[t])
        } else {
            let s = self.string.read(&string_line[..], ticks.main_delay[t]);
            self.stretch
                .allpass(&mut stretch_line[..], s, ticks.ap_delay[t], ticks.ap_gain)
        }
    }

    /// The second half of a tick: excites, filters and writes the line
    /// the sample `s` the tick read; returns what it wrote.
    #[inline(always)]
    fn settle(&mut self, (string_line, _): &mut StringLines, mut s: f32, input: f32) -> f32 {
        s += input;
        // `max` then `min`: two instructions, where `clamp` or `constrain`
        // compile to compares and selects (or branches) that slow the loop
        // on an in-order core. They differ only for a NaN.
        #[expect(clippy::manual_clamp, reason = "cheaper on in-order cores")]
        {
            s = s.max(-20.0).min(20.0);
        }

        s = self.dc_blocker.process(s);

        s = self.iir_damping_filter.low_pass_unflushed(s);
        self.string.write(&mut string_line[..], s);
        s
    }

    /// Takes a tick's sample `s` into the upsampler; returns what the
    /// string plays on a sample that ticks.
    #[inline(always)]
    fn ticked(&mut self, s: f32) -> f32 {
        self.out_sample[1] = self.out_sample[0];
        self.out_sample[0] = s;
        // The upsampler's phase stays at 1 when every sample ticks.
        self.out_sample[1] + (self.out_sample[0] - self.out_sample[1]) * self.src_phase
    }

    /// Runs the block's `ticks` alone, `input` exciting the string, and
    /// adds the string to `out`.
    fn run(&mut self, lines: &mut StringLines, ticks: &Ticks, input: &[f32], out: &mut [f32]) {
        match ticks.read {
            Read::Bridge => self.run_as::<{ Read::Bridge as u8 }>(lines, ticks, input, out),
            Read::Allpass => self.run_as::<{ Read::Allpass as u8 }>(lines, ticks, input, out),
            Read::Hermite => self.run_as::<{ Read::Hermite as u8 }>(lines, ticks, input, out),
            Read::Mixed => self.run_as::<{ Read::Mixed as u8 }>(lines, ticks, input, out),
        }
        self.dc_blocker.flush_denormals();
        self.iir_damping_filter.flush_denormals();
    }

    /// Never inlined, so a profile names it.
    #[inline(never)]
    fn run_as<const READ: u8>(
        &mut self,
        lines: &mut StringLines,
        ticks: &Ticks,
        input: &[f32],
        out: &mut [f32],
    ) {
        let mut string = *self;
        string.run_ticks::<READ>(lines, ticks, input, out);
        *self = string;
    }

    #[inline(always)]
    fn run_ticks<const READ: u8>(
        &mut self,
        lines: &mut StringLines,
        ticks: &Ticks,
        input: &[f32],
        out: &mut [f32],
    ) {
        if ticks.every_sample {
            let size = out.len().min(input.len()).min(MAX_BLOCK_SIZE);
            for t in 0..size {
                let s = self.tick::<READ>(lines, ticks, t, input[t]);
                out[t] += self.ticked(s);
            }
            return;
        }
        let mut t = 0;
        for (o, i) in out.iter_mut().zip(input) {
            self.src_phase += ticks.src_ratio;
            if self.src_phase > 1.0 {
                self.src_phase -= 1.0;
                let s = self.tick::<READ>(lines, ticks, t, *i);
                t += 1;
                self.out_sample[1] = self.out_sample[0];
                self.out_sample[0] = s;
            }
            *o += self.out_sample[1] + (self.out_sample[0] - self.out_sample[1]) * self.src_phase;
        }
    }
}

/// Runs the three strings' blocks in one loop, every string ticking every
/// sample and reading as `READ` (a [`Read`]). Each sample adds the strings
/// to `out` in turn, as running them one after another does. Never
/// inlined, so a profile names it.
#[inline(never)]
fn run_strings_as<const READ: u8>(
    [string_a, string_b, string_c]: [&mut KarplusString; NUM_STRINGS],
    [la, lb, lc]: &mut [StringLines; NUM_STRINGS],
    [ta, tb, tc]: &[Ticks; NUM_STRINGS],
    [ia, ib, ic]: &[[f32; MAX_BLOCK_SIZE]; NUM_STRINGS],
    out: &mut [f32],
) {
    let (mut a, mut b, mut c) = (*string_a, *string_b, *string_c);
    let size = out.len().min(MAX_BLOCK_SIZE);
    for (t, o) in out[..size].iter_mut().enumerate() {
        let ra = a.read::<READ>(la, ta, t);
        let rb = b.read::<READ>(lb, tb, t);
        let rc = c.read::<READ>(lc, tc, t);
        let sa = a.settle(la, ra, ia[t]);
        let sb = b.settle(lb, rb, ib[t]);
        let sc = c.settle(lc, rc, ic[t]);
        *o += a.ticked(sa);
        *o += b.ticked(sb);
        *o += c.ticked(sc);
    }
    for (string, run) in [(string_a, a), (string_b, b), (string_c, c)] {
        *string = run;
        string.dc_blocker.flush_denormals();
        string.iir_damping_filter.flush_denormals();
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
    fn new() -> Self {
        Self {
            excitation_filter: Svf::new(),
            string: KarplusString::new(),
            remaining_noise_samples: 0,
        }
    }

    /// The first half of Plaits' `StringVoice::Render`: fills `excitation`
    /// (a block long) and adds it to `aux`, then plans the string's block.
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors Plaits' StringVoice::Render"
    )]
    fn plan(
        &mut self,
        sustain: bool,
        trigger: bool,
        accent: f32,
        f0: f32,
        structure: f32,
        mut brightness: f32,
        mut damping: f32,
        excitation: &mut [f32],
        aux: &mut [f32],
        random: &mut Random,
    ) -> Ticks {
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

        let mut excited = sustain;
        if sustain {
            let dust_f = 0.00005 + 0.99995 * density * density;
            for e in excitation.iter_mut() {
                *e = random.dust(dust_f) * (8.0 - dust_f * 6.0) * accent;
            }
        } else if self.remaining_noise_samples > 0 {
            let noise_samples = self.remaining_noise_samples.min(excitation.len());
            self.remaining_noise_samples -= noise_samples;
            for e in &mut excitation[..noise_samples] {
                *e = 2.0 * random.get_float() - 1.0;
            }
            excited = true;
        }
        // Between strikes the filter rests at zero and filters silence
        // (`excitation` comes zeroed): its output would be zero, so skip it.
        if excited || !self.excitation_filter.is_at_rest() {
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
        self.string.plan(
            f0,
            non_linearity,
            brightness,
            damping,
            excitation.len(),
            random,
        )
    }
}

pub(super) struct InharmonicString {
    voices: [StringVoice; NUM_STRINGS],
    /// Each string's line, then its dispersion all-pass's, string after
    /// string.
    lines: WorkSlice,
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
            voices: std::array::from_fn(|_| StringVoice::new()),
            lines: work.allocate(NUM_STRINGS * (DELAY_LINE_SIZE + STRETCH_SIZE)),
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

        let size = out.len();
        let mut excitation = [[0.0; MAX_BLOCK_SIZE]; NUM_STRINGS];
        let ticks: [Ticks; NUM_STRINGS] = std::array::from_fn(|i| {
            self.voices[i].plan(
                // A part's trigger is always patched: no free-running string.
                false,
                rising_edge && i == self.active_string,
                c.accent,
                self.f0[i],
                c.harmonics,
                c.timbre * c.timbre,
                c.morph,
                &mut excitation[i][..size],
                aux,
                &mut self.random,
            )
        });

        let Some(mut lines) = string_lines(work.get_mut(self.lines)) else {
            return;
        };

        let read = ticks[0].read;
        let [v0, v1, v2] = &mut self.voices;
        let strings = [&mut v0.string, &mut v1.string, &mut v2.string];
        if ticks.iter().all(|t| t.every_sample && t.read == read) {
            match read {
                Read::Bridge => run_strings_as::<{ Read::Bridge as u8 }>(
                    strings,
                    &mut lines,
                    &ticks,
                    &excitation,
                    out,
                ),
                Read::Allpass => run_strings_as::<{ Read::Allpass as u8 }>(
                    strings,
                    &mut lines,
                    &ticks,
                    &excitation,
                    out,
                ),
                Read::Hermite => run_strings_as::<{ Read::Hermite as u8 }>(
                    strings,
                    &mut lines,
                    &ticks,
                    &excitation,
                    out,
                ),
                Read::Mixed => run_strings_as::<{ Read::Mixed as u8 }>(
                    strings,
                    &mut lines,
                    &ticks,
                    &excitation,
                    out,
                ),
            }
        } else {
            for (((string, lines), ticks), excitation) in strings
                .into_iter()
                .zip(&mut lines)
                .zip(&ticks)
                .zip(&excitation)
            {
                string.run(lines, ticks, &excitation[..size], out);
            }
        }
    }
}
