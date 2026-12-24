//! Each model against Plaits itself: a [`PartRenderer`] plays the settings
//! a reference recording was made with, and its output must match the
//! recording sample for sample within [`TOLERANCE`].
//!
//! The recordings in `tests/fixtures/plaits/` are Plaits' own C++ models
//! rendered at 48 kHz in 12-sample blocks by `scripts/plaits-ref`; `just
//! plaits-fixtures <eurorack>` re-records them. Each is raw little-endian
//! `f32`, `[out, aux]` per frame, before Plaits' output gains and
//! limiters, which the test applies as the port does.

use super::dx7::{self, Dx7Voice};
use super::filter::Limiter;
use super::{BLOCK_SIZE, Controls, Model, ModelSettings, PartRenderer};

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
        file: "swarm_a3.f32",
        model: Model::Swarm,
        note: 57.0,
        harmonics: 0.6,
        timbre: 0.5,
        morph: 0.4,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "filtered_noise_c4.f32",
        model: Model::FilteredNoise,
        note: 60.0,
        harmonics: 0.3,
        timbre: 0.7,
        morph: 0.6,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "particle_diffused.f32",
        model: Model::Particle,
        note: 60.0,
        harmonics: 0.5,
        timbre: 0.6,
        morph: 0.3,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "particle_resonant.f32",
        model: Model::Particle,
        note: 72.0,
        harmonics: 0.3,
        timbre: 0.4,
        morph: 0.8,
        accent: 0.8,
        gate_ms: 100.0,
    },
    Reference {
        file: "string_bridge_a2.f32",
        model: Model::String,
        note: 45.0,
        harmonics: 0.1,
        timbre: 0.5,
        morph: 0.6,
        accent: 0.8,
        gate_ms: 50.0,
    },
    Reference {
        file: "string_dispersion_e3.f32",
        model: Model::String,
        note: 52.0,
        harmonics: 0.9,
        timbre: 0.7,
        morph: 0.97,
        accent: 0.8,
        gate_ms: 50.0,
    },
    Reference {
        file: "modal_c3.f32",
        model: Model::Modal,
        note: 48.0,
        harmonics: 0.4,
        timbre: 0.6,
        morph: 0.5,
        accent: 0.8,
        gate_ms: 50.0,
    },
    Reference {
        file: "bass_drum_c2.f32",
        model: Model::BassDrum,
        note: 36.0,
        harmonics: 0.7,
        timbre: 0.5,
        morph: 0.6,
        accent: 0.8,
        gate_ms: 50.0,
    },
    Reference {
        file: "snare_808.f32",
        model: Model::Snare,
        note: 50.0,
        harmonics: 0.5,
        timbre: 0.4,
        morph: 0.5,
        accent: 0.8,
        gate_ms: 50.0,
    },
    Reference {
        file: "snare_extra_modes.f32",
        model: Model::Snare,
        note: 55.0,
        harmonics: 0.3,
        timbre: 0.85,
        morph: 0.7,
        accent: 0.8,
        gate_ms: 50.0,
    },
    Reference {
        file: "hi_hat_c5.f32",
        model: Model::HiHat,
        note: 72.0,
        harmonics: 0.4,
        timbre: 0.6,
        morph: 0.5,
        accent: 0.8,
        gate_ms: 50.0,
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
    Reference {
        file: "six_op_e_piano.f32",
        model: Model::SixOp,
        note: 60.0,
        harmonics: 0.9,
        timbre: 0.5,
        morph: 0.5,
        accent: 0.9,
        gate_ms: 100.0,
    },
    Reference {
        file: "six_op_brass_soft.f32",
        model: Model::SixOp,
        note: 52.0,
        harmonics: 0.2,
        timbre: 0.7,
        morph: 0.3,
        accent: 0.2,
        gate_ms: 100.0,
    },
    Reference {
        file: "six_op_alg4.f32",
        model: Model::SixOp,
        note: 64.0,
        harmonics: 0.6,
        timbre: 0.4,
        morph: 0.6,
        accent: 0.6,
        gate_ms: 100.0,
    },
    Reference {
        file: "six_op_alg6.f32",
        model: Model::SixOp,
        note: 45.0,
        harmonics: 1.0,
        timbre: 0.55,
        morph: 0.45,
        accent: 1.0,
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

/// The 6-op FM references' DX7 voices: the slot of [`DX7_BANK`] each plays
/// (`--patch`). Plaits reads velocity from accent where nekomata reads it
/// from harmonics, so those references set both alike.
const DX7_SLOTS: &[(&str, usize)] = &[
    ("six_op_e_piano.f32", 0),
    ("six_op_brass_soft.f32", 3),
    ("six_op_alg4.f32", 4),
    ("six_op_alg6.f32", 5),
];

/// The bank of nekomata-made DX7 voices the 6-op FM references play.
const DX7_BANK: &str = "dx7_bank.syx";

/// The voices in [`DX7_BANK`]: the shipped ones, then two that reach the
/// paths they don't (multi-operator feedback loops, fixed frequencies,
/// keyboard scaling curves, LFO modulation and the pitch envelope), then
/// the first again to fill 32 slots.
fn dx7_bank() -> Vec<Dx7Voice> {
    const G: usize = 126;
    let base = *dx7::SHIPPED[0].1.vced();
    let mut alg4 = base;
    alg4[G + 8] = 3; // algorithm 4: op 6 -> 5 -> 4 -> op 6 feedback
    alg4[17] = 1; // op 6: fixed frequency
    alg4[19] = 50;
    alg4[21 + 8..21 + 13].copy_from_slice(&[30, 50, 70, 1, 2]); // op 5 scaling
    alg4[42 + 14] = 3; // op 4: full amp mod sensitivity
    alg4[G..G + 8].copy_from_slice(&[70, 50, 40, 60, 60, 45, 50, 50]); // pitch EG
    alg4[G + 10] = 0; // free-running oscillators
    alg4[G + 11..G + 18].copy_from_slice(&[70, 20, 30, 60, 0, 5, 5]); // S&H LFO
    alg4[G + 19..].copy_from_slice(b"NK TEST 4 ");
    let mut alg6 = base;
    alg6[G + 8] = 5; // algorithm 6: op 6 -> 5 -> op 6 feedback
    alg6[G + 9] = 7;
    alg6[63 + 8..63 + 13].copy_from_slice(&[60, 40, 90, 3, 0]); // op 3 scaling
    alg6[G + 11..G + 18].copy_from_slice(&[40, 0, 50, 20, 1, 4, 7]); // sine LFO
    alg6[G + 19..].copy_from_slice(b"NK TEST 6 ");
    let mut bank: Vec<Dx7Voice> = dx7::SHIPPED.iter().map(|(_, v)| *v).collect();
    bank.push(Dx7Voice::from_vced(&alg4));
    bank.push(Dx7Voice::from_vced(&alg6));
    bank.resize(32, dx7::SHIPPED[0].1);
    bank
}

fn fixture_path(file: &str) -> String {
    format!(
        "{}/tests/fixtures/plaits/{file}",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[test]
fn the_dx7_reference_bank_holds_nekomatas_voices() {
    let path = fixture_path(DX7_BANK);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| {
        panic!(
            "{path}: {e}; write it with `cargo test --lib write_dx7_reference_bank -- --ignored`"
        )
    });
    assert_eq!(
        dx7::read_syx(&bytes).unwrap(),
        dx7_bank(),
        "{path} is stale; rewrite it with `cargo test --lib write_dx7_reference_bank -- --ignored`"
    );
}

/// Writes [`DX7_BANK`] for `just plaits-fixtures` to record from.
#[test]
#[ignore = "writes a fixture; `just plaits-fixtures` runs it"]
fn write_dx7_reference_bank() {
    std::fs::write(fixture_path(DX7_BANK), dx7::write_syx(&dx7_bank())).unwrap();
}

/// The recording's `[out, aux]` frames.
fn load(file: &str) -> Vec<(f32, f32)> {
    let path = fixture_path(file);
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
    let dx7 = DX7_SLOTS
        .iter()
        .find(|(file, _)| *file == r.file)
        .map(|&(_, slot)| dx7::register(dx7_bank()[slot]).unwrap())
        .unwrap_or_default();
    part.start_note(&ModelSettings {
        model: r.model,
        harmonics: r.harmonics,
        timbre: r.timbre,
        morph: r.morph,
        dx7,
        words: None,
    });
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
        let (out_gain, aux_gain) = r.model.gains();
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

/// nekomata's own models (ADR 0037): no C++ original to record, so each is
/// tested by its own measurements in its own file.
const OWN_MODELS: &[Model] = &[Model::Ride];

#[test]
fn every_model_of_plaits_has_a_reference_recording() {
    for &model in Model::ALL {
        assert!(
            OWN_MODELS.contains(&model) || REFERENCES.iter().any(|r| r.model == model),
            "{model:?} has no reference recording"
        );
    }
}
