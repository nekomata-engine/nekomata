//! LPC-10 words: the bit-packed format speaking toys stored their
//! vocabulary in, which Plaits' word banks use. A game author's speech part
//! lists its own words (`words`), each the hex digits of one word that
//! `nekomata word` encodes from a recording. nekomata's own factory words
//! (ADR 0022) are copied into a game's project first; it ships none of
//! Plaits' words, which come from Texas Instruments ROMs.
//!
//! A note-on can't carry a list of words (the event ring's events stay
//! small), so the game thread [`register`]s a part's words once as a
//! [`WordBank`] and the note-on carries its [`WordBankId`]; the audio
//! thread reads the bank back with [`bank`], lock-free. Banks are never
//! freed: the same words registered twice get the same id, so reloading a
//! game reuses its slots.
//!
//! The decoder is ported from
//! `plaits/dsp/speech/lpc_speech_synth_controller.{h,cc}` (`BitStream`,
//! `LPCSpeechSynthWordBank`). Copyright 2016 Emilie Gillet. MIT licence;
//! see the notice in [`crate::plaits`].

use crate::plaits::registry::Registry;

use super::lpc::Frame;

/// Most words a speech part lists: Plaits' word bank size.
pub const MAX_WORDS: usize = 32;

/// Word banks a game can register.
const BANKS_CAP: usize = crate::plaits::registry::CAPACITY;

/// The registered banks, each slot written once and read lock-free.
static BANKS: Registry<WordBank> = Registry::new();

/// A speech part's words, decoded: Plaits' `LPCSpeechSynthWordBank` once
/// loaded.
#[derive(Debug, PartialEq)]
pub struct WordBank {
    /// Each word's bytes, as registered.
    words: Vec<Vec<u8>>,
    /// Every word's frames, one after the other.
    frames: Vec<Frame>,
    /// Where each word's frames start in `frames`, then the end.
    boundaries: Vec<usize>,
}

impl WordBank {
    /// All the words' frames, one after the other.
    pub(super) fn frames(&self) -> &[Frame] {
        &self.frames
    }

    /// The first and last frame of the word `address` (`0.0..=1.0`) picks,
    /// the words sharing the range equally. Plaits' `GetWordBoundaries`.
    pub(super) fn word_boundaries(&self, address: f32) -> (usize, usize) {
        let word = word_at(address, self.words.len());
        (self.boundaries[word], self.boundaries[word + 1] - 1)
    }
}

/// The word of `num_words` (at least one) that `address` (`0.0..=1.0`,
/// a speech part's harmonics) picks, the words sharing the range equally.
pub(crate) fn word_at(address: f32, num_words: usize) -> usize {
    ((address * num_words as f32) as usize).min(num_words - 1)
}

/// The address in the middle of word `index`'s share of the range.
#[cfg(desktop)]
pub(crate) fn word_centre(index: usize, num_words: usize) -> f32 {
    (index as f32 + 0.5) / num_words as f32
}

/// Which word bank a note-on plays. Small and `Copy`, so it crosses the
/// event ring where the words would not fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WordBankId(u16);

/// One word from its hex digits: its bytes, checked to hold exactly one
/// word of at least one frame.
pub fn word_from_hex(hex: &str) -> Result<Vec<u8>, String> {
    let hex = hex.trim();
    if hex.is_empty() || !hex.len().is_multiple_of(2) || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("a word is hex digits, two per byte".into());
    }
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("checked hex digits"))
        .collect();
    match decode_word(&bytes) {
        None => Err("the word ends before its stop code".into()),
        Some((_, frames)) if frames.is_empty() => Err("the word has no frames".into()),
        Some((used, _)) if used != bytes.len() => {
            Err("the word runs on past its stop code: one word per string".into())
        }
        Some(_) => Ok(bytes),
    }
}

/// An id for the bank of `words` (each from [`word_from_hex`]): the id the
/// same words were registered under before, or a new one. Errors with no
/// words, more than [`MAX_WORDS`], or once [`BANKS_CAP`] different banks
/// are registered.
pub fn register(words: Vec<Vec<u8>>) -> Result<WordBankId, String> {
    if words.is_empty() {
        return Err("`words` lists no words".into());
    }
    if words.len() > MAX_WORDS {
        return Err(format!(
            "a speech part lists at most {MAX_WORDS} words, got {}",
            words.len()
        ));
    }
    let mut frames = Vec::new();
    let mut boundaries = Vec::with_capacity(words.len() + 1);
    for word in &words {
        boundaries.push(frames.len());
        let (_, word_frames) = decode_word(word).ok_or("a word ends before its stop code")?;
        frames.extend(word_frames);
    }
    boundaries.push(frames.len());
    let bank = WordBank {
        words,
        frames,
        boundaries,
    };
    BANKS
        .register(bank, BANKS_CAP)
        .map(|i| WordBankId(i as u16))
        .ok_or_else(|| {
            format!(
                "a game can register at most {BANKS_CAP} different word lists in one run; \
                 restart it to start over"
            )
        })
}

/// The bank `id` names.
pub fn bank(id: WordBankId) -> Option<&'static WordBank> {
    BANKS.get(usize::from(id.0))
}

pub(super) const ENERGY_LUT: [u8; 16] = [
    0x00, 0x02, 0x03, 0x04, 0x05, 0x07, 0x0a, 0x0f, 0x14, 0x20, 0x29, 0x39, 0x51, 0x72, 0xa1, 0xff,
];

#[rustfmt::skip]
pub(super) const PERIOD_LUT: [u8; 64] = [
    0, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31,
    32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 45, 47, 49, 51, 53,
    54, 57, 59, 61, 63, 66, 69, 71, 73, 77, 79, 81, 85, 87, 92, 95, 99,
    102, 106, 110, 115, 119, 123, 128, 133, 138, 143, 149, 154, 160,
];

#[rustfmt::skip]
pub(super) const K0_LUT: [i16; 32] = [
    -32064, -31872, -31808, -31680, -31552, -31424, -31232, -30848,
    -30592, -30336, -30016, -29696, -29376, -28928, -28480, -27968,
    -26368, -24256, -21632, -18368, -14528, -10048, -5184, 0,
    5184, 10048, 14528, 18368, 21632, 24256, 26368, 27968,
];

#[rustfmt::skip]
pub(super) const K1_LUT: [i16; 32] = [
    -20992, -19328, -17536, -15552, -13440, -11200, -8768, -6272,
    -3712, -1088, 1536, 4160, 6720, 9216, 11584, 13824,
    15936, 17856, 19648, 21248, 22656, 24000, 25152, 26176,
    27072, 27840, 28544, 29120, 29632, 30080, 30464, 32384,
];

pub(super) const K2_LUT: [i8; 16] = [
    -110, -97, -83, -70, -56, -43, -29, -16, -2, 11, 25, 38, 52, 65, 79, 92,
];
pub(super) const K3_LUT: [i8; 16] = [
    -82, -68, -54, -40, -26, -12, 1, 15, 29, 43, 57, 71, 85, 99, 113, 126,
];
pub(super) const K4_LUT: [i8; 16] = [
    -82, -70, -59, -47, -35, -24, -12, -1, 11, 23, 34, 46, 57, 69, 81, 92,
];
pub(super) const K5_LUT: [i8; 16] = [
    -64, -53, -42, -31, -20, -9, 3, 14, 25, 36, 47, 58, 69, 80, 91, 102,
];
pub(super) const K6_LUT: [i8; 16] = [
    -77, -65, -53, -41, -29, -17, -5, 7, 19, 31, 43, 55, 67, 79, 90, 102,
];
pub(super) const K7_LUT: [i8; 8] = [-64, -40, -16, 7, 31, 55, 79, 102];
pub(super) const K8_LUT: [i8; 8] = [-64, -44, -24, -4, 16, 37, 57, 77];
pub(super) const K9_LUT: [i8; 8] = [-51, -33, -15, 4, 22, 32, 59, 77];

/// Reads bits most significant first from bytes stored bit-reversed.
/// Plaits' `BitStream`.
struct BitStream<'a> {
    data: &'a [u8],
    pos: usize,
    available: u32,
    bits: u16,
}

impl<'a> BitStream<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            available: 0,
            bits: 0,
        }
    }

    /// Skips to the next byte boundary.
    fn flush(&mut self) {
        self.available = 0;
        self.bits = 0;
    }

    /// The next `num_bits` bits, or `None` past the end of the data.
    fn get_bits(&mut self, num_bits: u32) -> Option<u8> {
        let mut shift = num_bits;
        if num_bits > self.available {
            self.bits <<= self.available;
            shift -= self.available;
            self.bits |= u16::from(self.data.get(self.pos)?.reverse_bits());
            self.pos += 1;
            self.available += 8;
        }
        self.bits <<= shift;
        let result = (self.bits >> 8) as u8;
        self.bits &= 0xff;
        self.available -= num_bits;
        Some(result)
    }
}

/// Decodes one word from the start of `data`, until its stop code: the
/// bytes the word took and its frames. `None` if `data` ends before the
/// stop code.
pub(crate) fn decode_word(data: &[u8]) -> Option<(usize, Vec<Frame>)> {
    let mut bitstream = BitStream::new(data);
    let mut frame = Frame::default();
    let mut frames = Vec::new();
    loop {
        let energy = bitstream.get_bits(4)?;
        if energy == 0 {
            frame.energy = 0;
        } else if energy == 0xf {
            bitstream.flush();
            break;
        } else {
            frame.energy = ENERGY_LUT[usize::from(energy)];
            let repeat = bitstream.get_bits(1)? != 0;
            frame.period = PERIOD_LUT[usize::from(bitstream.get_bits(6)?)];
            if !repeat {
                frame.k0 = K0_LUT[usize::from(bitstream.get_bits(5)?)];
                frame.k1 = K1_LUT[usize::from(bitstream.get_bits(5)?)];
                frame.k[0] = K2_LUT[usize::from(bitstream.get_bits(4)?)];
                frame.k[1] = K3_LUT[usize::from(bitstream.get_bits(4)?)];
                if frame.period != 0 {
                    frame.k[2] = K4_LUT[usize::from(bitstream.get_bits(4)?)];
                    frame.k[3] = K5_LUT[usize::from(bitstream.get_bits(4)?)];
                    frame.k[4] = K6_LUT[usize::from(bitstream.get_bits(4)?)];
                    frame.k[5] = K7_LUT[usize::from(bitstream.get_bits(3)?)];
                    frame.k[6] = K8_LUT[usize::from(bitstream.get_bits(3)?)];
                    frame.k[7] = K9_LUT[usize::from(bitstream.get_bits(3)?)];
                }
            }
        }
        frames.push(frame);
    }
    Some((bitstream.pos, frames))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Packs `(value, bits)` fields most significant bit first, each byte
    /// then bit-reversed as LPC-10 data is stored.
    fn pack(fields: &[(u32, u32)]) -> Vec<u8> {
        let mut bits = Vec::new();
        for &(value, n) in fields {
            for i in (0..n).rev() {
                bits.push((value >> i) & 1 != 0);
            }
        }
        bits.chunks(8)
            .map(|chunk| {
                let byte = chunk
                    .iter()
                    .enumerate()
                    .fold(0u8, |b, (i, &bit)| b | (u8::from(bit) << (7 - i)));
                byte.reverse_bits()
            })
            .collect()
    }

    #[test]
    fn a_long_session_registers_thousands_of_different_word_lists() {
        // One unvoiced frame of energy `e` and period `p`, then stop.
        let word = |e: u32, p: u32| pack(&[(e, 4), (1, 1), (p, 6), (0xf, 4)]);
        let lists: Vec<Vec<Vec<u8>>> = (0..2000u32)
            .map(|i| {
                vec![
                    word(14, 63),
                    word(1 + i % 13, (i / 13) % 64),
                    word(1 + i / 832, 1),
                ]
            })
            .collect();
        let ids: Vec<WordBankId> = lists
            .iter()
            .map(|words| register(words.clone()).unwrap())
            .collect();
        for (words, id) in lists.iter().zip(&ids) {
            assert_eq!(&bank(*id).unwrap().words, words);
        }
    }

    #[test]
    fn a_hand_built_word_decodes_to_its_frames() {
        let data = pack(&[
            // A voiced frame: energy 9, no repeat, period 20, all ten
            // coefficients.
            (9, 4),
            (0, 1),
            (20, 6),
            (3, 5),
            (30, 5),
            (1, 4),
            (15, 4),
            (7, 4),
            (0, 4),
            (12, 4),
            (2, 3),
            (7, 3),
            (5, 3),
            // Silence.
            (0, 4),
            // An unvoiced frame repeating the coefficients it has.
            (3, 4),
            (1, 1),
            (0, 6),
            // Stop.
            (0xf, 4),
        ]);
        let (bytes, frames) = decode_word(&data).unwrap();

        assert_eq!(bytes, data.len());
        assert_eq!(frames.len(), 3);
        let voiced = Frame {
            energy: 0x20,
            period: 35,
            k0: -31680,
            k1: 30464,
            k: [-97, 126, -1, -64, 67, -16, 77, 32],
        };
        assert_eq!(frames[0], voiced);
        assert_eq!(
            frames[1],
            Frame {
                energy: 0,
                ..voiced
            }
        );
        assert_eq!(
            frames[2],
            Frame {
                energy: 0x04,
                period: 0,
                ..voiced
            }
        );
    }
}
