//! Encoding recordings into LPC-10 words, the bit-packed frames
//! [`super::lpc_words`] decodes, so a game author can give the speech model
//! words of their own (`nekomata word`).
//!
//! The textbook method, frame by frame: the recording is resampled to
//! 8 kHz and cut into 25 ms frames. Each frame's spectral envelope comes
//! from the autocorrelation of a windowed, pre-emphasised slice, turned
//! into ten reflection coefficients by the Levinson-Durbin recursion; its
//! pitch from the normalised autocorrelation of a low-passed slice, which
//! also decides whether the frame is voiced; its energy from what the
//! envelope leaves unpredicted. Each value is then quantised to the
//! nearest entry of the decoder's tables.

use super::lpc_words::{
    ENERGY_LUT, K0_LUT, K1_LUT, K2_LUT, K3_LUT, K4_LUT, K5_LUT, K6_LUT, K7_LUT, K8_LUT, K9_LUT,
    PERIOD_LUT,
};

/// One frame as a word codes it: indices into the decoder's tables. `k` is
/// `None` for a frame that repeats the last coefficients sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodedFrame {
    /// No sound for a frame.
    Silent,
    /// Noise through the filter: energy `1..=14`, the first four
    /// coefficients.
    Unvoiced { energy: u8, k: Option<[u8; 4]> },
    /// Pulses through the filter: energy `1..=14`, period `1..=63`, all ten
    /// coefficients.
    Voiced {
        energy: u8,
        period: u8,
        k: Option<[u8; 10]>,
    },
}

/// The rate words are analysed and played at.
const ANALYSIS_RATE: u32 = 8000;
/// Samples in a 25 ms frame at [`ANALYSIS_RATE`].
const FRAME: usize = 200;
/// Samples the envelope is measured over (30 ms), centred on its frame.
const LPC_WINDOW: usize = 240;
/// Samples the pitch is measured over: two of the longest periods.
const PITCH_WINDOW: usize = 2 * 160;
/// Pre-emphasis, LPC-10's first-difference filter, so the high formants
/// weigh as much as the low ones in the envelope.
const PRE_EMPHASIS: f32 = 0.9375;
/// A frame is voiced when its slice correlates this well with itself one
/// period later.
const VOICING_THRESHOLD: f32 = 0.5;
/// Frames quieter than this, relative to the loudest, are silent (-40 dB).
const SILENCE_RELATIVE: f32 = 0.01;
/// Frames quieter than this after normalising are silent (-60 dB).
const SILENCE_ABSOLUTE: f32 = 0.001;

/// Bits each coefficient index takes, `k0` first.
const K_BITS: [u32; 10] = [5, 5, 4, 4, 4, 4, 4, 3, 3, 3];

/// The stop code ending a word, where an energy would be.
const STOP: u32 = 0xf;

/// Writes bits most significant first into bytes stored bit-reversed, as
/// the decoder's `BitStream` reads them.
struct BitWriter {
    bytes: Vec<u8>,
    used: u32,
}

impl BitWriter {
    fn put(&mut self, value: u32, bits: u32) {
        for i in (0..bits).rev() {
            if self.used.is_multiple_of(8) {
                self.bytes.push(0);
            }
            let bit = ((value >> i) & 1) as u8;
            // Bit-reversed storage: the first bit read is the lowest.
            *self.bytes.last_mut().expect("pushed above") |= bit << (self.used % 8);
            self.used += 1;
        }
    }
}

/// Packs `frames` into one word, ending in the stop code and padded to a
/// whole byte.
pub(crate) fn pack(frames: &[CodedFrame]) -> Vec<u8> {
    let mut w = BitWriter {
        bytes: Vec::new(),
        used: 0,
    };
    for frame in frames {
        match *frame {
            CodedFrame::Silent => w.put(0, 4),
            CodedFrame::Unvoiced { energy, k } => {
                w.put(energy.into(), 4);
                w.put(k.is_none().into(), 1);
                w.put(0, 6);
                for (i, &index) in k.iter().flatten().enumerate() {
                    w.put(index.into(), K_BITS[i]);
                }
            }
            CodedFrame::Voiced { energy, period, k } => {
                w.put(energy.into(), 4);
                w.put(k.is_none().into(), 1);
                w.put(period.into(), 6);
                for (i, &index) in k.iter().flatten().enumerate() {
                    w.put(index.into(), K_BITS[i]);
                }
            }
        }
    }
    w.put(STOP, 4);
    w.bytes
}

/// What `nekomata word` writes for a WAV file, `wav` read from `source`:
/// a word file, the Lua module a speech part's `words` list requires,
/// returning the word's hex digits. A file of several channels is mixed
/// down to one.
pub(crate) fn wav_to_word_file(wav: &[u8], source: &str) -> Result<String, String> {
    let (samples, rate) = read_wav(wav)?;
    if samples.is_empty() {
        return Err("the recording holds no samples".into());
    }
    let word = encode_word(&samples, rate);
    let hex: String = word.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!(
        "-- An LPC-10 word for a synth.SPEECH part's `words`, encoded by\n\
         -- `nekomata word` from {source} ({:.2} s).\n\
         return \"{hex}\"\n",
        samples.len() as f32 / rate as f32
    ))
}

/// The samples of a WAV file, its channels mixed down to one, and its
/// rate: 8-, 16-, 24- or 32-bit integer PCM or 32-bit float.
fn read_wav(data: &[u8]) -> Result<(Vec<f32>, u32), String> {
    let not_wav = || "not a WAV file (RIFF WAVE)".to_string();
    if data.len() < 12 || &data[..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err(not_wav());
    }
    let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let mut format = None;
    let mut pos = 12;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let len = u32_at(data, pos + 4) as usize;
        let body = &data[pos + 8..(pos + 8 + len).min(data.len())];
        match id {
            b"fmt " if body.len() >= 16 => {
                let mut tag = u16_at(body, 0);
                // WAVE_FORMAT_EXTENSIBLE names the real format in its
                // sub-format GUID's first two bytes.
                if tag == 0xfffe && body.len() >= 26 {
                    tag = u16_at(body, 24);
                }
                format = Some((tag, u16_at(body, 2), u32_at(body, 4), u16_at(body, 14)));
            }
            b"data" => {
                let (tag, channels, rate, bits) =
                    format.ok_or("the WAV file has no format before its samples")?;
                let sample: fn(&[u8]) -> f32 = match (tag, bits) {
                    (1, 8) => |b| (f32::from(b[0]) - 128.0) / 128.0,
                    (1, 16) => |b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0,
                    (1, 24) => {
                        |b| i32::from_le_bytes([0, b[0], b[1], b[2]]) as f32 / 2_147_483_648.0
                    }
                    (1, 32) => {
                        |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0
                    }
                    (3, 32) => |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                    _ => {
                        return Err(format!(
                            "WAV format {tag} at {bits} bits isn't supported: \
                             save it as 8-, 16-, 24- or 32-bit PCM or 32-bit float"
                        ));
                    }
                };
                if channels == 0 || rate == 0 {
                    return Err("the WAV file has no channels or no sample rate".into());
                }
                let width = usize::from(bits / 8);
                let channels = usize::from(channels);
                let samples = body
                    .chunks_exact(width * channels)
                    .map(|frame| {
                        frame.chunks_exact(width).map(sample).sum::<f32>() / channels as f32
                    })
                    .collect();
                return Ok((samples, rate));
            }
            _ => {}
        }
        // Chunks are padded to an even length.
        pos += 8 + len + (len & 1);
    }
    Err("the WAV file has no samples (no data chunk)".into())
}

/// Encodes a mono recording, `samples` at `rate` Hz, into one word: its
/// frames packed, then a silent frame so the word ends quiet, then the
/// stop code.
pub(crate) fn encode_word(samples: &[f32], rate: u32) -> Vec<u8> {
    let mut frames = encode(samples, rate);
    frames.push(CodedFrame::Silent);
    pack(&frames)
}

/// The frames of a mono recording, `samples` at `rate` Hz.
fn encode(samples: &[f32], rate: u32) -> Vec<CodedFrame> {
    let mut x = resample(samples, rate, ANALYSIS_RATE);
    let peak = x.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak > 0.0 {
        let gain = 0.9 / peak;
        x.iter_mut().for_each(|s| *s *= gain);
    }
    let mut emphasised = x.clone();
    for i in 1..x.len() {
        emphasised[i] -= PRE_EMPHASIS * x[i - 1];
    }
    let low = low_pass(&x);

    let num_frames = x.len().div_ceil(FRAME);
    let rms: Vec<f32> = (0..num_frames)
        .map(|f| {
            let frame = &x[f * FRAME..((f + 1) * FRAME).min(x.len())];
            (frame.iter().map(|s| s * s).sum::<f32>() / FRAME as f32).sqrt()
        })
        .collect();
    let loudest = rms.iter().fold(0.0f32, |m, &r| m.max(r));
    let silence = (loudest * SILENCE_RELATIVE).max(SILENCE_ABSOLUTE);

    // The coefficient indices the decoder holds, to send repeats; `None`
    // until a voiced frame sets all ten.
    let mut held = None::<[u8; 10]>;
    (0..num_frames)
        .map(|f| {
            if rms[f] < silence {
                return CodedFrame::Silent;
            }
            let centre = f * FRAME + FRAME / 2;
            let Some((k, residual)) = envelope(&window(&emphasised, centre, LPC_WINDOW)) else {
                return CodedFrame::Silent;
            };
            let period = pitch_period(&window(&low, centre, PITCH_WINDOW));
            let excitation = match period {
                Some(p) => residual / (1.5 * (pulse_power() / p as f32).sqrt()),
                None => residual / 1.5,
            };
            let Some(energy) = quantise_energy(excitation) else {
                return CodedFrame::Silent;
            };
            let k = quantise_k(&k);
            match period {
                Some(p) => {
                    let repeat = held == Some(k);
                    held = Some(k);
                    CodedFrame::Voiced {
                        energy,
                        period: nearest(&PERIOD_LUT[1..], p as f32, |&v| f32::from(v)) as u8 + 1,
                        k: (!repeat).then_some(k),
                    }
                }
                None => {
                    let k4 = [k[0], k[1], k[2], k[3]];
                    let repeat = held.is_some_and(|h| h[..4] == k4);
                    if let Some(h) = &mut held {
                        h[..4].copy_from_slice(&k4);
                    }
                    CodedFrame::Unvoiced {
                        energy,
                        k: (!repeat).then_some(k4),
                    }
                }
            }
        })
        .collect()
}

/// `samples` at `from` Hz resampled to `to` Hz through a windowed-sinc
/// low-pass at 90 % of the lower Nyquist frequency.
fn resample(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    use std::f64::consts::PI;
    if from == to {
        return samples.to_vec();
    }
    let ratio = f64::from(from) / f64::from(to);
    // The cutoff as a fraction of the input rate.
    let cutoff = 0.45 * f64::from(from.min(to)) / f64::from(from);
    let half_width = (16.0 / cutoff).ceil() as isize;
    let len = (samples.len() as f64 / ratio).ceil() as usize;
    (0..len)
        .map(|n| {
            let t = n as f64 * ratio;
            let centre = t.floor() as isize;
            let mut acc = 0.0;
            for j in centre - half_width..=centre + half_width {
                let Some(&s) = usize::try_from(j).ok().and_then(|j| samples.get(j)) else {
                    continue;
                };
                let d = j as f64 - t;
                let x = 2.0 * cutoff * d;
                let sinc = if x == 0.0 {
                    1.0
                } else {
                    (PI * x).sin() / (PI * x)
                };
                // A Blackman window over the kernel's span.
                let w = 0.5 + d / (2.0 * half_width as f64 + 2.0);
                let blackman = 0.42 - 0.5 * (2.0 * PI * w).cos() + 0.08 * (4.0 * PI * w).cos();
                acc += f64::from(s) * 2.0 * cutoff * sinc * blackman;
            }
            acc as f32
        })
        .collect()
}

/// `x` through two one-pole low-passes at about 900 Hz, so the pitch
/// tracker hears the fundamental over the formants.
fn low_pass(x: &[f32]) -> Vec<f32> {
    let a = (-2.0 * std::f32::consts::PI * 900.0 / ANALYSIS_RATE as f32).exp();
    let mut out = x.to_vec();
    for _ in 0..2 {
        let mut y = 0.0;
        for s in &mut out {
            y = (1.0 - a) * *s + a * y;
            *s = y;
        }
    }
    out
}

/// `len` samples of `x` centred on `centre`, zero past either end.
fn window(x: &[f32], centre: usize, len: usize) -> Vec<f32> {
    let start = centre as isize - len as isize / 2;
    (0..len as isize)
        .map(|i| {
            usize::try_from(start + i)
                .ok()
                .and_then(|j| x.get(j))
                .copied()
                .unwrap_or(0.0)
        })
        .collect()
}

/// The spectral envelope of `slice`: ten reflection coefficients in the
/// decoder's sign, and the RMS of the residual they leave. `None` for a
/// slice with no energy.
fn envelope(slice: &[f32]) -> Option<([f32; 10], f32)> {
    let n = slice.len();
    let hamming =
        |i: usize| 0.54 - 0.46 * (2.0 * std::f64::consts::PI * i as f64 / (n - 1) as f64).cos();
    let windowed: Vec<f64> = (0..n).map(|i| f64::from(slice[i]) * hamming(i)).collect();
    let window_power: f64 = (0..n).map(|i| hamming(i).powi(2)).sum();
    let mut r = [0.0f64; 11];
    for (lag, r) in r.iter_mut().enumerate() {
        *r = (lag..n).map(|i| windowed[i] * windowed[i - lag]).sum();
    }
    if r[0] <= 1e-12 {
        return None;
    }
    // A -40 dB noise floor keeps the recursion well conditioned.
    r[0] *= 1.0001;

    // Levinson-Durbin, for A(z) = 1 - sum a_j z^-j.
    let mut a = [0.0f64; 11];
    let mut error = r[0];
    let mut k = [0.0f32; 10];
    for i in 1..=10 {
        let ki = (r[i] - (1..i).map(|j| a[j] * r[i - j]).sum::<f64>()) / error;
        let previous = a;
        a[i] = ki;
        for j in 1..i {
            a[j] = previous[j] - ki * previous[i - j];
        }
        error *= 1.0 - ki * ki;
        // The decoder's lattice subtracts where this recursion adds.
        k[i - 1] = -ki as f32;
    }
    Some((k, (error.max(0.0) / window_power).sqrt() as f32))
}

/// The pitch period of `slice` in 8 kHz samples, or `None` when it isn't
/// voiced: the lag in the decoder's range whose normalised autocorrelation
/// is highest, preferring the shortest lag near the best so a period's
/// multiples don't win.
fn pitch_period(slice: &[f32]) -> Option<usize> {
    let min = usize::from(PERIOD_LUT[1]);
    let max = usize::from(PERIOD_LUT[PERIOD_LUT.len() - 1]);
    let half = slice.len() / 2;
    let head = &slice[..half];
    let head_power: f32 = head.iter().map(|s| s * s).sum();
    let scores: Vec<f32> = (min..=max)
        .map(|lag| {
            let tail = &slice[lag..lag + half];
            let tail_power: f32 = tail.iter().map(|s| s * s).sum();
            let cross: f32 = head.iter().zip(tail).map(|(a, b)| a * b).sum();
            let norm = (head_power * tail_power).sqrt();
            if norm > 0.0 { cross / norm } else { 0.0 }
        })
        .collect();
    let best = scores.iter().fold(0.0f32, |m, &s| m.max(s));
    if best < VOICING_THRESHOLD {
        return None;
    }
    // The first local maximum close to the best.
    (0..scores.len())
        .find(|&i| {
            scores[i] >= 0.9 * best
                && i.checked_sub(1).is_none_or(|p| scores[i] >= scores[p])
                && scores.get(i + 1).is_none_or(|&next| scores[i] >= next)
        })
        .map(|i| i + min)
}

/// The power of one excitation pulse, the decoder's chirp at 8 kHz: what a
/// voiced frame's energy scales.
fn pulse_power() -> f32 {
    use crate::plaits::resources::LUT_LPC_EXCITATION_PULSE;
    LUT_LPC_EXCITATION_PULSE
        .iter()
        .step_by(32)
        .map(|&s| (f32::from(s) / 128.0).powi(2))
        .sum()
}

/// The energy index (`1..=14`) nearest `rms` as the decoder scales it, in
/// decibels; `None` when `rms` is quieter than the quietest.
fn quantise_energy(rms: f32) -> Option<u8> {
    let level = rms * 256.0;
    if level < f32::from(ENERGY_LUT[1]) / 2.0_f32.sqrt() {
        return None;
    }
    let db = |v: f32| v.max(1e-6).ln();
    Some(nearest(&ENERGY_LUT[1..15], db(level), |&v| db(f32::from(v))) as u8 + 1)
}

/// The table index of each reflection coefficient.
fn quantise_k(k: &[f32; 10]) -> [u8; 10] {
    let wide = |table: &[i16], v: f32| nearest(table, v, |&t| f32::from(t) / 32768.0) as u8;
    let narrow = |table: &[i8], v: f32| nearest(table, v, |&t| f32::from(t) / 128.0) as u8;
    [
        wide(&K0_LUT, k[0]),
        wide(&K1_LUT, k[1]),
        narrow(&K2_LUT, k[2]),
        narrow(&K3_LUT, k[3]),
        narrow(&K4_LUT, k[4]),
        narrow(&K5_LUT, k[5]),
        narrow(&K6_LUT, k[6]),
        narrow(&K7_LUT, k[7]),
        narrow(&K8_LUT, k[8]),
        narrow(&K9_LUT, k[9]),
    ]
}

/// The index of the entry of `table` whose `value` is nearest `v`.
fn nearest<T>(table: &[T], v: f32, value: impl Fn(&T) -> f32) -> usize {
    table
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (value(a) - v).abs().total_cmp(&(value(b) - v).abs()))
        .map_or(0, |(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::super::lpc::Frame;
    use super::super::lpc_words::decode_word;
    use super::*;

    /// The index of `value` in `table`.
    fn index_of<T: PartialEq>(table: &[T], value: T) -> u8 {
        table.iter().position(|v| *v == value).unwrap() as u8
    }

    /// A decoded frame's coefficients as table indices.
    fn k_indices(f: &Frame) -> [u8; 10] {
        [
            index_of(&K0_LUT, f.k0),
            index_of(&K1_LUT, f.k1),
            index_of(&K2_LUT, f.k[0]),
            index_of(&K3_LUT, f.k[1]),
            index_of(&K4_LUT, f.k[2]),
            index_of(&K5_LUT, f.k[3]),
            index_of(&K6_LUT, f.k[4]),
            index_of(&K7_LUT, f.k[5]),
            index_of(&K8_LUT, f.k[6]),
            index_of(&K9_LUT, f.k[7]),
        ]
    }

    /// A deterministic stream of every kind of frame, with indices spread
    /// over each table's whole range.
    fn varied_frames(n: usize) -> Vec<CodedFrame> {
        let mut seed = 0x1234_5678_u32;
        let mut next = |m: u32| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) % m
        };
        let mut frames = vec![CodedFrame::Voiced {
            energy: 9,
            period: 20,
            k: Some(std::array::from_fn(|i| next(1 << K_BITS[i]) as u8)),
        }];
        for _ in 1..n {
            let energy = 1 + next(14) as u8;
            frames.push(match next(5) {
                0 => CodedFrame::Silent,
                1 => CodedFrame::Unvoiced {
                    energy,
                    k: Some(std::array::from_fn(|i| next(1 << K_BITS[i]) as u8)),
                },
                2 => CodedFrame::Unvoiced { energy, k: None },
                3 => CodedFrame::Voiced {
                    energy,
                    period: 1 + next(63) as u8,
                    k: None,
                },
                _ => CodedFrame::Voiced {
                    energy,
                    period: 1 + next(63) as u8,
                    k: Some(std::array::from_fn(|i| next(1 << K_BITS[i]) as u8)),
                },
            });
        }
        frames
    }

    #[test]
    fn frames_round_trip_bit_exactly_through_the_packer_and_the_decoder() {
        let coded = varied_frames(500);
        let data = pack(&coded);
        let (bytes, decoded) = decode_word(&data).unwrap();
        assert_eq!(bytes, data.len(), "the word ends where its bytes do");
        assert_eq!(decoded.len(), coded.len());

        let mut last_k = k_indices(&decoded[0]);
        for (i, (c, d)) in coded.iter().zip(&decoded).enumerate() {
            match *c {
                CodedFrame::Silent => assert_eq!(d.energy, 0, "frame {i}"),
                CodedFrame::Unvoiced { energy, k } => {
                    assert_eq!(d.energy, ENERGY_LUT[usize::from(energy)], "frame {i}");
                    assert_eq!(d.period, 0, "frame {i}");
                    let got = k_indices(d);
                    match k {
                        Some(k) => assert_eq!(got[..4], k, "frame {i}"),
                        None => assert_eq!(got, last_k, "frame {i}"),
                    }
                    last_k = got;
                }
                CodedFrame::Voiced { energy, period, k } => {
                    assert_eq!(d.energy, ENERGY_LUT[usize::from(energy)], "frame {i}");
                    assert_eq!(d.period, PERIOD_LUT[usize::from(period)], "frame {i}");
                    let got = k_indices(d);
                    assert_eq!(got, k.unwrap_or(last_k), "frame {i}");
                    last_k = got;
                }
            }
        }
    }

    /// White noise at `rate`, `ms` long.
    fn noise(rate: u32, ms: u32) -> Vec<f32> {
        let mut seed = 1u32;
        (0..rate * ms / 1000)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 8) as f32 / (1 << 23) as f32 - 1.0
            })
            .map(|x| x * 0.5)
            .collect()
    }

    /// A vowel at `rate`: a `pitch_hz` pulse train through two-pole
    /// resonators at `formants` Hz, `ms` long.
    fn vowel(rate: u32, pitch_hz: f32, formants: &[f32], ms: u32) -> Vec<f32> {
        let fs = rate as f32;
        let n = (rate * ms / 1000) as usize;
        let period = fs / pitch_hz;
        let mut x: Vec<f32> = (0..n)
            .map(|i| {
                let phase = i as f32 % period;
                if phase < 1.0 { 1.0 } else { 0.0 }
            })
            .collect();
        for &f in formants {
            // Bandwidth 80 Hz.
            let r = (-std::f32::consts::PI * 80.0 / fs).exp();
            let theta = 2.0 * std::f32::consts::PI * f / fs;
            let (a1, a2) = (2.0 * r * theta.cos(), -r * r);
            let (mut y1, mut y2) = (0.0, 0.0);
            for s in &mut x {
                let y = *s + a1 * y1 + a2 * y2;
                y2 = y1;
                y1 = y;
                *s = y;
            }
        }
        x
    }

    /// The frames `samples` at `rate` encode to, decoded.
    fn round_trip(samples: &[f32], rate: u32) -> Vec<Frame> {
        let data = encode_word(samples, rate);
        let (bytes, frames) = decode_word(&data).unwrap();
        assert_eq!(bytes, data.len());
        frames
    }

    /// The spectral envelope's peaks, in Hz, of a decoded frame: the
    /// impulse response of the decoder's own lattice filter, its magnitude
    /// spectrum's local maxima from low to high.
    fn spectral_peaks(f: &Frame) -> Vec<f32> {
        let mut k = [0.0f32; 10];
        k[0] = f32::from(f.k0) / 32768.0;
        k[1] = f32::from(f.k1) / 32768.0;
        for i in 0..8 {
            k[i + 2] = f32::from(f.k[i]) / 128.0;
        }
        // The decoder's lattice (`LpcSpeechSynth::render`), fed an impulse.
        let mut s = [0.0f32; 11];
        let response: Vec<f32> = (0..1024)
            .map(|n| {
                let mut e = [0.0f32; 11];
                e[10] = if n == 0 { 1.0 } else { 0.0 };
                for i in (0..10).rev() {
                    e[i] = e[i + 1] - k[i] * s[i];
                }
                for i in (1..10).rev() {
                    s[i] = s[i - 1] + k[i - 1] * e[i - 1];
                }
                s[0] = e[0];
                e[0]
            })
            .collect();
        let bins = 400;
        let mag: Vec<f32> = (0..bins)
            .map(|b| {
                let w = std::f32::consts::PI * b as f32 / bins as f32;
                let (re, im) = response
                    .iter()
                    .enumerate()
                    .fold((0.0, 0.0), |(re, im), (n, &h)| {
                        (re + h * (w * n as f32).cos(), im - h * (w * n as f32).sin())
                    });
                (re * re + im * im).sqrt()
            })
            .collect();
        (1..bins - 1)
            .filter(|&b| mag[b] > mag[b - 1] && mag[b] >= mag[b + 1])
            .map(|b| b as f32 * 4000.0 / bins as f32)
            .collect()
    }

    #[test]
    fn silence_encodes_as_silent_frames() {
        let frames = round_trip(&vec![0.0; 22_050], 44_100);
        // Half a second is 20 frames of 25 ms.
        assert!((20..=22).contains(&frames.len()), "{} frames", frames.len());
        assert!(frames.iter().all(|f| f.energy == 0), "{frames:?}");
    }

    #[test]
    fn noise_encodes_as_unvoiced_frames() {
        let frames = round_trip(&noise(16_000, 500), 16_000);
        assert!(frames.len() >= 20);
        // All but the closing silent frame.
        let (last, sound) = frames.split_last().unwrap();
        assert_eq!(last.energy, 0, "a word ends on silence");
        for (i, f) in sound.iter().enumerate() {
            assert!(f.energy > 0, "frame {i} is silent");
            assert_eq!(f.period, 0, "frame {i} is voiced");
        }
    }

    #[test]
    fn a_vowel_comes_back_with_its_pitch_and_formants() {
        // An "ah": 125 Hz, formants at 700, 1220 and 2600 Hz, recorded at
        // 22.05 kHz so the encoder resamples it.
        let formants = [700.0, 1220.0, 2600.0];
        let frames = round_trip(&vowel(22_050, 125.0, &formants, 500), 22_050);
        // The steady middle, clear of the edges.
        for (i, f) in frames[4..frames.len() - 4].iter().enumerate() {
            assert!(f.energy > 0, "frame {i} is silent");
            // Within 3 %: the period is a whole number of 8 kHz samples.
            let pitch = 8000.0 / f32::from(f.period);
            assert!(
                (pitch - 125.0).abs() < 125.0 * 0.03,
                "frame {i}: {pitch} Hz"
            );
            let peaks = spectral_peaks(f);
            for &formant in &formants {
                // Within 10 %, after 4-bit coefficients.
                assert!(
                    peaks.iter().any(|&p| (p - formant).abs() < formant * 0.1),
                    "frame {i}: no peak near {formant} Hz in {peaks:?}"
                );
            }
        }
    }

    /// A WAV file of `channels` interleaved channels at `rate`, its samples
    /// in WAVE format `format` (1 integer PCM, 3 float) of `bits` each.
    fn wav(samples: &[f32], rate: u32, channels: u16, format: u16, bits: u16) -> Vec<u8> {
        let mut data = Vec::new();
        for &s in samples {
            for _ in 0..channels {
                match (format, bits) {
                    (3, 32) => data.extend(s.to_le_bytes()),
                    (1, 8) => data.push((s * 127.0 + 128.0) as u8),
                    (1, 16) => data.extend(((s * 32767.0) as i16).to_le_bytes()),
                    (1, 24) => data.extend(&((s * 8_388_607.0) as i32).to_le_bytes()[..3]),
                    _ => panic!("no such test format"),
                }
            }
        }
        let block = channels * bits / 8;
        let mut out = Vec::new();
        out.extend(b"RIFF");
        out.extend((36 + data.len() as u32).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        out.extend(format.to_le_bytes());
        out.extend(channels.to_le_bytes());
        out.extend(rate.to_le_bytes());
        out.extend((rate * u32::from(block)).to_le_bytes());
        out.extend(block.to_le_bytes());
        out.extend(bits.to_le_bytes());
        // A chunk a reader must skip.
        out.extend(b"LIST");
        out.extend(3u32.to_le_bytes());
        out.extend(b"abc\0");
        out.extend(b"data");
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    }

    /// The word a word file's text returns, run as Lua.
    fn word_of(text: &str) -> Vec<Frame> {
        let lua = mlua::Lua::new();
        let hex: String = lua.load(text).eval().unwrap();
        let bytes = super::super::lpc_words::word_from_hex(&hex).unwrap();
        decode_word(&bytes).unwrap().1
    }

    #[test]
    fn a_wav_file_in_any_common_sample_format_encodes_to_a_word_file() {
        let a = vowel(44_100, 125.0, &[700.0, 1220.0, 2600.0], 300);
        let peak = a.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let a: Vec<f32> = a.iter().map(|s| s / peak * 0.8).collect();
        for (channels, format, bits) in [(1, 1, 16), (1, 1, 8), (1, 1, 24), (1, 3, 32), (2, 1, 16)]
        {
            let file = wav(&a, 44_100, channels, format, bits);
            let text = wav_to_word_file(&file, "ah.wav").unwrap();
            assert!(text.contains("ah.wav"), "names its recording:\n{text}");
            let frames = word_of(&text);
            let voiced = &frames[2..frames.len() - 2];
            assert!(
                voiced
                    .iter()
                    .all(|f| f.energy > 0 && (8000.0 / f32::from(f.period) - 125.0).abs() < 4.0),
                "{channels} channels, format {format}, {bits} bits: {voiced:?}"
            );
        }
    }

    #[test]
    fn a_file_that_is_not_a_pcm_wav_is_refused() {
        let mut adpcm = wav(&[0.0; 100], 8000, 1, 1, 16);
        adpcm[20] = 2;
        for (data, reason) in [
            (b"not a wav file".to_vec(), "not a WAV file"),
            (adpcm, "format 2"),
            (wav(&[], 8000, 1, 1, 16), "no samples"),
        ] {
            let err = wav_to_word_file(&data, "x.wav").unwrap_err();
            assert!(err.contains(reason), "{err}");
        }
    }

    #[test]
    fn a_word_is_cut_short_without_its_stop_code() {
        let data = pack(&varied_frames(20));
        assert_eq!(decode_word(&data[..data.len() - 1]), None);
    }
}
