//! The voice budget check (`just bench-voices`): whether the mixer renders
//! its budget, [`VOICE_BUDGET`] voices of two parts (ADR 0021), faster than
//! real time with a safe margin. The budget is what every target promises
//! dropout-free; the voice limit, `MAX_VOICES` (ADR 0046), is higher, and
//! the voices past the budget aren't promised for the dearest model on a
//! slow core. It renders the engine as the audio callback does, one buffer
//! at a time, and times each buffer against the buffer's duration.
//!
//! Three scenarios:
//!
//! - **Busiest**: the budget's voices, each two parts of the most
//!   expensive model (every model is run; the dearest one counts), each
//!   part filtered and moved by four modulators, with a new note stealing
//!   a voice every 60 ms.
//! - **Sampled**: the budget's voices, each two parts looping a stereo
//!   **sample** (ADR 0033) at another rate than the mixer's, filtered and
//!   moved by four modulators, one of them the loop's length, the dearest
//!   way a sample plays; a new note steals a voice every 60 ms.
//! - **Decaying**: the budget's voices of the self-decaying models
//!   (string, modal, bass drum, snare, hi-hat), two parts each, struck once
//!   and left to fade to silence: the denormal guards' test, since wasm
//!   has no flush-to-zero mode.
//!
//! Every voice feeds both sends (ADR 0027): the busiest scenario plays
//! in the default space, the decaying one in the space with the longest
//! tails, which still ring when its voices have ended.
//!
//! Render cost is the proxy for dropout-free playback: no device is opened.
//! The run itself is an `#[ignore]` test, meant for release builds. The
//! `synth-bench` feature builds [`report`] into the `nekomata-synth-bench`
//! binary too, which runs under node for the web build and on Android
//! (DEVELOPING.md -> "Measuring the synth on web and Android").

pub(crate) mod headroom;

use std::time::Instant;

use super::{AudioEngine, Bus, Event, Instrument, InstrumentOpts};
use crate::modulator::{LfoShape, ModDest, ModShape};
use crate::plaits::{DELAY_MAX_TIME_MS, DelaySettings, FilterType, Model, ReverbSettings};
use crate::sample::{PlayMode, SampleData, SampleName, register};
use crate::sends::Sends;
use crate::synth::SAMPLE_RATE;

/// The voice budget (ADR 0021): how many voices of two parts, of any
/// model, every target plays without dropouts, slow phone cores included.
/// Fewer than the voice limit, `MAX_VOICES`.
pub(crate) use super::allowance::VOICE_BUDGET;

/// The sampled scenario's sample: its name, its rate (not the mixer's, so
/// the voices resample it) and its length, a second.
const SAMPLE_STEM: &str = "voice_budget_loop";
const SAMPLE_RATE_HZ: u32 = 44_100;

/// Frames per audio callback by default: 10 ms at 48 kHz, miniaudio's
/// default low-latency period, which raylib's device uses.
pub(crate) const BUFFER_FRAMES: usize = 480;

/// The budget: the mean render time per buffer must stay under this share
/// of the buffer's duration. Half leaves 2x headroom for raylib's own
/// mixing, the game, and slower machines; on the web the callback runs on
/// the page's main thread, beside the game's frame.
const BUDGET: f64 = 0.5;

/// The slow-core budget (ADR 0021, "How Android is measured"): pinned to
/// a phone's slowest cores, the mean buffer takes at most this share of
/// real time...
const SLOW_MEAN_BUDGET: f64 = 0.8;

/// ...and the 99th-percentile buffer at most this share.
const SLOW_P99_BUDGET: f64 = 1.0;

/// Seconds of audio the busiest scenario renders, per model.
const BUSY_SECONDS: usize = 5;

/// Longest the decaying scenario waits for its voices to fall silent.
const DECAY_MAX_SECONDS: usize = 30;

/// A new note steals a voice every this many frames in the busiest
/// scenario (60 ms), as a busy song would.
const RETRIGGER_FRAMES: usize = 2880;

/// Every voice's send levels: half to the reverb and half to the delay,
/// so both sends work throughout, as in a game that uses them.
const SENT: &str = "reverb = 0.5, delay_send = 0.5,";

/// The models that shape their own decay and ring out to silence.
const DECAYING: [Model; 6] = [
    Model::String,
    Model::Modal,
    Model::BassDrum,
    Model::Snare,
    Model::HiHat,
    Model::Ride,
];

/// A fresh engine with its part renderers, boxed: it is large.
fn engine() -> Box<AudioEngine> {
    let e = Box::new(AudioEngine::new());
    // SAFETY: nothing renders this engine yet.
    unsafe { e.install_part_renderers() };
    e
}

/// Evaluates a Lua instrument table with the `synth` constants it names,
/// and resolves it as `synth.sfx` does.
fn instrument(id: u32, src: &str) -> Instrument {
    let lua = mlua::Lua::new();
    let synth = lua.create_table().unwrap();
    for (name, v, _) in ModShape::LUA_CONSTS {
        synth.set(*name, *v).unwrap();
    }
    for (name, v, _) in ModDest::LUA_CONSTS {
        synth.set(*name, *v).unwrap();
    }
    for (name, v, _) in LfoShape::LUA_CONSTS {
        synth.set(*name, *v).unwrap();
    }
    for (name, v) in FilterType::LUA_CONSTS.iter().chain(Model::LUA_CONSTS) {
        synth.set(*name, *v).unwrap();
    }
    for (name, v, _) in PlayMode::LUA_CONSTS {
        synth.set(*name, *v).unwrap();
    }
    lua.globals().set("synth", synth).unwrap();
    let tbl: mlua::Table = lua.load(src).eval().unwrap();
    InstrumentOpts::from_lua_table(&tbl)
        .unwrap()
        .resolve(id, Bus::Sfx)
}

/// The `n`th note of a two-octave spread from A2.
fn note_hz(n: u32) -> f32 {
    110.0 * 2.0f32.powf((n % 24) as f32 / 12.0)
}

/// The busiest instrument: two parts of `model`, a fifth apart, each
/// through a resonant filter, with four modulators: envelopes on the level,
/// timbre and cutoff and an LFO on morph, held until stolen.
fn busiest(id: u32, model: Model) -> Instrument {
    let part = |extra: &str| {
        format!(
            "{{ model = synth.{model}, harmonics = 0.5, timbre = 0.5, morph = 0.5,
                filter = synth.LOWPASS, cutoff = 0.7, resonance = 0.5, aux = 0.3,
                mods = {{
                  {{ shape = synth.ADSR, dest = synth.LEVEL, attack = 5, decay = 80, sustain = 0.8, release = 200 }},
                  {{ shape = synth.ADSR, dest = synth.TIMBRE, amount = 0.3, attack = 300, decay = 600, sustain = 0.4 }},
                  {{ shape = synth.ADSR, dest = synth.CUTOFF, amount = -0.3, attack = 2, decay = 400, sustain = 0.5 }},
                  {{ lfo = synth.LFO_SINE, rate = 5, dest = synth.MORPH, amount = 0.2 }},
                }}{extra} }}",
            model = model.lua_name(),
        )
    };
    instrument(
        id,
        &format!(
            "return {{ freq = {}, volume = 0.1, {SENT} parts = {{ {}, {} }} }}",
            note_hz(id),
            part(""),
            part(", transpose = 7, detune = 8"),
        ),
    )
}

/// The sampled instrument: two parts looping the [`SAMPLE_STEM`] sample, a
/// fifth apart, each through a resonant filter, with four modulators:
/// envelopes on the level and cutoff, an LFO on the loop's length and one
/// on its start, held until stolen.
fn sampled(id: u32) -> Instrument {
    let part = |extra: &str| {
        format!(
            "{{ sample = '{SAMPLE_STEM}', play_mode = synth.FORWARD_LOOP,
                loop_start = 0.2, length = 0.6,
                filter = synth.LOWPASS, cutoff = 0.7, resonance = 0.5,
                mods = {{
                  {{ shape = synth.ADSR, dest = synth.LEVEL, attack = 5, decay = 80, sustain = 0.8, release = 200 }},
                  {{ shape = synth.ADSR, dest = synth.CUTOFF, amount = -0.3, attack = 2, decay = 400, sustain = 0.5 }},
                  {{ lfo = synth.LFO_SINE, rate = 5, dest = synth.LENGTH, amount = 0.2 }},
                  {{ lfo = synth.LFO_SINE, rate = 3, dest = synth.START, amount = 0.1 }},
                }}{extra} }}",
        )
    };
    instrument(
        id,
        &format!(
            "return {{ freq = {}, volume = 0.1, {SENT} parts = {{ {}, {} }} }}",
            note_hz(id),
            part(""),
            part(", transpose = 7, detune = 8"),
        ),
    )
}

/// The light instrument: one part of the default model with a held level
/// envelope and nothing else set, feeding no send: what a voice costs at
/// least, and what the stress test's voices play.
fn light(id: u32) -> Instrument {
    instrument(
        id,
        &format!(
            "return {{ freq = {}, volume = 0.1, shape = synth.ADSR }}",
            note_hz(id)
        ),
    )
}

/// The sampled scenario's sample, a second of stereo: a chord on the left
/// and another on the right, so the two sides differ and never fall
/// silent.
fn loop_sample() -> SampleData {
    let frames = SAMPLE_RATE_HZ as usize;
    let tone = |i: usize, hz: [f32; 3]| {
        let t = i as f32 / SAMPLE_RATE_HZ as f32;
        let s: f32 = hz
            .iter()
            .map(|f| (std::f32::consts::TAU * f * t).sin())
            .sum();
        ((s / 3.0) * 16_000.0) as i16
    };
    let bytes: Vec<u8> = (0..frames)
        .flat_map(|i| {
            [
                tone(i, [220.0, 277.2, 329.6]),
                tone(i, [246.9, 311.1, 370.0]),
            ]
        })
        .flat_map(i16::to_le_bytes)
        .collect();
    SampleData::new(bytes.into_boxed_slice(), 0, frames, false, SAMPLE_RATE_HZ)
}

/// Gives `e` the sampled scenario's sample, under [`SAMPLE_STEM`].
fn install_sample(e: &AudioEngine) {
    let id = register(loop_sample()).unwrap();
    e.set_sample(SampleName::intern(SAMPLE_STEM).unwrap(), Some(id));
}

/// The `n`th decaying voice: two parts of one of [`DECAYING`], the second
/// an octave up, with no envelope, so the model's own decay ends it.
fn decaying(id: u32) -> Instrument {
    let model = DECAYING[id as usize % DECAYING.len()].lua_name();
    let part = format!("model = synth.{model}, harmonics = 0.5, timbre = 0.5, morph = 0.6");
    instrument(
        id,
        &format!(
            "return {{ freq = {}, volume = 0.1, {SENT} parts = {{ {{ {part} }}, {{ {part}, transpose = 12 }} }} }}",
            note_hz(id)
        ),
    )
}

/// What rendering cost, per buffer.
struct Cost {
    /// Mean render time per buffer, as a share of the buffer's duration.
    mean: f64,
    /// The 99th-percentile buffer, as a share of the buffer's duration.
    p99: f64,
    /// The slowest buffer, as a share of the buffer's duration.
    max: f64,
    /// Seconds of audio measured.
    seconds: f64,
}

impl Cost {
    /// The cost of buffers of `frames` frames that took `times` seconds.
    fn of(times: &[f64], frames: usize) -> Self {
        let buffer_s = frames as f64 / SAMPLE_RATE as f64;
        let n = times.len().max(1) as f64;
        Self {
            mean: times.iter().sum::<f64>() / n / buffer_s,
            p99: percentile(times, 0.99) / buffer_s,
            max: times.iter().cloned().fold(0.0, f64::max) / buffer_s,
            seconds: times.len() as f64 * buffer_s,
        }
    }

    /// Whether this is over the slow-core budget.
    fn over_slow_core_budget(&self) -> bool {
        self.mean > SLOW_MEAN_BUDGET || self.p99 > SLOW_P99_BUDGET
    }

    fn line(&self, what: &str) -> String {
        format!(
            "{what:<44} {:>6.2}% of real time (p99 {:>6.2}%, slowest buffer {:>6.2}%) over {:.1} s",
            self.mean * 100.0,
            self.p99 * 100.0,
            self.max * 100.0,
            self.seconds,
        )
    }
}

/// The nearest-rank `q` quantile of `times` (0 when empty).
fn percentile(times: &[f64], q: f64) -> f64 {
    if times.is_empty() {
        return 0.0;
    }
    let mut sorted = times.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// Renders one callback buffer of `e` (`buf` holds it, two channels) and
/// returns how long it took, in s.
fn render_buffer(e: &AudioEngine, buf: &mut [f32]) -> f64 {
    buf.fill(0.0);
    let start = Instant::now();
    // SAFETY: this thread is the engine's only renderer.
    unsafe { e.render(buf, buf.len() / 2) };
    std::hint::black_box(&buf);
    start.elapsed().as_secs_f64()
}

/// How many voices of `e` sound.
fn active_voices(e: &AudioEngine) -> usize {
    // SAFETY: read between renders on the rendering thread.
    let voices = unsafe { &*e.voices.get() };
    voices.iter().filter(|v| v.active).count()
}

/// Whether any voice of `e` still sounds.
fn any_voice_active(e: &AudioEngine) -> bool {
    active_voices(e) > 0
}

/// A held scenario: what each voice plays, by voice id.
#[derive(Clone, Copy)]
enum Held {
    /// The busiest scenario, of a model.
    Busiest(Model),
    /// The sampled scenario.
    Sampled,
    /// The light instrument, for the headroom measurement.
    Light,
}

impl Held {
    /// The instrument voice `id` plays.
    fn instrument(self, id: u32) -> Instrument {
        match self {
            Self::Busiest(model) => busiest(id, model),
            Self::Sampled => sampled(id),
            Self::Light => light(id),
        }
    }

    /// A fresh engine set up for it.
    fn engine(self) -> Box<AudioEngine> {
        let e = engine();
        if let Self::Sampled = self {
            install_sample(&e);
        }
        e
    }

    /// Starts it on `e`: `voices` voices, with ids from 1.
    fn start(self, e: &AudioEngine, voices: usize) {
        for id in 1..=voices as u32 {
            e.post(Event::NoteOn(self.instrument(id)));
            // A buffer of no frames applies the events and sounds nothing,
            // so the ring never fills.
            if id % 64 == 0 {
                render_buffer(e, &mut []);
            }
        }
    }
}

/// The space with the longest tails a game can give the sends: the
/// reverb's longest decay, and the delay's longest time and feedback with
/// its tone open. Its echoes take minutes to fall quiet, so the decaying
/// scenario ends with its voices, both sends still ringing.
fn longest_space() -> Sends {
    Sends {
        reverb: ReverbSettings {
            decay: 1.0,
            tone: 1.0,
            level: 1.0,
        },
        delay: DelaySettings {
            time_ms: DELAY_MAX_TIME_MS,
            feedback: 1.0,
            tone: 1.0,
            width: 1.0,
            level: 1.0,
        },
    }
}

/// Starts the decaying scenario: [`VOICE_BUDGET`] struck voices, in
/// [`longest_space`].
fn start_decaying(e: &AudioEngine) {
    e.post(Event::SetSends(longest_space()));
    for id in 1..=VOICE_BUDGET as u32 {
        e.post(Event::NoteOn(decaying(id)));
    }
}

/// A held scenario's render cost over [`BUSY_SECONDS`], in buffers of
/// `frames` frames.
fn held_cost(held: Held, frames: usize) -> Cost {
    let mut times = Vec::new();
    run_held(held, VOICE_BUDGET, BUSY_SECONDS, frames, |_, t| {
        times.push(t)
    });
    Cost::of(&times, frames)
}

/// Runs `voices` voices of `held` for `seconds` in buffers of `frames`
/// frames, handing `each` the engine and the render time of every buffer.
/// Every [`RETRIGGER_FRAMES`] a new note takes the place of the oldest
/// voice, killed first, so `voices` voices sound throughout: below the
/// voice limit a note on its own would add a voice, not steal one.
fn run_held(
    held: Held,
    voices: usize,
    seconds: usize,
    frames: usize,
    mut each: impl FnMut(&AudioEngine, f64),
) {
    let e = held.engine();
    let mut buf = vec![0.0f32; frames * 2];
    // Built before timing: reading Lua isn't the mixer's work.
    let notes: Vec<Instrument> = (1..=64)
        .map(|n| held.instrument(voices as u32 + n))
        .collect();
    held.start(&e, voices);
    let mut sounding: std::collections::VecDeque<u32> = (1..=voices as u32).collect();
    let buffers = seconds * SAMPLE_RATE as usize / frames;
    let retrigger = (RETRIGGER_FRAMES / frames).max(1);
    for b in 0..buffers {
        if b > 0 && b % retrigger == 0 {
            let note = notes[(b / retrigger) % notes.len()];
            if let Some(oldest) = sounding.pop_front() {
                e.post(Event::Kill { id: oldest });
            }
            sounding.push_back(note.id);
            e.post(Event::NoteOn(note));
        }
        let t = render_buffer(&e, &mut buf);
        each(&e, t);
    }
}

#[cfg(test)]
#[test]
fn the_busiest_scenario_keeps_its_voice_budget_sounding_as_new_notes_come() {
    let mut most = 0;
    let mut last = 0;
    run_held(
        Held::Busiest(Model::Fm2),
        VOICE_BUDGET,
        BUSY_SECONDS,
        BUFFER_FRAMES,
        |e, _| {
            last = active_voices(e);
            most = most.max(last);
        },
    );
    assert_eq!(most, VOICE_BUDGET, "never more than the budget");
    assert_eq!(last, VOICE_BUDGET, "still the budget at the end");
}

/// The decaying scenario's render cost from the strike until every voice
/// has fallen silent, and over the last quarter of that: the quiet tail;
/// and whether they all did fall silent within [`DECAY_MAX_SECONDS`]; in
/// buffers of `frames` frames.
fn decaying_cost(frames: usize) -> (Cost, Cost, bool) {
    let e = engine();
    let mut buf = vec![0.0f32; frames * 2];
    start_decaying(&e);
    let max_buffers = DECAY_MAX_SECONDS * SAMPLE_RATE as usize / frames;
    let mut times = Vec::with_capacity(max_buffers);
    for _ in 0..max_buffers {
        times.push(render_buffer(&e, &mut buf));
        if !any_voice_active(&e) {
            break;
        }
    }
    let tail = &times[times.len() * 3 / 4..];
    (
        Cost::of(&times, frames),
        Cost::of(tail, frames),
        !any_voice_active(&e),
    )
}

#[cfg(test)]
#[test]
fn the_busiest_scenario_sounds_every_voice_of_two_parts_of_its_model() {
    assert_sounds_every_voice_of_two_parts(Held::Busiest(Model::Fm2));
}

#[cfg(test)]
#[test]
fn the_sampled_scenario_loops_a_stereo_sample_in_every_voice_of_two_parts() {
    assert_sounds_every_voice_of_two_parts(Held::Sampled);
    let e = Held::Sampled.engine();
    Held::Sampled.start(&e, VOICE_BUDGET);
    let mut buf = vec![0.0f32; BUFFER_FRAMES * 2];
    // Past the sample's second: the loop keeps it sounding.
    for _ in 0..2 * SAMPLE_RATE as usize / BUFFER_FRAMES {
        render_buffer(&e, &mut buf);
    }
    assert_eq!(active_voices(&e), VOICE_BUDGET, "every voice still loops");
    assert!(
        buf.chunks(2).any(|f| (f[0] - f[1]).abs() > 1e-3),
        "in stereo"
    );
}

/// Asserts `held` sounds [`VOICE_BUDGET`] voices of two parts, feeding both
/// sends.
#[cfg(test)]
fn assert_sounds_every_voice_of_two_parts(held: Held) {
    let e = held.engine();
    held.start(&e, VOICE_BUDGET);
    let mut buf = vec![0.0f32; BUFFER_FRAMES * 2];
    render_buffer(&e, &mut buf);
    let held = e.held_parts();
    assert_eq!(held.len(), VOICE_BUDGET, "every voice holds a note");
    assert!(
        held.iter().all(|(_, _, parts)| parts.len() == 2),
        "every voice sounds both parts: {held:?}"
    );
    assert!(buf.iter().any(|s| *s != 0.0), "the voices sound");
    assert!(
        unsafe { &*e.reverb.get() }
            .as_ref()
            .is_some_and(|r| r.is_ringing()),
        "the voices feed the reverb"
    );
    assert!(
        unsafe { &*e.delay.get() }
            .as_ref()
            .is_some_and(|d| d.is_ringing()),
        "and the delay"
    );
}

#[cfg(test)]
#[test]
fn the_decaying_scenario_strikes_every_voice_that_fade_to_silence() {
    let e = engine();
    start_decaying(&e);
    let mut buf = vec![0.0f32; BUFFER_FRAMES * 2];
    render_buffer(&e, &mut buf);
    assert_eq!(active_voices(&e), VOICE_BUDGET);
    assert!(buf.iter().any(|s| *s != 0.0), "the voices sound");
    let max_buffers = DECAY_MAX_SECONDS * SAMPLE_RATE as usize / BUFFER_FRAMES;
    for _ in 0..max_buffers {
        if !any_voice_active(&e) {
            break;
        }
        render_buffer(&e, &mut buf);
    }
    assert!(!any_voice_active(&e), "every voice rang out and ended");
    assert!(
        unsafe { &*e.reverb.get() }
            .as_ref()
            .is_some_and(|r| r.is_ringing())
            && unsafe { &*e.delay.get() }
                .as_ref()
                .is_some_and(|d| d.is_ringing()),
        "while both sends' long tails ring on"
    );
}

#[cfg(test)]
#[test]
#[ignore = "benchmark; run with `just bench-voices`"]
fn bench_voice_budget() {
    assert!(
        report(BUFFER_FRAMES, Gate::Budget, None),
        "the mixer is over its voice budget"
    );
}

#[cfg(test)]
#[test]
fn the_p99_is_the_nearest_rank_buffer() {
    let times: Vec<f64> = (1..=200).map(f64::from).collect();
    assert_eq!(percentile(&times, 0.99), 198.0);
    assert_eq!(percentile(&[3.0, 1.0, 2.0], 0.99), 3.0);
    assert_eq!(percentile(&[], 0.99), 0.0);
}

#[cfg(test)]
#[test]
fn a_slow_core_line_is_over_on_its_mean_or_its_p99() {
    let cost = |mean, p99| Cost {
        mean,
        p99,
        max: p99,
        seconds: 1.0,
    };
    assert!(!cost(0.8, 1.0).over_slow_core_budget());
    assert!(cost(0.81, 0.9).over_slow_core_budget());
    assert!(cost(0.5, 1.01).over_slow_core_budget());
}

#[cfg(test)]
#[test]
fn the_slow_core_gate_fails_on_any_line_over_or_a_decay_that_never_ends() {
    let cost = |mean, p99| Cost {
        mean,
        p99,
        max: p99,
        seconds: 1.0,
    };
    let within = [cost(0.8, 1.0), cost(0.3, 0.4)];
    assert!(within_slow_core_budget(within.iter(), true));
    let one_over = [cost(0.3, 0.4), cost(0.79, 1.02)];
    assert!(!within_slow_core_budget(one_over.iter(), true));
    assert!(!within_slow_core_budget(within.iter(), false));
}

/// What a voice budget run's results decide.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Gate {
    /// The run passes or fails on [`BUDGET`].
    Budget,
    /// The run passes or fails on the slow-core budget (mean
    /// [`SLOW_MEAN_BUDGET`], p99 [`SLOW_P99_BUDGET`]): a line over it is
    /// marked, and fails the run.
    SlowCore,
    /// Report only: lines over the slow-core budget are marked, and the
    /// run always passes.
    ReportSlowCore,
}

impl Gate {
    /// The budget it holds a line to, as the report prints it.
    fn budget_text(self) -> String {
        match self {
            Gate::Budget => format!("{:.0}% mean", BUDGET * 100.0),
            Gate::SlowCore | Gate::ReportSlowCore => slow_core_budget_text(),
        }
    }

    /// Whether `cost` is within that budget.
    fn allows(self, cost: &Cost) -> bool {
        match self {
            Gate::Budget => cost.mean < BUDGET,
            Gate::SlowCore | Gate::ReportSlowCore => !cost.over_slow_core_budget(),
        }
    }

    /// Whether lines over the slow-core budget are marked.
    fn marks_slow_core(self) -> bool {
        matches!(self, Gate::SlowCore | Gate::ReportSlowCore)
    }
}

/// Whether every one of `costs` is within the slow-core budget and the
/// decaying voices fell `silent`: [`Gate::SlowCore`]'s pass.
fn within_slow_core_budget<'a>(mut costs: impl Iterator<Item = &'a Cost>, silent: bool) -> bool {
    silent && !costs.any(Cost::over_slow_core_budget)
}

/// The slow-core budget, as the report prints it.
fn slow_core_budget_text() -> String {
    format!(
        "{:.0}% mean, {:.0}% p99",
        SLOW_MEAN_BUDGET * 100.0,
        SLOW_P99_BUDGET * 100.0
    )
}

/// Prints that the decaying voices still sound, after `prefix`.
fn print_still_sounding(prefix: &str) {
    println!("{prefix}the decaying voices still sound after {DECAY_MAX_SECONDS} s");
}

/// Runs every scenario in buffers of `frames` frames, prints their cost,
/// and says whether the run passes: under [`Gate::Budget`], whether the
/// mixer stays within [`BUDGET`] in each and the decaying voices fall
/// silent; under [`Gate::SlowCore`], whether every line is within the
/// slow-core budget and the decaying voices fall silent; under
/// [`Gate::ReportSlowCore`], always. With `only`, runs just
/// that model's busiest scenario, and passes when it is within the budget
/// its gate names.
pub(crate) fn report(frames: usize, gate: Gate, only: Option<Model>) -> bool {
    if let Some(model) = only {
        let cost = held_cost(Held::Busiest(model), frames);
        println!(
            "{}",
            cost.line(&format!(
                "{VOICE_BUDGET} voices x 2 parts of {}",
                model.lua_name()
            ))
        );
        return gate == Gate::ReportSlowCore || gate.allows(&cost);
    }
    // Every model: which is dearest in the mixer differs from one part
    // alone (modulated controls cost some models more) and by platform.
    let busy: Vec<(Model, Cost)> = Model::ALL
        .iter()
        .map(|&m| (m, held_cost(Held::Busiest(m), frames)))
        .collect();
    let sample = held_cost(Held::Sampled, frames);
    let (decay, tail, silent) = decaying_cost(frames);
    let budget = match gate {
        Gate::Budget => format!("budget {}", gate.budget_text()),
        Gate::SlowCore => format!(
            "slow-core budget {}, lines over it marked OVER",
            slow_core_budget_text()
        ),
        Gate::ReportSlowCore => format!(
            "report only, lines over the slow-core budget ({}) marked OVER",
            slow_core_budget_text()
        ),
    };
    println!(
        "Voice budget: render time per {frames}-frame buffer ({:.1} ms) \
         vs the buffer's duration; {budget}; every voice feeds the reverb and the delay",
        frames as f64 * 1000.0 / SAMPLE_RATE as f64,
    );
    let print = |cost: &Cost, what: &str| {
        let over = gate.marks_slow_core() && cost.over_slow_core_budget();
        println!("{}{}", cost.line(what), if over { "  OVER" } else { "" });
    };
    for (model, cost) in &busy {
        print(
            cost,
            &format!("{VOICE_BUDGET} voices x 2 parts of {}", model.lua_name()),
        );
    }
    print(
        &sample,
        &format!("{VOICE_BUDGET} voices x 2 stereo looping samples"),
    );
    print(
        &decay,
        &format!("{VOICE_BUDGET} decaying voices, longest send tails"),
    );
    print(&tail, "  their last quarter (the quiet tail)");
    match gate {
        Gate::Budget => {}
        Gate::SlowCore => {
            if !silent {
                print_still_sounding("FAILED: ");
            }
            let lines = busy.iter().map(|(_, c)| c).chain([&sample, &decay, &tail]);
            let within = within_slow_core_budget(lines, silent);
            if !within {
                println!(
                    "OVER BUDGET: a line marked OVER is past the slow-core budget ({})",
                    slow_core_budget_text()
                );
            }
            return within;
        }
        Gate::ReportSlowCore => {
            if !silent {
                print_still_sounding("");
            }
            return true;
        }
    }
    let worst = busy
        .iter()
        .map(|(_, c)| c)
        .max_by(|a, b| a.mean.total_cmp(&b.mean));
    let checks = worst.map(|c| (c, "busiest")).into_iter().chain([
        (&sample, "sampled"),
        (&decay, "decaying"),
        (&tail, "decay tail"),
    ]);
    let mut within = silent;
    if !silent {
        print_still_sounding("FAILED: ");
    }
    for (cost, what) in checks {
        if cost.mean >= BUDGET {
            println!(
                "OVER BUDGET: the {what} scenario takes {:.1}% of real time, over {:.0}%",
                cost.mean * 100.0,
                BUDGET * 100.0
            );
            within = false;
        }
    }
    within
}
