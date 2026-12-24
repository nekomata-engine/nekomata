//! Ride cymbal (`synth.RIDE`): a stick's ping over a metallic wash (main),
//! or the wash alone (aux). nekomata's own model (ADR 0037), not one of
//! Plaits'.
//!
//! Six square waves at inharmonic ratios, as an analog drum machine makes
//! its metal, are blended with noise and split into three bands. Each band
//! fades at its own rate, the high ones first, so the wash starts as a burst
//! of sizzle and darkens as it rings, which one envelope over the whole
//! sound can't do. The **ping** is three inharmonic sines that stand clear
//! of it.
//!
//! Struck on every note-on, it decays on its own.

use super::dsp::{
    ParameterInterpolator, SAMPLE_RATE_HZ, flush_denormal, min, note_to_frequency,
    semitones_to_ratio, soft_clip,
};
use super::filter::{Approximation, Svf};
use super::random::Random;
use super::sine_oscillator::sine;
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer, trigger};

/// The squares' pitches, as ratios of the note: no two make a simple
/// interval, so their harmonics crowd into a metallic hiss.
const METAL_RATIOS: [f32; 6] = [1.0, 1.483, 1.8, 2.546, 2.63, 3.897];

/// Brings the squares up to the noise's level: most of their energy lies
/// under the bands.
const METAL_LEVEL: f32 = 1.9;

/// The ping's partials, as ratios of the note, and their levels. At middle
/// C they sit between 2 and 5 kHz, where a stick on a ride rings.
const PING_RATIOS: [f32; 3] = [9.13, 13.71, 19.37];
const PING_LEVELS: [f32; 3] = [0.37, 0.24, 0.13];

/// The bands: low, middle and high.
const BANDS: usize = 3;
/// The high-pass ahead of the bands, in Hz: it keeps the squares' own low
/// notes out, which would drone under the metal.
const RUMBLE_HZ: f32 = 3_200.0;
/// Each band's frequency in Hz: the low band is all that lies below its own,
/// the middle one is centred on it, the high one is all that lies above.
const BAND_HZ: [f32; BANDS] = [3_600.0, 6_000.0, 9_500.0];
/// Each band's resonance.
const BAND_Q: [f32; BANDS] = [0.7, 1.6, 0.7];
/// How long each band rings, against the low one.
const BAND_DECAY: [f32; BANDS] = [1.0, 0.65, 0.4];
/// Brings the bands to a like level at a middle timbre.
const BAND_LEVEL: [f32; BANDS] = [2.1, 1.35, 1.05];

/// The low band's time constant at a morph of 0, in seconds: a choke.
const SHORTEST_S: f32 = 0.03;
/// How far morph lengthens it, in octaves.
const DECAY_OCTAVES: f32 = 5.2;
/// The stick's burst over the middle and high bands: its time constant in
/// seconds, and its level against the wash.
const STRIKE_S: f32 = 0.008;
const STRIKE_LEVEL: f32 = 0.5;
/// How far a band's fade is flattened at its top, so the wash holds up for a
/// moment behind the strike. It bends the level, not the sound: clipping the
/// sound would put back the highs the split takes out.
const HOLD: f32 = 2.0;
/// The wash's level under the ping, against its level alone on aux.
const WASH_UNDER_PING: f32 = 0.5;

/// The factor a level falls by each sample to fade with time constant
/// `seconds`.
fn decay_per_sample(seconds: f32) -> f32 {
    1.0 - 1.0 / (seconds * SAMPLE_RATE_HZ)
}

pub(super) struct Ride {
    metal_phase: [u32; 6],
    random: Random,
    rumble: Svf,
    bands: [Svf; BANDS],
    /// Each band's level as it fades.
    wash: [f32; BANDS],
    strike: f32,
    ping: f32,
    ping_phase: [f32; 3],
    noisiness: f32,
    band_gain: [f32; BANDS],
}

impl ModelDsp for Ride {
    const OUT_GAIN: f32 = 0.8;
    const AUX_GAIN: f32 = 0.8;
    const ALREADY_ENVELOPED: bool = true;

    fn new(_work: &mut WorkAllocator) -> Self {
        let mut bands = [Svf::new(), Svf::new(), Svf::new()];
        for ((band, hz), q) in bands.iter_mut().zip(BAND_HZ).zip(BAND_Q) {
            band.set_f_q(Approximation::Accurate, hz / SAMPLE_RATE_HZ, q);
        }
        let mut rumble = Svf::new();
        rumble.set_f_q(Approximation::Accurate, RUMBLE_HZ / SAMPLE_RATE_HZ, 0.7);
        Self {
            metal_phase: [0; 6],
            random: Random::new(),
            rumble,
            bands,
            wash: [0.0; BANDS],
            strike: 0.0,
            ping: 0.0,
            ping_phase: [0.0; 3],
            noisiness: 0.0,
            band_gain: [0.0; BANDS],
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
        let ring = SHORTEST_S * semitones_to_ratio(c.morph * DECAY_OCTAVES * 12.0);

        // Timbre leans from the low band to the high one, and the middle
        // band stays.
        let band_gain = [
            BAND_LEVEL[0] * (1.0 - c.timbre).sqrt(),
            BAND_LEVEL[1] * 0.7,
            BAND_LEVEL[2] * c.timbre.sqrt(),
        ];

        if params.trigger & trigger::RISING_EDGE != 0 {
            let level = 0.3 + 0.7 * c.accent;
            self.wash = [level; BANDS];
            self.strike = level * STRIKE_LEVEL;
            self.ping = level;
            self.ping_phase = [0.0; 3];
            // A new hit starts on its own settings, not a glide to them.
            self.band_gain = band_gain;
            self.noisiness = c.harmonics;
        }

        let size = out.len();
        let mut noisiness = ParameterInterpolator::new(self.noisiness, c.harmonics, size);
        let mut gains: [_; BANDS] = std::array::from_fn(|i| {
            ParameterInterpolator::new(self.band_gain[i], band_gain[i], size)
        });
        let wash_decay = BAND_DECAY.map(|share| decay_per_sample(ring * share));
        let strike_decay = decay_per_sample(STRIKE_S);
        let ping_decay = decay_per_sample(0.04 + ring * 0.35);

        let metal_step =
            METAL_RATIOS.map(|ratio| (min(f0 * ratio, 0.499) * 4_294_967_296.0) as u32);
        // A partial too high to play stays silent rather than folding back.
        let ping_step = PING_RATIOS.map(|ratio| f0 * ratio);
        let ping_level: [f32; 3] = std::array::from_fn(|i| {
            if ping_step[i] < 0.45 {
                PING_LEVELS[i]
            } else {
                0.0
            }
        });

        for (out, aux) in out.iter_mut().zip(aux.iter_mut()) {
            let mut high = 0;
            for (phase, step) in self.metal_phase.iter_mut().zip(metal_step) {
                *phase = phase.wrapping_add(step);
                high += *phase >> 31;
            }
            let metal = (high as f32 / 3.0 - 1.0) * METAL_LEVEL;
            let noise = 2.0 * self.random.get_float() - 1.0;
            let source = self
                .rumble
                .high_pass(metal + noisiness.next() * (noise - metal));

            // Where two neighbours meet, their phases are opposed: the middle
            // band is turned over so they add up instead of leaving a hole.
            let split = [
                self.bands[0].low_pass(source),
                -self.bands[1].band_pass(source),
                self.bands[2].high_pass(source),
            ];
            self.strike *= strike_decay;
            let mut wash = 0.0;
            for i in 0..BANDS {
                self.wash[i] *= wash_decay[i];
                let strike = if i == 0 { 0.0 } else { self.strike };
                wash += split[i] * gains[i].next() * (soft_clip(self.wash[i] * HOLD) + strike);
            }

            let wash = soft_clip(wash);

            self.ping *= ping_decay;
            let mut ping = 0.0;
            for i in 0..3 {
                self.ping_phase[i] += ping_step[i];
                self.ping_phase[i] -= self.ping_phase[i].floor();
                ping += ping_level[i] * sine(self.ping_phase[i]);
            }

            *out = wash * WASH_UNDER_PING + ping * self.ping;
            *aux = wash;
        }

        self.noisiness = noisiness.value();
        self.band_gain = std::array::from_fn(|i| gains[i].value());
        self.wash = self.wash.map(flush_denormal);
        self.strike = flush_denormal(self.strike);
        self.ping = flush_denormal(self.ping);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plaits::{Controls, Model, ModelSettings, PartRenderer};

    const PINGED: usize = 0;
    const WASH: usize = 1;
    const SECOND: usize = SAMPLE_RATE_HZ as usize;

    /// One output of a ride struck once at middle C, `seconds` long.
    fn strike(harmonics: f32, timbre: f32, morph: f32, output: usize, seconds: f32) -> Vec<f32> {
        let mut part = Box::new(PartRenderer::new());
        part.start_note(&ModelSettings {
            model: Model::Ride,
            harmonics,
            timbre,
            morph,
            dx7: Default::default(),
            words: None,
        });
        let controls = Controls {
            note: 60.0,
            harmonics,
            timbre,
            morph,
            accent: 0.8,
        };
        (0..(seconds * SECOND as f32) as usize)
            .map(|_| <[f32; 2]>::from(part.next_sample(true, || controls))[output])
            .collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt()
    }

    /// `x`'s level in a narrow band around `hz`.
    fn band(x: &[f32], hz: f32) -> f32 {
        let mut filter = Svf::new();
        filter.set_f_q(Approximation::Accurate, hz / SAMPLE_RATE_HZ, 6.0);
        rms(&x.iter().map(|&s| filter.band_pass(s)).collect::<Vec<_>>())
    }

    /// How bright `x` is: its level above 9 kHz against that below 5 kHz.
    fn brightness(x: &[f32]) -> f32 {
        let at = |hz: f32| {
            let mut filter = Svf::new();
            filter.set_f_q(Approximation::Accurate, hz / SAMPLE_RATE_HZ, 0.7);
            filter
        };
        let (mut above, mut below) = (at(9_000.0), at(5_000.0));
        let high: Vec<f32> = x.iter().map(|&s| above.high_pass(s)).collect();
        let low: Vec<f32> = x.iter().map(|&s| below.low_pass(s)).collect();
        rms(&high) / rms(&low)
    }

    /// Seconds until `x` stays 40 dB under its loudest 10 ms.
    fn ring(x: &[f32]) -> f32 {
        let levels: Vec<f32> = x.chunks(SECOND / 100).map(rms).collect();
        let loudest = levels.iter().copied().fold(0.0, f32::max);
        let last = levels.iter().rposition(|l| *l > loudest * 0.01).unwrap();
        last as f32 / 100.0
    }

    #[test]
    fn the_wash_darkens_as_it_rings() {
        let x = strike(0.5, 0.5, 0.8, WASH, 1.5);
        let early = brightness(&x[SECOND / 10..SECOND * 3 / 10]);
        let late = brightness(&x[SECOND * 12 / 10..SECOND * 14 / 10]);
        assert!(late < early * 0.5, "from {early} to {late}");
    }

    #[test]
    fn timbre_goes_from_dark_to_bright() {
        let at = |timbre| brightness(&strike(0.5, timbre, 0.8, WASH, 0.5));
        let (dark, middle, bright) = (at(0.0), at(0.5), at(1.0));
        assert!(dark * 1.5 < middle, "{dark} to {middle}");
        assert!(middle * 1.5 < bright, "{middle} to {bright}");
    }

    #[test]
    fn morph_goes_from_a_choke_to_a_long_ring() {
        let choke = ring(&strike(0.5, 0.5, 0.0, WASH, 1.0));
        let middle = ring(&strike(0.5, 0.5, 0.5, WASH, 3.0));
        let long = ring(&strike(0.5, 0.5, 1.0, WASH, 8.0));
        assert!((0.05..0.25).contains(&choke), "a choke rings {choke} s");
        assert!((0.4..1.5).contains(&middle), "the middle rings {middle} s");
        assert!((3.0..7.0).contains(&long), "the longest rings {long} s");
    }

    #[test]
    fn harmonics_goes_from_metal_to_noise_at_a_like_level() {
        // The squares repeat their peaks and dips from one moment to the
        // next; noise doesn't. Compare neighbouring narrow bands.
        let uneven = |x: &[f32]| {
            let levels: Vec<f32> = (0..40)
                .map(|i| {
                    let mut filter = Svf::new();
                    let hz = 4_000.0 + 50.0 * i as f32;
                    filter.set_f_q(Approximation::Accurate, hz / SAMPLE_RATE_HZ, 200.0);
                    rms(&x.iter().map(|&s| filter.band_pass(s)).collect::<Vec<_>>())
                })
                .collect();
            let loudest = levels.iter().copied().fold(0.0, f32::max);
            loudest / (levels.iter().sum::<f32>() / levels.len() as f32)
        };
        let metal = strike(0.0, 0.5, 1.0, WASH, 1.0);
        let noise = strike(1.0, 0.5, 1.0, WASH, 1.0);
        let (metal_peaks, noise_peaks) = (uneven(&metal), uneven(&noise));
        assert!(
            metal_peaks > noise_peaks * 1.3,
            "metal {metal_peaks}, noise {noise_peaks}"
        );
        let louder = rms(&noise) / rms(&metal);
        assert!(
            (0.5..2.0).contains(&louder),
            "noise is {louder} times metal"
        );
    }

    #[test]
    fn the_ping_stands_clear_of_the_wash() {
        let ping = 261.63 * PING_RATIOS[0];
        let clear = |output| {
            let x = &strike(0.3, 0.5, 0.7, output, 0.3);
            band(x, ping) / band(x, 9_000.0)
        };
        let (wash, pinged) = (clear(WASH), clear(PINGED));
        assert!(pinged > wash * 4.0, "wash {wash}, pinged {pinged}");
    }

    #[test]
    fn it_stays_finite_and_within_full_scale_at_every_corner() {
        for corner in 0..8 {
            let at = |bit: i32| (corner >> bit & 1) as f32;
            for output in [PINGED, WASH] {
                let x = strike(at(0), at(1), at(2), output, 0.5);
                assert!(
                    x.iter().all(|s| s.is_finite() && s.abs() < 1.0),
                    "corner {corner:03b}, output {output}"
                );
            }
        }
    }
}
