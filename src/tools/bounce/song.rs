//! Printing a **song** to WAV files in `bounces/<song>/` (ADR 0038):
//! `nekomata bounce --song <name>` calls [`bounce_song`].
//!
//! - The song plays on an offline mixer as the game plays it, from row 0
//!   or the row given, following its **row markers** to the first loop
//!   back or stop, or past its last row. Its notes are released there, and
//!   the file ends once the sound has died away, or 10 s later.
//! - The loop alone is asked for in place of the mix: the song plays until
//!   its loop has gone round once, and the second pass is kept, cut at its
//!   exact length. The first pass's tails ring into its start, so the file
//!   repeats without a gap.
//! - 16-bit stereo at 48 kHz, its **pan** kept. Dry, unless the mix is
//!   asked for wet: with the **sends** as the project's `sends.lua` sets
//!   them.
//! - The `CHA` dice are seeded, so the same options print the same
//!   samples.
//! - The files carry the bounce marker, and one without it is left alone
//!   unless forced, as an instrument's are. Nothing in `bounces/` is loaded
//!   or bundled.

use super::{
    BLOCK, FLOOR, MAX_MS, QUIET_MS, WET_QUIET_MS, file_name, frames, is_hand_made, load_samples,
    project_dir, project_sends, write_wav,
};
use crate::audio_engine::{AudioEngine, Event};
use crate::error::Error;
use crate::sample::{SampleId, SampleName};
use crate::sends::Sends;
use crate::song::{Song, SongHandle};
use crate::song_player::SongPlayer;
use crate::synth::SAMPLE_RATE;
use crate::tools::{instrument_doc, song_doc};
use std::cell::RefCell;
use std::path::Path;

/// How to bounce a song.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SongOptions {
    /// The row it starts at, from 0, as `song.play(handle, row)` counts it.
    pub row: usize,
    /// What the `CHA` dice are drawn from.
    pub seed: u32,
    /// Whether the song's loop is printed alone, to `loop.wav`, in place of
    /// the whole song.
    pub only_loop: bool,
    /// Whether the mix has the **sends** too.
    pub wet: bool,
    /// Whether a file a bounce didn't write is overwritten.
    pub force: bool,
}

/// The seed a bounce's `CHA` dice are drawn from unless another is given.
pub(crate) const DEFAULT_SEED: u32 = 1;

impl Default for SongOptions {
    fn default() -> Self {
        Self {
            row: 0,
            seed: DEFAULT_SEED,
            only_loop: false,
            wet: false,
            force: false,
        }
    }
}

/// What a song's bounce did.
#[derive(Debug, PartialEq)]
pub(crate) struct SongReport {
    /// Each file, by its path in the project, and what became of it.
    pub files: Vec<(String, SongFile)>,
    /// The problems a wet bounce found in the project's `sends.lua`.
    pub sends_warnings: Vec<String>,
}

/// What became of one of a song's files.
#[derive(Debug, PartialEq)]
pub(crate) enum SongFile {
    /// Written, lasting `ms`.
    Written { ms: usize },
    /// Left alone: no bounce wrote the file that is there.
    HandMade,
    /// Not written, and why.
    Failed(String),
}

impl SongFile {
    /// Whether the bounce did what was asked of it.
    fn is_done(&self) -> bool {
        matches!(self, SongFile::Written { .. })
    }
}

impl SongReport {
    /// What became of `file`, in a line.
    fn line(file: &str, outcome: &SongFile) -> String {
        match outcome {
            SongFile::Written { ms } => format!("bounced to {file} (stereo, {ms} ms)"),
            SongFile::HandMade => format!("skipped {file}: it wasn't written by a bounce"),
            SongFile::Failed(why) => format!("skipped {file}: {why}"),
        }
    }
}

/// `nekomata bounce --song`: bounces song `name` of the project at `path`
/// and says what became of each file. Fails when one wasn't written.
pub(crate) fn run(path: &str, name: &str, opts: &SongOptions) -> crate::error::Result<()> {
    let report = bounce_song(project_dir(path), name, opts).map_err(Error::Cli)?;
    for (file, outcome) in &report.files {
        let line = SongReport::line(file, outcome);
        if outcome.is_done() {
            println!("{line}");
        } else {
            eprintln!("{line}");
        }
    }
    for warning in &report.sends_warnings {
        eprintln!("{warning}");
    }
    if report.files.iter().any(|(_, o)| *o == SongFile::HandMade) {
        eprintln!("--force overwrites a file in bounces/ that a bounce didn't write");
    }
    match report.files.iter().filter(|(_, o)| !o.is_done()).count() {
        0 => Ok(()),
        skipped => Err(Error::Cli(format!("{skipped} file(s) not bounced"))),
    }
}

/// Bounces `songs/<name>.lua` of the project at `dir` (see the module doc).
/// An error is one that leaves nothing to bounce, naming the song.
pub(crate) fn bounce_song(
    dir: &Path,
    name: &str,
    opts: &SongOptions,
) -> Result<SongReport, String> {
    let name = file_name(name);
    let source = format!("songs/{name}.lua");
    if !dir.join(&source).is_file() {
        return Err(format!("no {source} in {}", dir.display()));
    }
    let named = |why: String| format!("{source}: {why}");
    let (song, samples) = load(dir, &source).map_err(named)?;
    song.check_row(opts.row).map_err(named)?;
    let take = if opts.only_loop {
        Take::of_loop(&song, opts)
    } else {
        Take::once_through(&song, opts)
    }
    .map_err(named)?;
    let mut report = SongReport {
        files: Vec::new(),
        sends_warnings: Vec::new(),
    };
    let stem = if opts.only_loop { "loop" } else { "mix" };
    let file = format!("bounces/{name}/{stem}.wav");
    let path = dir.join(&file);
    if !opts.force && is_hand_made(&path) {
        report.files.push((file, SongFile::HandMade));
        return Ok(report);
    }
    let sends = opts.wet.then(|| {
        let (sends, warnings) = project_sends(dir);
        report.sends_warnings = warnings;
        sends
    });
    let mix = take
        .render(&samples, sends)
        .ok_or_else(|| named("it makes no sound".into()))?;
    let outcome = match write_wav(&path, 2, &mix, &source) {
        Ok(ms) => SongFile::Written { ms },
        Err(why) => SongFile::Failed(why),
    };
    report.files.push((file, outcome));
    Ok(report)
}

/// The samples a song's instruments play, by name.
type Samples = Vec<(SampleName, SampleId)>;

/// Reads the project's song file `source` and compiles it as `song.play`
/// plays it, with the samples its instruments play.
fn load(dir: &Path, source: &str) -> Result<(Song, Samples), String> {
    let text = std::fs::read_to_string(dir.join(source)).map_err(|e| e.to_string())?;
    let song = song_doc::load(&text)?;
    let samples = RefCell::new(Vec::new());
    let instrument = |file: &str| {
        let in_file = |why: String| format!("instruments/{file}.lua: {why}");
        let text = std::fs::read_to_string(dir.join("instruments").join(format!("{file}.lua")))
            .map_err(|e| in_file(e.to_string()))?;
        let doc = instrument_doc::load_in(&text, Some(dir)).map_err(in_file)?;
        let played = load_samples(&dir.join("sfx"), &doc).map_err(in_file)?;
        samples.borrow_mut().extend(played);
        Ok(doc.to_opts())
    };
    let (rows, markers) = (song.rows.clone(), song.markers.clone());
    let spec = song_doc::arrangement_spec(&song, rows, markers, instrument)?;
    let song = crate::song::compile(spec).map_err(|e| e.message)?;
    Ok((song, samples.into_inner()))
}

/// The longest a bounced song plays: an hour, so a tempo close to 0 is
/// refused in place of filling the memory.
const MAX_SONG_FRAMES: usize = SAMPLE_RATE as usize * 60 * 60;

/// A song set to be printed: what plays, and which of it is kept. Every file of a
/// bounce is printed from the one take, so they line up.
struct Take {
    /// The rows played, in order, with no markers.
    song: Song,
    seed: u32,
    /// The first frame kept.
    start: usize,
    /// The frame the kept part ends on.
    end: usize,
    /// Whether the song ends on `end`, its notes released, and what rings
    /// out after it is kept too.
    rings_out: bool,
}

impl Take {
    /// `song` once through from its starting row.
    fn once_through(song: &Song, opts: &SongOptions) -> Result<Self, String> {
        let song = song.of_rows(&song.pass_from(opts.row));
        let end = row_starts(&song, opts.seed)?.last().map_or(0, |s| s.frame);
        Ok(Self {
            song,
            seed: opts.seed,
            start: 0,
            end,
            rings_out: true,
        })
    }

    /// The second pass of the first loop `song` reaches from its starting
    /// row.
    fn of_loop(song: &Song, opts: &SongOptions) -> Result<Self, String> {
        let (before, round) = song.loop_from(opts.row).ok_or_else(|| {
            format!(
                "played from row {}, it ends in place of looping: a loop needs a loop back",
                opts.row
            )
        })?;
        let first = before.len();
        let next = first + round.len();
        // The row the third pass starts on ends the second.
        let rows = [&before[..], &round, &round[..1]].concat();
        let song = song.of_rows(&rows);
        let starts = row_starts(&song, opts.seed)?;
        let start = starts[first].frame;
        // Its own length, to the nearest sample: the frames its ends round
        // to may be one more or one less apart.
        let length = (starts[next].exact - starts[first].exact).round() as usize;
        Ok(Self {
            song,
            seed: opts.seed,
            start,
            end: start + length,
            rings_out: false,
        })
    }

    /// The take's samples, interleaved stereo: through `sends`, or dry
    /// without. `None` when they never rise above the bounce's floor.
    fn render(&self, samples: &Samples, sends: Option<Sends>) -> Option<Vec<f32>> {
        let quiet = frames(if sends.is_some() {
            WET_QUIET_MS
        } else {
            QUIET_MS
        });
        // Outlives the engine, which holds a pointer to it.
        let mut player = Box::new(player(&self.song, self.seed));
        let mut engine = AudioEngine::offline(sends);
        for &(name, id) in samples {
            engine.set_sample(name, Some(id));
        }
        engine.post(Event::SongStart {
            slot: 0,
            player: &mut *player,
            song: &self.song,
        });
        let max = self.end + if self.rings_out { frames(MAX_MS) } else { 0 };
        let mut stereo = Vec::with_capacity(max * 2);
        // Frames up to and including the last audible one.
        let mut audible = 0;
        while stereo.len() / 2 < max {
            let at = stereo.len() / 2;
            if at >= self.end.max(audible) + quiet {
                break;
            }
            let block = engine.render_offline(BLOCK.min(max - at));
            if let Some(i) = block.iter().rposition(|s| s.abs() > FLOOR) {
                audible = at + i / 2 + 1;
            }
            stereo.extend(block);
        }
        stereo.truncate(audible.max(self.end) * 2);
        stereo.drain(..self.start * 2);
        (audible > self.start).then_some(stereo)
    }
}

/// `song`'s player from its first row, its dice drawn from `seed`.
fn player(song: &Song, seed: u32) -> SongPlayer {
    SongPlayer::starting_at(SongHandle::FIRST_ID, song, 0).seeded(seed)
}

/// Where a row starts.
#[derive(Debug, Clone, Copy)]
struct RowStart {
    /// The frame it first sounds on.
    frame: usize,
    /// Its exact start, in frames, before rounding.
    exact: f64,
}

/// Plays `song`, whose rows play in order, without sounding it: where each
/// row starts, then the frame the song ends on. An error when it runs for over an
/// hour.
fn row_starts(song: &Song, seed: u32) -> Result<Vec<RowStart>, String> {
    let mut player = player(song, seed);
    let mut starts = Vec::new();
    let mut row = None;
    let mut frame = 0;
    while frame <= MAX_SONG_FRAMES {
        player.tick(song, &mut || 0, &mut |_| {});
        if player.row() != row || player.is_finished() {
            row = player.row();
            starts.push(RowStart {
                frame,
                exact: player.row_started_at(),
            });
        }
        if player.is_finished() {
            return Ok(starts);
        }
        frame += 1 + player.skip_quiet() as usize;
    }
    Err("it plays for more than an hour".into())
}

#[cfg(test)]
mod tests {
    use super::super::tests::{PLUCK, Wav, project, read_wav};
    use super::*;

    /// Holds while its note does, and dies 50 ms after.
    const ORGAN: &str = "return { model = synth.VA, shape = synth.ADSR, attack = 1, \
                         decay = 10, sustain = 0.8, release = 50 }\n";

    /// A song at 120 bpm, four steps a beat (6000 samples a step), of
    /// one-phrase chains `a`, `b`, ... holding `phrases`' steps on
    /// instrument `organ`, played as `rows` says.
    fn song(phrases: &[&str], rows: &str) -> String {
        let names = ["a", "b", "c", "d"];
        let named: Vec<_> = names.iter().zip(phrases).collect();
        let phrases: String = named
            .iter()
            .map(|(n, steps)| format!("{n} = {{ instrument = \"organ\", steps = {{ {steps} }} }},"))
            .collect();
        let chains: String = named
            .iter()
            .map(|(n, _)| format!("{n} = {{ \"{n}\" }},"))
            .collect();
        format!(
            "return {{ bpm = 120, instruments = {{ organ = require(\"instruments.organ\") }}, \
             phrases = {{ {phrases} }}, chains = {{ {chains} }}, rows = {{ {rows} }} }}\n"
        )
    }

    /// Samples in one step of [`song`].
    const STEP: usize = 6000;

    /// A project holding [`ORGAN`] and `songs/theme.lua` with `text`.
    fn with_song(text: &str) -> tempfile::TempDir {
        project(&[("instruments/organ.lua", ORGAN), ("songs/theme.lua", text)])
    }

    /// Bounces `theme` and reads its mix.
    fn mix(dir: &tempfile::TempDir, opts: &SongOptions) -> Wav {
        let report = bounce_song(dir.path(), "theme", opts).unwrap();
        assert!(
            matches!(&report.files[0], (f, SongFile::Written { .. }) if f == "bounces/theme/mix.wav"),
            "{report:?}"
        );
        read_wav(&dir.path().join("bounces/theme/mix.wav"))
    }

    fn all() -> SongOptions {
        SongOptions::default()
    }

    /// Which of `side`'s steps sound, half-way through each.
    fn steps(side: &[f32]) -> String {
        (0..side.len() / STEP)
            .map(|i| {
                let middle = &side[i * STEP + STEP / 2..i * STEP + STEP / 2 + 500];
                if middle.iter().any(|s| s.abs() > 0.01) {
                    'x'
                } else {
                    '.'
                }
            })
            .collect()
    }

    #[test]
    fn a_song_bounces_once_through_to_its_first_loop_back_and_rings_out() {
        // Row 1 loops back; row 2 is only reached by a jump.
        let dir = with_song(&song(
            &["\"C4\", \"-\"", "\"-\", \"C4\"", "\"C4\", \"C4\""],
            "{ \"a\" }, { \"b\", loop_back = true }, { \"c\" }",
        ));
        let wav = mix(&dir, &all());
        assert_eq!((wav.channels, wav.rate, wav.bits), (2, 48_000, 16));
        assert_eq!(steps(&wav.samples[0]), "x..x");
        let tail = wav.samples[0].len() - 4 * STEP;
        assert!(
            tail > 100,
            "the last note's release is kept: {tail} samples"
        );
        assert!(tail < 48_000 / 4, "and nothing after it: {tail} samples");
    }

    #[test]
    fn a_stop_or_the_last_row_ends_it_and_its_closing_rests_are_kept() {
        let phrases = ["\"C4\", \"-\"", "\"-\", \"-\""];
        for rows in [
            "{ \"a\" }, { \"b\", stop = true }, { \"a\" }",
            "{ \"a\" }, { \"b\" }",
        ] {
            let wav = mix(&with_song(&song(&phrases, rows)), &all());
            assert_eq!(wav.samples[0].len(), 4 * STEP, "{rows}");
        }
    }

    #[test]
    fn a_note_that_never_dies_away_is_cut_10_s_after_the_song_ends() {
        let dir = with_song(&song(&["\"C4\", \"&\""], "{ \"a\" }"));
        let endless = ORGAN.replace("release = 50", "release = 60000");
        std::fs::write(dir.path().join("instruments/organ.lua"), endless).unwrap();
        assert_eq!(mix(&dir, &all()).samples[0].len(), 2 * STEP + 480_000);
    }

    #[test]
    fn it_starts_on_the_row_given_and_refuses_one_the_song_doesnt_have() {
        let dir = with_song(&song(
            &[
                "\"C4\", \"-\"",
                "\"-\", \"C4\"",
                "\"-\", \"-\", \"C4\", \"-\"",
            ],
            "{ \"a\", stop = true }, { \"b\" }, { \"c\" }",
        ));
        let from = |row| SongOptions { row, ..all() };
        assert_eq!(steps(&mix(&dir, &from(1)).samples[0]), ".x..x.");
        assert_eq!(
            bounce_song(dir.path(), "theme", &from(3)).unwrap_err(),
            "songs/theme.lua: row 3 is past the song's 3 rows (0 to 2)"
        );
    }

    #[test]
    fn pan_is_kept() {
        let dir = with_song(&song(&["\"C4\", \"-\""], "{ \"a\" }"));
        let left = ORGAN.replace("return {", "return { pan = -1,");
        std::fs::write(dir.path().join("instruments/organ.lua"), left).unwrap();
        let wav = mix(&dir, &all());
        assert!(wav.samples[0].iter().any(|s| s.abs() > 0.1), "on the left");
        assert!(wav.samples[1].iter().all(|s| *s == 0.0), "only");
    }

    #[test]
    fn the_sends_are_in_the_mix_only_when_it_is_wet() {
        let dir = with_song(&song(&["\"C4\", \"-\""], "{ \"a\" }"));
        let sending = ORGAN.replace("return {", "return { reverb = 1,");
        std::fs::write(dir.path().join("instruments/organ.lua"), sending).unwrap();
        let wet = SongOptions { wet: true, ..all() };
        let len = |opts: &SongOptions| mix(&dir, opts).samples[0].len();
        let (dry, default_space) = (len(&all()), len(&wet));
        assert!(default_space > dry + 10_000, "{default_space}, dry {dry}");
        std::fs::write(
            dir.path().join("sends.lua"),
            "return { reverb = { decay = 0.95 } }\n",
        )
        .unwrap();
        let long = len(&wet);
        assert!(long > default_space + 10_000, "{long}, {default_space}");
    }

    /// Eight notes, a rest after each, that each play about half the time.
    fn dicey() -> String {
        song(
            &[&"{ note = \"C4\", cmd = \"CHA80\" }, \"-\",".repeat(8)],
            "{ \"a\" }",
        )
    }

    #[test]
    fn two_bounces_print_the_same_samples_and_another_seed_other_steps() {
        let dir = with_song(&dicey());
        let file = dir.path().join("bounces/theme/mix.wav");
        let first = steps(&mix(&dir, &all()).samples[0]);
        let bytes = std::fs::read(&file).unwrap();
        mix(&dir, &all());
        assert!(bytes == std::fs::read(&file).unwrap(), "the same file");
        assert!(first.contains('x') && first.contains('.'), "{first}");
        let other = SongOptions { seed: 2, ..all() };
        assert_ne!(steps(&mix(&dir, &other).samples[0]), first);
    }

    #[test]
    fn an_instruments_sample_plays_and_one_that_cant_is_named() {
        let dir = with_song(&song(&["\"C4\", \"-\""], "{ \"a\" }"));
        std::fs::write(
            dir.path().join("instruments/organ.lua"),
            "return { sample = \"hum\" }\n",
        )
        .unwrap();
        assert_eq!(
            bounce_song(dir.path(), "theme", &all()).unwrap_err(),
            "songs/theme.lua: instruments/organ.lua: sample \"hum\": there is no sfx/hum.wav"
        );
        std::fs::create_dir(dir.path().join("sfx")).unwrap();
        std::fs::write(
            dir.path().join("sfx/hum.wav"),
            crate::sample::test_support::wav16(48_000, 1, &[8000; 9_000]),
        )
        .unwrap();
        let wav = mix(&dir, &all());
        assert!(wav.samples[0].iter().any(|s| s.abs() > 0.05));
    }

    /// Bounces `theme`'s loop and reads it.
    fn looped(dir: &tempfile::TempDir, opts: &SongOptions) -> Wav {
        let opts = SongOptions {
            only_loop: true,
            ..opts.clone()
        };
        let report = bounce_song(dir.path(), "theme", &opts).unwrap();
        let [(file, SongFile::Written { .. })] = &report.files[..] else {
            panic!("{report:?}");
        };
        assert_eq!(file, "bounces/theme/loop.wav");
        read_wav(&dir.path().join(file))
    }

    #[test]
    fn a_loop_is_printed_alone_from_its_start_to_its_loop_back() {
        let dir = with_song(&song(
            &["\"C4\", \"C4\"", "\"C4\", \"-\"", "\"-\", \"C4\", \"-\""],
            "{ \"a\" }, { \"b\", loop_start = true }, { \"c\", loop_back = true }, \
             { \"a\", loop_back = true, loop_start = true }",
        ));
        assert_eq!(steps(&looped(&dir, &all()).samples[0]), "x..x.");
        assert!(!dir.path().join("bounces/theme/mix.wav").exists());
        for (row, want) in [(1, "x..x."), (2, "x..x."), (3, "xx")] {
            let from = SongOptions { row, ..all() };
            let wav = looped(&dir, &from);
            assert_eq!(steps(&wav.samples[0]), want, "from row {row}");
            assert_eq!(wav.samples[0].len(), want.len() * STEP);
        }
    }

    #[test]
    fn a_loops_length_is_its_second_passs_to_the_nearest_sample() {
        // 71 bpm: a step is 10140.845 samples. A TPO8E (142 bpm) on the
        // third of the loop's four steps stays set, so the second pass is
        // all at 142 bpm: 4 steps of 5070.42 samples, 20281.69 in all.
        let text = song(
            &[
                "\"C4\"",
                "\"C4\", \"-\", { note = \"C4\", cmd = \"TPO8E\" }, \"-\"",
            ],
            "{ \"a\" }, { \"b\", loop_start = true, loop_back = true }",
        )
        .replace("bpm = 120", "bpm = 71");
        let wav = looped(&with_song(&text), &all());
        assert_eq!(wav.samples[0].len(), 20_282);
    }

    #[test]
    fn the_first_passs_tails_ring_at_the_loops_start() {
        // The loop starts with a rest and ends on a note.
        let text = song(&["\"-\", \"-\", \"C4\""], "{ \"a\", loop_back = true }");
        let dir = with_song(&text);
        let peak = |wav: &Wav, from: usize| {
            wav.samples[0][from..from + 1000]
                .iter()
                .fold(0.0f32, |m, s| m.max(s.abs()))
        };
        let dry = looped(&dir, &all());
        assert!(peak(&dry, 0) > 0.05, "the note's release");
        assert!(peak(&dry, STEP) < 0.001, "which has died by step 1");
        assert_eq!(peak(&mix(&dir, &all()), 0), 0.0, "the song starts silent");
        let sending = ORGAN.replace("return {", "return { reverb = 1,");
        std::fs::write(dir.path().join("instruments/organ.lua"), sending).unwrap();
        let wet = looped(&dir, &SongOptions { wet: true, ..all() });
        assert!(peak(&wet, STEP) > 0.01, "the reverb's tail");
        assert_eq!(wet.samples[0].len(), 3 * STEP);
    }

    #[test]
    fn a_song_that_never_goes_round_a_loop_has_none_to_print() {
        let only_loop = SongOptions {
            only_loop: true,
            ..all()
        };
        for (rows, row) in [
            ("{ \"a\" }", 0),
            ("{ \"a\", stop = true }, { \"a\", loop_back = true }", 0),
            // Row 1 loops back to row 0, which stops.
            ("{ \"a\", stop = true }, { \"a\", loop_back = true }", 1),
        ] {
            let dir = with_song(&song(&["\"C4\""], rows));
            let opts = SongOptions {
                row,
                ..only_loop.clone()
            };
            assert_eq!(
                bounce_song(dir.path(), "theme", &opts).unwrap_err(),
                format!(
                    "songs/theme.lua: played from row {row}, it ends in place of looping: \
                     a loop needs a loop back"
                )
            );
        }
    }

    #[test]
    fn a_file_a_bounce_didnt_write_is_left_alone_unless_forced() {
        let dir = with_song(&song(&["\"C4\", \"-\""], "{ \"a\" }"));
        let file = dir.path().join("bounces/theme/mix.wav");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "my own mix").unwrap();
        let report = bounce_song(dir.path(), "theme", &all()).unwrap();
        assert_eq!(
            report.files,
            [("bounces/theme/mix.wav".to_string(), SongFile::HandMade)]
        );
        assert_eq!(std::fs::read(&file).unwrap(), b"my own mix");
        mix(
            &dir,
            &SongOptions {
                force: true,
                ..all()
            },
        );
        // The file is a bounce's now.
        mix(&dir, &all());
    }

    #[test]
    fn a_song_that_cant_be_bounced_says_why() {
        let why = |text: &str| {
            let dir = with_song(text);
            let why = bounce_song(dir.path(), "theme", &all()).unwrap_err();
            assert!(!dir.path().join("bounces").exists(), "{why}");
            why
        };
        assert_eq!(
            why(&song(&["\"-\", \"-\""], "{ \"a\" }")),
            "songs/theme.lua: it makes no sound"
        );
        assert_eq!(
            why("return 3\n"),
            "songs/theme.lua: it doesn't return a table"
        );
        let no_chain = why(&song(&["\"C4\""], "{ \"z\" }"));
        assert!(no_chain.contains("'z'"), "{no_chain}");
        let slow = song(&["\"C4\", \"C4\""], "{ \"a\" }").replace("120", "0.001");
        assert_eq!(
            why(&slow),
            "songs/theme.lua: it plays for more than an hour"
        );
        let dir = project(&[("instruments/organ.lua", PLUCK)]);
        let gone = bounce_song(dir.path(), "theme", &all()).unwrap_err();
        assert!(gone.starts_with("no songs/theme.lua in "), "{gone}");
    }
}
