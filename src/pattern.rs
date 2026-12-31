//! Steps and the form they play in. A [`Step`] is a note, rest or tie
//! with its step volume and step command; [`parse_step_string`] and
//! [`parse_note_token`] read the step strings `song.compile` takes. A
//! [`Pattern`] is tracks of steps on one [`PatternClock`]: a song compiles
//! each phrase into a one-track `Pattern` (`crate::song`), which
//! `crate::pattern_player` plays. The name is the engine's from before
//! songs replaced patterns (ADR 0028): no Lua API or project file holds a
//! pattern any more.

use crate::step_command::{StepCommands, StepKind};
#[cfg(test)]
use std::collections::BTreeMap;
use std::fmt;

/// Why a step's `slide` is refused (ADR 0025), after the track and step
/// that carry it: `song.compile` and the song editor's reader say it.
pub const SLIDE_RETIRED: &str = "`slide` is retired: a `PSL` step command glides into a note now; \
     run `nekomata migrate` to rewrite a project's files (see manual/migrating.md, \
     \"Migrating from the step slide\")";

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StepParams {
    pub volume: Option<f32>,
    /// The note's step commands, one per command column (ADR 0023, ADR
    /// 0030).
    pub cmds: StepCommands,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Pitch(f32, StepParams),
    /// Releases the track's voice. Its step commands can still act: a
    /// delayed release, a cut tail (ADR 0023).
    Rest {
        cmds: StepCommands,
    },
    /// Holds the previous note. A step volume sets the held voice to its
    /// patch volume × the step volume from this step on (ADR 0018, ADR
    /// 0020).
    Tie {
        volume: Option<f32>,
        cmds: StepCommands,
    },
}

impl Step {
    /// A rest without a step command.
    pub const REST: Step = Step::Rest {
        cmds: StepCommands::NONE,
    };

    /// A tie without a step volume or a step command.
    pub const TIE: Step = Step::Tie {
        volume: None,
        cmds: StepCommands::NONE,
    };

    /// The step's commands.
    pub fn cmds(&self) -> StepCommands {
        match *self {
            Step::Pitch(_, StepParams { cmds, .. })
            | Step::Rest { cmds }
            | Step::Tie { cmds, .. } => cmds,
        }
    }

    /// The step with commands `cmds`.
    #[cfg(test)]
    pub fn with_cmds(self, cmds: StepCommands) -> Step {
        match self {
            Step::Pitch(hz, params) => Step::Pitch(hz, StepParams { cmds, ..params }),
            Step::Rest { .. } => Step::Rest { cmds },
            Step::Tie { volume, .. } => Step::Tie { volume, cmds },
        }
    }

    /// Which kind of step it is, for the commands it allows.
    pub fn kind(&self) -> StepKind {
        match self {
            Step::Pitch(..) => StepKind::Note,
            Step::Tie { .. } => StepKind::Tie,
            Step::Rest { .. } => StepKind::Rest,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Track {
    /// Only tests read it today; kept so a track knows its own name.
    #[allow(dead_code)]
    pub name: String,
    pub steps: Vec<Step>,
    /// The instrument the track starts on.
    pub patch: crate::audio_engine::InstrumentOpts,
    /// A phrase's instrument changes (ADR 0028), as (row, instrument) in
    /// row order: from each change's row on the track plays its
    /// instrument, until the next. A pattern's tracks have none.
    pub instrument_changes: Vec<(usize, crate::audio_engine::InstrumentOpts)>,
}

/// Which of a track's instruments plays: 0 is [`Track::patch`], n the
/// nth of [`Track::instrument_changes`]. Only means something against the
/// track it came from.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct InstrumentIndex(usize);

impl Track {
    /// Which instrument the track plays at `row`.
    pub fn instrument_at(&self, row: usize) -> InstrumentIndex {
        InstrumentIndex(
            self.instrument_changes
                .partition_point(|(from, _)| *from <= row),
        )
    }

    /// The instrument at `index`: the starting one for an index an edit
    /// has taken away.
    pub fn instrument(&self, index: InstrumentIndex) -> &crate::audio_engine::InstrumentOpts {
        index
            .0
            .checked_sub(1)
            .and_then(|i| self.instrument_changes.get(i))
            .map_or(&self.patch, |(_, patch)| patch)
    }
}

/// The volume a voice of `instrument` plays at for `step_volume`: its
/// volume (1 when it sets none) × the step volume (ADR 0020).
pub fn voice_volume(instrument: &crate::audio_engine::InstrumentOpts, step_volume: f32) -> f32 {
    instrument.volume.unwrap_or(1.0) * step_volume
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoteOn {
    pub owner: u64,
    pub patch: crate::audio_engine::InstrumentOpts,
    pub bus: crate::audio_engine::Bus,
    /// A glide from the track's previous note (a `PSL` step command, ADR
    /// 0025); `None` plays the note plain.
    pub glide: Option<PitchGlide>,
    /// The pattern's tempo, which its synced LFOs keep.
    pub tempo_bpm: f32,
}

/// Where a retriggered note's pitch starts, relative to its own, and how
/// long it takes to get there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PitchGlide {
    pub from_semitones: f32,
    pub ms: f32,
}

/// A compiled pattern. Its tracks are in column order: `opts.order` when
/// the pattern has one, else by name. Where tracks disagree (two `TPO`s on
/// one step), the last track in this order wins.
#[derive(Debug, Clone)]
pub struct Pattern {
    pub tracks: Vec<Track>,
    pub bpm: f32,
    pub steps_per_beat: f32,
    pub looping: bool,
    pub bus: crate::audio_engine::Bus,
}

impl Pattern {
    pub fn step_duration_seconds(&self) -> f32 {
        60.0 / (self.bpm * self.steps_per_beat)
    }

    #[allow(dead_code)]
    pub fn total_duration_seconds(&self) -> f32 {
        self.step_duration_seconds() * self.max_track_len() as f32
    }

    pub fn max_track_len(&self) -> usize {
        self.tracks.iter().map(|t| t.steps.len()).max().unwrap_or(0)
    }

    #[cfg(test)]
    fn note_ons_at_step(&self, step_idx: usize, owner: u64) -> Vec<NoteOn> {
        let mut notes = Vec::new();
        for track in 0..self.tracks.len() {
            let row = self.track_row(track, step_idx);
            if let Some(Step::Pitch(freq, params)) = row.map(|r| self.tracks[track].steps[r]) {
                let instrument = self.tracks[track].instrument_at(row.unwrap());
                notes.push(self.note_on(track, instrument, freq, params, owner));
            }
        }
        notes
    }

    /// The row of its own that `track` plays at the shared `step_idx`, or `None`
    /// once a one-shot track has run out.
    pub fn track_row(&self, track: usize, step_idx: usize) -> Option<usize> {
        let track = &self.tracks[track];
        // Differing-length rule: one shared global step index; each track maps
        // that index to its own timeline. In loop mode, each track wraps on its
        // own length. In non-loop mode, a shorter track becomes silent once it
        // reaches the end while longer tracks continue.
        // A track with no steps (an edit can leave one) plays nothing.
        if track.steps.is_empty() {
            None
        } else if self.looping {
            Some(step_idx % track.steps.len())
        } else if step_idx < track.steps.len() {
            Some(step_idx)
        } else {
            None
        }
    }

    /// The note-on for `track` playing `freq` on its instrument at
    /// `instrument` (see [`Track::instrument_at`]) with this step's params.
    /// No glide: the caller adds one from the track's playback history.
    pub fn note_on(
        &self,
        track: usize,
        instrument: InstrumentIndex,
        freq: f32,
        params: StepParams,
        owner: u64,
    ) -> NoteOn {
        let track = &self.tracks[track];
        let mut patch = *track.instrument(instrument);
        patch.freq_hz = Some(freq);
        if let Some(step_volume) = params.volume {
            patch.volume = Some(voice_volume(track.instrument(instrument), step_volume));
        }
        NoteOn {
            owner,
            patch,
            bus: self.bus,
            glide: None,
            tempo_bpm: self.bpm,
        }
    }
}

/// Ticks a step has: the unit step commands count time in (ADR 0023).
pub const TICKS_PER_STEP: u64 = 6;

/// A tick of the pattern clock: tick `tick` (0 to 5) of step `step`,
/// counted from 0 without wrapping. Tick 0 is the step's start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockTick {
    pub step: u64,
    pub tick: u8,
}

/// A pattern's clock: the shared timing source for all its tracks, counted
/// in output samples, so each step and each of its six ticks starts on an
/// exact sample whatever the frame rate, and the clock keeps time while
/// frames stall (ADR 0017). The mixer ticks it once per sample.
///
/// A `TPO` changes its tempo from the start of a step (ADR 0026): ticks
/// are then counted from that step, so no rounding builds up into drift
/// across tempo changes either.
#[derive(Debug, Clone, Copy)]
pub struct PatternClock {
    /// The tempo, in bpm.
    bpm: f32,
    steps_per_beat: f32,
    /// Samples per step at `bpm`. Fractional: each tick's start is worked
    /// out from `base_tick`'s, rounded once.
    step_samples: f64,
    /// Samples since the clock started.
    elapsed: u64,
    /// The next tick to start, counted from step 0's first without
    /// wrapping: step × 6 + tick.
    next_tick: u64,
    /// The first tick of the step the tempo last changed on (or the clock
    /// last sought or restarted to), and the sample it started on:
    /// fractional after a restart or a tempo change, so neither rounds an
    /// error into the steps after it, and a pattern's `TPO` times its
    /// steps as a song's does (ADR 0028).
    base_tick: u64,
    base_sample: f64,
}

impl PatternClock {
    pub fn new(pattern: &Pattern) -> Self {
        Self {
            bpm: pattern.bpm,
            steps_per_beat: pattern.steps_per_beat,
            step_samples: step_samples(pattern.bpm, pattern.steps_per_beat),
            elapsed: 0,
            next_tick: 0,
            base_tick: 0,
            base_sample: 0.0,
        }
    }

    /// The tempo the clock runs at, in bpm.
    pub fn bpm(&self) -> f32 {
        self.bpm
    }

    /// Sets the tempo from the start of the step last started: that step's
    /// remaining ticks and every step after it run at `bpm`.
    pub fn set_bpm(&mut self, bpm: f32) {
        // Before the first step after a seek has started, from that step.
        let step_tick = (self.next_tick.saturating_sub(1) / TICKS_PER_STEP * TICKS_PER_STEP)
            .max(self.base_tick);
        self.base_sample = self.exact_start(step_tick);
        self.base_tick = step_tick;
        self.bpm = bpm;
        self.step_samples = step_samples(bpm, self.steps_per_beat);
    }

    /// The exact, unrounded sample the next tick starts on.
    pub fn next_tick_at(&self) -> f64 {
        self.exact_start(self.next_tick)
    }

    /// How many of the next [`tick`](Self::tick)s start nothing: `0`
    /// when the next one starts a tick.
    pub fn quiet_samples(&self) -> u64 {
        self.tick_start(self.next_tick).saturating_sub(self.elapsed)
    }

    /// Sets the tempo from sample `at` (exact, unrounded), between ticks:
    /// what's left of the tick under way then lasts as long as the new
    /// tempo says, and every tick after it runs at `bpm`. How a song's
    /// `TPO` retimes every track's clock at once, each part-way through
    /// its own step (ADR 0028). Kept fractional, so it drifts no sample.
    pub fn retime(&mut self, bpm: f32, at: f64) {
        let left = self.next_tick_at() - at;
        let old = self.step_samples;
        self.step_samples = step_samples(bpm, self.steps_per_beat);
        self.base_sample = at + left * self.step_samples / old;
        self.base_tick = self.next_tick;
        self.bpm = bpm;
    }

    /// Moves the clock to the start of `step`: the next sample starts it.
    /// The tempo stays.
    pub fn seek(&mut self, step: u64) {
        self.next_tick = step * TICKS_PER_STEP;
        self.base_tick = self.next_tick;
        self.base_sample = self.elapsed as f64;
    }

    /// The tick the next [`PatternClock::tick`] starts, if it starts one.
    pub fn peek(&self) -> Option<ClockTick> {
        (self.elapsed >= self.tick_start(self.next_tick)).then_some(ClockTick {
            step: self.next_tick / TICKS_PER_STEP,
            tick: (self.next_tick % TICKS_PER_STEP) as u8,
        })
    }

    /// Counts the step about to start as step `from` and runs at
    /// `steps_per_beat` from it, at the same tempo. It starts on the
    /// sample it would have, and the steps after it are worked out from
    /// its exact, unrounded start, so restarting the clock at every
    /// phrase of a song drifts no sample from a clock never restarted.
    /// Call it between ticks, while no step is part-way through.
    pub fn restart(&mut self, steps_per_beat: f32, from: u64) {
        let step_tick = self.next_tick.div_ceil(TICKS_PER_STEP) * TICKS_PER_STEP;
        self.base_sample = self.exact_start(step_tick);
        self.base_tick = from * TICKS_PER_STEP;
        self.next_tick = self.base_tick;
        self.steps_per_beat = steps_per_beat;
        self.step_samples = step_samples(self.bpm, steps_per_beat);
    }

    /// Starts step `from` at exact sample `at` and runs at `bpm` and
    /// `steps_per_beat` from it, `now` being the sample the next
    /// [`PatternClock::tick`] counts: how a song starts every track of a
    /// row on the sample its row starts, whatever each played before
    /// (ADR 0036). Kept fractional, so it drifts no sample.
    pub fn start_at(&mut self, bpm: f32, steps_per_beat: f32, from: u64, at: f64, now: u64) {
        self.elapsed = now;
        self.base_sample = at;
        self.base_tick = from * TICKS_PER_STEP;
        self.next_tick = self.base_tick;
        self.bpm = bpm;
        self.steps_per_beat = steps_per_beat;
        self.step_samples = step_samples(bpm, steps_per_beat);
    }

    /// Advances one sample. Returns the tick that starts on this sample,
    /// if one does: tick 0 is a step's start.
    pub fn tick(&mut self) -> Option<ClockTick> {
        let started = (self.elapsed >= self.tick_start(self.next_tick)).then(|| {
            self.next_tick += 1;
            ClockTick {
                step: (self.next_tick - 1) / TICKS_PER_STEP,
                tick: ((self.next_tick - 1) % TICKS_PER_STEP) as u8,
            }
        });
        self.elapsed += 1;
        started
    }

    /// Counts `samples` samples that start no tick, as that many
    /// [`PatternClock::tick`]s would.
    #[cfg(desktop)]
    pub fn skip(&mut self, samples: u64) {
        debug_assert!(samples <= self.quiet_samples());
        self.elapsed += samples;
    }

    /// The sample tick `n` (step × 6 + tick, at or after `base_tick`)
    /// starts on: the base step's start plus a step per step since and a
    /// sixth of a step per tick, rounded once.
    fn tick_start(&self, n: u64) -> u64 {
        self.exact_start(n).round() as u64
    }

    /// The sample tick `n` starts on, unrounded.
    fn exact_start(&self, n: u64) -> f64 {
        let since = n - self.base_tick;
        let steps = (since / TICKS_PER_STEP) as f64;
        let tick = (since % TICKS_PER_STEP) as f64;
        self.base_sample
            + steps * self.step_samples
            + tick * self.step_samples / TICKS_PER_STEP as f64
    }
}

/// Samples in a step at `bpm`: at least a sample a tick, so no tick
/// shares a sample.
fn step_samples(bpm: f32, steps_per_beat: f32) -> f64 {
    let seconds = 60.0 / (f64::from(bpm) * f64::from(steps_per_beat));
    (seconds * f64::from(crate::synth::SAMPLE_RATE)).max(TICKS_PER_STEP as f64)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ParseError {}

pub fn note_to_freq(letter: char, accidental: i32, octave: i32) -> f32 {
    let midi = note_to_midi(letter, accidental, octave);
    midi_to_freq(midi)
}

fn note_to_midi(letter: char, accidental: i32, octave: i32) -> i32 {
    let note_offset = match letter.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return 0,
    };

    let midi = 12 * (octave + 1) + note_offset + accidental;
    midi.max(0)
}

pub fn midi_to_freq(midi: i32) -> f32 {
    let a4_midi = 69;
    let a4_freq = 440.0;
    let semitone_offset = (midi - a4_midi) as f32;
    a4_freq * 2.0_f32.powf(semitone_offset / 12.0)
}

pub fn parse_note_token(token: &str) -> Result<Step, ParseError> {
    let token = token.trim();

    if token == "-" {
        return Ok(Step::REST);
    }

    if token == "&" {
        return Ok(Step::TIE);
    }

    if token.is_empty() {
        return Err(ParseError {
            message: "Empty note token".to_string(),
        });
    }

    let mut chars = token.chars().peekable();

    let letter = match chars.next() {
        Some(c) if c.is_ascii_alphabetic() => {
            let upper = c.to_ascii_uppercase();
            if matches!(upper, 'A'..='G') {
                upper
            } else {
                return Err(ParseError {
                    message: format!("Invalid note: '{}' - must start with A-G", token),
                });
            }
        }
        _ => {
            return Err(ParseError {
                message: format!("Invalid note: '{}' - must start with A-G", token),
            });
        }
    };

    let mut accidental: i32 = 0;
    while let Some(&next_char) = chars.peek() {
        match next_char {
            '#' => {
                chars.next();
                accidental += 1;
            }
            'b' => {
                chars.next();
                accidental -= 1;
            }
            _ => break,
        }
    }

    if accidental.abs() > 1 {
        return Err(ParseError {
            message: format!("Invalid note: '{}' - double accidentals not allowed", token),
        });
    }

    let octave_str: String = chars.collect();
    if octave_str.is_empty() {
        return Err(ParseError {
            message: format!("Invalid note: '{}' - missing octave", token),
        });
    }

    let octave: i32 = octave_str.parse().map_err(|_| ParseError {
        message: format!("Invalid octave in '{}': must be a number", token),
    })?;

    let freq = note_to_freq(letter, accidental, octave);
    Ok(Step::Pitch(freq, StepParams::default()))
}
pub fn parse_step_string(input: &str) -> Result<Vec<Step>, ParseError> {
    let tokens: Vec<&str> = input.split(',').collect();
    let mut steps = Vec::new();

    for (idx, token) in tokens.iter().enumerate() {
        let trimmed = token.trim();

        if trimmed.is_empty() {
            return Err(ParseError {
                message: format!("Empty token at step index {}", idx),
            });
        }

        let step = parse_note_token(trimmed)?;
        steps.push(step);
    }

    Ok(steps)
}

#[cfg(test)]
pub fn compile_pattern(
    step_string: &str,
    bpm: f32,
    steps_per_beat: f32,
    patch: crate::audio_engine::InstrumentOpts,
    looping: bool,
    bus: crate::audio_engine::Bus,
) -> Result<Pattern, ParseError> {
    let mut tracks = BTreeMap::new();
    tracks.insert("main".to_string(), step_string.to_string());

    let mut patches = BTreeMap::new();
    patches.insert("main".to_string(), patch);

    compile_multi_track_pattern(&tracks, bpm, steps_per_beat, &patches, looping, bus)
}

#[cfg(test)]
pub fn compile_multi_track_pattern(
    track_steps: &BTreeMap<String, String>,
    bpm: f32,
    steps_per_beat: f32,
    patches: &BTreeMap<String, crate::audio_engine::InstrumentOpts>,
    looping: bool,
    bus: crate::audio_engine::Bus,
) -> Result<Pattern, ParseError> {
    if bpm <= 0.0 {
        return Err(ParseError {
            message: "bpm must be positive".to_string(),
        });
    }
    if steps_per_beat <= 0.0 {
        return Err(ParseError {
            message: "steps_per_beat must be positive".to_string(),
        });
    }

    if track_steps.is_empty() {
        return Err(ParseError {
            message: "pattern must have at least one track".to_string(),
        });
    }

    for track_name in track_steps.keys() {
        if !patches.contains_key(track_name) {
            return Err(ParseError {
                message: format!("missing instrument for track '{track_name}'"),
            });
        }
    }

    for instrument_name in patches.keys() {
        if !track_steps.contains_key(instrument_name) {
            return Err(ParseError {
                message: format!("instrument names unknown track '{instrument_name}'"),
            });
        }
    }

    let mut tracks = Vec::with_capacity(track_steps.len());
    for (track_name, step_string) in track_steps {
        let steps = parse_step_string(step_string)?;
        if steps.is_empty() {
            return Err(ParseError {
                message: format!("track '{track_name}' must have at least one step"),
            });
        }

        let patch = *patches.get(track_name).unwrap();

        tracks.push(Track {
            name: track_name.clone(),
            steps,
            patch,
            instrument_changes: Vec::new(),
        });
    }

    Ok(Pattern {
        tracks,
        bpm,
        steps_per_beat,
        looping,
        bus,
    })
}

#[cfg(test)]
pub fn compile_multi_track_pattern_with_steps(
    track_steps: &BTreeMap<String, Vec<Step>>,
    bpm: f32,
    steps_per_beat: f32,
    patches: &BTreeMap<String, crate::audio_engine::InstrumentOpts>,
    looping: bool,
    bus: crate::audio_engine::Bus,
) -> Result<Pattern, ParseError> {
    if bpm <= 0.0 {
        return Err(ParseError {
            message: "bpm must be positive".to_string(),
        });
    }
    if steps_per_beat <= 0.0 {
        return Err(ParseError {
            message: "steps_per_beat must be positive".to_string(),
        });
    }

    if track_steps.is_empty() {
        return Err(ParseError {
            message: "pattern must have at least one track".to_string(),
        });
    }

    for track_name in track_steps.keys() {
        if !patches.contains_key(track_name) {
            return Err(ParseError {
                message: format!("missing instrument for track '{track_name}'"),
            });
        }
    }

    for instrument_name in patches.keys() {
        if !track_steps.contains_key(instrument_name) {
            return Err(ParseError {
                message: format!("instrument names unknown track '{instrument_name}'"),
            });
        }
    }

    let mut tracks = Vec::with_capacity(track_steps.len());
    for (track_name, steps) in track_steps {
        if steps.is_empty() {
            return Err(ParseError {
                message: format!("track '{track_name}' must have at least one step"),
            });
        }

        let patch = *patches.get(track_name).unwrap();

        tracks.push(Track {
            name: track_name.clone(),
            steps: steps.clone(),
            patch,
            instrument_changes: Vec::new(),
        });
    }

    Ok(Pattern {
        tracks,
        bpm,
        steps_per_beat,
        looping,
        bus,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_engine::{Bus, InstrumentOpts, PartOpts};
    use std::collections::BTreeMap;

    fn default_patch() -> InstrumentOpts {
        InstrumentOpts {
            volume: Some(0.5),
            ..PartOpts {
                model: Some(0),
                attack_ms: Some(4.0),
                hold_ms: Some(0.0),
                decay_ms: Some(100.0),
                sustain: Some(0.0),
                release_ms: Some(10.0),
                ..Default::default()
            }
            .into()
        }
    }

    #[test]
    fn pitch_core_a4_is_440hz() {
        let freq = note_to_freq('A', 0, 4);
        assert!((freq - 440.0).abs() < 0.01);
    }

    #[test]
    fn pitch_core_octave_doubling() {
        let a3_freq = note_to_freq('A', 0, 3);
        let a4_freq = note_to_freq('A', 0, 4);
        let a5_freq = note_to_freq('A', 0, 5);

        assert!((a4_freq - a3_freq * 2.0).abs() < 0.01);
        assert!((a5_freq - a4_freq * 2.0).abs() < 0.01);
    }

    #[test]
    fn pitch_core_sharps_flats() {
        let c_freq = note_to_freq('C', 0, 4);
        let c_sharp_freq = note_to_freq('C', 1, 4);
        let d_flat_freq = note_to_freq('D', -1, 4);

        assert!((c_sharp_freq - d_flat_freq).abs() < 0.01);
        assert!(c_sharp_freq > c_freq);
    }

    #[test]
    fn parse_note_token_valid() {
        match (
            parse_note_token("A4"),
            parse_note_token("C#4"),
            parse_note_token("Db4"),
        ) {
            (
                Ok(Step::Pitch(freq_a, _)),
                Ok(Step::Pitch(freq_cs, _)),
                Ok(Step::Pitch(freq_db, _)),
            ) => {
                assert!((freq_a - 440.0).abs() < 0.01);
                assert!((freq_cs - freq_db).abs() < 0.01);
            }
            _ => panic!("Expected valid note tokens"),
        }
        assert_eq!(parse_note_token("-"), Ok(Step::REST));
        assert_eq!(
            parse_note_token("&"),
            Ok(Step::Tie {
                volume: None,
                cmds: StepCommands::NONE
            })
        );
    }

    #[test]
    fn parse_note_token_errors() {
        assert!(parse_note_token("").is_err());
        assert!(parse_note_token("Z4").is_err());
        assert!(parse_note_token("C").is_err());
        assert!(parse_note_token("C##4").is_err());
    }

    #[test]
    fn parse_step_string_simple() {
        let steps = parse_step_string("A4, -, C#4").unwrap();
        assert_eq!(steps.len(), 3);
        assert!(matches!(steps[0], Step::Pitch(..)));
        assert_eq!(steps[1], Step::REST);
        assert!(matches!(steps[2], Step::Pitch(..)));
    }

    #[test]
    fn parse_step_string_with_ties() {
        let steps = parse_step_string("A4, &, &, -, C#4, &").unwrap();
        assert_eq!(steps.len(), 6);
        assert!(matches!(steps[0], Step::Pitch(..)));
        assert_eq!(
            steps[1],
            Step::Tie {
                volume: None,
                cmds: StepCommands::NONE
            }
        );
        assert_eq!(
            steps[2],
            Step::Tie {
                volume: None,
                cmds: StepCommands::NONE
            }
        );
        assert_eq!(steps[3], Step::REST);
        assert!(matches!(steps[4], Step::Pitch(..)));
        assert_eq!(
            steps[5],
            Step::Tie {
                volume: None,
                cmds: StepCommands::NONE
            }
        );
    }

    #[test]
    fn parse_step_string_whitespace() {
        let s1 = parse_step_string("A4, -, C#4").unwrap();
        let s2 = parse_step_string("A4,  -  , C#4").unwrap();
        assert_eq!(s1.len(), s2.len());
    }

    #[test]
    fn parse_step_string_empty_token() {
        let result = parse_step_string("A4,,C#4");
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.message.contains("Empty token"));
        assert!(err.message.contains("step index 1"));
    }

    #[test]
    fn parse_step_string_trailing_comma() {
        let result = parse_step_string("A4, C4,");
        assert!(result.is_err());
    }

    #[test]
    fn compile_pattern_valid() {
        let patch = default_patch();
        let pattern = compile_pattern("A4, -, C#4", 120.0, 4.0, patch, true, Bus::Music).unwrap();
        assert_eq!(pattern.tracks.len(), 1);
        assert_eq!(pattern.tracks[0].steps.len(), 3);
        assert_eq!(pattern.bpm, 120.0);
        assert_eq!(pattern.steps_per_beat, 4.0);
        assert!(pattern.looping);
    }

    #[test]
    fn compile_pattern_rejects_invalid_bpm() {
        let patch = default_patch();
        assert!(compile_pattern("A4", 0.0, 4.0, patch, false, Bus::Music).is_err());
        let patch = default_patch();
        assert!(compile_pattern("A4", -10.0, 4.0, patch, false, Bus::Music).is_err());
    }

    #[test]
    fn compile_pattern_rejects_invalid_steps_per_beat() {
        let patch = default_patch();
        assert!(compile_pattern("A4", 120.0, 0.0, patch, false, Bus::Music).is_err());
        let patch = default_patch();
        assert!(compile_pattern("A4", 120.0, -2.0, patch, false, Bus::Music).is_err());
    }

    #[test]
    fn compile_pattern_rejects_empty_pattern() {
        let patch = default_patch();
        assert!(compile_pattern("", 120.0, 4.0, patch, false, Bus::Music).is_err());
    }

    #[test]
    fn pattern_step_duration() {
        let patch = default_patch();
        let pattern = compile_pattern("A4, -, C#4", 60.0, 1.0, patch, false, Bus::Music).unwrap();
        assert!((pattern.step_duration_seconds() - 1.0).abs() < 0.001);
    }

    #[test]
    fn pattern_step_duration_with_steps_per_beat() {
        let patch = default_patch();
        let pattern = compile_pattern("A4, -, C#4", 60.0, 4.0, patch, false, Bus::Music).unwrap();
        assert!((pattern.step_duration_seconds() - 0.25).abs() < 0.001);
    }

    #[test]
    fn pattern_total_duration() {
        let patch = default_patch();
        let pattern = compile_pattern("A4, -, C#4", 60.0, 2.0, patch, false, Bus::Music).unwrap();
        let step_dur = 60.0 / (60.0 * 2.0);
        let expected = step_dur * 3.0;
        assert!((pattern.total_duration_seconds() - expected).abs() < 0.001);
    }

    #[test]
    fn compile_multi_track_rejects_missing_patch() {
        let mut tracks = BTreeMap::new();
        tracks.insert("bass".to_string(), "A2, -".to_string());
        tracks.insert("lead".to_string(), "E4, -".to_string());

        let mut patches = BTreeMap::new();
        patches.insert("bass".to_string(), default_patch());

        let err = compile_multi_track_pattern(&tracks, 120.0, 4.0, &patches, true, Bus::Music)
            .unwrap_err();
        assert!(err.message.contains("missing instrument for track 'lead'"));
    }

    #[test]
    fn compile_multi_track_rejects_unknown_patch_track() {
        let mut tracks = BTreeMap::new();
        tracks.insert("bass".to_string(), "A2, -".to_string());

        let mut patches = BTreeMap::new();
        patches.insert("bass".to_string(), default_patch());
        patches.insert("leed".to_string(), default_patch());

        let err = compile_multi_track_pattern(&tracks, 120.0, 4.0, &patches, true, Bus::Music)
            .unwrap_err();
        assert!(
            err.message
                .contains("instrument names unknown track 'leed'")
        );
    }

    #[test]
    fn shared_clock_fires_all_tracks_on_same_step() {
        let mut tracks = BTreeMap::new();
        tracks.insert("bass".to_string(), "A2, C3".to_string());
        tracks.insert("lead".to_string(), "E4, G4".to_string());

        let mut patches = BTreeMap::new();
        patches.insert("bass".to_string(), default_patch());
        patches.insert("lead".to_string(), default_patch());

        let pattern =
            compile_multi_track_pattern(&tracks, 60.0, 1.0, &patches, true, Bus::Music).unwrap();
        let note_ons = pattern.note_ons_at_step(1, 0);
        assert_eq!(note_ons.len(), 2);
        let freqs: Vec<f32> = note_ons.iter().filter_map(|n| n.patch.freq_hz).collect();
        assert_eq!(freqs.len(), 2);
        assert!(
            freqs
                .iter()
                .any(|&f| (f - note_to_freq('C', 0, 3)).abs() < 0.01)
        );
        assert!(
            freqs
                .iter()
                .any(|&f| (f - note_to_freq('G', 0, 4)).abs() < 0.01)
        );
    }

    #[test]
    fn differing_track_lengths_loop_independently_on_shared_clock() {
        let mut tracks = BTreeMap::new();
        tracks.insert("bass".to_string(), "A2, C3".to_string());
        tracks.insert("lead".to_string(), "E4, G4, B4".to_string());

        let mut patches = BTreeMap::new();
        patches.insert("bass".to_string(), default_patch());
        patches.insert("lead".to_string(), default_patch());

        let pattern =
            compile_multi_track_pattern(&tracks, 60.0, 1.0, &patches, true, Bus::Music).unwrap();
        let note_ons = pattern.note_ons_at_step(2, 0);
        assert_eq!(note_ons.len(), 2);
        let freqs: Vec<f32> = note_ons.iter().filter_map(|n| n.patch.freq_hz).collect();
        assert_eq!(freqs.len(), 2);
        assert!(
            freqs
                .iter()
                .any(|&f| (f - note_to_freq('A', 0, 2)).abs() < 0.01)
        );
        assert!(
            freqs
                .iter()
                .any(|&f| (f - note_to_freq('B', 0, 4)).abs() < 0.01)
        );
    }

    /// Runs `clock` for `samples` samples: each step started, with the
    /// sample it started on.
    fn run(clock: &mut PatternClock, samples: u64) -> Vec<(u64, u64)> {
        run_ticks(clock, samples)
            .into_iter()
            .filter(|(_, t)| t.tick == 0)
            .map(|(n, t)| (n, t.step))
            .collect()
    }

    /// Runs `clock` for `samples` samples: each tick started, with the
    /// sample it started on.
    fn run_ticks(clock: &mut PatternClock, samples: u64) -> Vec<(u64, ClockTick)> {
        (0..samples)
            .filter_map(|n| clock.tick().map(|tick| (n, tick)))
            .collect()
    }

    #[test]
    fn pattern_clock_starts_six_ticks_a_step_on_their_own_samples() {
        // 256 bpm, 4 steps a beat: a step is 2812.5 samples at 48 kHz, a
        // tick 468.75.
        let pattern =
            compile_pattern("A4, -, C#4", 256.0, 4.0, default_patch(), true, Bus::Music).unwrap();
        let mut clock = PatternClock::new(&pattern);
        let ticks = run_ticks(&mut clock, 3_300);
        let at = |step, tick| ClockTick { step, tick };
        assert_eq!(
            ticks,
            vec![
                (0, at(0, 0)),
                (469, at(0, 1)),
                (938, at(0, 2)),
                (1_406, at(0, 3)),
                (1_875, at(0, 4)),
                (2_344, at(0, 5)),
                (2_813, at(1, 0)),
                (3_281, at(1, 1)),
            ]
        );
    }

    #[test]
    fn a_tick_after_1000_steps_has_not_drifted() {
        let pattern =
            compile_pattern("A4, -, C#4", 256.0, 4.0, default_patch(), true, Bus::Music).unwrap();
        let mut clock = PatternClock::new(&pattern);
        let ticks = run_ticks(&mut clock, 2_812_970);
        // Step 1000 starts on 2 812 500; its tick 1 is 468.75 later.
        assert_eq!(
            ticks.last(),
            Some(&(
                2_812_969,
                ClockTick {
                    step: 1000,
                    tick: 1
                }
            ))
        );
    }

    #[test]
    fn pattern_clock_starts_step_zero_on_the_first_sample() {
        let pattern =
            compile_pattern("A4, -, C#4", 120.0, 4.0, default_patch(), false, Bus::Music).unwrap();
        assert_eq!(
            PatternClock::new(&pattern).tick(),
            Some(ClockTick { step: 0, tick: 0 })
        );
    }

    #[test]
    fn pattern_clock_starts_each_step_a_step_length_of_samples_later() {
        // 60 bpm, one step a beat: a step is one second.
        let pattern =
            compile_pattern("A4, -, C#4", 60.0, 1.0, default_patch(), false, Bus::Music).unwrap();
        let mut clock = PatternClock::new(&pattern);
        let step = u64::from(crate::synth::SAMPLE_RATE);
        assert_eq!(
            run(&mut clock, 3 * step + 1),
            vec![(0, 0), (step, 1), (2 * step, 2), (3 * step, 3)]
        );
    }

    #[test]
    fn pattern_clock_keeps_its_tempo_on_a_48_khz_device() {
        // 120 bpm, one step a beat: a step is half a second, 24 000
        // frames of 48 kHz output.
        let pattern =
            compile_pattern("A4, -, C#4", 120.0, 1.0, default_patch(), false, Bus::Music).unwrap();
        let mut clock = PatternClock::new(&pattern);
        assert_eq!(
            run(&mut clock, 2 * 24_000 + 1),
            vec![(0, 0), (24_000, 1), (48_000, 2)]
        );
    }

    #[test]
    fn pattern_clock_rounds_fractional_steps_without_drifting() {
        // 256 bpm, 4 steps a beat: a step is 60/1024 s, 2812.5 samples at
        // 48 kHz.
        let pattern =
            compile_pattern("A4, -, C#4", 256.0, 4.0, default_patch(), true, Bus::Music).unwrap();
        let mut clock = PatternClock::new(&pattern);
        let started = run(&mut clock, 2_812_501);
        assert_eq!(started[1], (2_813, 1));
        assert_eq!(started[2], (5_625, 2));
        assert_eq!(
            started[1000],
            (2_812_500, 1000),
            "no drift after 1000 steps"
        );
    }

    #[test]
    fn pattern_clock_seek_starts_that_step_on_the_next_sample() {
        let pattern =
            compile_pattern("A4, -, C#4", 60.0, 1.0, default_patch(), false, Bus::Music).unwrap();
        let mut clock = PatternClock::new(&pattern);
        let _ = run(&mut clock, 100);
        clock.seek(2);
        let step = u64::from(crate::synth::SAMPLE_RATE);
        assert_eq!(run(&mut clock, step + 1), vec![(0, 2), (step, 3)]);
    }

    #[test]
    fn a_tempo_change_counts_its_steps_ticks_and_the_steps_after_from_that_steps_start() {
        // 60 bpm, one step a beat: a step is 48 000 samples. At 120 bpm
        // it's 24 000, a tick 4 000.
        let pattern =
            compile_pattern("A4, -, C#4", 60.0, 1.0, default_patch(), true, Bus::Music).unwrap();
        let mut clock = PatternClock::new(&pattern);
        let step = u64::from(crate::synth::SAMPLE_RATE);
        let _ = run_ticks(&mut clock, step + 1);
        clock.set_bpm(120.0);
        let ticks = run_ticks(&mut clock, 2 * 24_000);
        let at = |step, tick| ClockTick { step, tick };
        assert_eq!(ticks[0], (4_000 - 1, at(1, 1)));
        assert_eq!(ticks[5], (24_000 - 1, at(2, 0)));
        assert_eq!(ticks[11], (48_000 - 1, at(3, 0)));
        assert_eq!(clock.bpm(), 120.0);
    }

    #[test]
    fn steps_after_a_fractional_tempo_change_have_not_drifted() {
        // From step 3 at 256 bpm, 4 steps a beat: 2812.5 samples a step.
        let pattern =
            compile_pattern("A4, -, C#4", 60.0, 4.0, default_patch(), true, Bus::Music).unwrap();
        let mut clock = PatternClock::new(&pattern);
        let started = run(&mut clock, 3 * 12_000 + 1);
        assert_eq!(started.last(), Some(&(36_000, 3)));
        clock.set_bpm(256.0);
        let started = run(&mut clock, 2_812_501);
        // Run from the sample after step 3's start.
        assert_eq!(started[0], (2_813 - 1, 4));
        assert_eq!(
            started[999],
            (2_812_500 - 1, 1003),
            "no drift after 1000 steps"
        );
    }

    #[test]
    fn a_seek_keeps_the_tempo() {
        let pattern =
            compile_pattern("A4, -, C#4", 60.0, 1.0, default_patch(), true, Bus::Music).unwrap();
        let mut clock = PatternClock::new(&pattern);
        let _ = run(&mut clock, 1);
        clock.set_bpm(120.0);
        let _ = run(&mut clock, 30_000);
        clock.seek(0);
        assert_eq!(run(&mut clock, 24_001), vec![(0, 0), (24_000, 1)]);
    }

    #[test]
    fn util_note_parity() {
        use crate::api::setup_api_lua55;
        use mlua::prelude::*;

        let lua = Lua::new();
        setup_api_lua55(&lua);

        let util_src = include_str!("../runtime/util.lua");
        let util_table: LuaTable = lua.load(util_src).set_name("util.lua").eval().unwrap();
        lua.globals().set("util", util_table).unwrap();

        let test_notes = vec![
            ("C4", 0),
            ("C#4", 1),
            ("Db4", 1),
            ("D4", 2),
            ("E4", 4),
            ("F4", 5),
            ("G4", 7),
            ("A4", 9),
            ("B4", 11),
            ("C5", 12),
        ];

        let tolerance = 0.01;

        for (note_name, midi) in test_notes {
            let expected = midi_to_freq(69 + (midi - 9));

            let lua_result: f32 = lua
                .load(format!("return util.note('{}')", note_name))
                .eval()
                .unwrap();

            assert!(
                (lua_result - expected).abs() < tolerance,
                "Parity mismatch for {}: Lua={}, expected={}",
                note_name,
                lua_result,
                expected
            );
        }
    }

    #[test]
    fn step_pitch_with_default_params() {
        let step = parse_note_token("A4").unwrap();
        match step {
            Step::Pitch(freq, params) => {
                assert!((freq - 440.0).abs() < 0.01);
                assert!(params.volume.is_none());
            }
            _ => panic!("Expected Step::Pitch"),
        }
    }

    #[test]
    fn step_pitch_with_overrides() {
        let params = StepParams {
            volume: Some(0.8),
            cmds: StepCommands::NONE,
        };
        let step = Step::Pitch(440.0, params);
        match step {
            Step::Pitch(freq, p) => {
                assert!((freq - 440.0).abs() < 0.01);
                assert_eq!(p.volume, Some(0.8));
            }
            _ => panic!("Expected Step::Pitch"),
        }
    }

    #[test]
    fn a_step_volume_scales_its_track_patch_volume() {
        let mut tracks = BTreeMap::new();
        tracks.insert(
            "bass".to_string(),
            vec![
                Step::Pitch(
                    note_to_freq('A', 0, 2),
                    StepParams {
                        volume: Some(0.2),
                        cmds: StepCommands::NONE,
                    },
                ),
                Step::Pitch(note_to_freq('C', 0, 3), StepParams::default()),
            ],
        );
        tracks.insert(
            "lead".to_string(),
            vec![
                Step::Pitch(note_to_freq('E', 0, 4), StepParams::default()),
                Step::Pitch(
                    note_to_freq('G', 0, 4),
                    StepParams {
                        volume: Some(0.9),
                        cmds: StepCommands::NONE,
                    },
                ),
            ],
        );

        let mut patches = BTreeMap::new();
        patches.insert("bass".to_string(), {
            let mut p = default_patch();
            p.volume = Some(0.5);
            p
        });
        patches.insert("lead".to_string(), {
            let mut p = default_patch();
            p.volume = Some(0.3);
            p
        });

        let pattern =
            compile_multi_track_pattern_with_steps(&tracks, 60.0, 1.0, &patches, true, Bus::Music)
                .unwrap();

        let note_ons = pattern.note_ons_at_step(0, 0);
        assert_eq!(note_ons.len(), 2);
        let a2_freq = note_to_freq('A', 0, 2);
        let e4_freq = note_to_freq('E', 0, 4);
        let bass_note = note_ons
            .iter()
            .find(|n| n.patch.freq_hz.is_some_and(|f| (f - a2_freq).abs() < 0.01))
            .unwrap();
        let lead_note = note_ons
            .iter()
            .find(|n| n.patch.freq_hz.is_some_and(|f| (f - e4_freq).abs() < 0.01))
            .unwrap();

        assert!(
            (bass_note.patch.volume.unwrap_or(0.0) - 0.1).abs() < 0.001,
            "Bass step volume 0.2 scales its patch volume 0.5 to 0.1"
        );
        assert!(
            (lead_note.patch.volume.unwrap_or(0.0) - 0.3).abs() < 0.01,
            "Lead step has no override, should use default 0.3"
        );

        let note_ons = pattern.note_ons_at_step(1, 0);
        assert_eq!(note_ons.len(), 2);
        let c3_freq = note_to_freq('C', 0, 3);
        let g4_freq = note_to_freq('G', 0, 4);
        let bass_note = note_ons
            .iter()
            .find(|n| n.patch.freq_hz.is_some_and(|f| (f - c3_freq).abs() < 0.01))
            .unwrap();
        let lead_note = note_ons
            .iter()
            .find(|n| n.patch.freq_hz.is_some_and(|f| (f - g4_freq).abs() < 0.01))
            .unwrap();

        assert!(
            (bass_note.patch.volume.unwrap_or(0.0) - 0.5).abs() < 0.01,
            "Bass step 2 has no override, should use default 0.5"
        );
        assert!(
            (lead_note.patch.volume.unwrap_or(0.0) - 0.27).abs() < 0.001,
            "Lead step volume 0.9 scales its patch volume 0.3 to 0.27"
        );
    }

    #[test]
    fn step_string_remains_pitch_only() {
        let result = parse_step_string("A4, C4, E4");
        assert!(result.is_ok());
        let steps = result.unwrap();
        assert_eq!(steps.len(), 3);
        for step in steps {
            match step {
                Step::Pitch(_, params) => {
                    assert!(params.volume.is_none());
                }
                _ => panic!("Step string should only contain pitches"),
            }
        }
    }
}
