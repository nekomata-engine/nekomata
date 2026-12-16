//! Waveshaping (`synth.WAVESHAPING`): a triangle bent by a waveshaper and
//! then folded. Morph skews the triangle toward a ramp, harmonics picks
//! the waveshaper's curve, timbre how hard the folder folds. The aux output
//! folds a sine differently.
//!
//! Ported from `plaits/dsp/engine/waveshaping_engine.{h,cc}`. Copyright 2016
//! Emilie Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::dsp::{
    ParameterInterpolator, constrain, integral_fractional, interpolate_hermite, note_to_frequency,
};
use super::oscillator::{Oscillator, OscillatorShape};
use super::resources::{
    LUT_FOLD, LUT_FOLD_2, LUT_WS_BUMP, LUT_WS_DOUBLE_BUMP, LUT_WS_INVERSE_SIN, LUT_WS_INVERSE_TAN,
    LUT_WS_LINEAR,
};
use super::sine_oscillator::sine;
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer};

/// The waveshaper curves harmonics sweeps through.
static WAVESHAPERS: [&[i16; 257]; 5] = [
    &LUT_WS_INVERSE_TAN,
    &LUT_WS_INVERSE_SIN,
    &LUT_WS_LINEAR,
    &LUT_WS_BUMP,
    &LUT_WS_DOUBLE_BUMP,
];

pub(super) struct Waveshaping {
    slope: Oscillator,
    triangle: Oscillator,
    previous_shape: f32,
    previous_wavefolder_gain: f32,
    previous_overtone_gain: f32,
}

/// How much of a control's range to keep so a waveform of `order`
/// harmonics at `f0 * harmonics` doesn't alias.
fn tame(f0: f32, harmonics: f32, order: f32) -> f32 {
    let f0 = f0 * harmonics;
    let max_f = 0.5 / order;
    let max_amount = constrain(1.0 - (f0 - max_f) / (0.5 - max_f), 0.0, 1.0);
    max_amount * max_amount * max_amount
}

impl ModelDsp for Waveshaping {
    const OUT_GAIN: f32 = 0.7;
    const AUX_GAIN: f32 = 0.6;

    fn new(_work: &mut WorkAllocator) -> Self {
        Self {
            slope: Oscillator::new(),
            triangle: Oscillator::new(),
            previous_shape: 0.0,
            previous_wavefolder_gain: 0.0,
            previous_overtone_gain: 0.0,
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
        let size = out.len();
        let f0 = note_to_frequency(c.note);
        let pw = c.morph * 0.45 + 0.5;

        // Start from a band-limited slope.
        self.slope.render(OscillatorShape::Slope, f0, pw, out);
        self.triangle.render(OscillatorShape::Slope, f0, 0.5, aux);

        // Estimate how rich the spectrum is, and narrow the waveshaper's
        // range to match.
        let slope = 3.0 + (c.morph - 0.5).abs() * 5.0;
        let shape_amount = (c.harmonics - 0.5).abs() * 2.0;
        let shape_amount_attenuation = tame(f0, slope, 16.0);
        let wavefolder_gain = c.timbre;
        let wavefolder_gain_attenuation = tame(
            f0,
            slope * (3.0 + shape_amount * shape_amount_attenuation * 5.0),
            12.0,
        );

        let mut shape_modulation = ParameterInterpolator::new(
            self.previous_shape,
            0.5 + (c.harmonics - 0.5) * shape_amount_attenuation,
            size,
        );
        let mut wf_gain_modulation = ParameterInterpolator::new(
            self.previous_wavefolder_gain,
            0.03 + 0.46 * wavefolder_gain * wavefolder_gain_attenuation,
            size,
        );
        let overtone_gain = c.timbre * (2.0 - c.timbre);
        let mut overtone_gain_modulation = ParameterInterpolator::new(
            self.previous_overtone_gain,
            overtone_gain * (2.0 - overtone_gain),
            size,
        );

        for (o, a) in out.iter_mut().zip(aux.iter_mut()) {
            let (shape_integral, shape_fractional) =
                integral_fractional(shape_modulation.next() * 3.9999);
            let shape_1 = WAVESHAPERS[shape_integral as usize];
            let shape_2 = WAVESHAPERS[shape_integral as usize + 1];

            let (ws_integral, ws_fractional) = integral_fractional(127.0 * *o + 128.0);
            let ws = (ws_integral & 255) as usize;

            let x0 = f32::from(shape_1[ws]) / 32768.0;
            let x1 = f32::from(shape_1[ws + 1]) / 32768.0;
            let x = x0 + (x1 - x0) * ws_fractional;

            let y0 = f32::from(shape_2[ws]) / 32768.0;
            let y1 = f32::from(shape_2[ws + 1]) / 32768.0;
            let y = y0 + (y1 - y0) * ws_fractional;

            let mix = x + (y - x) * shape_fractional;
            let index = mix * wf_gain_modulation.next() + 0.5;
            let fold = interpolate_hermite(&LUT_FOLD, index, 512.0);
            let fold_2 = -interpolate_hermite(&LUT_FOLD_2, index, 512.0);

            let sine = sine(*a * 0.25 + 0.5);
            *o = fold;
            *a = sine + (fold_2 - sine) * overtone_gain_modulation.next();
        }
        self.previous_shape = shape_modulation.value();
        self.previous_wavefolder_gain = wf_gain_modulation.value();
        self.previous_overtone_gain = overtone_gain_modulation.value();
    }
}
