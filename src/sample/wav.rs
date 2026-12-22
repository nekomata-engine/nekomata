//! Reading a `.wav` file into a [`SampleData`]: mono or stereo, PCM at 8,
//! 16, 24 or 32 bits, or float at 32 or 64 bits. A 16-bit file keeps its
//! bytes as read and plays them in place; the others convert to 16-bit
//! once, here.

use super::SampleData;

/// The format tags a sample may have: integer PCM, float, and the
/// extensible header naming one of those in its subformat.
const PCM: u16 = 1;
const FLOAT: u16 = 3;
const EXTENSIBLE: u16 = 0xFFFE;

/// The sample in the WAV file `bytes`, or why it isn't one a part can
/// play (a sentence to follow the file's name).
pub(crate) fn read(bytes: Vec<u8>) -> Result<SampleData, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("is not a WAV file".into());
    }
    let mut fmt: Option<Format> = None;
    let mut data: Option<(usize, usize)> = None;
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]])
            as usize;
        let body = at + 8;
        let end = body.saturating_add(size).min(bytes.len());
        match id {
            b"fmt " => fmt = Some(Format::read(&bytes[body..end])?),
            b"data" => data = Some((body, end - body)),
            _ => {}
        }
        // Chunks are padded to an even size.
        at = body.saturating_add(size).saturating_add(size & 1);
    }
    let fmt = fmt.ok_or("has no `fmt ` chunk")?;
    let (start, len) = data.ok_or("has no `data` chunk")?;
    let frames = len / fmt.block_align();
    let mono = fmt.channels == 1;
    if fmt.encoding == Encoding::Int && fmt.bits == 16 {
        return Ok(SampleData::new(
            bytes.into_boxed_slice(),
            start,
            frames,
            mono,
            fmt.rate,
        ));
    }
    let width = usize::from(fmt.bits / 8);
    let values = frames * usize::from(fmt.channels);
    let mut pcm = Vec::with_capacity(values * 2);
    for value in bytes[start..start + values * width].chunks_exact(width) {
        pcm.extend_from_slice(&fmt.to_i16(value).to_le_bytes());
    }
    Ok(SampleData::new(
        pcm.into_boxed_slice(),
        0,
        frames,
        mono,
        fmt.rate,
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Int,
    Float,
}

/// What a file's `fmt ` chunk says about its frames.
struct Format {
    encoding: Encoding,
    channels: u16,
    rate: u32,
    bits: u16,
}

impl Format {
    fn read(chunk: &[u8]) -> Result<Self, String> {
        if chunk.len() < 16 {
            return Err("has a `fmt ` chunk too short to read".into());
        }
        let u16_at = |o: usize| u16::from_le_bytes([chunk[o], chunk[o + 1]]);
        let mut tag = u16_at(0);
        if tag == EXTENSIBLE && chunk.len() >= 26 {
            tag = u16_at(24);
        }
        let channels = u16_at(2);
        let rate = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        let bits = u16_at(14);
        let encoding = match (tag, bits) {
            (PCM, 8 | 16 | 24 | 32) => Encoding::Int,
            (FLOAT, 32 | 64) => Encoding::Float,
            (PCM, _) => {
                return Err(format!(
                    "has {bits}-bit PCM: a sample is 8, 16, 24 or 32-bit"
                ));
            }
            (FLOAT, _) => return Err(format!("has {bits}-bit float: a sample is 32 or 64-bit")),
            _ => {
                return Err(format!(
                    "is compressed (format tag {tag:#06x}): a sample is PCM or float"
                ));
            }
        };
        if !(1..=2).contains(&channels) {
            return Err(format!(
                "has {channels} channels: a sample is mono or stereo"
            ));
        }
        if rate == 0 {
            return Err("has a sample rate of 0 Hz".into());
        }
        Ok(Self {
            encoding,
            channels,
            rate,
            bits,
        })
    }

    /// Bytes in one frame.
    fn block_align(&self) -> usize {
        usize::from(self.channels) * usize::from(self.bits / 8)
    }

    /// One value's little-endian `bytes` at 16 bits.
    fn to_i16(&self, b: &[u8]) -> i16 {
        match (self.encoding, self.bits) {
            // 8-bit WAV is unsigned, centred on 128.
            (Encoding::Int, 8) => (i16::from(b[0]) - 128) << 8,
            (Encoding::Int, 16) => i16::from_le_bytes([b[0], b[1]]),
            // The top 16 bits of a wider value.
            (Encoding::Int, 24) => i16::from_le_bytes([b[1], b[2]]),
            (Encoding::Int, _) => i16::from_le_bytes([b[2], b[3]]),
            (Encoding::Float, 32) => {
                float_to_i16(f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])))
            }
            (Encoding::Float, _) => float_to_i16(f64::from_le_bytes([
                b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
            ])),
        }
    }
}

/// A `-1.0..=1.0` float at 16 bits; beyond the range clips, a NaN is 0.
fn float_to_i16(v: f64) -> i16 {
    if v.is_nan() {
        return 0;
    }
    (v.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::test_support::{wav, wav16};

    #[test]
    fn a_16_bit_stereo_file_reads_its_frames_in_place() {
        let s = read(wav16(44_100, 2, &[16384, -16384, 0, 32767])).unwrap();
        assert_eq!((s.frames(), s.is_stereo(), s.rate()), (2, true, 44_100));
        assert_eq!(s.frame(0), (0.5, -0.5));
        assert_eq!(s.frame(1).0, 0.0);
        assert_eq!(s.frame(2), (0.0, 0.0), "past the end is silent");
    }

    #[test]
    fn eight_24_and_float_files_convert_to_16_bit() {
        let eight = read(wav(1, 8000, 1, 8, &[192, 64])).unwrap();
        assert_eq!((eight.frame(0).0, eight.frame(1).0), (0.5, -0.5));

        let twenty_four = read(wav(1, 8000, 1, 24, &[0xFF, 0x00, 0x40])).unwrap();
        assert_eq!(twenty_four.frame(0).0, 0.5);

        let float: Vec<u8> = [0.5f32, -1.0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let float = read(wav(3, 8000, 1, 32, &float)).unwrap();
        assert!((float.frame(0).0 - 0.5).abs() < 1e-4 && float.frame(1).0 < -0.99);
    }

    #[test]
    fn a_file_a_sample_cannot_be_is_refused_saying_why() {
        let err = |bytes: Vec<u8>| read(bytes).unwrap_err();
        assert!(err(b"not a wav".to_vec()).contains("not a WAV file"));
        assert!(err(wav(1, 8000, 6, 16, &[])).contains("6 channels"));
        assert!(err(wav(2, 8000, 1, 4, &[])).contains("compressed"));
        assert!(err(wav(1, 8000, 1, 12, &[])).contains("12-bit"));
    }
}
