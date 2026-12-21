//! **Samples** (ADR 0033): `.wav` files under a project's `sfx/` folder
//! that a **part** plays as its source in place of a **model**.
//!
//! How a sample reaches the **callback mixer**, apart from the note-on:
//!
//! - The game thread reads a file ([`wav::read`]) into a [`SampleData`] and
//!   [`register`]s it, getting a [`SampleId`]. Registered samples are never
//!   freed, so a voice still playing one after a **live reload** keeps
//!   reading it; the same bytes registered again get the same id.
//! - A part names its sample by stem, interned as a [`SampleName`] so the
//!   note-on stays `Copy`. Its [`SampleSettings`] ride the note-on.
//! - Each mixer holds [`SampleSlots`]: which sample each name plays now.
//!   The game's [`bank::SampleBank`] sets them as it loads and reloads
//!   files; a voice looks its sample up there when it starts, so voices
//!   started after a reload play the new file.
//! - [`voice::SampleVoice`] plays a sample on the audio thread: lock-free,
//!   allocation-free, never panicking (ADR 0002).
//!
//! A 16-bit file plays from its bytes as read, with no decoded copy; other
//! bit depths are converted to 16-bit once, when read. Bundles hand out a
//! copy of a file's bytes, so a shipped game holds each sample twice (in
//! the bundle and here): ADR 0033's fallback of one 16-bit copy per sample.

use std::sync::atomic::{AtomicU32, Ordering};

use crate::plaits::registry::{CAPACITY, Registry};

pub(crate) mod bank;
mod controls;
pub(crate) mod voice;

pub(crate) use controls::{PlayMode, SampleControlOpts};
pub(crate) mod wav;

#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod mixer_tests;
#[cfg(test)]
mod slice_tests;

/// Most different sample names (file stems) a run can intern: the size of
/// every mixer's [`SampleSlots`].
pub(crate) const MAX_SAMPLE_NAMES: usize = 4096;

/// The registered samples, each slot written once and read lock-free.
static SAMPLES: Registry<SampleData> = Registry::new();

/// The interned sample names.
static NAMES: Registry<String> = Registry::new();

/// A sample's audio, as the mixer plays it: 16-bit little-endian frames,
/// mono or stereo (interleaved), at the file's own rate.
#[derive(PartialEq)]
pub(crate) struct SampleData {
    /// The bytes holding the frames: the file as read for a 16-bit file,
    /// else its frames converted to 16-bit.
    bytes: Box<[u8]>,
    /// Where the first frame starts in `bytes`.
    start: usize,
    /// Frames in the sample.
    frames: usize,
    /// 1 (mono) or 2 (stereo).
    channels: usize,
    /// The file's sample rate, in Hz.
    rate: u32,
}

impl std::fmt::Debug for SampleData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SampleData")
            .field("frames", &self.frames)
            .field("channels", &self.channels)
            .field("rate", &self.rate)
            .finish_non_exhaustive()
    }
}

impl SampleData {
    /// A sample of the 16-bit frames at `bytes[start..]`. Frames past the
    /// end of `bytes` are dropped.
    pub(crate) fn new(
        bytes: Box<[u8]>,
        start: usize,
        frames: usize,
        mono: bool,
        rate: u32,
    ) -> Self {
        let channels = if mono { 1 } else { 2 };
        let room = bytes.len().saturating_sub(start) / (2 * channels);
        Self {
            bytes,
            start,
            frames: frames.min(room),
            channels,
            rate,
        }
    }

    /// Frames in the sample.
    pub(crate) fn frames(&self) -> usize {
        self.frames
    }

    /// Whether the sample has two channels.
    pub(crate) fn is_stereo(&self) -> bool {
        self.channels == 2
    }

    /// The file's sample rate, in Hz.
    pub(crate) fn rate(&self) -> u32 {
        self.rate
    }

    /// Frame `i` as `-1.0..1.0` left and right; a mono frame on both. Past
    /// the end it is silent.
    #[inline]
    pub(crate) fn frame(&self, i: usize) -> (f32, f32) {
        let at = |channel: usize| {
            let o = self.start + (i * self.channels + channel) * 2;
            self.bytes.get(o..o + 2).map_or(0.0, |b| {
                f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0
            })
        };
        if i >= self.frames {
            return (0.0, 0.0);
        }
        let left = at(0);
        if self.channels == 2 {
            (left, at(1))
        } else {
            (left, left)
        }
    }
}

/// A registered sample, as a note-on's voice finds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SampleId(u16);

/// Registers `data` for voices to play: the id the same audio was
/// registered under before, or a new one. Game thread.
pub(crate) fn register(data: SampleData) -> Result<SampleId, String> {
    SAMPLES
        .register(data, CAPACITY)
        .map(|i| SampleId(i as u16))
        .ok_or_else(|| {
            format!(
                "a game can load at most {CAPACITY} different samples in one run; \
                 restart it to start over"
            )
        })
}

/// The sample `id` names. Lock-free and allocation-free.
pub(crate) fn get(id: SampleId) -> Option<&'static SampleData> {
    SAMPLES.get(usize::from(id.0))
}

/// A sample's name, the stem of its file under `sfx/`, interned so a
/// note-on carries it as a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SampleName(u16);

impl SampleName {
    /// The name `stem` interns as. Errors once [`MAX_SAMPLE_NAMES`]
    /// different stems are interned.
    pub(crate) fn intern(stem: &str) -> Result<Self, String> {
        NAMES
            .register(stem.to_string(), MAX_SAMPLE_NAMES)
            .map(|i| SampleName(i as u16))
            .ok_or_else(|| {
                format!(
                    "a game can name at most {MAX_SAMPLE_NAMES} different samples in one run; \
                     restart it to start over"
                )
            })
    }

    /// The file stem the name stands for.
    pub(crate) fn stem(self) -> &'static str {
        NAMES.get(usize::from(self.0)).map_or("", String::as_str)
    }

    /// The sample's file, relative to the project root.
    pub(crate) fn file(self) -> String {
        file_of(self.stem())
    }
}

/// The file of the sample `stem`, relative to the project root.
pub(crate) fn file_of(stem: &str) -> String {
    format!("sfx/{stem}.wav")
}

/// What a sample part plays, carried by its note-on. Its sample controls
/// (play mode, start, loop, length, slices, degrade) join it here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SampleSettings {
    /// The sample the part plays.
    pub(crate) name: SampleName,
    /// How it runs through the stretch it plays.
    pub(crate) play_mode: PlayMode,
    /// Where the stretch starts, a fraction of the sample (or of its
    /// slice).
    pub(crate) start: Fraction,
    /// Where a looping mode's loop starts; one before `start` loops from
    /// `start`.
    pub(crate) loop_start: Fraction,
    /// How long the stretch is from `start`; it stops at the sample's (or
    /// slice's) end.
    pub(crate) length: Fraction,
    /// How many equal slices it cuts the sample into, `1..=MAX_SLICES`:
    /// above 1 the note picks one, from [`SLICE_BASE_NOTE`] up, and no
    /// longer sets the pitch.
    pub(crate) slices: u8,
    /// How far the part lowers its sample's rate, `0.0..=1.0`: 0 plays it
    /// as recorded, above 0 each frame is held for longer
    /// ([`voice::hold_samples`]) and read without interpolation.
    pub(crate) degrade: Fraction,
}

/// A sample part's control `0..=1` (a position in its sample, its
/// degrade) in 32768ths, so halves and quarters stay exact: two bytes, so
/// the note-on carrying it stays within the event ring's slot size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Fraction(u16);

impl Fraction {
    /// What a whole is, in the fraction's units.
    const ONE: f32 = 32768.0;

    /// The nearest fraction to `v`, clamped to `0..=1`; a NaN is `0`.
    pub(crate) fn new(v: f32) -> Self {
        let v = if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) };
        Self((v * Self::ONE).round() as u16)
    }

    /// The fraction as `0.0..=1.0`.
    pub(crate) fn get(self) -> f32 {
        f32::from(self.0) / Self::ONE
    }
}

/// The most slices a sample part cuts its sample into.
pub(crate) const MAX_SLICES: u8 = 128;

/// The note that picks a sliced sample's first slice, as a MIDI number:
/// C0, the lowest note the song editor writes. Each note up picks the
/// next slice.
pub(crate) const SLICE_BASE_NOTE: i32 = 12;

/// Which sample each [`SampleName`] plays now, in one mixer: written by
/// the game thread, read by the audio thread as a voice starts,
/// lock-free. A note-on posted after a write sees it: the event ring's
/// release and acquire order the two.
pub(crate) struct SampleSlots {
    /// Per name, its sample's id plus one; `0` for none.
    slots: [AtomicU32; MAX_SAMPLE_NAMES],
}

impl SampleSlots {
    pub(crate) const fn new() -> Self {
        Self {
            slots: [const { AtomicU32::new(0) }; MAX_SAMPLE_NAMES],
        }
    }

    /// Makes `name` play `sample`, or nothing with `None`, for voices
    /// started from now on.
    pub(crate) fn set(&self, name: SampleName, sample: Option<SampleId>) {
        if let Some(slot) = self.slots.get(usize::from(name.0)) {
            slot.store(
                sample.map_or(0, |id| u32::from(id.0) + 1),
                Ordering::Release,
            );
        }
    }

    /// The sample `name` plays now. Lock-free and allocation-free.
    pub(crate) fn get(&self, name: SampleName) -> Option<&'static SampleData> {
        let stored = self.slots.get(usize::from(name.0))?.load(Ordering::Acquire);
        let id = u16::try_from(stored.checked_sub(1)?).ok()?;
        get(SampleId(id))
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    /// A 16-bit PCM WAV file of `values`, interleaved across `channels`,
    /// at `rate` Hz.
    pub(crate) fn wav16(rate: u32, channels: u16, values: &[i16]) -> Vec<u8> {
        let data: Vec<u8> = values.iter().flat_map(|s| s.to_le_bytes()).collect();
        wav(1, rate, channels, 16, &data)
    }

    /// A WAV file of format tag `format`, holding `data` as its frames.
    pub(crate) fn wav(format: u16, rate: u32, channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        let block = channels * bits / 8;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&format.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * u32::from(block)).to_le_bytes());
        out.extend_from_slice(&block.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }
}
