//! Particle noise (`synth.PARTICLE`): random clicks, from sparse crackle
//! to dense rain, each ringing a resonant filter tuned near the note
//! (main), or the bare clicks (aux). Below the middle of its range, morph
//! smears the clicks through a diffuser instead.
//!
//! Ported from `plaits/dsp/engine/particle_engine.{h,cc}` and
//! `plaits/dsp/noise/particle.h`. Copyright 2016 Emilie Gillet. MIT
//! licence; see the notice in [`crate::plaits`].

use super::diffuser::Diffuser;
use super::dsp::{min, note_to_frequency, semitones_to_ratio};
use super::filter::{Approximation, Svf};
use super::random::Random;
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer, trigger};

const NUM_PARTICLES: usize = 6;

/// One stream of clicks and the band-pass it rings.
struct Particle {
    pre_gain: f32,
    filter: Svf,
}

impl Particle {
    fn new() -> Self {
        Self {
            pre_gain: 0.0,
            filter: Svf::new(),
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors Plaits' Particle::Render"
    )]
    fn render_add(
        &mut self,
        sync: bool,
        density: f32,
        gain: f32,
        frequency: f32,
        spread: f32,
        q: f32,
        random: &mut Random,
        out: &mut [f32],
        aux: &mut [f32],
    ) {
        let mut u = random.get_float();
        if sync {
            u = density;
        }
        let mut can_randomize_frequency = true;
        for (o, a) in out.iter_mut().zip(aux.iter_mut()) {
            let mut s = 0.0;
            if u <= density {
                s = u * gain;
                if can_randomize_frequency {
                    let u = 2.0 * random.get_float() - 1.0;
                    let f = min(semitones_to_ratio(spread * u) * frequency, 0.25);
                    self.pre_gain = 0.5 / (q * f * density.sqrt()).sqrt();
                    self.filter.set_f_q(Approximation::Dirty, f, q);
                    // One cutoff for the whole block.
                    can_randomize_frequency = false;
                }
            }
            *a += s;
            *o += self.filter.band_pass(self.pre_gain * s);
            u = random.get_float();
        }
        self.filter.flush_denormals();
    }
}

pub(super) struct ParticleNoise {
    particles: [Particle; NUM_PARTICLES],
    diffuser: Diffuser,
    post_filter: Svf,
    random: Random,
}

impl ModelDsp for ParticleNoise {
    const OUT_GAIN: f32 = -2.0;
    const AUX_GAIN: f32 = 1.0;

    fn new(work: &mut WorkAllocator) -> Self {
        Self {
            particles: std::array::from_fn(|_| Particle::new()),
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
        let gain = 1.0 / density;
        let q_sqrt = semitones_to_ratio(if c.morph >= 0.5 {
            (c.morph - 0.5) * 120.0
        } else {
            0.0
        });
        let q = 0.5 + q_sqrt * q_sqrt;
        let spread = 48.0 * c.harmonics * c.harmonics;
        let raw_diffusion_sqrt = 2.0 * (c.morph - 0.5).abs();
        let raw_diffusion = raw_diffusion_sqrt * raw_diffusion_sqrt;
        let diffusion = if c.morph < 0.5 { raw_diffusion } else { 0.0 };
        let sync = params.trigger & trigger::RISING_EDGE != 0;

        out.fill(0.0);
        aux.fill(0.0);
        for particle in &mut self.particles {
            particle.render_add(
                sync,
                density,
                gain,
                f0,
                spread,
                q,
                &mut self.random,
                out,
                aux,
            );
        }

        self.post_filter
            .set_f_q(Approximation::Dirty, min(f0, 0.49), 0.5);
        for o in out.iter_mut() {
            *o = self.post_filter.low_pass(*o);
        }
        self.post_filter.flush_denormals();
        self.diffuser.process(
            0.8 * diffusion * diffusion,
            0.5 * diffusion + 0.25,
            out,
            work,
        );
    }
}
