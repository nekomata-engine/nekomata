//! Printing a **song** to WAV files in `bounces/<song>/` (ADR 0038):
//! `nekomata bounce --song <name>` and the Song tab's Bounce button both
//! call [`bounce_song`].
//!
//! - The song plays on an offline mixer as the game plays it, from row 0
//!   or the row given, following its **row markers** to the first loop
//!   back or stop, or past its last row. Its notes are released there, and
//!   the file ends once the sound has died away, or 10 s later.
//! - The loop alone is asked for in place of the mix: the song plays until
//!   its loop has gone round once, and the second pass is kept, cut at its
//!   exact length. The first pass's tails ring into its start, so the file
//!   repeats without a gap.
//! - A file per **track** goes beside it when asked for: the same take
//!   played whole with the other tracks' voices left out, so every file
//!   lines up. A track that makes no sound gets none, and one an earlier
//!   bounce left for it is removed.
//! - 16-bit stereo at 48 kHz, its **pan** kept. Dry, unless the mix is
//!   asked for wet: with the **sends** as the project's `sends.lua` sets
//!   them. Track files are always dry.
//! - The `CHA` dice are seeded, so the same options print the same
//!   samples.
//! - The files carry the bounce marker, and one without it is left alone
//!   unless forced, as an instrument's are. Nothing in `bounces/` is loaded
//!   or bundled.

use super::{
    BLOCK, FLOOR, MAX_MS, QUIET_MS, WET_QUIET_MS, frames, is_hand_made, load_samples, project_dir,
    project_sends, write_wav,
};
use crate::audio_engine::{AudioEngine, Event};
use crate::error::Error;
use crate::sample::{SampleId, SampleName};
use crate::sends::Sends;
use crate::song::{MAX_TRACKS, Song, SongHandle};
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
    /// Whether each track that sounds is printed too, to `track_1.wav` to
    /// `track_8.wav`.
    pub tracks: bool,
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
            tracks: false,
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
    /// An earlier bounce of a track that makes no sound now: removed.
    Removed,
    /// Not written: the song makes no sound above the bounce's floor.
    Silent,
    /// Left alone: no bounce wrote the file that is there.
    HandMade,
    /// Not written, and why.
    Failed(String),
}

impl SongFile {
    /// Whether the bounce did what was asked of it.
    fn is_done(&self) -> bool {
        matches!(self, SongFile::Written { .. } | SongFile::Removed)
    }
}

impl SongReport {
    /// What became of `file`, in a line.
    fn line(file: &str, outcome: &SongFile) -> String {
        match outcome {
            SongFile::Written { ms } => format!("bounced to {file} (stereo, {ms} ms)"),
            SongFile::Removed => format!("removed {file}: the track makes no sound"),
            SongFile::Silent => format!("skipped {file}: the song makes no sound"),
            SongFile::HandMade => format!("skipped {file}: it wasn't written by a bounce"),
            SongFile::Failed(why) => format!("skipped {file}: {why}"),
        }
    }

    /// One line for a toast: what became of each file.
    pub(crate) fn summary(&self) -> String {
        let lines: Vec<_> = self.files.iter().map(|(f, o)| Self::line(f, o)).collect();
        lines.join("; ")
    }
}

/// `nekomata bounce --song`: bounces song `name` of the project at `path`
/// and says what became of each file. Fails when one wasn't written.
pub(crate) fn run(path: &str, name: &str, opts: &SongOptions) -> crate::error::Result<()> {
    let name = song_name(name).map_err(Error::Cli)?;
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

/// The song `--song`'s value names: a name as it is, dots and all, or a
/// file's in a `songs/` folder. An error for one in another folder.
fn song_name(value: &str) -> Result<&str, String> {
    let path = Path::new(value.strip_suffix(".lua").unwrap_or(value));
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
    match path.file_name().and_then(|n| n.to_str()) {
        Some(name) if folder.is_none_or(|f| f.ends_with("songs")) => Ok(name),
        _ => Err(format!(
            "{value} isn't a song: songs are the files in songs/"
        )),
    }
}

/// Bounces `songs/<name>.lua` of the project at `dir` (see the module doc).
/// An error is one that leaves nothing to bounce, naming the song.
pub(crate) fn bounce_song(
    dir: &Path,
    name: &str,
    opts: &SongOptions,
) -> Result<SongReport, String> {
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
    let folder = format!("bounces/{name}");
    // Prints the take to the folder's `stem`.wav: `None` when it makes no
    // sound.
    let bounce = |stem: &str, sends, track| {
        let file = format!("{folder}/{stem}.wav");
        let path = dir.join(&file);
        let outcome = take.print(&samples, sends, track).map(|stereo| {
            if !opts.force && is_hand_made(&path) {
                return SongFile::HandMade;
            }
            match write_wav(&path, 2, &stereo, &source) {
                Ok(ms) => SongFile::Written { ms },
                Err(why) => SongFile::Failed(why),
            }
        });
        (file, outcome)
    };
    let sends = opts.wet.then(|| {
        let (sends, warnings) = project_sends(dir);
        report.sends_warnings = warnings;
        sends
    });
    let (file, mix) = bounce(if opts.only_loop { "loop" } else { "mix" }, sends, None);
    report.files.push((file, mix.unwrap_or(SongFile::Silent)));
    if opts.tracks {
        for track in 0..MAX_TRACKS {
            let (file, outcome) = bounce(&format!("track_{}", track + 1), None, Some(track));
            let path = dir.join(&file);
            let outcome = match outcome {
                None if path.exists() && !is_hand_made(&path) => {
                    Some(match std::fs::remove_file(&path) {
                        Ok(()) => SongFile::Removed,
                        Err(e) => SongFile::Failed(e.to_string()),
                    })
                }
                outcome => outcome,
            };
            report.files.extend(outcome.map(|outcome| (file, outcome)));
        }
    }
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
        // An empty row's own markers count, as the game follows them.
        let from = song.settle(Some(opts.row));
        let song = song.of_rows(&from.map_or(Vec::new(), |row| song.pass_from(row)));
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
        let from = song.settle(Some(opts.row));
        let looped = from.and_then(|row| song.loop_from(row));
        let (before, round) = looped.ok_or_else(|| {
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
    /// without, and of `track` alone when one is given. `None` when they
    /// never rise above the bounce's floor.
    fn print(
        &self,
        samples: &Samples,
        sends: Option<Sends>,
        track: Option<usize>,
    ) -> Option<Vec<f32>> {
        let mut player = player(&self.song, self.seed);
        if let Some(track) = track {
            let plays = |row: &[Option<usize>; MAX_TRACKS]| row[track].is_some();
            if !self.song.rows.iter().any(plays) {
                return None;
            }
            player = player.only_track(track);
        }
        let quiet = frames(if sends.is_some() {
            WET_QUIET_MS
        } else {
            QUIET_MS
        });
        // Outlives the engine, which holds a pointer to it.
        let mut player = Box::new(player);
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
    fn an_empty_row_given_sends_it_where_its_loop_back_does() {
        let dir = with_song(&song(
            &["\"C4\", \"-\""],
            "{ \"a\" }, { false, loop_back = true }",
        ));
        let from_empty = SongOptions { row: 1, ..all() };
        assert_eq!(steps(&mix(&dir, &from_empty).samples[0]), "x.");
    }

    #[test]
    fn a_song_is_named_by_its_whole_name_or_its_file_in_songs() {
        for (value, name) in [
            ("theme", "theme"),
            ("boss.2", "boss.2"),
            ("boss.2.lua", "boss.2"),
            ("game/songs/theme.lua", "theme"),
        ] {
            assert_eq!(song_name(value), Ok(name));
        }
        for value in ["sub/theme", "songs/sub/theme.lua", "..", ""] {
            assert!(song_name(value).is_err(), "{value}");
        }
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

    /// Bounces `theme` with its tracks: the files written, and each one's
    /// left side by its name.
    fn tracks(dir: &tempfile::TempDir, opts: &SongOptions) -> Vec<(String, Vec<f32>)> {
        let opts = SongOptions {
            tracks: true,
            ..opts.clone()
        };
        let report = bounce_song(dir.path(), "theme", &opts).unwrap();
        report
            .files
            .iter()
            .map(|(file, outcome)| {
                assert!(matches!(outcome, SongFile::Written { .. }), "{report:?}");
                let mut wav = read_wav(&dir.path().join(file));
                assert_eq!(wav.channels, 2);
                let stem = file.rsplit('/').next().unwrap().replace(".wav", "");
                (stem, wav.samples.swap_remove(0))
            })
            .collect()
    }

    fn stems(files: &[(String, Vec<f32>)]) -> Vec<&str> {
        files.iter().map(|(stem, _)| stem.as_str()).collect()
    }

    /// The frame `side` first sounds on, from `from` on.
    fn onset(side: &[f32], from: usize) -> usize {
        from + side[from..].iter().position(|s| *s != 0.0).unwrap()
    }

    #[test]
    fn a_track_file_keeps_time_with_the_mix_when_another_track_sets_tempo_and_length() {
        // Track 1 holds the TPO (240 bpm from its second step: half as long
        // a step) and the longest chain, and never sounds; track 3 plays
        // a note at the start of each of two rows.
        let dir = with_song(&song(
            &[
                "\"-\", { note = \"-\", cmd = \"TPOF0\" }, \"-\", \"-\", \"-\", \"-\"",
                "\"C4\", \"-\", \"-\", \"-\", \"-\", \"-\"",
                "\"C4\", \"-\"",
            ],
            "{ \"a\", false, \"b\" }, { \"a\", false, \"c\" }",
        ));
        let files = tracks(&dir, &all());
        assert_eq!(stems(&files), ["mix", "track_3"]);
        let (mix, track) = (&files[0].1, &files[1].1);
        // Row 2 starts a step and five half steps in.
        let row = STEP + 5 * STEP / 2;
        assert_eq!(onset(track, 3 * STEP), onset(mix, 3 * STEP));
        assert!(
            onset(track, 3 * STEP).abs_diff(row) < 50,
            "{}",
            onset(track, 3 * STEP)
        );
        assert!(mix == track, "the one track that sounds is the mix");
    }

    #[test]
    fn a_wet_mixs_tracks_stay_dry_and_keep_their_pan() {
        let dir = with_song(&song(&["\"C4\", \"-\""], "{ \"a\" }"));
        let sending = ORGAN.replace("return {", "return { pan = 1, reverb = 1,");
        std::fs::write(dir.path().join("instruments/organ.lua"), sending).unwrap();
        let files = tracks(&dir, &SongOptions { wet: true, ..all() });
        assert!(files[0].1.iter().any(|s| *s != 0.0), "the reverb is wide");
        assert!(files[1].1.iter().all(|s| *s == 0.0), "panned right");
        assert_eq!(files[1].1.len(), 2 * STEP, "no tail");
    }

    #[test]
    fn a_step_the_dice_skip_in_the_mix_is_skipped_in_its_tracks_file() {
        // Track 1's dicey notes on even steps, track 2's on odd ones.
        let dicey = "{ note = \"C4\", cmd = \"CHA80\" }";
        let dir = with_song(&song(
            &[
                &format!("{dicey}, \"-\",").repeat(8),
                &format!("\"-\", {dicey},").repeat(8),
            ],
            "{ \"a\", \"b\" }",
        ));
        let files = tracks(&dir, &all());
        let heard: Vec<String> = files.iter().map(|(_, side)| steps(side)).collect();
        let (mix, one, two) = (&heard[0], &heard[1], &heard[2]);
        let both: String = (one.chars().zip(two.chars()))
            .map(|(a, b)| if a == 'x' || b == 'x' { 'x' } else { '.' })
            .collect();
        assert_eq!(*mix, both, "{one} and {two}");
        assert!(one.contains('x') && two.contains('x'), "{one} and {two}");
        assert_ne!(one[..15], two[1..], "each track rolls its own dice");
    }

    #[test]
    fn a_track_that_fell_silent_loses_its_bounce_but_never_a_hand_made_file() {
        let phrases = ["\"C4\"", "\"-\""];
        let dir = with_song(&song(&phrases, "{ \"a\", \"a\", \"a\" }"));
        assert_eq!(
            stems(&tracks(&dir, &all())),
            ["mix", "track_1", "track_2", "track_3"]
        );
        let folder = dir.path().join("bounces/theme");
        for hand_made in ["track_3.wav", "track_4.wav"] {
            std::fs::write(folder.join(hand_made), "mine").unwrap();
        }
        // Track 2 plays rests, 3 and 4 nothing at all.
        let text = song(&phrases, "{ \"a\", \"b\" }");
        std::fs::write(dir.path().join("songs/theme.lua"), text).unwrap();
        for force in [false, true] {
            let opts = SongOptions {
                tracks: true,
                force,
                ..all()
            };
            let report = bounce_song(dir.path(), "theme", &opts).unwrap();
            assert!(
                report.files.iter().all(|(_, o)| o.is_done()),
                "a hand-made file in a silent track's place isn't in the way: {report:?}"
            );
            assert!(folder.join("track_1.wav").exists());
            assert!(!folder.join("track_2.wav").exists());
            for hand_made in ["track_3.wav", "track_4.wav"] {
                assert_eq!(std::fs::read(folder.join(hand_made)).unwrap(), b"mine");
            }
        }
        // The whole song falls silent: so does track 1.
        let text = song(&["\"-\""], "{ \"a\" }");
        std::fs::write(dir.path().join("songs/theme.lua"), text).unwrap();
        let opts = SongOptions {
            tracks: true,
            ..all()
        };
        let report = bounce_song(dir.path(), "theme", &opts).unwrap();
        assert_eq!(
            report.files,
            [
                ("bounces/theme/mix.wav".to_string(), SongFile::Silent),
                ("bounces/theme/track_1.wav".to_string(), SongFile::Removed),
            ]
        );
    }

    #[test]
    fn the_tracks_of_a_loop_are_all_as_long_as_it() {
        let dir = with_song(&song(
            &["\"C4\", \"-\", \"-\"", "\"C4\""],
            "{ \"b\" }, { \"a\", \"b\", loop_start = true, loop_back = true }",
        ));
        let only_loop = SongOptions {
            only_loop: true,
            ..all()
        };
        let files = tracks(&dir, &only_loop);
        assert_eq!(stems(&files), ["loop", "track_1", "track_2"]);
        for (stem, side) in &files {
            assert_eq!(side.len(), 3 * STEP, "{stem}");
        }
        assert_eq!(steps(&files[1].1), "x..");
        assert_eq!(steps(&files[2].1), "xxx");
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
        let dir = with_song(&song(&["\"-\", \"-\""], "{ \"a\" }"));
        assert_eq!(
            bounce_song(dir.path(), "theme", &all()).unwrap().summary(),
            "skipped bounces/theme/mix.wav: the song makes no sound"
        );
        assert!(run(dir.path().to_str().unwrap(), "theme", &all()).is_err());
        let dir = project(&[("instruments/organ.lua", PLUCK)]);
        let gone = bounce_song(dir.path(), "theme", &all()).unwrap_err();
        assert!(gone.starts_with("no songs/theme.lua in "), "{gone}");
    }
}
