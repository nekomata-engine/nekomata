//! A sample part's playback on the audio thread: where it is in its
//! sample, which way it moves and how fast. It runs through the stretch
//! its settings choose, of the whole sample or of the **slice** the note
//! picks, in its **play mode**, at the speed the note asks for (a
//! slice's own), reading between frames with linear interpolation, or,
//! degraded, holding each frame it reads for longer, with no
//! interpolation. Lock-free, allocation-free and never panicking (ADR
//! 0002).
//!
//! Each frame [`SampleVoice::next_frame`] gives is the sample's sound
//! before the part's tone: the part then runs it through its filter and
//! level, as it runs a model's output.

use super::{PlayMode, SLICE_BASE_NOTE, SampleData, SampleSettings};
use crate::plaits::semitones_to_ratio;
use crate::synth::SAMPLE_RATE;

/// The note that plays a sample at the speed it was recorded: C4.
pub(crate) const ROOT_NOTE: f32 = 60.0;

/// How many octaves full degrade lowers the rate: each frame read is held
/// for `2^6 = 64` mixer samples, 750 Hz at 48 kHz.
const DEGRADE_OCTAVES: f32 = 6.0;

/// How many mixer samples a part at `degrade` (`0.0..=1.0`) holds each
/// frame it reads: 1 at 0, doubling each sixth of the way to 64 at 1.
pub(crate) fn hold_samples(degrade: f32) -> f32 {
    (DEGRADE_OCTAVES * degrade).exp2()
}

/// What a part's modulators add to its stretch's start, loop start and
/// length this frame, as fractions of the sample (or of its slice).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct StretchOffsets {
    pub(crate) start: f32,
    pub(crate) loop_start: f32,
    pub(crate) length: f32,
}

/// The stretch a part plays this frame, in frames from the sample's
/// first: from `begin` up to `end` (not included), its loop from
/// `loop_begin`.
#[derive(Debug, Clone, Copy)]
struct Stretch {
    begin: f64,
    loop_begin: f64,
    end: f64,
}

/// A sample part's place in its sample.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SampleVoice {
    /// The sample playing; `None` for a part that plays none, or one that
    /// has run out.
    data: Option<&'static SampleData>,
    /// The part's sample, playing or not, so a song's `SLI` can cue one
    /// of its slices; `None` for a part that has none.
    sample: Option<&'static SampleData>,
    /// How many slices the part cuts its sample into, 1 for none.
    slices: u8,
    /// Where it is, in frames from the sample's first; `None` before the
    /// first frame, whose stretch picks where it starts.
    pos: Option<f64>,
    /// Whether it is moving backwards.
    reversed: bool,
    /// The frames its stretch's fractions are of: the whole sample, or
    /// its slice. From `region_begin` up to `region_end`, not included.
    region_begin: usize,
    region_end: usize,
    /// Whether the note sets the speed: false for a slice, which plays
    /// at the sample's own pitch.
    follows_note: bool,
    /// How many frames a mixer sample moves at the recorded speed: the
    /// file's rate over the mixer's.
    rate_ratio: f32,
    play_mode: PlayMode,
    /// The part's own play mode, which a song's `PLY` moves `play_mode`
    /// from until the next note.
    home_mode: PlayMode,
    start: f32,
    loop_start: f32,
    length: f32,
    /// The part's degrade before modulators.
    degrade: f32,
    /// The frame a degraded part holds, and how many mixer samples it
    /// holds it still; `0` reads a new one.
    held: (f32, f32),
    hold_left: f32,
}

impl SampleVoice {
    /// Playing nothing.
    pub(crate) const fn silent() -> Self {
        Self {
            data: None,
            sample: None,
            slices: 1,
            pos: None,
            reversed: false,
            region_begin: 0,
            region_end: 0,
            follows_note: true,
            rate_ratio: 1.0,
            play_mode: PlayMode::Forward,
            home_mode: PlayMode::Forward,
            start: 0.0,
            loop_start: 0.0,
            length: 1.0,
            degrade: 0.0,
            held: (0.0, 0.0),
            hold_left: 0.0,
        }
    }

    /// About to play `data` as `settings` say, for the voice's `note` (a
    /// fractional MIDI note). A sliced part plays the slice the note
    /// picks, the nearest note's; one above the last slice, or below the
    /// first, plays nothing until a song's `SLI` cues one.
    pub(crate) fn start(data: &'static SampleData, settings: &SampleSettings, note: f32) -> Self {
        let slices = settings.slices.max(1);
        let mut voice = Self {
            sample: Some(data),
            slices,
            reversed: settings.play_mode.starts_reversed(),
            region_begin: 0,
            region_end: data.frames(),
            follows_note: slices == 1,
            rate_ratio: data.rate() as f32 / SAMPLE_RATE as f32,
            play_mode: settings.play_mode,
            home_mode: settings.play_mode,
            start: settings.start.get(),
            loop_start: settings.loop_start.get(),
            length: settings.length.get(),
            degrade: settings.degrade.get(),
            ..Self::silent()
        };
        if slices == 1 {
            voice.data = Some(data);
        } else {
            let slice = note.round() as i32 - SLICE_BASE_NOTE;
            if let Ok(k) = usize::try_from(slice) {
                voice.cue(k);
            }
        }
        voice
    }

    /// Plays slice `k` from the start of its stretch, if the part is
    /// sliced and has a slice `k`. Whether it does.
    fn cue(&mut self, k: usize) -> bool {
        let slices = usize::from(self.slices);
        let Some(data) = self.sample.filter(|_| slices > 1 && k < slices) else {
            return false;
        };
        let frames = data.frames();
        *self = Self {
            data: Some(data),
            pos: None,
            reversed: self.play_mode.starts_reversed(),
            region_begin: frames * k / slices,
            region_end: frames * (k + 1) / slices,
            held: (0.0, 0.0),
            hold_left: 0.0,
            ..*self
        };
        true
    }

    /// A song's `SLI`: plays slice `slice` (from 0) from the start of its
    /// stretch, if the part is sliced and has that slice; otherwise
    /// changes nothing. Whether it cued one.
    pub(crate) fn cue_slice(&mut self, slice: f32) -> bool {
        slice.is_finite() && slice >= 0.0 && self.cue(slice as usize)
    }

    /// A song's `PLY`: plays on in `mode` from where it is, in the
    /// direction the mode starts in, or with `None` in the part's own
    /// mode. The same mode changes nothing.
    pub(crate) fn set_play_mode(&mut self, mode: Option<PlayMode>) {
        let mode = mode.unwrap_or(self.home_mode);
        if mode != self.play_mode {
            self.play_mode = mode;
            self.reversed = mode.starts_reversed();
        }
    }

    /// Whether the voice's note sets the speed; a slice plays at the
    /// sample's own pitch, which only the part's transpose, detune, pin
    /// and pitch bends move.
    pub(crate) fn follows_note(&self) -> bool {
        self.follows_note
    }

    /// Whether a sample is playing, not run out.
    pub(crate) fn is_playing(&self) -> bool {
        self.data.is_some()
    }

    /// Whether the sample has two channels.
    pub(crate) fn is_stereo(&self) -> bool {
        self.data.is_some_and(SampleData::is_stereo)
    }

    /// The stretch of the region the settings, moved by `offsets`,
    /// choose: at least one frame long, inside the region, its loop
    /// inside it. `None` for an empty region.
    fn stretch(&self, offsets: StretchOffsets) -> Option<Stretch> {
        let unit = |v: f32| f64::from(if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) });
        if self.region_end <= self.region_begin {
            return None;
        }
        // Whole frames, so a fraction's rounding error can't add a frame.
        let base = self.region_begin as f64;
        let n = (self.region_end - self.region_begin) as f64;
        let start = unit(self.start + offsets.start);
        let begin = (start * n).round().min(n - 1.0);
        let end = ((start + unit(self.length + offsets.length)) * n)
            .round()
            .min(n)
            .max(begin + 1.0);
        let loop_begin = (unit(self.loop_start + offsets.loop_start) * n)
            .round()
            .clamp(begin, end - 1.0);
        Some(Stretch {
            begin: base + begin,
            loop_begin: base + loop_begin,
            end: base + end,
        })
    }

    /// `pos` brought back inside `s` by the play mode, or `None` once a
    /// mode that plays once has run past its end. Ping-pong turns on the
    /// loop's first and last frames; the other loops jump from the end to
    /// the loop start, or back.
    fn wrapped(&mut self, pos: f64, s: Stretch) -> Option<f64> {
        let mode = self.play_mode;
        let last = s.end - 1.0;
        if mode.ping_pongs() {
            if pos > last {
                self.reversed = true;
                return Some((2.0 * last - pos).max(s.loop_begin));
            }
            if self.reversed && pos < s.loop_begin {
                self.reversed = false;
                return Some((2.0 * s.loop_begin - pos).min(last));
            }
            return Some(pos);
        }
        let loop_len = s.end - s.loop_begin;
        if pos >= s.end {
            return mode
                .loops()
                .then(|| s.loop_begin + (pos - s.end) % loop_len);
        }
        let floor = if mode.loops() { s.loop_begin } else { s.begin };
        if self.reversed && pos < floor {
            return mode.loops().then(|| s.end - (floor - pos) % loop_len);
        }
        Some(pos)
    }

    /// The next frame, left and right, at `note` (a fractional MIDI
    /// note: [`ROOT_NOTE`] plays the recorded speed, each octave up
    /// twice it), with the stretch moved by `offsets` and the part's
    /// degrade by `degrade_offset` (its modulators), and moves on.
    /// `None` once the sample has run out.
    #[inline]
    pub(crate) fn next_frame(
        &mut self,
        note: f32,
        offsets: StretchOffsets,
        degrade_offset: f32,
    ) -> Option<(f32, f32)> {
        let data = self.data?;
        let speed = self.rate_ratio * semitones_to_ratio(note - ROOT_NOTE);
        let s = self.stretch(offsets).filter(|_| speed.is_finite());
        let Some(s) = s else {
            self.data = None;
            return None;
        };
        let pos = match self.pos {
            Some(pos) => pos,
            None if self.reversed => s.end - 1.0,
            None => s.begin,
        };
        let Some(pos) = self.wrapped(pos, s) else {
            self.data = None;
            return None;
        };
        let step = f64::from(speed);
        self.pos = Some(if self.reversed {
            pos - step
        } else {
            pos + step
        });
        let i = (pos.max(0.0) as usize).clamp(self.region_begin, self.region_end - 1);
        // A NaN offset plays undegraded rather than hold forever.
        let degrade = (self.degrade + degrade_offset).clamp(0.0, 1.0);
        if degrade > 0.0 {
            if self.hold_left <= 0.0 {
                self.held = data.frame(i);
                self.hold_left += hold_samples(degrade);
            }
            self.hold_left -= 1.0;
            return Some(self.held);
        }
        self.hold_left = 0.0;
        let frac = (pos - i as f64).clamp(0.0, 1.0) as f32;
        let (l0, r0) = data.frame(i);
        let (l1, r1) = if i + 1 < self.region_end {
            data.frame(i + 1)
        } else {
            (l0, r0)
        };
        Some((l0 + (l1 - l0) * frac, r0 + (r1 - r0) * frac))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::{Fraction, SampleName, register};

    /// A mono sample of `frames` frames whose frame `i` reads `i`.
    fn ramp(frames: usize) -> &'static SampleData {
        let bytes: Vec<u8> = (0..frames)
            .flat_map(|i| ((i * 8) as i16).to_le_bytes())
            .collect();
        let data = SampleData::new(bytes.into(), 0, frames, true, SAMPLE_RATE);
        crate::sample::get(register(data).unwrap()).unwrap()
    }

    /// The frames a voice of `settings` plays over a 10-frame ramp at its
    /// recorded speed, at most `limit`, with `offsets` each frame.
    fn played(settings: SampleSettings, limit: usize, offsets: StretchOffsets) -> Vec<usize> {
        let mut voice = SampleVoice::start(ramp(10), &settings, ROOT_NOTE);
        let mut out = Vec::new();
        while out.len() < limit {
            match voice.next_frame(ROOT_NOTE, offsets, 0.0) {
                Some((l, _)) => out.push((l * 32768.0 / 8.0).round() as usize),
                None => break,
            }
        }
        out
    }

    fn mode(play_mode: PlayMode, start: f32, loop_start: f32, length: f32) -> SampleSettings {
        SampleSettings {
            name: SampleName::intern("voice-test").unwrap(),
            play_mode,
            start: Fraction::new(start),
            loop_start: Fraction::new(loop_start),
            length: Fraction::new(length),
            slices: 1,
            degrade: Fraction::new(0.0),
        }
    }

    fn still() -> StretchOffsets {
        StretchOffsets::default()
    }

    /// The next `n` frames `voice` plays at its recorded speed.
    fn next(voice: &mut SampleVoice, n: usize) -> Vec<usize> {
        (0..n)
            .map_while(|_| voice.next_frame(ROOT_NOTE, still(), 0.0))
            .map(|(l, _)| (l * 32768.0 / 8.0).round() as usize)
            .collect()
    }

    #[test]
    fn a_cued_slice_plays_from_its_start() {
        let sliced = SampleSettings {
            slices: 5,
            ..mode(PlayMode::Forward, 0.0, 0.0, 1.0)
        };
        let mut voice = SampleVoice::start(ramp(10), &sliced, SLICE_BASE_NOTE as f32);
        assert_eq!(next(&mut voice, 1), [0], "the note picks slice 0");
        assert!(voice.cue_slice(3.0));
        assert_eq!(next(&mut voice, 9), [6, 7], "slice 3, to its end");
        assert!(voice.cue_slice(1.0), "a slice cues a part that ran out");
        assert_eq!(next(&mut voice, 9), [2, 3]);
        assert!(!voice.cue_slice(5.0), "there is no slice 5");
        assert!(!voice.cue_slice(f32::NAN));
    }

    #[test]
    fn a_cue_finds_a_slice_where_the_note_found_none() {
        let sliced = SampleSettings {
            slices: 2,
            ..mode(PlayMode::Forward, 0.0, 0.0, 1.0)
        };
        let mut voice = SampleVoice::start(ramp(10), &sliced, 99.0);
        assert!(!voice.is_playing(), "the note is past the last slice");
        assert!(voice.cue_slice(1.0));
        assert_eq!(next(&mut voice, 9), [5, 6, 7, 8, 9]);
    }

    #[test]
    fn an_unsliced_part_takes_no_cue() {
        let mut voice =
            SampleVoice::start(ramp(10), &mode(PlayMode::Forward, 0.0, 0.0, 1.0), ROOT_NOTE);
        next(&mut voice, 2);
        assert!(!voice.cue_slice(0.0));
        assert_eq!(next(&mut voice, 2), [2, 3], "it plays on");
    }

    #[test]
    fn a_new_play_mode_plays_on_from_where_the_part_is() {
        let mut voice =
            SampleVoice::start(ramp(10), &mode(PlayMode::Forward, 0.0, 0.0, 1.0), ROOT_NOTE);
        assert_eq!(next(&mut voice, 4), [0, 1, 2, 3]);
        voice.set_play_mode(Some(PlayMode::Reverse));
        assert_eq!(next(&mut voice, 9), [4, 3, 2, 1, 0], "back from here");

        let mut voice =
            SampleVoice::start(ramp(10), &mode(PlayMode::Forward, 0.0, 0.0, 1.0), ROOT_NOTE);
        voice.set_play_mode(Some(PlayMode::ForwardLoop));
        assert_eq!(next(&mut voice, 12), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1]);
        voice.set_play_mode(None);
        assert_eq!(next(&mut voice, 20).len(), 8, "its own mode ends it");
    }

    #[test]
    fn forward_plays_the_stretch_once_from_its_start() {
        assert_eq!(
            played(mode(PlayMode::Forward, 0.0, 0.0, 1.0), 99, still()),
            (0..10).collect::<Vec<_>>()
        );
        assert_eq!(
            played(mode(PlayMode::Forward, 0.2, 0.0, 0.5), 99, still()),
            vec![2, 3, 4, 5, 6],
            "from 20% for half the sample"
        );
        assert_eq!(
            played(mode(PlayMode::Forward, 0.6, 0.0, 1.0), 99, still()),
            vec![6, 7, 8, 9],
            "a length past the end stops at the sample's end"
        );
    }

    #[test]
    fn reverse_plays_the_stretch_once_from_its_end() {
        assert_eq!(
            played(mode(PlayMode::Reverse, 0.0, 0.0, 1.0), 99, still()),
            (0..10).rev().collect::<Vec<_>>()
        );
        assert_eq!(
            played(mode(PlayMode::Reverse, 0.2, 0.0, 0.5), 99, still()),
            vec![6, 5, 4, 3, 2]
        );
    }

    #[test]
    fn forward_loop_returns_to_the_loop_start_after_the_end() {
        assert_eq!(
            played(mode(PlayMode::ForwardLoop, 0.2, 0.5, 0.6), 14, still()),
            vec![2, 3, 4, 5, 6, 7, 5, 6, 7, 5, 6, 7, 5, 6]
        );
        assert_eq!(
            played(mode(PlayMode::ForwardLoop, 0.5, 0.0, 1.0), 8, still()),
            vec![5, 6, 7, 8, 9, 5, 6, 7],
            "a loop start before the start loops from the start"
        );
    }

    #[test]
    fn reverse_loop_plays_the_loop_backwards_over_and_over() {
        assert_eq!(
            played(mode(PlayMode::ReverseLoop, 0.0, 0.6, 1.0), 10, still()),
            vec![9, 8, 7, 6, 9, 8, 7, 6, 9, 8]
        );
    }

    #[test]
    fn ping_pong_turns_back_at_each_end_of_the_loop() {
        let forward = played(mode(PlayMode::PingPong, 0.0, 0.6, 1.0), 16, still());
        assert_eq!(
            forward,
            vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 8, 7, 6, 7, 8, 9],
            "forward to the end, then back and forth over the loop"
        );
        let reverse = played(mode(PlayMode::ReversePingPong, 0.0, 0.6, 1.0), 10, still());
        assert_eq!(reverse, vec![9, 8, 7, 6, 7, 8, 9, 8, 7, 6]);
    }

    #[test]
    fn a_modulated_loop_start_moves_the_loop() {
        let settings = mode(PlayMode::ForwardLoop, 0.0, 0.5, 1.0);
        let moved = StretchOffsets {
            loop_start: 0.3,
            ..still()
        };
        assert_eq!(
            played(settings, 14, moved),
            vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 8, 9, 8, 9],
            "0.5 + 0.3 loops from frame 8"
        );
        let past = StretchOffsets {
            loop_start: -0.9,
            ..still()
        };
        assert_eq!(
            played(settings, 12, past)[10..],
            [0, 1],
            "an offset below 0 loops from the start"
        );
    }

    #[test]
    fn modulated_start_and_length_move_the_stretch() {
        let offsets = StretchOffsets {
            start: 0.3,
            length: -0.5,
            ..still()
        };
        assert_eq!(
            played(mode(PlayMode::Forward, 0.0, 0.0, 1.0), 99, offsets),
            vec![3, 4, 5, 6, 7]
        );
    }

    #[test]
    fn a_slice_plays_in_the_play_mode_over_its_own_stretch() {
        // The second of two slices is frames 5 to 9; its loop starts 40%
        // into it, on frame 7.
        let settings = SampleSettings {
            slices: 2,
            ..mode(PlayMode::ForwardLoop, 0.0, 0.4, 1.0)
        };
        let note = (SLICE_BASE_NOTE + 1) as f32;
        let mut voice = SampleVoice::start(ramp(10), &settings, note);
        let got: Vec<usize> = (0..8)
            .filter_map(|_| voice.next_frame(ROOT_NOTE, still(), 0.0))
            .map(|(l, _)| (l * 32768.0 / 8.0).round() as usize)
            .collect();
        assert_eq!(got, vec![5, 6, 7, 8, 9, 7, 8, 9]);
    }
}
