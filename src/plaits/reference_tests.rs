//! Each model against Plaits itself: a [`PartRenderer`] plays the settings
//! a reference recording was made with, and its output must match the
//! recording sample for sample within [`TOLERANCE`].
//!
//! The recordings in `tests/fixtures/plaits/` are Plaits' own C++ models
//! rendered at 48 kHz in 12-sample blocks by `scripts/plaits-ref`; `just
//! plaits-fixtures <eurorack>` re-records them. Each is raw little-endian
//! `f32`, `[out, aux]` per frame, before Plaits' output gains and
//! limiter.

use super::filter::Limiter;
use super::{BLOCK_SIZE, Controls, Model, PartRenderer};

/// Largest difference allowed between the port and Plaits, on samples of
/// about `-1.0..=1.0`. The port mirrors the C++ operation for operation and
/// matches bit for bit on x86-64; the margin absorbs a compiler reordering
/// float math on another target, still far below 16-bit resolution (3e-5).
const TOLERANCE: f32 = 1e-5;

/// One reference recording and the settings it was made with. Keep in step
/// with the `plaits-fixtures` recipe in the justfile.
struct Reference {
    file: &'static str,
    model: Model,
    note: f32,
    harmonics: f32,
    timbre: f32,
    morph: f32,
    accent: f32,
    /// How long the note is held, from the first sample (`--gate-off-ms`).
    gate_ms: f32,
}

const REFERENCES: &[Reference] = &[
    Reference {
        file: "va_a3.f32",
        model: Model::Va,
        note: 57.0,
        harmonics: 0.3,
        timbre: 0.6,
        morph: 0.4,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "va_a2_sync.f32",
        model: Model::Va,
        note: 45.0,
        harmonics: 0.85,
        timbre: 0.9,
        morph: 0.75,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "va_vcf_a2.f32",
        model: Model::VaVcf,
        note: 45.0,
        harmonics: 0.2,
        timbre: 0.55,
        morph: 0.3,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "va_vcf_e3_resonant.f32",
        model: Model::VaVcf,
        note: 52.0,
        harmonics: 0.85,
        timbre: 0.4,
        morph: 0.9,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "pd_a3.f32",
        model: Model::PhaseDistortion,
        note: 57.0,
        harmonics: 0.3,
        timbre: 0.6,
        morph: 0.4,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "pd_c3_pulse.f32",
        model: Model::PhaseDistortion,
        note: 48.0,
        harmonics: 0.75,
        timbre: 0.9,
        morph: 0.85,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "wave_terrain_a3.f32",
        model: Model::WaveTerrain,
        note: 57.0,
        harmonics: 0.3,
        timbre: 0.6,
        morph: 0.4,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "wave_terrain_c2_wavetable.f32",
        model: Model::WaveTerrain,
        note: 36.0,
        harmonics: 0.9,
        timbre: 0.95,
        morph: 0.97,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "wave_terrain_g3_wavetable.f32",
        model: Model::WaveTerrain,
        note: 55.0,
        harmonics: 0.72,
        timbre: 0.8,
        morph: 0.1,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "wave_terrain_e2_folds.f32",
        model: Model::WaveTerrain,
        note: 40.0,
        harmonics: 0.02,
        timbre: 0.9,
        morph: 0.6,
        accent: 0.8,
        gate_ms: 100.0,
    },
    // Chiptune plays its chord whatever the gate does, as Plaits does with
    // its trigger unpatched; recorded with `--trigger none`.
    Reference {
        file: "chiptune_a3.f32",
        model: Model::Chiptune,
        note: 57.0,
        harmonics: 0.3,
        timbre: 0.6,
        morph: 0.4,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "chiptune_c3_inverted.f32",
        model: Model::Chiptune,
        note: 48.0,
        harmonics: 0.8,
        timbre: 0.85,
        morph: 0.9,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "string_machine_a3.f32",
        model: Model::StringMachine,
        note: 57.0,
        harmonics: 0.3,
        timbre: 0.6,
        morph: 0.4,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "string_machine_c2_organ.f32",
        model: Model::StringMachine,
        note: 36.0,
        harmonics: 0.75,
        timbre: 0.15,
        morph: 0.85,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "string_machine_c6_high.f32",
        model: Model::StringMachine,
        note: 84.0,
        harmonics: 0.95,
        timbre: 0.9,
        morph: 0.6,
        accent: 0.8,
        gate_ms: 100.0,
    },
    // Speech's harmonics is a third of Plaits' (see the justfile).
    Reference {
        file: "waveshaping_a3.f32",
        model: Model::Waveshaping,
        note: 57.0,
        harmonics: 0.3,
        timbre: 0.6,
        morph: 0.4,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "waveshaping_a2_folded.f32",
        model: Model::Waveshaping,
        note: 45.0,
        harmonics: 0.8,
        timbre: 0.9,
        morph: 0.7,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "fm2_a3.f32",
        model: Model::Fm2,
        note: 57.0,
        harmonics: 0.3,
        timbre: 0.6,
        morph: 0.4,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "fm2_a2_feedback.f32",
        model: Model::Fm2,
        note: 45.0,
        harmonics: 0.7,
        timbre: 0.8,
        morph: 0.8,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "formant_a3.f32",
        model: Model::Formant,
        note: 57.0,
        harmonics: 0.3,
        timbre: 0.6,
        morph: 0.4,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "formant_a2.f32",
        model: Model::Formant,
        note: 45.0,
        harmonics: 0.7,
        timbre: 0.3,
        morph: 0.8,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "additive_a3.f32",
        model: Model::Additive,
        note: 57.0,
        harmonics: 0.3,
        timbre: 0.6,
        morph: 0.4,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "additive_a2_bumps.f32",
        model: Model::Additive,
        note: 45.0,
        harmonics: 0.8,
        timbre: 0.3,
        morph: 0.7,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "wavetable_a3.f32",
        model: Model::Wavetable,
        note: 57.0,
        harmonics: 0.3,
        timbre: 0.6,
        morph: 0.4,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "wavetable_a2_quantized.f32",
        model: Model::Wavetable,
        note: 45.0,
        harmonics: 0.8,
        timbre: 0.3,
        morph: 0.7,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "chords_a3.f32",
        model: Model::Chords,
        note: 57.0,
        harmonics: 0.3,
        timbre: 0.6,
        morph: 0.4,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "chords_a2_wavetable.f32",
        model: Model::Chords,
        note: 45.0,
        harmonics: 0.8,
        timbre: 0.3,
        morph: 0.7,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "speech_a3_naive_sam.f32",
        model: Model::Speech,
        note: 57.0,
        harmonics: 0.375,
        timbre: 0.6,
        morph: 0.4,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "speech_d3_sam_lpc.f32",
        model: Model::Speech,
        note: 50.0,
        harmonics: 0.75,
        timbre: 0.3,
        morph: 0.7,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "speech_a2_lpc.f32",
        model: Model::Speech,
        note: 45.0,
        harmonics: 1.0,
        timbre: 0.5,
        morph: 0.5,
        accent: 0.8,
        gate_ms: 100.0,
    },
];

/// The recording's `[out, aux]` frames.
fn load(file: &str) -> Vec<(f32, f32)> {
    let path = format!(
        "{}/tests/fixtures/plaits/{file}",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let (frames, rest) = bytes.as_chunks::<8>();
    assert!(rest.is_empty(), "{path}: not whole [out, aux] frames");
    frames
        .iter()
        .map(|f| {
            let out = f32::from_le_bytes([f[0], f[1], f[2], f[3]]);
            let aux = f32::from_le_bytes([f[4], f[5], f[6], f[7]]);
            (out, aux)
        })
        .collect()
}

/// A recorded output channel after its gain, as Plaits' voice applies it:
/// a positive gain scales, a negative one drives a [`Limiter`] from the
/// first sample.
fn post_process(mut channel: Vec<f32>, gain: f32) -> Vec<f32> {
    if gain < 0.0 {
        let mut limiter = Limiter::new();
        for block in channel.chunks_mut(BLOCK_SIZE) {
            limiter.process(-gain, block);
        }
    } else {
        for s in &mut channel {
            *s *= gain;
        }
    }
    channel
}

/// What the port plays for `r`, `frames` long, after the model's output
/// gains.
fn render(r: &Reference, frames: usize) -> Vec<(f32, f32)> {
    let mut part = Box::new(PartRenderer::new());
    part.start(r.model);
    let controls = Controls {
        note: r.note,
        harmonics: r.harmonics,
        timbre: r.timbre,
        morph: r.morph,
        accent: r.accent,
    };
    // Plaits samples the gate once per block, at the block's first sample.
    let gate_samples = (r.gate_ms * 1e-3 * crate::synth::SAMPLE_RATE as f32) as usize;
    (0..frames)
        .map(|i| {
            let block_start = i - i % BLOCK_SIZE;
            part.next_sample(block_start < gate_samples, || controls)
        })
        .collect()
}

#[test]
fn every_model_matches_its_plaits_reference_recording() {
    for r in REFERENCES {
        let (out_gain, aux_gain) = PartRenderer::gains(r.model);
        let (out, aux): (Vec<f32>, Vec<f32>) = load(r.file).into_iter().unzip();
        let expected: Vec<_> = post_process(out, out_gain)
            .into_iter()
            .zip(post_process(aux, aux_gain))
            .collect();
        assert!(!expected.is_empty(), "{}: empty recording", r.file);
        let actual = render(r, expected.len());
        let mut worst = (0.0f32, 0usize);
        for (i, (a, e)) in actual.iter().zip(&expected).enumerate() {
            let err = (a.0 - e.0).abs().max((a.1 - e.1).abs());
            // A NaN counts as the worst.
            if err > worst.0 || (err.is_nan() && !worst.0.is_nan()) {
                worst = (err, i);
            }
        }
        assert!(
            worst.0 <= TOLERANCE,
            "{} ({:?}): off by {} at frame {} (port {:?}, Plaits {:?})",
            r.file,
            r.model,
            worst.0,
            worst.1,
            actual[worst.1],
            expected[worst.1],
        );
    }
}

#[test]
fn every_model_has_a_reference_recording() {
    for &model in Model::ALL {
        assert!(
            REFERENCES.iter().any(|r| r.model == model),
            "{model:?} has no reference recording"
        );
    }
}
