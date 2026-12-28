//! **Bounce**: printing to WAV files. A **song** goes to `bounces/`: see
//! [`song`](self::song). The rest of this module prints each **instrument
//! file** of a project, played at one note, to a WAV file in `sfx/`:
//! `instruments/<name>.lua` becomes
//! `sfx/<name>.wav`, where a sample part (`sample = "<name>"`)
//! finds it.
//! `nekomata bounce` and the instrument editor's Bounce and Bounce all
//! buttons all call [`bounce_project`].
//!
//! - Each instrument plays alone on an engine of its own, at its base
//!   pitch (its frequency) unless a note is given.
//! - One that [holds a part](holds_a_part) is released after the hold
//!   time (500 ms unless set); a one-shot is never released, as a game's
//!   `synth.sfx` plays it, so it rings out whole.
//! - The file ends once the sound has fallen below -60 dBFS for good, or
//!   at 10 s for a sound that never dies away.
//! - Dry by default: the instrument alone, mono and centred, whatever
//!   its **pan**, its parts' or their pan modulators (the game pans the
//!   sound effect as it plays it). Wet: with the **sends** as the project's `sends.lua` sets them, stereo and
//!   panned, until their tails die too.
//! - 16-bit PCM at the synth's 48 kHz, taken after the mixer's soft clip
//!   at full bus volume and never normalized, so a bounced sfx is as loud
//!   as the synthesized one.
//! - Each file carries a marker naming the instrument file it came from.
//!   A bounce overwrites a file with the marker; one without (a
//!   hand-made sound of the same name) is skipped unless forced.
//! - A sample part (ADR 0033) plays its file from the project's `sfx/`.
//!   An instrument playing the very file its bounce would write
//!   (`instruments/jump.lua` playing `sfx/jump.wav`) is never bounced,
//!   forced or not.
//! - An instrument that can't be read, plays a sample that can't be,
//!   or makes no sound, is skipped with the reason; the others are still
//!   bounced.

pub(crate) mod song;

use super::instrument_doc::{self, InstrumentDoc, holds_a_part};
use crate::audio_engine::{AudioEngine, Bus, Event};
use crate::modulator::ModDest;
use crate::sample::bank::{sample_of, sample_problem};
use crate::sample::{SampleId, SampleName};
use crate::synth::SAMPLE_RATE;
use std::path::{Path, PathBuf};

/// What to bounce and how.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Options {
    /// The one instrument to bounce, by name (or its file's path); `None`
    /// bounces them all.
    pub only: Option<String>,
    /// The MIDI note every instrument is played at; `None` plays each at
    /// its own base pitch (its frequency).
    pub note: Option<f32>,
    /// How long a note is held before it is released, in ms, for an
    /// instrument with a part that holds while its note does.
    pub hold_ms: usize,
    /// Whether the **sends** are bounced too, as the project's `sends.lua`
    /// sets them: a stereo file. Otherwise the dry sound alone, mono.
    pub wet: bool,
    /// Whether a WAV a bounce didn't write is overwritten.
    pub force: bool,
}

/// How long a note is held by default, in ms.
pub(crate) const DEFAULT_HOLD_MS: usize = 500;

impl Default for Options {
    fn default() -> Self {
        Self {
            only: None,
            note: None,
            hold_ms: DEFAULT_HOLD_MS,
            wet: false,
            force: false,
        }
    }
}

/// What a bounce did with each instrument file.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Report {
    /// Each instrument by name, in name order, and what became of it.
    pub instruments: Vec<(String, Outcome)>,
    /// The problems a wet bounce found in the project's `sends.lua`.
    pub sends_warnings: Vec<String>,
}

/// What became of one instrument.
#[derive(Debug, PartialEq)]
pub(crate) enum Outcome {
    /// Bounced to `path`: `channels` (1 dry, 2 wet), lasting `ms`.
    Written {
        path: PathBuf,
        channels: u16,
        ms: usize,
    },
    /// Not bounced, and why.
    Skipped(Skip),
}

/// Why an instrument wasn't bounced.
#[derive(Debug, PartialEq)]
pub(crate) enum Skip {
    /// `sfx/<name>.wav` is there and no bounce wrote it.
    HandMade,
    /// The instrument file can't be read, or its WAV can't be written,
    /// and why.
    Failed(String),
    /// It made no sound above the bounce's floor (-60 dBFS).
    Silent,
}

impl Report {
    /// The names of the instruments written.
    fn written(&self) -> Vec<&str> {
        self.instruments
            .iter()
            .filter(|(_, o)| matches!(o, Outcome::Written { .. }))
            .map(|(name, _)| name.as_str())
            .collect()
    }

    /// Whether every instrument was written.
    pub(crate) fn all_bounced(&self) -> bool {
        self.written().len() == self.instruments.len()
    }

    /// What became of instrument `name`, in a line.
    fn line(name: &str, outcome: &Outcome) -> String {
        match outcome {
            Outcome::Written { channels, ms, .. } => {
                let shape = if *channels == 1 { "mono" } else { "stereo" };
                format!("instruments/{name}.lua -> sfx/{name}.wav ({shape}, {ms} ms)")
            }
            Outcome::Skipped(Skip::HandMade) => {
                format!("skipped instruments/{name}.lua: sfx/{name}.wav wasn't written by a bounce")
            }
            Outcome::Skipped(Skip::Failed(why)) => format!("skipped instruments/{name}.lua: {why}"),
            Outcome::Skipped(Skip::Silent) => {
                format!("skipped instruments/{name}.lua: it makes no sound")
            }
        }
    }

    /// One line for a toast: the instruments written, then each skipped
    /// one and why.
    pub(crate) fn summary(&self) -> String {
        let written = self.written();
        let mut parts = Vec::new();
        if !written.is_empty() {
            parts.push(format!("bounced {} to sfx/", written.join(", ")));
        }
        parts.extend(
            self.instruments
                .iter()
                .filter(|(_, o)| matches!(o, Outcome::Skipped(_)))
                .map(|(name, o)| Self::line(name, o)),
        );
        parts.join("; ")
    }
}

/// The `nekomata bounce` command: bounces the project at `path` and says
/// what became of each instrument. Fails when one wasn't bounced.
pub(crate) fn run(path: &str, opts: &Options) -> crate::error::Result<()> {
    let dir = project_dir(path);
    let report = bounce_project(dir, opts).map_err(crate::error::Error::Cli)?;
    for (name, outcome) in &report.instruments {
        match outcome {
            Outcome::Written { .. } => println!("{}", Report::line(name, outcome)),
            Outcome::Skipped(_) => eprintln!("{}", Report::line(name, outcome)),
        }
    }
    for warning in &report.sends_warnings {
        eprintln!("{warning}");
    }
    if report.instruments.is_empty() {
        println!(
            "no instrument files in {}",
            dir.join("instruments").display()
        );
    }
    if report
        .instruments
        .iter()
        .any(|(_, o)| *o == Outcome::Skipped(Skip::HandMade))
    {
        eprintln!("--force overwrites a sound in sfx/ that a bounce didn't write");
    }
    if report.all_bounced() {
        Ok(())
    } else {
        let skipped = report.instruments.len() - report.written().len();
        Err(crate::error::Error::Cli(format!(
            "{skipped} instrument(s) not bounced"
        )))
    }
}

/// The project folder a command's `path` names: the folder itself, or the
/// one its script is in.
fn project_dir(path: &str) -> &Path {
    let dir = Path::new(path);
    if dir.is_file() {
        dir.parent().unwrap_or(Path::new("."))
    } else {
        dir
    }
}

/// The name a command's `name` gives: a file's, without its folder and
/// extension, or the name itself.
fn file_name(name: &str) -> String {
    let path = Path::new(name);
    path.file_stem()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// The **sends** a wet bounce plays through, and the problems in their
/// file. Read as the game reads the default space (`spaces::read_space`):
/// lossily, the defaults when there is no file.
fn project_sends(dir: &Path) -> (crate::sends::Sends, Vec<String>) {
    match std::fs::read(dir.join(crate::sends::FILE)) {
        Ok(bytes) => crate::sends::read(&String::from_utf8_lossy(&bytes)),
        Err(_) => Default::default(),
    }
}

/// Whether a file is at `path` that no bounce wrote. One that can't be
/// read is no bounce's either.
fn is_hand_made(path: &Path) -> bool {
    path.exists() && !std::fs::read(path).is_ok_and(|b| is_bounce(&b))
}

/// `e`, an error on `what`, as a message.
fn io_error(what: &Path, e: std::io::Error) -> String {
    format!("{}: {e}", what.display())
}

/// Bounces the project at `dir` (see the module doc). An error is one
/// that leaves nothing to bounce: no `instruments/` folder, or no
/// instrument file of the one name asked for.
pub(crate) fn bounce_project(dir: &Path, opts: &Options) -> Result<Report, String> {
    let instruments = dir.join("instruments");
    let files: Vec<PathBuf> = match &opts.only {
        Some(name) => {
            let name = file_name(name);
            let file = instruments.join(format!("{name}.lua"));
            if !file.is_file() {
                return Err(format!("no instruments/{name}.lua in {}", dir.display()));
            }
            vec![file]
        }
        None => {
            let mut files: Vec<PathBuf> = std::fs::read_dir(&instruments)
                .map_err(|e| io_error(&instruments, e))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "lua"))
                .collect();
            files.sort();
            files
        }
    };
    let mut report = Report::default();
    let sends = opts.wet.then(|| {
        let (sends, warnings) = project_sends(dir);
        report.sends_warnings = warnings;
        sends
    });
    for file in files {
        let name = file
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let outcome = bounce_one(dir, &name, opts, sends);
        report.instruments.push((name, outcome));
    }
    Ok(report)
}

/// Bounces `instruments/<name>.lua` of the project at `dir`.
fn bounce_one(
    dir: &Path,
    name: &str,
    opts: &Options,
    sends: Option<crate::sends::Sends>,
) -> Outcome {
    let file = dir.join("instruments").join(format!("{name}.lua"));
    let doc = std::fs::read_to_string(&file)
        .map_err(|e| io_error(&file, e))
        .and_then(|text| instrument_doc::load_in(&text, Some(dir)));
    let mut doc = match doc {
        Ok(doc) => doc,
        Err(why) => return Outcome::Skipped(Skip::Failed(why)),
    };
    if let Some(note) = opts.note {
        doc.freq = super::pitch::midi_to_hz(note);
    }
    let sfx = dir.join("sfx");
    let path = sfx.join(format!("{name}.wav"));
    // Its bounce would overwrite the very sample it plays, forced or not.
    if doc.parts().any(|p| p.sample.as_deref() == Some(name)) {
        return Outcome::Skipped(Skip::Failed(format!(
            "it plays sfx/{name}.wav, the file its bounce would write"
        )));
    }
    if !opts.force && is_hand_made(&path) {
        return Outcome::Skipped(Skip::HandMade);
    }
    let samples = match load_samples(&sfx, &doc) {
        Ok(samples) => samples,
        Err(why) => return Outcome::Skipped(Skip::Failed(why)),
    };
    let Some((channels, samples)) = bounce_samples(&doc, &samples, opts.hold_ms, sends) else {
        return Outcome::Skipped(Skip::Silent);
    };
    match write_wav(
        &path,
        channels,
        &samples,
        &format!("instruments/{name}.lua"),
    ) {
        Ok(ms) => Outcome::Written { ms, path, channels },
        Err(why) => Outcome::Skipped(Skip::Failed(why)),
    }
}

/// Writes `samples`, interleaved over `channels`, to the WAV file `path`,
/// making its folder and marking it as a bounce of the project file
/// `source`. Returns how long it lasts, in ms.
fn write_wav(path: &Path, channels: u16, samples: &[f32], source: &str) -> Result<usize, String> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| io_error(folder, e))?;
    }
    let bytes = wav(channels, samples, &format!("{MARKER}{source}"));
    std::fs::write(path, bytes).map_err(|e| io_error(path, e))?;
    Ok(samples.len() / usize::from(channels) * 1000 / SAMPLE_RATE as usize)
}

/// The samples `doc`'s sample parts play, read from the project's `sfx`
/// folder, or the first that can't be, named as the game names it. A
/// file already registered (the tools window's own, or an earlier
/// bounce's) keeps its id: registering the same audio twice doesn't copy
/// it.
pub(super) fn load_samples(
    sfx: &Path,
    doc: &InstrumentDoc,
) -> Result<Vec<(SampleName, SampleId)>, String> {
    doc.parts()
        .filter_map(|p| p.sample.as_deref())
        .map(|stem| {
            let name = SampleName::intern(stem)?;
            let bytes = match std::fs::read(sfx.join(format!("{stem}.wav"))) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Err(sample_problem(stem, None));
                }
                read => read.ok(),
            };
            let id = sample_of(bytes).map_err(|why| sample_problem(stem, Some(&why)))?;
            Ok((name, id))
        })
        .collect()
}

/// The level a bounce ends below: -60 dBFS, linear.
const FLOOR: f32 = 0.001;
/// The longest an instrument's bounce runs, and a song's after the song
/// has ended, in ms, so a sound that never dies away still ends.
const MAX_MS: usize = 10_000;
/// How long a bounce renders on past the last audible sample before it
/// decides the sound has ended, in ms.
const QUIET_MS: usize = 500;
/// The same for a wet bounce: longer than the longest gap between a
/// delay's echoes.
const WET_QUIET_MS: usize = crate::plaits::DELAY_MAX_TIME_MS as usize + QUIET_MS;
/// Frames rendered at a time.
const BLOCK: usize = SAMPLE_RATE as usize / 100;

/// How many frames `ms` milliseconds last.
fn frames(ms: usize) -> usize {
    SAMPLE_RATE as usize * ms / 1000
}

/// The samples of `doc`'s bounce: played alone at its frequency, released
/// after `hold_ms` when it [holds a part](holds_a_part) (one without is a
/// one-shot, never released, as a game's `synth.sfx` plays it), until it falls below [`FLOOR`] (or
/// [`MAX_MS`]). Dry without `sends`: one channel, the dry mix. With
/// them: two, interleaved, the dry mix and the sends' returns. `None`
/// when it never rises above [`FLOOR`].
fn bounce_samples(
    doc: &InstrumentDoc,
    samples: &[(SampleName, SampleId)],
    hold_ms: usize,
    sends: Option<crate::sends::Sends>,
) -> Option<(u16, Vec<f32>)> {
    let wet = sends.is_some();
    let mut instrument = doc.to_opts().resolve(1, Bus::Sfx);
    // A dry bounce is one channel: the game places it with the pan it
    // plays it at, so the instrument's own pan, its parts' and their pan
    // modulators stay out (ADR 0031, ADR 0032).
    if !wet {
        instrument.pan = 0.0;
        for part in instrument.parts.iter_mut().flatten() {
            part.pan = 0.0;
            for i in 0..part.mods.count() {
                if let Some(m) = part.mods.get_mut(i).filter(|m| m.dest == ModDest::Pan) {
                    m.amount = 0.0;
                }
            }
        }
    }
    let id = instrument.id;
    let mut engine = AudioEngine::offline(sends);
    for &(name, id) in samples {
        engine.set_sample(name, Some(id));
    }
    engine.post(Event::NoteOn(instrument));
    let mut release = holds_a_part(doc).then(|| frames(hold_ms));
    let max = frames(MAX_MS);
    let quiet = frames(if wet { WET_QUIET_MS } else { QUIET_MS });
    let mut stereo = Vec::new();
    // Frames up to and including the last audible one.
    let mut audible = 0;
    while stereo.len() / 2 < max {
        let at = stereo.len() / 2;
        if release.is_some_and(|r| at >= r) {
            engine.post(Event::NoteOff { id });
            release = None;
        }
        let until = release.unwrap_or(max).min(max);
        let block = engine.render_offline(BLOCK.min(until - at));
        if let Some(i) = block.iter().rposition(|s| s.abs() > FLOOR) {
            audible = at + i / 2 + 1;
        }
        stereo.extend(block);
        if release.is_none() && audible > 0 && stereo.len() / 2 - audible >= quiet {
            break;
        }
    }
    if audible == 0 {
        return None;
    }
    stereo.truncate(audible * 2);
    Some(if wet {
        (2, stereo)
    } else {
        // No sends: both channels carry the same dry mix.
        (1, stereo.into_iter().step_by(2).collect())
    })
}

/// How a bounced WAV's marker starts: the software tag (`ISFT`) of its
/// `LIST`/`INFO` chunk, which WAV readers skip. The path of the
/// instrument or song file it came from follows.
const MARKER: &str = "nekomata bounce of ";

/// Whether the WAV file `bytes` carries a bounce's [`MARKER`].
fn is_bounce(bytes: &[u8]) -> bool {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return false;
    }
    let u32_at = |i: usize| -> Option<usize> {
        let b = bytes.get(i..i + 4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let mut pos = 12;
    while let Some(len) = u32_at(pos + 4) {
        let body = bytes
            .get(pos + 8..(pos + 8).saturating_add(len))
            .unwrap_or(&[]);
        if &bytes[pos..pos + 4] == b"LIST" && body.starts_with(b"INFOISFT") {
            return body
                .get(12..)
                .is_some_and(|tag| tag.starts_with(MARKER.as_bytes()));
        }
        pos += 8 + len + len % 2;
    }
    false
}

/// A 16-bit PCM WAV file at the synth's rate holding `samples`,
/// interleaved over `channels`, its `LIST`/`INFO` chunk tagging it with
/// `software`.
fn wav(channels: u16, samples: &[f32], software: &str) -> Vec<u8> {
    let data: Vec<u8> = samples
        .iter()
        .flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes())
        .collect();
    // A null-terminated string, padded to an even length.
    let mut tag = software.as_bytes().to_vec();
    tag.push(0);
    let tag_len = tag.len() as u32;
    if tag.len() % 2 == 1 {
        tag.push(0);
    }
    let list_len = 4 + 8 + tag.len() as u32;
    let block = channels * 2;
    let riff_len = 4 + (8 + 16) + (8 + list_len) + (8 + data.len() as u32);
    let mut out = Vec::with_capacity(8 + riff_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_len.to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * u32::from(block)).to_le_bytes());
    out.extend_from_slice(&block.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"LIST");
    out.extend_from_slice(&list_len.to_le_bytes());
    out.extend_from_slice(b"INFOISFT");
    out.extend_from_slice(&tag_len.to_le_bytes());
    out.extend_from_slice(&tag);
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project folder holding `files` (path, text).
    pub(super) fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir
    }

    /// A WAV file read back: its format and each channel's samples.
    pub(super) struct Wav {
        pub channels: u16,
        pub rate: u32,
        pub bits: u16,
        pub samples: Vec<Vec<f32>>,
    }

    /// Reads the 16-bit PCM WAV at `path`.
    pub(super) fn read_wav(path: &Path) -> Wav {
        let data = std::fs::read(path).unwrap();
        assert_eq!(&data[..4], b"RIFF");
        assert_eq!(&data[8..12], b"WAVE");
        let u16_at = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]);
        let u32_at =
            |i: usize| u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
        assert_eq!(u32_at(4) as usize, data.len() - 8, "the RIFF size");
        let (mut format, mut samples) = (None, None);
        let mut pos = 12;
        while pos + 8 <= data.len() {
            let len = u32_at(pos + 4) as usize;
            let body = pos + 8;
            match &data[pos..pos + 4] {
                b"fmt " => {
                    format = Some((
                        u16_at(body),
                        u16_at(body + 2),
                        u32_at(body + 4),
                        u16_at(body + 14),
                    ))
                }
                b"data" => samples = Some(&data[body..body + len]),
                _ => {}
            }
            pos = body + len + len % 2;
        }
        let (tag, channels, rate, bits) = format.expect("a fmt chunk");
        assert_eq!(tag, 1, "PCM");
        let frames: Vec<i16> = samples
            .expect("a data chunk")
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&b| i16::from_le_bytes(b))
            .collect();
        let samples = (0..channels as usize)
            .map(|c| {
                frames
                    .iter()
                    .skip(c)
                    .step_by(channels as usize)
                    .map(|&s| f32::from(s) / 32768.0)
                    .collect()
            })
            .collect();
        Wav {
            channels,
            rate,
            bits,
            samples,
        }
    }

    fn all() -> Options {
        Options::default()
    }

    pub(super) const PLUCK: &str =
        "return { model = synth.STRING, harmonics = 0.2, timbre = 0.5, morph = 0.4 }\n";
    pub(super) const PAD: &str = "return { model = synth.VA, shape = synth.ADSR, attack = 0.01, \
                       decay = 0.1, sustain = 0.8, release = 0.1 }\n";

    #[test]
    fn bouncing_a_project_writes_each_instrument_to_sfx_as_16_bit_48_khz_mono() {
        let dir = project(&[
            ("instruments/pluck.lua", PLUCK),
            ("instruments/pad.lua", PAD),
        ]);
        let report = bounce_project(dir.path(), &all()).unwrap();
        let names: Vec<&str> = report.instruments.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["pad", "pluck"]);
        for name in names {
            let wav = read_wav(&dir.path().join(format!("sfx/{name}.wav")));
            assert_eq!(
                (wav.channels, wav.rate, wav.bits),
                (1, 48_000, 16),
                "{name}"
            );
            let peak = wav.samples[0].iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.05, "{name} sounds: peak {peak}");
        }
    }

    /// The number of frames until `mono` last rises above -60 dBFS.
    fn audible_frames(mono: &[f32]) -> usize {
        mono.iter()
            .rposition(|s| s.abs() > 0.001)
            .map_or(0, |i| i + 1)
    }

    /// `text`'s instrument played alone, never released, for `ms`, as the
    /// engine's own test render plays it: the left channel.
    fn heard(text: &str, ms: usize) -> Vec<f32> {
        let doc = instrument_doc::load(text).unwrap();
        AudioEngine::render_alone_for_test(doc.to_opts().resolve(1, Bus::Sfx), frames(ms))
    }

    const MS: usize = SAMPLE_RATE as usize / 1000;

    #[test]
    fn a_one_shot_rings_out_unreleased_and_ends_where_it_falls_below_minus_60_db() {
        // A long string: rings for seconds, longer than any fixed window.
        let string =
            "return { model = synth.STRING, harmonics = 0.2, timbre = 0.8, morph = 0.4 }\n";
        let dir = project(&[("instruments/string.lua", string)]);
        bounce_project(dir.path(), &all()).unwrap();
        let got = read_wav(&dir.path().join("sfx/string.wav"))
            .samples
            .remove(0);
        let want = audible_frames(&heard(string, 6000));
        assert!(want > 1500 * MS, "the string rings {} ms", want / MS);
        assert!(
            got.len().abs_diff(want) <= 10 * MS,
            "bounced {} ms, heard {} ms",
            got.len() / MS,
            want / MS
        );
    }

    /// `text`'s instrument played alone, released after `held_ms`, for
    /// `ms`, as the engine's own test render plays it: the left channel.
    fn heard_released(text: &str, held_ms: usize, ms: usize) -> Vec<f32> {
        let doc = instrument_doc::load(text).unwrap();
        AudioEngine::render_released_for_test(
            doc.to_opts().resolve(1, Bus::Sfx),
            held_ms * MS,
            ms * MS,
        )
    }

    #[test]
    fn a_sustained_instrument_is_released_after_the_hold_and_its_release_tail_kept() {
        let dir = project(&[("instruments/pad.lua", PAD)]);
        let mut lengths = Vec::new();
        for hold_ms in [DEFAULT_HOLD_MS, 1500] {
            let opts = Options { hold_ms, ..all() };
            bounce_project(dir.path(), &opts).unwrap();
            let got = read_wav(&dir.path().join("sfx/pad.wav")).samples.remove(0);
            let want = audible_frames(&heard_released(PAD, hold_ms, hold_ms + 2000));
            assert!(want > hold_ms * MS, "the pad sounds past its release");
            assert!(
                got.len().abs_diff(want) <= 10 * MS,
                "held {hold_ms} ms: bounced {} ms, heard {} ms",
                got.len() / MS,
                want / MS
            );
            lengths.push(got.len());
        }
        let longer = lengths[1] - lengths[0];
        assert!(
            longer.abs_diff(1000 * MS) <= 10 * MS,
            "a second more of hold: {} ms longer",
            longer / MS
        );
    }

    /// The pitch of the steady stretch of a bounced sound, in Hz.
    fn pitch_of(mono: &[f32]) -> f32 {
        super::super::measure::pitch_hz(&mono[100 * MS..400 * MS]).expect("a pitch")
    }

    #[test]
    fn each_instrument_plays_at_its_own_base_pitch_unless_a_note_is_given() {
        let low = "return { model = synth.VA, freq = 220, shape = synth.ADSR, \
                   attack = 0.01, decay = 0.1, sustain = 0.8, release = 0.1 }\n";
        let dir = project(&[("instruments/low.lua", low)]);
        bounce_project(dir.path(), &all()).unwrap();
        let got = pitch_of(&read_wav(&dir.path().join("sfx/low.wav")).samples[0]);
        assert!(
            super::super::measure::cents(got, 220.0).abs() < 5.0,
            "base pitch: {got} Hz"
        );
        let a4 = Options {
            note: Some(69.0),
            ..all()
        };
        bounce_project(dir.path(), &a4).unwrap();
        let got = pitch_of(&read_wav(&dir.path().join("sfx/low.wav")).samples[0]);
        assert!(
            super::super::measure::cents(got, 440.0).abs() < 5.0,
            "A4: {got} Hz"
        );
    }

    #[test]
    fn a_wet_bounce_is_stereo_with_the_projects_sends_and_runs_until_their_tails_die() {
        let wet_pluck = "return { model = synth.STRING, harmonics = 0.2, timbre = 0.5, \
                         morph = 0.2, reverb = 0.6 }\n";
        let dir = project(&[("instruments/pluck.lua", wet_pluck)]);
        let path = dir.path().join("sfx/pluck.wav");
        bounce_project(dir.path(), &all()).unwrap();
        let dry = read_wav(&path);
        assert_eq!(dry.channels, 1, "dry is mono");
        let wet = Options { wet: true, ..all() };
        bounce_project(dir.path(), &wet).unwrap();
        let default_sends = read_wav(&path);
        assert_eq!(default_sends.channels, 2, "wet is stereo");
        let [l, r] = &default_sends.samples[..] else {
            unreachable!()
        };
        assert!(
            l.iter().zip(r).any(|(l, r)| (l - r).abs() > 0.01),
            "the reverb is stereo"
        );
        assert!(
            l.len() > dry.samples[0].len() + 200 * MS,
            "the reverb tail runs past the dry sound: {} ms wet, {} ms dry",
            l.len() / MS,
            dry.samples[0].len() / MS
        );
        // A longer reverb in the project's sends.lua: a longer tail.
        std::fs::write(
            dir.path().join("sends.lua"),
            "return { reverb = { decay = 0.95 } }\n",
        )
        .unwrap();
        bounce_project(dir.path(), &wet).unwrap();
        let long = read_wav(&path);
        assert!(
            long.samples[0].len() > l.len() + 200 * MS,
            "sends.lua's long reverb: {} ms, the default's: {} ms",
            long.samples[0].len() / MS,
            l.len() / MS
        );
    }

    #[test]
    fn a_dry_bounce_ignores_pan_and_a_wet_one_keeps_it() {
        let pluck = |pan: &str| {
            format!(
                "return {{ model = synth.STRING, harmonics = 0.2, timbre = 0.5, morph = 0.2, \
                 pan = {pan} }}\n"
            )
        };
        let bounced = |text: &str, options: &Options| {
            let dir = project(&[("instruments/pluck.lua", text)]);
            bounce_project(dir.path(), options).unwrap();
            read_wav(&dir.path().join("sfx/pluck.wav"))
        };
        let centred = bounced(&pluck("0"), &all());
        let left = bounced(&pluck("-1"), &all());
        assert_eq!(left.channels, 1, "dry is mono");
        assert_eq!(left.samples, centred.samples, "a dry bounce plays centred");

        let wet = Options { wet: true, ..all() };
        let left = bounced(&pluck("-1"), &wet);
        let [l, r] = &left.samples[..] else {
            unreachable!()
        };
        assert!(
            l.iter().any(|s| s.abs() > 0.01),
            "hard left sounds on the left"
        );
        assert!(
            r.iter().all(|s| *s == 0.0),
            "and not on the right, with no send"
        );

        // With one, its echoes are on its side too, at delay width 0.
        let dir = project(&[
            (
                "instruments/pluck.lua",
                &pluck("-1").replace("pan", "delay_send = 1, pan"),
            ),
            ("sends.lua", "return { delay = { width = 0 } }\n"),
        ]);
        bounce_project(dir.path(), &wet).unwrap();
        let echoed = read_wav(&dir.path().join("sfx/pluck.wav"));
        let [echoed_l, echoed_r] = &echoed.samples[..] else {
            unreachable!()
        };
        assert!(
            echoed_l.len() > l.len() + 200 * MS,
            "the echoes run past the dry sound"
        );
        assert!(
            echoed_r.iter().all(|s| *s == 0.0),
            "and stay on the voice's side"
        );
    }

    #[test]
    fn a_dry_bounce_ignores_part_pans_and_a_wet_one_keeps_them() {
        let pair = |a: &str, b: &str| {
            format!(
                "return {{ parts = {{ {{ model = synth.STRING, pan = {a} }}, \
                 {{ model = synth.STRING, transpose = 12, amp = 0, pan = {b} }} }} }}\n"
            )
        };
        let bounced = |text: &str, options: &Options| {
            let dir = project(&[("instruments/pair.lua", text)]);
            bounce_project(dir.path(), options).unwrap();
            read_wav(&dir.path().join("sfx/pair.wav"))
        };
        let centred = bounced(&pair("0", "0"), &all());
        let spread = bounced(&pair("-1", "1"), &all());
        assert_eq!(spread.channels, 1, "dry is mono");
        assert_eq!(
            spread.samples, centred.samples,
            "a dry bounce plays centred"
        );

        // The part on the right is silent, so the wet bounce's right is too.
        let wet = bounced(&pair("-1", "1"), &Options { wet: true, ..all() });
        let [l, r] = &wet.samples[..] else {
            unreachable!()
        };
        assert!(l.iter().any(|s| s.abs() > 0.01), "the left part sounds");
        assert!(r.iter().all(|s| *s == 0.0), "and not on the right");
    }

    #[test]
    fn a_dry_bounce_ignores_pan_modulators_and_a_wet_one_keeps_them() {
        let swept = |amount: &str| {
            format!(
                "return {{ model = synth.STRING, mods = {{ \
                 {{ shape = synth.ADSR, release = 30 }}, \
                 {{ lfo = synth.LFO_SQUARE, rate = 1, dest = synth.PAN, amount = {amount} }} }} }}\n"
            )
        };
        let bounced = |text: &str, options: &Options| {
            let dir = project(&[("instruments/swept.lua", text)]);
            bounce_project(dir.path(), options).unwrap();
            read_wav(&dir.path().join("sfx/swept.wav"))
        };
        let centred = bounced(&swept("0"), &all());
        let panned = bounced(&swept("1"), &all());
        assert_eq!(panned.channels, 1, "dry is mono");
        assert_eq!(
            panned.samples, centred.samples,
            "a dry bounce plays centred"
        );

        // A square LFO holds the first half second hard right.
        let wet = bounced(&swept("1"), &Options { wet: true, ..all() });
        let [l, r] = &wet.samples[..] else {
            unreachable!()
        };
        let half = 400 * MS;
        assert!(r[..half].iter().any(|s| s.abs() > 0.01), "the right sounds");
        assert!(l[..half].iter().all(|s| *s == 0.0), "and not the left");
    }

    #[test]
    fn a_bounce_is_as_loud_as_the_synth_plays_it() {
        let quiet = "return { model = synth.STRING, harmonics = 0.2, timbre = 0.5, \
                     morph = 0.4, volume = 0.3 }\n";
        let dir = project(&[("instruments/quiet.lua", quiet)]);
        bounce_project(dir.path(), &all()).unwrap();
        let got = read_wav(&dir.path().join("sfx/quiet.wav"))
            .samples
            .remove(0);
        let want = heard(quiet, 3000);
        let peak = |w: &[f32]| w.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(
            (peak(&got) - peak(&want)).abs() < 2.0 / 32768.0,
            "bounced peak {}, the synth's {}",
            peak(&got),
            peak(&want)
        );
        let n = 200 * MS;
        let off = got[..n].iter().zip(&want[..n]).map(|(a, b)| (a - b).abs());
        assert!(off.fold(0.0, f32::max) < 2.0 / 32768.0, "sample for sample");
    }

    #[test]
    fn a_bounce_overwrites_its_own_earlier_bounce_but_not_a_hand_made_file() {
        let dir = project(&[
            ("instruments/pluck.lua", PLUCK),
            ("instruments/pad.lua", PAD),
            ("sfx/pad.wav", "a recording"),
        ]);
        let report = bounce_project(dir.path(), &all()).unwrap();
        assert_eq!(
            report.instruments[0],
            ("pad".to_string(), Outcome::Skipped(Skip::HandMade)),
        );
        assert_eq!(
            std::fs::read(dir.path().join("sfx/pad.wav")).unwrap(),
            b"a recording",
            "the hand-made file is left as it was"
        );
        let pluck = dir.path().join("sfx/pluck.wav");
        let first = std::fs::read(&pluck).unwrap();
        // Bounced again at another pitch: the earlier bounce is replaced.
        let c4 = Options {
            note: Some(60.0),
            ..all()
        };
        let report = bounce_project(dir.path(), &c4).unwrap();
        assert!(matches!(report.instruments[1].1, Outcome::Written { .. }));
        assert_ne!(std::fs::read(&pluck).unwrap(), first, "re-bounced");
    }

    #[test]
    fn a_truncated_hand_made_wav_is_skipped_not_a_crash() {
        // A LIST chunk cut off right after its INFOISFT header.
        let mut cut = b"RIFF\0\0\0\0WAVELIST\x0a\0\0\0INFOISFT".to_vec();
        cut.extend_from_slice(&[1, 0]);
        let dir = project(&[("instruments/pad.lua", PAD)]);
        std::fs::create_dir_all(dir.path().join("sfx")).unwrap();
        std::fs::write(dir.path().join("sfx/pad.wav"), &cut).unwrap();
        let report = bounce_project(dir.path(), &all()).unwrap();
        assert_eq!(report.instruments[0].1, Outcome::Skipped(Skip::HandMade));
    }

    #[test]
    fn force_overwrites_a_hand_made_file() {
        let dir = project(&[("instruments/pad.lua", PAD), ("sfx/pad.wav", "a recording")]);
        let force = Options {
            force: true,
            ..all()
        };
        let report = bounce_project(dir.path(), &force).unwrap();
        assert!(matches!(report.instruments[0].1, Outcome::Written { .. }));
        assert_eq!(read_wav(&dir.path().join("sfx/pad.wav")).channels, 1);
    }

    #[test]
    fn a_bounced_file_names_the_instrument_file_it_came_from() {
        let dir = project(&[("instruments/pad.lua", PAD)]);
        bounce_project(dir.path(), &all()).unwrap();
        let bytes = std::fs::read(dir.path().join("sfx/pad.wav")).unwrap();
        let needle = b"nekomata bounce of instruments/pad.lua";
        assert!(bytes.windows(needle.len()).any(|w| w == needle));
    }

    #[test]
    fn an_instrument_that_fails_is_skipped_with_its_reason_and_the_rest_bounced() {
        let speech = "return { model = synth.SPEECH, words = { require(\"words.hello\") } }\n";
        let dir = project(&[
            ("instruments/broken.lua", "return 42\n"),
            ("instruments/hello.lua", speech),
            ("instruments/pluck.lua", PLUCK),
        ]);
        let report = bounce_project(dir.path(), &all()).unwrap();
        let [(broken, b), (hello, h), (pluck, p)] = &report.instruments[..] else {
            panic!("{report:?}")
        };
        assert_eq!(
            (broken.as_str(), hello.as_str(), pluck.as_str()),
            ("broken", "hello", "pluck")
        );
        assert!(
            matches!(b, Outcome::Skipped(Skip::Failed(why)) if why.contains("table")),
            "{b:?}"
        );
        assert!(
            matches!(h, Outcome::Skipped(Skip::Failed(why)) if why.contains("hello")),
            "{h:?}"
        );
        assert!(matches!(p, Outcome::Written { .. }));
        assert!(!dir.path().join("sfx/broken.wav").exists());
        assert!(!dir.path().join("sfx/hello.wav").exists());
        assert!(dir.path().join("sfx/pluck.wav").exists());
    }

    #[test]
    fn a_silent_instrument_writes_no_file() {
        let silent = "return { model = synth.VA, volume = 0 }\n";
        let dir = project(&[("instruments/silent.lua", silent)]);
        let report = bounce_project(dir.path(), &all()).unwrap();
        assert_eq!(
            report.instruments,
            [("silent".to_string(), Outcome::Skipped(Skip::Silent))]
        );
        assert!(!dir.path().join("sfx/silent.wav").exists());
    }

    #[test]
    fn naming_one_instrument_bounces_only_that_one() {
        let dir = project(&[
            ("instruments/pluck.lua", PLUCK),
            ("instruments/pad.lua", PAD),
        ]);
        let pad = Options {
            only: Some("pad".into()),
            ..all()
        };
        let report = bounce_project(dir.path(), &pad).unwrap();
        assert_eq!(report.instruments.len(), 1);
        assert!(dir.path().join("sfx/pad.wav").exists());
        assert!(!dir.path().join("sfx/pluck.wav").exists());
        let missing = Options {
            only: Some("drum".into()),
            ..all()
        };
        let err = bounce_project(dir.path(), &missing).unwrap_err();
        assert!(err.contains("instruments/drum.lua"), "{err}");
    }

    #[test]
    fn a_sound_that_never_dies_away_stops_at_10_seconds() {
        // A string this long-lived sustains without end.
        let drone = "return { model = synth.STRING, harmonics = 0.2, timbre = 0.8, morph = 0.9 }\n";
        let dir = project(&[("instruments/drone.lua", drone)]);
        bounce_project(dir.path(), &all()).unwrap();
        let got = read_wav(&dir.path().join("sfx/drone.wav"))
            .samples
            .remove(0);
        assert_eq!(got.len(), 10_000 * MS);
    }

    #[test]
    fn the_engines_wav_decoder_reads_a_bounce_whole() {
        let dir = project(&[("instruments/pad.lua", PAD)]);
        bounce_project(dir.path(), &all()).unwrap();
        let bytes = std::fs::read(dir.path().join("sfx/pad.wav")).unwrap();
        let frames = read_wav(&dir.path().join("sfx/pad.wav")).samples[0].len();
        // What a sample part plays it with.
        let sample = crate::sample::wav::read(bytes).unwrap();
        let got = (sample.frames(), sample.rate(), sample.is_stereo());
        assert_eq!(got, (frames, 48_000, false));
    }

    #[test]
    fn a_held_part_under_a_struck_part_is_released_after_the_hold() {
        // A pad that would hold forever under a pluck that rings out.
        let layered = "return { parts = {\n  \
                       { model = synth.STRING, harmonics = 0.2, timbre = 0.5, morph = 0.4 },\n  \
                       { model = synth.VA, shape = synth.ADSR, attack = 0.01, decay = 0.1, \
                       sustain = 0.8, release = 0.1 },\n} }\n";
        let dir = project(&[("instruments/layered.lua", layered)]);
        bounce_project(dir.path(), &all()).unwrap();
        let got = read_wav(&dir.path().join("sfx/layered.wav"))
            .samples
            .remove(0);
        let want = audible_frames(&heard_released(layered, DEFAULT_HOLD_MS, 6000));
        assert!(
            got.len().abs_diff(want) <= 10 * MS,
            "bounced {} ms, heard {} ms",
            got.len() / MS,
            want / MS
        );
    }

    /// Sample instruments (ADR 0033): a part playing a file under `sfx/`.
    mod samples {
        use super::*;
        use crate::sample::test_support::wav16;

        /// A project with `instruments/<name>.lua` holding `text` for each
        /// instrument, and `sfx/<stem>.wav` holding `wav` for each sample.
        fn project(instruments: &[(&str, &str)], samples: &[(&str, Vec<u8>)]) -> tempfile::TempDir {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(dir.path().join("instruments")).unwrap();
            std::fs::create_dir_all(dir.path().join("sfx")).unwrap();
            for (name, text) in instruments {
                let path = dir.path().join(format!("instruments/{name}.lua"));
                std::fs::write(path, text).unwrap();
            }
            for (stem, wav) in samples {
                std::fs::write(dir.path().join(format!("sfx/{stem}.wav")), wav).unwrap();
            }
            dir
        }

        /// A tenth of a second of a half-scale square wave at 48 kHz.
        fn tone() -> Vec<u8> {
            let values: Vec<i16> = (0..4800)
                .map(|i| if i / 50 % 2 == 0 { 16384 } else { -16384 })
                .collect();
            wav16(48_000, 1, &values)
        }

        fn outcome(dir: &Path, opts: &Options) -> Outcome {
            let mut report = bounce_project(dir, opts).unwrap();
            assert_eq!(report.instruments.len(), 1);
            report.instruments.remove(0).1
        }

        fn forced() -> Options {
            Options {
                force: true,
                ..Options::default()
            }
        }

        #[test]
        fn a_sample_instrument_bounces_its_sample_not_silence() {
            let dir = project(
                &[("hit", "return { sample = \"tone\", freq = 261.63 }\n")],
                &[("tone", tone())],
            );
            let Outcome::Written { path, ms, .. } = outcome(dir.path(), &all()) else {
                panic!("not written");
            };
            let wav = read_wav(&path);
            let peak = wav.samples[0].iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.1, "peak {peak}");
            assert!((90..700).contains(&ms), "{ms} ms");
        }

        #[test]
        fn a_sample_instrument_never_overwrites_the_sample_it_plays() {
            for opts in [all(), forced()] {
                let dir = project(
                    &[("jump", "return { sample = \"jump\", freq = 261.63 }\n")],
                    &[("jump", tone())],
                );
                let Outcome::Skipped(Skip::Failed(why)) = outcome(dir.path(), &opts) else {
                    panic!("bounced over its own sample ({opts:?})");
                };
                assert!(why.contains("sfx/jump.wav"), "{why}");
                let kept = std::fs::read(dir.path().join("sfx/jump.wav")).unwrap();
                assert_eq!(kept, tone(), "{opts:?}");
            }
        }

        #[test]
        fn either_part_playing_the_bounce_s_own_file_is_refused() {
            let text = "return { parts = { { model = synth.VA }, { sample = \"jump\" } } }\n";
            let dir = project(&[("jump", text)], &[("jump", tone())]);
            assert!(matches!(
                outcome(dir.path(), &forced()),
                Outcome::Skipped(Skip::Failed(_))
            ));
            let kept = std::fs::read(dir.path().join("sfx/jump.wav")).unwrap();
            assert_eq!(kept, tone());
        }

        #[test]
        fn a_sample_instrument_without_its_file_is_skipped_naming_it() {
            let dir = project(&[("hit", "return { sample = \"gone\" }\n")], &[]);
            let Outcome::Skipped(Skip::Failed(why)) = outcome(dir.path(), &all()) else {
                panic!("bounced without its sample");
            };
            assert_eq!(why, "sample \"gone\": there is no sfx/gone.wav");
        }
    }
}
