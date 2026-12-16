//! Decoding LPC-10 words: the bit-packed format speaking toys stored their
//! vocabulary in, which Plaits' word banks use. Nekomata ships no words yet
//! (Plaits' come from Texas Instruments ROMs), so nothing plays these
//! until a word bank of nekomata's own exists (#263, #264).
//!
//! Ported from `plaits/dsp/speech/lpc_speech_synth_controller.{h,cc}`
//! (`BitStream`, `LPCSpeechSynthWordBank::LoadNextWord`). Copyright 2016
//! Emilie Gillet. MIT licence; see the notice in [`crate::plaits`].

#![cfg_attr(
    not(test),
    expect(dead_code, reason = "no word bank ships yet (#263, #264)")
)]

use super::lpc::Frame;

const ENERGY_LUT: [u8; 16] = [
    0x00, 0x02, 0x03, 0x04, 0x05, 0x07, 0x0a, 0x0f, 0x14, 0x20, 0x29, 0x39, 0x51, 0x72, 0xa1, 0xff,
];

#[rustfmt::skip]
const PERIOD_LUT: [u8; 64] = [
    0, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31,
    32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 45, 47, 49, 51, 53,
    54, 57, 59, 61, 63, 66, 69, 71, 73, 77, 79, 81, 85, 87, 92, 95, 99,
    102, 106, 110, 115, 119, 123, 128, 133, 138, 143, 149, 154, 160,
];

#[rustfmt::skip]
const K0_LUT: [i16; 32] = [
    -32064, -31872, -31808, -31680, -31552, -31424, -31232, -30848,
    -30592, -30336, -30016, -29696, -29376, -28928, -28480, -27968,
    -26368, -24256, -21632, -18368, -14528, -10048, -5184, 0,
    5184, 10048, 14528, 18368, 21632, 24256, 26368, 27968,
];

#[rustfmt::skip]
const K1_LUT: [i16; 32] = [
    -20992, -19328, -17536, -15552, -13440, -11200, -8768, -6272,
    -3712, -1088, 1536, 4160, 6720, 9216, 11584, 13824,
    15936, 17856, 19648, 21248, 22656, 24000, 25152, 26176,
    27072, 27840, 28544, 29120, 29632, 30080, 30464, 32384,
];

const K2_LUT: [i8; 16] = [
    -110, -97, -83, -70, -56, -43, -29, -16, -2, 11, 25, 38, 52, 65, 79, 92,
];
const K3_LUT: [i8; 16] = [
    -82, -68, -54, -40, -26, -12, 1, 15, 29, 43, 57, 71, 85, 99, 113, 126,
];
const K4_LUT: [i8; 16] = [
    -82, -70, -59, -47, -35, -24, -12, -1, 11, 23, 34, 46, 57, 69, 81, 92,
];
const K5_LUT: [i8; 16] = [
    -64, -53, -42, -31, -20, -9, 3, 14, 25, 36, 47, 58, 69, 80, 91, 102,
];
const K6_LUT: [i8; 16] = [
    -77, -65, -53, -41, -29, -17, -5, 7, 19, 31, 43, 55, 67, 79, 90, 102,
];
const K7_LUT: [i8; 8] = [-64, -40, -16, 7, 31, 55, 79, 102];
const K8_LUT: [i8; 8] = [-64, -44, -24, -4, 16, 37, 57, 77];
const K9_LUT: [i8; 8] = [-51, -33, -15, 4, 22, 32, 59, 77];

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
        while self.available != 0 {
            self.get_bits(1);
        }
    }

    fn get_bits(&mut self, num_bits: u32) -> u8 {
        let mut shift = num_bits;
        if num_bits > self.available {
            self.bits <<= self.available;
            shift -= self.available;
            self.bits |= u16::from(self.data[self.pos].reverse_bits());
            self.pos += 1;
            self.available += 8;
        }
        self.bits <<= shift;
        let result = (self.bits >> 8) as u8;
        self.bits &= 0xff;
        self.available -= num_bits;
        result
    }
}

/// Decodes one word from the start of `data` into `frames`, until its stop
/// code. Returns the bytes the word took and the frames written.
///
/// # Panics
/// If `data` ends before the word's stop code or `frames` is too short.
pub(crate) fn decode_word(data: &[u8], frames: &mut [Frame]) -> (usize, usize) {
    let mut bitstream = BitStream::new(data);
    let mut frame = Frame::default();
    let mut num_frames = 0;
    loop {
        let energy = bitstream.get_bits(4);
        if energy == 0 {
            frame.energy = 0;
        } else if energy == 0xf {
            bitstream.flush();
            break;
        } else {
            frame.energy = ENERGY_LUT[usize::from(energy)];
            let repeat = bitstream.get_bits(1) != 0;
            frame.period = PERIOD_LUT[usize::from(bitstream.get_bits(6))];
            if !repeat {
                frame.k0 = K0_LUT[usize::from(bitstream.get_bits(5))];
                frame.k1 = K1_LUT[usize::from(bitstream.get_bits(5))];
                frame.k[0] = K2_LUT[usize::from(bitstream.get_bits(4))];
                frame.k[1] = K3_LUT[usize::from(bitstream.get_bits(4))];
                if frame.period != 0 {
                    frame.k[2] = K4_LUT[usize::from(bitstream.get_bits(4))];
                    frame.k[3] = K5_LUT[usize::from(bitstream.get_bits(4))];
                    frame.k[4] = K6_LUT[usize::from(bitstream.get_bits(4))];
                    frame.k[5] = K7_LUT[usize::from(bitstream.get_bits(3))];
                    frame.k[6] = K8_LUT[usize::from(bitstream.get_bits(3))];
                    frame.k[7] = K9_LUT[usize::from(bitstream.get_bits(3))];
                }
            }
        }
        frames[num_frames] = frame;
        num_frames += 1;
    }
    (bitstream.pos, num_frames)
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
        let mut frames = [Frame::default(); 8];
        let (bytes, num_frames) = decode_word(&data, &mut frames);

        assert_eq!(bytes, data.len());
        assert_eq!(num_frames, 3);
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
