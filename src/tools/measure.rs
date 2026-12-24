//! Measuring an instrument as an author hears it: render it headless at a
//! note and read off its peak, its RMS loudness and the pitch it plays.
//! Test-only: the model init tests and the factory preset tests measure
//! with it, and `just measure-instrument <file>` runs
//! [`measure_instrument_file`] to print the same numbers for any
//! instrument file.
//!
//! How a sound is measured depends on whether it holds while its note
//! does:
//!
//! - A **sustained** instrument is held until its level envelopes have
//!   swelled to their loudest ([`swell_ms`]: a part's start offset,
//!   attack and hold), as a song's long note would be, then for
//!   [`RELEASE_MS`] more, and released. Its RMS is over the
//!   [`SUSTAINED_MS`] from the swell on (the decay to the sustain, the
//!   sustain and the release), never a slow attack's swell alone. Its
//!   pitch is still read early in the note, as a one-shot's is.
//! - A **one-shot** (a model that shapes its own decay, a low-pass gate,
//!   or a level envelope that ends by itself) is rendered for up to
//!   [`ONE_SHOT_MS`], and its RMS is over its own decay: from the note-on
//!   until it falls [`DECAY_FLOOR_DB`] below its loudest. It is never
//!   released, as a game's `synth.sfx` plays it, so a long string or bell
//!   rings out whole, unless some part of it holds while its note does (a
//!   pad under a struck part): that part swells whole and is released
//!   [`RELEASE_MS`] later, as a song's long note would end it, rather
//!   than held for the whole render.
//!
//! The sends are left out: an instrument is measured dry, whatever its
//! `reverb` and `delay_send` levels. The sends belong to the project it
//! plays in (ADR 0027), so they are no part of its level or pitch, and a
//! reverb tail would stretch a one-shot's decay. `nekomata bounce --wet`
//! renders them.
//!
//! Peaks are read before the mixer's soft clip (its `tanh` undone), so a
//! peak of 1 or more is a sound that would clip.

use super::instrument_doc::{self, InstrumentDoc, holds_a_part, holds_while_gated, rings_out};
use crate::audio_engine::{AudioEngine, Bus};
use crate::sample::{SampleId, SampleName};
use crate::synth::SAMPLE_RATE;

/// When a held note is released, in ms after its held parts have swelled
/// ([`swell_ms`]).
pub(crate) const RELEASE_MS: usize = 500;
/// The longest swell a measure waits for, in ms: an envelope held for
/// minutes still gets a render of bounded length.
pub(crate) const MAX_SWELL_MS: usize = 10_000;
/// How long a sustained instrument is rendered after it swells, in ms.
pub(crate) const SUSTAINED_MS: usize = 1000;
/// How long a one-shot is rendered at most, in ms.
pub(crate) const ONE_SHOT_MS: usize = 4000;
/// How far below its loudest a one-shot's decay is measured to, in dB.
pub(crate) const DECAY_FLOOR_DB: f32 = -40.0;
/// Middle C, the note the model inits and factory presets are measured at.
pub(crate) const C4_HZ: f32 = 261.625_58;
/// The Cs a tuning check plays, C2 to C6, as (name, Hz).
pub(crate) const TUNING_NOTES: [(&str, f32); 5] = [
    ("C2", C4_HZ / 4.0),
    ("C3", C4_HZ / 2.0),
    ("C4", C4_HZ),
    ("C5", C4_HZ * 2.0),
    ("C6", C4_HZ * 4.0),
];
/// How far from its reference an instrument's loudness may sit, in dB:
/// a model init from the VA init's, a factory preset from its category's
/// median.
pub(crate) const LOUDNESS_TOLERANCE_DB: f32 = 3.0;

/// What [`measure`] reads off an instrument.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Measurement {
    /// The loudest sample before the mixer's soft clip, linear.
    pub peak: f32,
    /// RMS over the measured span, linear.
    pub rms: f32,
    /// The pitch it plays in Hz, if it has one.
    pub pitch_hz: Option<f32>,
    /// Whether it was measured as a one-shot (see the module doc).
    pub one_shot: bool,
    /// How long the measured span lasts, in ms.
    pub span_ms: f32,
}

/// `x` (linear) in dB.
pub(crate) fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

/// How many frames `ms` milliseconds last.
fn frames(ms: usize) -> usize {
    SAMPLE_RATE as usize * ms / 1000
}

/// Whether `doc` is measured as a one-shot: some part's level is shaped by
/// something other than a held envelope.
pub(crate) fn is_one_shot(doc: &InstrumentDoc) -> bool {
    let resolved = doc.to_opts().resolve(1, Bus::Sfx);
    !doc.sustains() || resolved.parts.iter().flatten().any(rings_out)
}

/// How long the parts of `doc` that hold while its note does take to
/// swell to their loudest ([`instrument_doc::swell_ms`]), in ms, at most
/// [`MAX_SWELL_MS`]. 0 for an instrument with no held part.
pub(crate) fn swell_ms(doc: &InstrumentDoc) -> usize {
    let resolved = doc.to_opts().resolve(1, Bus::Sfx);
    let ms = resolved
        .parts
        .iter()
        .flatten()
        .filter(|p| !rings_out(p) && holds_while_gated(p))
        .map(instrument_doc::swell_ms)
        .fold(0.0, f32::max);
    (ms.ceil() as usize).min(MAX_SWELL_MS)
}

/// `doc` played at `hz` alone, released as the module doc says: the mono
/// samples as the mixer outputs them, dry (see the module doc), a
/// sustained instrument's from the note-on to [`SUSTAINED_MS`] past its
/// [`swell_ms`].
fn render(doc: &InstrumentDoc, hz: f32, samples: &[(SampleName, SampleId)]) -> Vec<f32> {
    let played = InstrumentDoc {
        freq: hz,
        reverb: 0.0,
        delay_send: 0.0,
        ..doc.clone()
    };
    let instrument = played.to_opts().resolve(1, Bus::Sfx);
    let swell = swell_ms(doc);
    let ms = if is_one_shot(doc) {
        ONE_SHOT_MS.max(swell + SUSTAINED_MS)
    } else {
        swell + SUSTAINED_MS
    };
    let held = if holds_a_part(doc) {
        frames(swell + RELEASE_MS)
    } else {
        frames(ms)
    };
    AudioEngine::render_samples_for_test(instrument, samples, held, frames(ms))
}

/// Measures `doc` played at `hz` (see the module doc). A sample part is
/// silent: see [`measure_with`].
pub(crate) fn measure(doc: &InstrumentDoc, hz: f32) -> Measurement {
    measure_with(doc, hz, &[])
}

/// [`measure`], the sample parts playing `samples`.
pub(crate) fn measure_with(
    doc: &InstrumentDoc,
    hz: f32,
    samples: &[(SampleName, SampleId)],
) -> Measurement {
    let one_shot = is_one_shot(doc);
    let rendered = render(doc, hz, samples);
    // A sustained instrument from its swell on, a one-shot from its
    // note-on (see the module doc).
    let read_from = if one_shot { 0 } else { frames(swell_ms(doc)) };
    let mono = &rendered[read_from.min(rendered.len())..];
    // The peak over the whole render: an attack can overshoot the sustain.
    let peak = rendered
        .iter()
        .fold(0.0f32, |m, s| m.max(s.abs()))
        .min(1.0 - f32::EPSILON)
        .atanh();
    let end = if one_shot {
        decay_end(mono)
    } else {
        mono.len()
    };
    let span = &mono[..end.max(1)];
    let rms = (span.iter().map(|s| s * s).sum::<f32>() / span.len() as f32).sqrt();
    // A steady stretch to read the pitch from, early in the note, before a
    // slow part (a sub-octave, a noise bed) swells over the one that plays
    // it: past the first transient, before any release. A one-shot's
    // render starts at its note-on, so `end` counts in it too.
    let from = frames(if one_shot { 20 } else { 100 });
    let to = if one_shot { end } else { rendered.len() }
        .min(frames(RELEASE_MS))
        .min(from + 2 * PITCH_WINDOW);
    let pitch_hz = (to > from).then(|| pitch_hz(&rendered[from..to])).flatten();
    Measurement {
        peak,
        rms,
        pitch_hz,
        one_shot,
        span_ms: end as f32 * 1000.0 / SAMPLE_RATE as f32,
    }
}

/// Where a one-shot's decay ends: the end of the last 10 ms window whose
/// RMS is within [`DECAY_FLOOR_DB`] of the loudest window's.
fn decay_end(mono: &[f32]) -> usize {
    let n = frames(10);
    let windows: Vec<f32> = mono
        .chunks(n)
        .map(|w| (w.iter().map(|s| s * s).sum::<f32>() / w.len() as f32).sqrt())
        .collect();
    let loudest = windows.iter().copied().fold(0.0f32, f32::max);
    let floor = loudest * 10f32.powf(DECAY_FLOOR_DB / 20.0);
    windows
        .iter()
        .rposition(|w| *w > floor)
        .map_or(mono.len(), |i| ((i + 1) * n).min(mono.len()))
}

/// Samples the pitch detector compares at each lag.
const PITCH_WINDOW: usize = 4096;
/// The lowest and highest pitch the detector looks for, in Hz.
const PITCH_MIN_HZ: f32 = 30.0;
const PITCH_MAX_HZ: f32 = 4000.0;
/// How periodic a sound must be to have a pitch: the YIN dip it must
/// reach (0 is a perfect repeat).
const PITCH_THRESHOLD: f32 = 0.2;

/// The pitch of `w` in Hz by the YIN method: the first lag at which the
/// signal best repeats itself, placed between samples. `None` when it
/// never repeats well enough (noise) or `w` is too short.
pub(crate) fn pitch_hz(w: &[f32]) -> Option<f32> {
    let rate = SAMPLE_RATE as f32;
    let min_lag = (rate / PITCH_MAX_HZ) as usize;
    let max_lag = ((rate / PITCH_MIN_HZ) as usize).min(w.len() / 2);
    let window = PITCH_WINDOW.min(w.len() - max_lag);
    if max_lag <= min_lag + 2 || window < max_lag {
        return None;
    }
    // The cumulative mean normalised difference at each lag.
    let mut d = vec![1.0f32; max_lag + 1];
    let mut sum = 0.0f32;
    for (lag, slot) in d.iter_mut().enumerate().skip(1) {
        let diff: f32 = (0..window).map(|i| (w[i] - w[i + lag]).powi(2)).sum();
        sum += diff;
        *slot = if sum > 0.0 {
            diff * lag as f32 / sum
        } else {
            1.0
        };
    }
    let mut lag = (min_lag..max_lag).find(|&t| d[t] < PITCH_THRESHOLD)?;
    while lag + 1 < max_lag && d[lag + 1] < d[lag] {
        lag += 1;
    }
    let (a, b, c) = (d[lag - 1], d[lag], d[lag + 1]);
    let bend = a - 2.0 * b + c;
    let shift = if bend.abs() > f32::EPSILON {
        0.5 * (a - c) / bend
    } else {
        0.0
    };
    Some(rate / (lag as f32 + shift))
}

/// Cents from `want` to `hz`.
pub(crate) fn cents(hz: f32, want: f32) -> f32 {
    1200.0 * (hz / want).log2()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (std::f32::consts::TAU * hz * i as f32 / SAMPLE_RATE as f32).sin())
            .collect()
    }

    #[test]
    fn a_struck_model_is_measured_over_the_decay_a_game_hears() {
        // A long string: rings well past half a second.
        let text = "return { model = synth.STRING, harmonics = 0.2, timbre = 0.8, morph = 0.9 }";
        let doc = super::super::instrument_doc::load(text).unwrap();
        let m = measure(&doc, C4_HZ);
        assert!(m.one_shot);
        // As `synth.sfx` plays it: struck, never released by the game.
        let played = InstrumentDoc {
            freq: C4_HZ,
            ..doc.clone()
        };
        let heard = AudioEngine::render_alone_for_test(
            played.to_opts().resolve(1, Bus::Sfx),
            frames(ONE_SHOT_MS),
        );
        let heard_ms = decay_end(&heard) as f32 * 1000.0 / SAMPLE_RATE as f32;
        // Past a note-off at RELEASE_MS and its release.
        assert!(heard_ms > 2000.0, "the string rings {heard_ms:.0} ms");
        assert!(
            (m.span_ms - heard_ms).abs() <= 20.0,
            "measured over {:.0} ms, a game hears {heard_ms:.0} ms",
            m.span_ms
        );
    }

    #[test]
    fn a_slow_attack_is_measured_at_the_level_it_sustains_at() {
        let pad = |attack: u32| {
            format!(
                "return {{ model = synth.VA, mods = {{ {{ shape = synth.ADSR, \
                 dest = synth.LEVEL, amount = 1, attack = {attack}, decay = 500, \
                 sustain = 0.8, release = 300 }} }} }}"
            )
        };
        let load = |text: String| super::super::instrument_doc::load(&text).unwrap();
        let fast = measure(&load(pad(5)), C4_HZ);
        let slow = measure(&load(pad(2500)), C4_HZ);
        assert!(!slow.one_shot);
        let gap = db(slow.rms) - db(fast.rms);
        assert!(
            gap.abs() < 1.0,
            "the slow attack reads {gap:+.1} dB off the fast one"
        );
        // Read early in the swell, where the level is low: the pitch
        // detector normalises it.
        assert!(slow.pitch_hz.is_some(), "its pitch is read");
    }

    #[test]
    fn a_one_shots_slow_held_part_swells_whole_before_its_release() {
        // A struck string over a pad that takes 2 s to swell.
        let text = "return { parts = { \
             { model = synth.STRING, harmonics = 0.2, timbre = 0.5, morph = 0.3 }, \
             { model = synth.VA, mods = { { shape = synth.ADSR, dest = synth.LEVEL, \
               amount = 1, attack = 2000, decay = 100, sustain = 0.8, release = 300 } } } } }";
        let doc = super::super::instrument_doc::load(text).unwrap();
        let m = measure(&doc, C4_HZ);
        assert!(m.one_shot);
        assert!(
            m.span_ms > (2000 + RELEASE_MS) as f32,
            "the pad is cut off at {:.0} ms",
            m.span_ms
        );
    }

    #[test]
    fn an_instruments_send_levels_leave_its_measurement_alone() {
        // A one-shot: a reverb tail would stretch the decay it is read over.
        let text = "return { model = synth.STRING, harmonics = 0.2, timbre = 0.8, morph = 0.9 }";
        let doc = super::super::instrument_doc::load(text).unwrap();
        let sent = InstrumentDoc {
            reverb: 1.0,
            delay_send: 1.0,
            ..doc.clone()
        };
        let (dry, wet) = (measure(&doc, C4_HZ), measure(&sent, C4_HZ));
        assert_eq!(wet.rms, dry.rms);
        assert_eq!(wet.peak, dry.peak);
        assert_eq!(wet.span_ms, dry.span_ms);
    }

    #[test]
    fn the_pitch_detector_reads_a_tone_to_within_a_cent() {
        for hz in [65.41, 261.63, 1046.5] {
            let got = pitch_hz(&sine(hz, 16_000)).unwrap();
            assert!(cents(got, hz).abs() < 1.0, "{hz} Hz read as {got}");
        }
    }

    #[test]
    fn the_pitch_detector_finds_no_pitch_in_noise() {
        let mut rng = crate::effect::Xorshift32::new(7);
        let noise: Vec<f32> = (0..16_000).map(|_| rng.next_f32() * 2.0 - 1.0).collect();
        assert_eq!(pitch_hz(&noise), None);
    }

    /// Prints what [`measure`] reads off the instrument file named by
    /// `NEKO_MEASURE_FILE`, at the MIDI note in `NEKO_MEASURE_NOTE` (60,
    /// middle C, unless set), against the VA model init's loudness, and its
    /// pitch from C2 to C6. Run by `just measure-instrument`.
    #[test]
    #[ignore = "a tool: `just measure-instrument <file>`"]
    fn measure_instrument_file() {
        let path = std::path::PathBuf::from(
            std::env::var("NEKO_MEASURE_FILE").expect("NEKO_MEASURE_FILE names a file"),
        );
        let note: f32 = std::env::var("NEKO_MEASURE_NOTE")
            .ok()
            .map(|n| n.parse().expect("NEKO_MEASURE_NOTE is a MIDI note number"))
            .unwrap_or(60.0);
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        // An instrument file sits in a project's `instruments/` folder; its
        // word links point into the project's `words/`.
        let project = path.parent().and_then(|dir| dir.parent());
        let doc = super::super::instrument_doc::load_in(&text, project)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let sfx = project.map(|p| p.join("sfx")).unwrap_or_default();
        let samples = super::super::bounce::load_samples(&sfx, &doc)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        println!("{}", report(&doc, &samples, note));
    }

    /// The measuring tool's printout for `doc` at MIDI `note`.
    fn report(doc: &InstrumentDoc, samples: &[(SampleName, SampleId)], note: f32) -> String {
        let hz = 440.0 * 2f32.powf((note - 69.0) / 12.0);
        let m = measure_with(doc, hz, samples);
        let reference = measure(&super::super::model_init::va_init_instrument(), C4_HZ);
        let pitch = |m: &Measurement, want: f32| match m.pitch_hz {
            Some(got) => format!("{got:8.2} Hz ({:+6.1} cents)", cents(got, want)),
            None => "    none (no steady pitch)".to_string(),
        };
        let mut out = format!(
            "note {note} ({hz:.2} Hz), measured as {}{}\n\
             peak  {:+6.1} dBFS (before the soft clip){}\n\
             rms   {:+6.1} dBFS, {:+5.1} dB from the VA model init\n\
             pitch {}\n\
             pitch across the keyboard:\n",
            if m.one_shot {
                "a one-shot"
            } else {
                "sustained"
            },
            if m.one_shot {
                format!(" over its {:.0} ms decay", m.span_ms)
            } else {
                let swell = swell_ms(doc);
                format!(
                    ", loudest at {swell} ms, released {RELEASE_MS} ms later, \
                     read over {SUSTAINED_MS} ms"
                )
            },
            db(m.peak),
            if m.peak >= 1.0 { "  CLIPS" } else { "" },
            db(m.rms),
            db(m.rms) - db(reference.rms),
            pitch(&m, hz),
        );
        for (name, want) in TUNING_NOTES {
            out.push_str(&format!(
                "  {name} {}\n",
                pitch(&measure_with(doc, want, samples), want)
            ));
        }
        out
    }
}
