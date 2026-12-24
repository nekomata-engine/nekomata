//! Per-model benchmark (`just bench-plaits`): what one part of each model
//! costs per second of audio, while it sounds and while a long decay fades
//! to silence, and what each send (reverb, delay) costs fed and ringing
//! out. The second number guards the denormal flushing: a model whose
//! tail sinks into subnormal floats renders it several times slower.
//!
//! An `#[ignore]` test, run in release builds only:
//! `cargo test --release --lib bench_plaits_models -- --ignored --nocapture`.
//! The `synth-bench` feature builds [`report`] into the
//! `nekomata-synth-bench` binary too, for the web build and Android.

use std::time::Instant;

use super::{Controls, Model, PartRenderer};
use crate::synth::SAMPLE_RATE;

/// Seconds of audio rendered per measurement.
const SECONDS: usize = 10;

/// CPU time, in ms, to render [`SECONDS`] of `model`, held (`gate`) or
/// released after its note-on block.
fn time_ms(part: &mut PartRenderer, controls: &Controls, gate: bool) -> f64 {
    let frames = SECONDS * SAMPLE_RATE as usize;
    let start = Instant::now();
    let mut sink = 0.0f32;
    for _ in 0..frames {
        let (out, aux) = part.next_sample(gate, || *controls);
        sink += out + aux;
    }
    std::hint::black_box(sink);
    start.elapsed().as_secs_f64() * 1000.0
}

#[cfg(test)]
#[test]
#[ignore = "benchmark; run with `just bench-plaits`"]
fn bench_plaits_models() {
    report();
}

/// Prints each model's cost per second of audio, sounding and decaying.
pub(crate) fn report() {
    let controls = Controls {
        note: 48.0,
        harmonics: 0.5,
        timbre: 0.5,
        morph: 0.5,
        accent: super::DEFAULT_ACCENT,
    };
    println!("Plaits models, one part, cost per second of audio (% of one core):");
    println!(
        "{:<16} {:>12} {:>16}",
        "model", "sounding", "decay to silence"
    );
    for &model in Model::ALL {
        let mut part = Box::new(PartRenderer::new());
        part.start(model);
        let sounding = time_ms(&mut part, &controls, true) / SECONDS as f64;
        // Released: decaying models ring out to silence over these seconds.
        part.start(model);
        part.next_sample(true, || controls);
        let decay = time_ms(&mut part, &controls, false) / SECONDS as f64;
        println!(
            "{:<16} {:>9.3} ms {:>13.3} ms   ({:.2}% / {:.2}%)",
            model.lua_name(),
            sounding,
            decay,
            sounding / 10.0,
            decay / 10.0,
        );
    }
    let mut reverb = Box::new(super::Reverb::new());
    send("reverb send", |input| reverb.next(input));
    let mut delay = Box::new(super::Delay::new());
    send("delay send", |input| delay.next((input, -input)));
}

/// Prints a send's cost per second of audio, in the models' columns: fed
/// throughout, and unfed while its tail fades to silence (after which it
/// does no work). `next` feeds it one sample and returns its stereo
/// return.
fn send(name: &str, mut next: impl FnMut(f32) -> (f32, f32)) {
    let frames = SECONDS * SAMPLE_RATE as usize;
    let mut run = |feed: bool| {
        let start = Instant::now();
        let mut sink = 0.0f32;
        for i in 0..frames {
            // A full-scale square at 100 Hz.
            let input = if feed {
                if (i / 240) % 2 == 0 { 1.0 } else { -1.0 }
            } else {
                0.0
            };
            let (l, r) = next(input);
            sink += l + r;
        }
        std::hint::black_box(sink);
        start.elapsed().as_secs_f64() * 1000.0 / SECONDS as f64
    };
    let fed = run(true);
    let tail = run(false);
    println!(
        "{:<16} {:>9.3} ms {:>13.3} ms   ({:.2}% / {:.2}%)",
        name,
        fed,
        tail,
        fed / 10.0,
        tail / 10.0,
    );
}
