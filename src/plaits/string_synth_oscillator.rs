//! A divide-down organ voice: saws and squares at four octaves from one
//! phase counter.
//!
//! Ported from `plaits/dsp/oscillator/string_synth_oscillator.h`. Copyright
//! 2016 Emilie Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::dsp::{ParameterInterpolator, next_blep_sample, this_blep_sample};

/// Mixes seven band-limited waves, in registration order: saw 8', square
/// 8', saw 4', square 4', saw 2', square 2', saw 1'. The squares come from
/// differences of saws an octave apart. Plaits' `StringSynthOscillator`.
pub(super) struct StringSynthOscillator {
    phase: f32,
    next_sample: f32,
    segment: i32,

    frequency: f32,
    saw_8_gain: f32,
    saw_4_gain: f32,
    saw_2_gain: f32,
    saw_1_gain: f32,
}

impl StringSynthOscillator {
    pub(super) fn new() -> Self {
        Self {
            phase: 0.0,
            next_sample: 0.0,
            segment: 0,
            frequency: 0.001,
            saw_8_gain: 0.0,
            saw_4_gain: 0.0,
            saw_2_gain: 0.0,
            saw_1_gain: 0.0,
        }
    }

    /// Adds `out.len()` samples at `gain` to `out`, the seven waves mixed by
    /// the first seven `unshifted_registration` levels.
    pub(super) fn render(
        &mut self,
        frequency: f32,
        unshifted_registration: &[f32],
        gain: f32,
        out: &mut [f32],
    ) {
        let mut frequency = frequency * 8.0;

        // Very high notes play shifted down an octave or two, on the
        // registration's higher footages.
        let mut shift = 0;
        while frequency > 0.5 {
            shift += 2;
            frequency *= 0.5;
        }
        // Too high to play at all.
        if shift >= 8 {
            return;
        }

        let mut registration = [0.0; 7];
        registration[shift..].copy_from_slice(&unshifted_registration[..7 - shift]);

        let size = out.len();
        let mut fm = ParameterInterpolator::new(self.frequency, frequency, size);
        let mut saw_8_gain_modulation = ParameterInterpolator::new(
            self.saw_8_gain,
            (registration[0] + 2.0 * registration[1]) * gain,
            size,
        );
        let mut saw_4_gain_modulation = ParameterInterpolator::new(
            self.saw_4_gain,
            (registration[2] - registration[1] + 2.0 * registration[3]) * gain,
            size,
        );
        let mut saw_2_gain_modulation = ParameterInterpolator::new(
            self.saw_2_gain,
            (registration[4] - registration[3] + 2.0 * registration[5]) * gain,
            size,
        );
        let mut saw_1_gain_modulation = ParameterInterpolator::new(
            self.saw_1_gain,
            (registration[6] - registration[5]) * gain,
            size,
        );

        let mut phase = self.phase;
        let mut next_sample = self.next_sample;
        let mut segment = self.segment;
        for o in out.iter_mut() {
            let mut this_sample = next_sample;
            next_sample = 0.0;

            let frequency = fm.next();
            let saw_8_gain = saw_8_gain_modulation.next();
            let saw_4_gain = saw_4_gain_modulation.next();
            let saw_2_gain = saw_2_gain_modulation.next();
            let saw_1_gain = saw_1_gain_modulation.next();

            phase += frequency;
            let mut next_segment = phase as i32;
            if next_segment != segment {
                let mut discontinuity = 0.0;
                if next_segment == 8 {
                    phase -= 8.0;
                    next_segment -= 8;
                    discontinuity -= saw_8_gain;
                }
                if (next_segment & 3) == 0 {
                    discontinuity -= saw_4_gain;
                }
                if (next_segment & 1) == 0 {
                    discontinuity -= saw_2_gain;
                }
                discontinuity -= saw_1_gain;
                if discontinuity != 0.0 {
                    let fraction = phase - next_segment as f32;
                    let t = fraction / frequency;
                    this_sample += this_blep_sample(t) * discontinuity;
                    next_sample += next_blep_sample(t) * discontinuity;
                }
            }
            segment = next_segment;

            next_sample += (phase - 4.0) * saw_8_gain * 0.125;
            next_sample += (phase - (segment & 4) as f32 - 2.0) * saw_4_gain * 0.25;
            next_sample += (phase - (segment & 6) as f32 - 1.0) * saw_2_gain * 0.5;
            next_sample += (phase - (segment & 7) as f32 - 0.5) * saw_1_gain;
            *o += 2.0 * this_sample;
        }
        self.next_sample = next_sample;
        self.phase = phase;
        self.segment = segment;
        self.frequency = fm.value();
        self.saw_8_gain = saw_8_gain_modulation.value();
        self.saw_4_gain = saw_4_gain_modulation.value();
        self.saw_2_gain = saw_2_gain_modulation.value();
        self.saw_1_gain = saw_1_gain_modulation.value();
    }
}
