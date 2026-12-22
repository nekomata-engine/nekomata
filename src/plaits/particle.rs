//! Particle noise (`synth.PARTICLE`): random clicks, from sparse crackle
//! to dense rain, each ringing a resonant filter tuned near the note
//! (main), or the bare clicks (aux). Below the middle of its range, morph
//! smears the clicks through a diffuser instead.
//!
//! Plaits renders each particle's clicks and band-pass in turn. The port
//! draws every particle's clicks first, in Plaits' order, then runs the
//! band-passes side by side a sample at a time ([`BandPasses`]): short
//! chains in step instead of one long one, which slow in-order cores
//! render faster and the compiler can vectorise. Each sum and filter step
//! is the C++ one, so the output still matches Plaits' recordings.
//!
//! Ported from `plaits/dsp/engine/particle_engine.{h,cc}` and
//! `plaits/dsp/noise/particle.h`. Copyright 2016 Emilie Gillet. MIT
//! licence; see the notice in [`crate::plaits`].

use super::diffuser::Diffuser;
use super::dsp::{flush_denormal, min, note_to_frequency, semitones_to_ratio};
use super::filter::{Approximation, Svf, tan};
use super::random::Random;
use super::{BlockParams, MAX_BLOCK_SIZE, ModelDsp, WorkAllocator, WorkBuffer, trigger};

const NUM_PARTICLES: usize = 6;

/// Band-passes run side by side: one per particle, padded to a whole
/// number of vectors with lanes that are never fed.
const LANES: usize = 8;

/// The band-passes' coefficients, one per lane: an `Svf`'s `g`, `r` and
/// `h`.
#[derive(Clone, Copy)]
struct Tuning {
    g: [f32; LANES],
    r: [f32; LANES],
    h: [f32; LANES],
}

impl Tuning {
    /// `Svf::set_f_q` for one lane, in the dirty approximation.
    fn set_f_q(&mut self, lane: usize, f: f32, resonance: f32) {
        let g = tan(Approximation::Dirty, f);
        let r = 1.0 / resonance;
        self.g[lane] = g;
        self.r[lane] = r;
        self.h[lane] = 1.0 / (1.0 + r * g + g * g);
    }
}

/// The particles' band-passes: stmlib's `Svf`, one per lane, laid out to
/// step together.
struct BandPasses {
    tuning: Tuning,
    state_1: [f32; LANES],
    state_2: [f32; LANES],
}

impl BandPasses {
    /// Filters at rest, tuned as `Svf::new` tunes one.
    fn new() -> Self {
        let mut tuning = Tuning {
            g: [0.0; LANES],
            r: [0.0; LANES],
            h: [0.0; LANES],
        };
        for lane in 0..LANES {
            tuning.set_f_q(lane, 0.01, 100.0);
        }
        Self {
            tuning,
            state_1: [0.0; LANES],
            state_2: [0.0; LANES],
        }
    }

    /// Band-passes `input`, a sample of every lane at a time, into `out`:
    /// the particles' outputs summed in lane order, as Plaits adds them
    /// up. Each lane takes its coefficients in `retuned` from sample
    /// `retune_at` on, and keeps them.
    fn render(
        &mut self,
        input: &[[f32; LANES]],
        retuned: &Tuning,
        retune_at: &[usize; LANES],
        out: &mut [f32],
    ) {
        let old = self.tuning;
        for (i, (x, o)) in input.iter().zip(out.iter_mut()).enumerate() {
            let mut bp = [0.0; LANES];
            for lane in 0..LANES {
                let t = if i >= retune_at[lane] { retuned } else { &old };
                let (g, r, h) = (t.g[lane], t.r[lane], t.h[lane]);
                // `Svf::process`, step for step.
                let s1 = self.state_1[lane];
                let s2 = self.state_2[lane];
                let hp = (x[lane] - r * s1 - g * s1 - s2) * h;
                let b = g * hp + s1;
                self.state_1[lane] = flush_denormal(g * hp + b);
                let lp = g * b + s2;
                self.state_2[lane] = flush_denormal(g * b + lp);
                bp[lane] = b;
            }
            let mut sum = 0.0;
            for b in &bp[..NUM_PARTICLES] {
                sum += b;
            }
            *o = sum;
        }
        self.tuning = *retuned;
    }
}

/// One block's particle settings, as Plaits' `Particle::Render` takes them.
struct ClickSettings {
    sync: bool,
    density: f32,
    gain: f32,
    frequency: f32,
    spread: f32,
    q: f32,
}

pub(super) struct ParticleNoise {
    /// Each particle's click gain into its band-pass.
    pre_gain: [f32; NUM_PARTICLES],
    filters: BandPasses,
    diffuser: Diffuser,
    post_filter: Svf,
    random: Random,
}

impl ParticleNoise {
    /// Draws every particle's clicks for a block, in Plaits' order
    /// (`Particle::Render`): adds them to `aux`, writes each lane's
    /// band-pass input to `input`, and the cutoff a particle's first click
    /// picks to `retuned`, from that sample on (`retune_at`).
    fn draw_clicks(
        &mut self,
        settings: &ClickSettings,
        input: &mut [[f32; LANES]],
        retuned: &mut Tuning,
        retune_at: &mut [usize; LANES],
        aux: &mut [f32],
    ) {
        let ClickSettings {
            sync,
            density,
            gain,
            frequency,
            spread,
            q,
        } = *settings;
        for (p, pre_gain) in self.pre_gain.iter_mut().enumerate() {
            let mut u = self.random.get_float();
            if sync {
                u = density;
            }
            let mut can_randomize_frequency = true;
            for (i, (x, a)) in input.iter_mut().zip(aux.iter_mut()).enumerate() {
                let mut s = 0.0;
                if u <= density {
                    s = u * gain;
                    if can_randomize_frequency {
                        let u = 2.0 * self.random.get_float() - 1.0;
                        let f = min(semitones_to_ratio(spread * u) * frequency, 0.25);
                        *pre_gain = 0.5 / (q * f * density.sqrt()).sqrt();
                        retuned.set_f_q(p, f, q);
                        retune_at[p] = i;
                        // One cutoff for the whole block.
                        can_randomize_frequency = false;
                    }
                }
                *a += s;
                x[p] = *pre_gain * s;
                u = self.random.get_float();
            }
        }
    }
}

impl ModelDsp for ParticleNoise {
    const OUT_GAIN: f32 = -2.0;
    const AUX_GAIN: f32 = 1.0;

    fn new(work: &mut WorkAllocator) -> Self {
        Self {
            pre_gain: [0.0; NUM_PARTICLES],
            filters: BandPasses::new(),
            diffuser: Diffuser::new(work),
            post_filter: Svf::new(),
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
        let f0 = note_to_frequency(c.note);
        let density_sqrt = note_to_frequency(60.0 + c.timbre * c.timbre * 72.0);
        let density = density_sqrt * density_sqrt * (1.0 / NUM_PARTICLES as f32);
        let q_sqrt = semitones_to_ratio(if c.morph >= 0.5 {
            (c.morph - 0.5) * 120.0
        } else {
            0.0
        });
        let raw_diffusion_sqrt = 2.0 * (c.morph - 0.5).abs();
        let raw_diffusion = raw_diffusion_sqrt * raw_diffusion_sqrt;
        let diffusion = if c.morph < 0.5 { raw_diffusion } else { 0.0 };
        let settings = ClickSettings {
            sync: params.trigger & trigger::RISING_EDGE != 0,
            density,
            gain: 1.0 / density,
            frequency: f0,
            spread: 48.0 * c.harmonics * c.harmonics,
            q: 0.5 + q_sqrt * q_sqrt,
        };

        let n = out.len();
        let mut input = [[0.0; LANES]; MAX_BLOCK_SIZE];
        let input = &mut input[..n];
        let mut retuned = self.filters.tuning;
        let mut retune_at = [n; LANES];
        aux.fill(0.0);
        self.draw_clicks(&settings, input, &mut retuned, &mut retune_at, aux);
        self.filters.render(input, &retuned, &retune_at, out);

        self.post_filter
            .set_f_q(Approximation::Dirty, min(f0, 0.49), 0.5);
        for o in out.iter_mut() {
            *o = self.post_filter.low_pass(*o);
        }
        self.diffuser.process(
            0.8 * diffusion * diffusion,
            0.5 * diffusion + 0.25,
            out,
            work,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_by_side_band_passes_sum_what_one_svf_per_particle_renders() {
        let mut bank = BandPasses::new();
        let mut svfs = [Svf::new(); NUM_PARTICLES];
        let mut expected = [0.0f32; 2 * MAX_BLOCK_SIZE];
        let mut out = [0.0f32; 2 * MAX_BLOCK_SIZE];
        for block in 0..2 {
            // Clicks on a few samples; each particle retunes at its own one.
            let mut input = [[0.0; LANES]; MAX_BLOCK_SIZE];
            let mut retuned = bank.tuning;
            let mut retune_at = [MAX_BLOCK_SIZE; LANES];
            for p in 0..NUM_PARTICLES {
                let at = (3 * p + block) % MAX_BLOCK_SIZE;
                let f = 0.01 + 0.03 * p as f32;
                let q = 2.0 + block as f32;
                retuned.set_f_q(p, f, q);
                retune_at[p] = at;
                input[at][p] = 0.5;
                input[(at + 5) % MAX_BLOCK_SIZE][p] = -0.25;
            }
            let range = block * MAX_BLOCK_SIZE..(block + 1) * MAX_BLOCK_SIZE;
            bank.render(&input, &retuned, &retune_at, &mut out[range.clone()]);
            for (i, e) in expected[range].iter_mut().enumerate() {
                for (p, svf) in svfs.iter_mut().enumerate() {
                    if i == retune_at[p] {
                        let f = 0.01 + 0.03 * p as f32;
                        svf.set_f_q(Approximation::Dirty, f, 2.0 + block as f32);
                    }
                    *e += svf.band_pass(input[i][p]);
                }
            }
        }
        assert_eq!(out, expected);
    }
}
