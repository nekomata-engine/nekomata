//! DX7 voices: the sound data the 6-op FM model plays (ADR 0021).
//!
//! A [`Dx7Voice`] is one DX7 sound's parameters in Yamaha's single-voice
//! layout (VCED, 155 bytes): six operators, op 6 first, then the pitch
//! envelope, algorithm, feedback, LFO, transpose and a 10-character name.
//! An instrument carries one, written in Lua as its 310 hex digits
//! ([`Dx7Voice::hex`]) or as the name of a voice nekomata ships
//! ([`SHIPPED`]). [`read_syx`] turns a `.syx` file, one voice or a
//! 32-voice bank, into voices; `nekomata dx7` prints them as hex.
//!
//! A note-on can't carry 155 bytes (the event ring's events stay small), so
//! the game thread [`register`]s a voice once and the note-on carries its
//! [`Dx7VoiceId`]; the audio thread reads the voice back with [`voice`],
//! lock-free. Registered voices are never freed: the same voice registered
//! twice gets the same id, so reloading a game reuses its slots.
//!
//! Plaits' bundled DX7 banks are Yamaha's factory voices and are not
//! shipped; the voices in [`SHIPPED`] are nekomata's own.

use crate::plaits::registry::Registry;

/// Bytes in a DX7 voice (VCED single-voice parameters).
pub const VOICE_BYTES: usize = 155;
/// Bytes of one operator's parameters in a voice.
const OP_BYTES: usize = 21;
/// Bytes of one voice in a 32-voice bank's packed format (VMEM).
#[cfg(any(desktop, test))]
const PACKED_BYTES: usize = 128;
/// Voices in a bank dump.
#[cfg(any(desktop, test))]
const BANK_VOICES: usize = 32;

/// A single-voice dump: `F0 43 0n 00 01 1B`, the voice, checksum, `F7`.
#[cfg(any(desktop, test))]
const SINGLE_HEADER: [u8; 3] = [0x00, 0x01, 0x1B];
#[cfg(any(desktop, test))]
const SINGLE_SYX_BYTES: usize = 6 + VOICE_BYTES + 2;
/// A 32-voice bank dump: `F0 43 0n 09 20 00`, 32 packed voices, checksum, `F7`.
#[cfg(any(desktop, test))]
const BANK_HEADER: [u8; 3] = [0x09, 0x20, 0x00];
#[cfg(any(desktop, test))]
const BANK_SYX_BYTES: usize = 6 + BANK_VOICES * PACKED_BYTES + 2;

/// The largest value of each byte of a voice, in VCED order; the DX7
/// ignores anything above. An operator's 21 bytes repeat six times first.
const OP_MAX: [u8; OP_BYTES] = [
    99, 99, 99, 99, // envelope rates
    99, 99, 99, 99, // envelope levels
    99, 99, 99, // break point, left depth, right depth
    3, 3,  // left curve, right curve
    7,  // rate scaling
    3,  // amp mod sensitivity
    7,  // velocity sensitivity
    99, // output level
    1,  // oscillator mode (ratio / fixed)
    31, // coarse frequency
    99, // fine frequency
    14, // detune
];
const GLOBAL_MAX: [u8; VOICE_BYTES - 6 * OP_BYTES] = [
    99, 99, 99, 99, // pitch envelope rates
    99, 99, 99, 99, // pitch envelope levels
    31, // algorithm
    7,  // feedback
    1,  // oscillator key sync
    99, 99, 99, 99, // LFO speed, delay, pitch mod depth, amp mod depth
    1,  // LFO key sync
    5,  // LFO waveform
    7,  // pitch mod sensitivity
    48, // transpose
    127, 127, 127, 127, 127, 127, 127, 127, 127, 127, // name
];

/// The largest value byte `i` of a voice may hold.
const fn max_of(i: usize) -> u8 {
    if i < 6 * OP_BYTES {
        OP_MAX[i % OP_BYTES]
    } else {
        GLOBAL_MAX[i - 6 * OP_BYTES]
    }
}

/// One DX7 voice, its bytes in range (see the module doc).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Dx7Voice {
    bytes: [u8; VOICE_BYTES],
}

impl std::fmt::Debug for Dx7Voice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Dx7Voice({:?})", self.name())
    }
}

impl Dx7Voice {
    /// A voice from VCED bytes, each clamped into range as the DX7 reads
    /// it.
    pub const fn from_vced(bytes: &[u8; VOICE_BYTES]) -> Self {
        let mut out = [0u8; VOICE_BYTES];
        let mut i = 0;
        while i < VOICE_BYTES {
            let b = bytes[i] & 0x7f;
            let max = max_of(i);
            out[i] = if b > max { max } else { b };
            i += 1;
        }
        Self { bytes: out }
    }

    /// The voice's VCED bytes.
    pub fn vced(&self) -> &[u8; VOICE_BYTES] {
        &self.bytes
    }

    /// A voice from a bank's packed 128 bytes (VMEM), unpacked and clamped
    /// as Plaits' `Patch::Unpack` does.
    #[cfg(any(desktop, test))]
    fn unpack(data: &[u8; PACKED_BYTES]) -> Self {
        let mut v = [0u8; VOICE_BYTES];
        for op in 0..6 {
            let p = &data[op * 17..op * 17 + 17];
            let o = &mut v[op * OP_BYTES..op * OP_BYTES + OP_BYTES];
            o[..11].copy_from_slice(&p[..11]);
            o[11] = p[11] & 0x3;
            o[12] = (p[11] >> 2) & 0x3;
            o[13] = p[12] & 0x7;
            o[14] = p[13] & 0x3;
            o[15] = (p[13] >> 2) & 0x7;
            o[16] = p[14];
            o[17] = p[15] & 0x1;
            o[18] = (p[15] >> 1) & 0x1f;
            o[19] = p[16];
            o[20] = (p[12] >> 3) & 0xf;
        }
        let g = &mut v[6 * OP_BYTES..];
        g[..10].copy_from_slice(&data[102..112]);
        g[9] = data[111] & 0x7;
        g[10] = (data[111] >> 3) & 0x1;
        g[11..15].copy_from_slice(&data[112..116]);
        g[15] = data[116] & 0x1;
        g[16] = (data[116] >> 1) & 0x7;
        g[17] = data[116] >> 4;
        g[18] = data[117];
        g[19..29].copy_from_slice(&data[118..128]);
        Self::from_vced(&v)
    }

    /// The voice in a bank's packed 128-byte format (VMEM): the inverse of
    /// `unpack`, for writing test banks.
    #[cfg(test)]
    pub(crate) fn pack(&self) -> [u8; PACKED_BYTES] {
        let v = &self.bytes;
        let mut p = [0u8; PACKED_BYTES];
        for op in 0..6 {
            let o = &v[op * OP_BYTES..op * OP_BYTES + OP_BYTES];
            let d = &mut p[op * 17..op * 17 + 17];
            d[..11].copy_from_slice(&o[..11]);
            d[11] = o[11] | (o[12] << 2);
            d[12] = o[13] | (o[20] << 3);
            d[13] = o[14] | (o[15] << 2);
            d[14] = o[16];
            d[15] = o[17] | (o[18] << 1);
            d[16] = o[19];
        }
        let g = &v[6 * OP_BYTES..];
        p[102..111].copy_from_slice(&g[..9]);
        p[111] = g[9] | (g[10] << 3);
        p[112..116].copy_from_slice(&g[11..15]);
        p[116] = g[15] | (g[16] << 1) | (g[17] << 4);
        p[117] = g[18];
        p[118..128].copy_from_slice(&g[19..29]);
        p
    }

    /// The voice's name as the DX7 shows it, trailing spaces trimmed.
    pub fn name(&self) -> String {
        self.bytes[VOICE_BYTES - 10..]
            .iter()
            .map(|&b| {
                if (0x20..0x7f).contains(&b) {
                    b as char
                } else {
                    ' '
                }
            })
            .collect::<String>()
            .trim_end()
            .to_string()
    }

    /// The voice as 310 lowercase hex digits, how Lua and instrument files
    /// write it.
    #[cfg(any(desktop, test))]
    pub fn hex(&self) -> String {
        self.bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// A voice from [`hex`](Self::hex)'s digits.
    pub fn from_hex(hex: &str) -> Result<Self, String> {
        let hex = hex.trim();
        if hex.len() != VOICE_BYTES * 2 {
            return Err(format!(
                "DX7 voice data is {} hex digits, got {}",
                VOICE_BYTES * 2,
                hex.len()
            ));
        }
        let mut bytes = [0u8; VOICE_BYTES];
        for (i, b) in bytes.iter_mut().enumerate() {
            let pair = hex.get(i * 2..i * 2 + 2).unwrap_or("");
            *b = u8::from_str_radix(pair, 16)
                .map_err(|_| format!("DX7 voice data has a non-hex digit near {pair:?}"))?;
        }
        Ok(Self::from_vced(&bytes))
    }
}

/// The voices in a DX7 `.syx` file: one for a single-voice dump, 32 for a
/// bank. Anything else, or a dump whose checksum doesn't match its data, is
/// an error that says what is wrong.
#[cfg(any(desktop, test))]
pub fn read_syx(data: &[u8]) -> Result<Vec<Dx7Voice>, String> {
    if data.len() < 6 || data[0] != 0xF0 || data[1] != 0x43 || data[2] & 0xF0 != 0 {
        return Err("not a Yamaha DX7 SysEx file: it must start with F0 43".into());
    }
    let header = [data[3], data[4], data[5]];
    let (what, len, payload_len) = if header == SINGLE_HEADER {
        ("single-voice", SINGLE_SYX_BYTES, VOICE_BYTES)
    } else if header == BANK_HEADER {
        ("32-voice bank", BANK_SYX_BYTES, BANK_VOICES * PACKED_BYTES)
    } else {
        return Err(format!(
            "not a DX7 voice dump: its header is {:02X} {:02X} {:02X}, \
             expected 00 01 1B (one voice) or 09 20 00 (a 32-voice bank)",
            header[0], header[1], header[2]
        ));
    };
    if data.len() != len {
        return Err(format!(
            "a DX7 {what} dump is {len} bytes, this file has {}",
            data.len()
        ));
    }
    if data[len - 1] != 0xF7 {
        return Err(format!("the {what} dump doesn't end with F7"));
    }
    let payload = &data[6..6 + payload_len];
    let sum = payload.iter().fold(0u8, |s, &b| s.wrapping_add(b));
    let checksum = sum.wrapping_neg() & 0x7F;
    if checksum != data[len - 2] {
        return Err(format!(
            "the {what} dump is corrupt: its checksum is {:02X}, its data sums to {checksum:02X}",
            data[len - 2]
        ));
    }
    if header == SINGLE_HEADER {
        let mut bytes = [0u8; VOICE_BYTES];
        bytes.copy_from_slice(payload);
        Ok(vec![Dx7Voice::from_vced(&bytes)])
    } else {
        Ok(payload
            .as_chunks::<PACKED_BYTES>()
            .0
            .iter()
            .map(Dx7Voice::unpack)
            .collect())
    }
}

/// What `nekomata dx7` prints for a `.syx` file: voice `number` (from 1)
/// as an instrument's `dx7` field, or for a bank asked for no number, its
/// numbered voice names.
#[cfg(any(desktop, test))]
pub fn syx_to_lua(data: &[u8], number: Option<usize>) -> Result<String, String> {
    let voices = read_syx(data)?;
    let field = |v: &Dx7Voice| format!("dx7 = \"{}\", -- {}\n", v.hex(), v.name());
    match (voices.as_slice(), number) {
        ([one], None | Some(1)) => Ok(field(one)),
        ([_], Some(_)) => Err("the file holds one voice: leave out --voice".into()),
        (bank, None) => {
            let mut out: String = bank
                .iter()
                .enumerate()
                .map(|(i, v)| format!("{:2}  {}\n", i + 1, v.name()))
                .collect();
            out.push_str("Pass --voice <number> to print one as an instrument's dx7 field.\n");
            Ok(out)
        }
        (bank, Some(n)) => bank
            .get(n.wrapping_sub(1))
            .map(field)
            .ok_or_else(|| format!("--voice must be 1 to {}, got {n}", bank.len())),
    }
}

/// `voices` as a `.syx` dump: a single voice for one, a bank for 32.
#[cfg(test)]
pub(crate) fn write_syx(voices: &[Dx7Voice]) -> Vec<u8> {
    let (header, payload): ([u8; 3], Vec<u8>) = match voices {
        [one] => (SINGLE_HEADER, one.bytes.to_vec()),
        _ => {
            assert_eq!(voices.len(), BANK_VOICES, "a bank is 32 voices");
            (BANK_HEADER, voices.iter().flat_map(|v| v.pack()).collect())
        }
    };
    let sum = payload.iter().fold(0u8, |s, &b| s.wrapping_add(b));
    let mut out = vec![0xF0, 0x43, 0x00, header[0], header[1], header[2]];
    out.extend_from_slice(&payload);
    out.push(sum.wrapping_neg() & 0x7F);
    out.push(0xF7);
    out
}

/// One operator of a [`shipped`] voice, as a sound designer sets it.
struct Op {
    rates: [u8; 4],
    levels: [u8; 4],
    level: u8,
    coarse: u8,
    fine: u8,
    detune: u8,
    velocity: u8,
    rate_scaling: u8,
}

/// An operator: a ratio of `coarse` (+ `fine` %), the given envelope and
/// level, no keyboard level scaling, no LFO.
const fn op(rates: [u8; 4], levels: [u8; 4], level: u8, coarse: u8, velocity: u8) -> Op {
    Op {
        rates,
        levels,
        level,
        coarse,
        fine: 0,
        detune: 7,
        velocity,
        rate_scaling: 2,
    }
}

impl Op {
    const fn fine(mut self, fine: u8) -> Self {
        self.fine = fine;
        self
    }
    const fn detune(mut self, detune: u8) -> Self {
        self.detune = detune;
        self
    }
}

/// A voice built from its operators, op 1 first: a flat pitch envelope, a
/// gentle triangle LFO left at zero depth, transpose C3.
const fn shipped(name: &[u8; 10], algorithm: u8, feedback: u8, ops: [Op; 6]) -> Dx7Voice {
    let mut v = [0u8; VOICE_BYTES];
    let mut i = 0;
    while i < 6 {
        // VCED stores op 6 first.
        let o = &ops[5 - i];
        let b = i * OP_BYTES;
        let mut j = 0;
        while j < 4 {
            v[b + j] = o.rates[j];
            v[b + 4 + j] = o.levels[j];
            j += 1;
        }
        v[b + 8] = 39; // break point C3, depths zero, linear curves
        v[b + 13] = o.rate_scaling;
        v[b + 15] = o.velocity;
        v[b + 16] = o.level;
        v[b + 18] = o.coarse;
        v[b + 19] = o.fine;
        v[b + 20] = o.detune;
        i += 1;
    }
    let g = 6 * OP_BYTES;
    let mut j = 0;
    while j < 4 {
        v[g + j] = 99;
        v[g + 4 + j] = 50;
        j += 1;
    }
    v[g + 8] = algorithm - 1;
    v[g + 9] = feedback;
    v[g + 10] = 1; // oscillator key sync
    v[g + 11] = 35; // LFO speed
    v[g + 15] = 1; // LFO key sync
    v[g + 17] = 3; // pitch mod sensitivity
    v[g + 18] = 24; // transpose: C3
    let mut k = 0;
    while k < 10 {
        v[g + 19 + k] = name[k];
        k += 1;
    }
    Dx7Voice::from_vced(&v)
}

/// The DX7 voices nekomata ships, by the name Lua picks them with. The
/// first plays when an instrument names none.
pub const SHIPPED: &[(&str, Dx7Voice)] = &[
    (
        "e_piano",
        // Three pairs: a soft body, a bright tine that velocity opens up,
        // a detuned shimmer.
        shipped(
            b"NK E.PIANO",
            5,
            6,
            [
                op([96, 25, 25, 67], [99, 75, 0, 0], 99, 1, 2),
                op([95, 50, 35, 78], [99, 75, 0, 0], 62, 1, 7),
                op([95, 20, 20, 67], [99, 85, 0, 0], 92, 1, 2).detune(10),
                op([98, 60, 30, 80], [99, 50, 0, 0], 55, 14, 6),
                op([95, 29, 20, 50], [99, 95, 0, 0], 78, 1, 0).detune(4),
                op([95, 40, 20, 50], [99, 80, 0, 0], 58, 1, 3),
            ],
        ),
    ),
    (
        "bell",
        // Inharmonic pairs ringing down together.
        shipped(
            b"NK BELL   ",
            5,
            2,
            [
                op([99, 30, 20, 40], [99, 0, 0, 0], 99, 1, 1),
                op([99, 32, 20, 40], [99, 0, 0, 0], 75, 3, 5).fine(50),
                op([99, 35, 20, 40], [99, 0, 0, 0], 85, 2, 1),
                op([99, 40, 20, 40], [99, 0, 0, 0], 70, 7, 4).fine(6),
                op([99, 45, 20, 45], [99, 0, 0, 0], 70, 4, 0),
                op([99, 50, 20, 45], [99, 0, 0, 0], 60, 11, 2).fine(10),
            ],
        ),
    ),
    (
        "bass",
        // A sub-octave stack whose growl closes fast.
        shipped(
            b"NK BASS   ",
            1,
            5,
            [
                op([99, 40, 30, 70], [99, 80, 0, 0], 99, 0, 1),
                op([99, 55, 30, 70], [99, 40, 0, 0], 80, 0, 5),
                op([99, 45, 30, 70], [99, 70, 0, 0], 80, 0, 1).detune(9),
                op([99, 60, 30, 70], [99, 30, 0, 0], 72, 1, 4),
                op([99, 60, 30, 70], [99, 0, 0, 0], 50, 1, 3),
                op([99, 70, 30, 70], [99, 0, 0, 0], 40, 1, 2),
            ],
        ),
    ),
    (
        "brass",
        // Three swelling carriers under one feedback modulator.
        shipped(
            b"NK BRASS  ",
            22,
            7,
            [
                op([62, 40, 30, 60], [99, 95, 90, 0], 92, 1, 1),
                op([55, 40, 30, 60], [99, 90, 85, 0], 78, 1, 4),
                op([62, 40, 30, 60], [99, 95, 90, 0], 85, 1, 1).detune(6),
                op([62, 40, 30, 60], [99, 95, 90, 0], 85, 1, 1).detune(8),
                op([62, 40, 30, 60], [99, 95, 90, 0], 88, 1, 1),
                op([60, 45, 30, 60], [99, 85, 80, 0], 72, 1, 3),
            ],
        ),
    ),
];

/// Voices a game can register beyond the shipped ones: what a `u16` id
/// has room for after them.
const REGISTERED_CAP: usize = crate::plaits::registry::CAPACITY - SHIPPED.len();

/// The registered voices, each slot written once and read lock-free.
static REGISTERED: Registry<Dx7Voice> = Registry::new();

/// Which DX7 voice a note-on plays: a shipped voice or a [`register`]ed
/// one. Small and `Copy`, so it crosses the event ring where the voice
/// itself would not fit. The default is the first shipped voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Dx7VoiceId(u16);

/// The shipped voice called `name`, if any.
pub fn shipped_id(name: &str) -> Option<Dx7VoiceId> {
    SHIPPED
        .iter()
        .position(|(n, _)| *n == name)
        .map(|i| Dx7VoiceId(i as u16))
}

/// The names of the shipped voices, comma-separated, for messages.
pub fn shipped_names() -> String {
    SHIPPED
        .iter()
        .map(|(n, _)| *n)
        .collect::<Vec<_>>()
        .join(", ")
}

/// An id for `v`: a shipped voice's own, the id `v` was registered under
/// before, or a new one. Errors once [`REGISTERED_CAP`] different voices
/// are registered.
pub fn register(v: Dx7Voice) -> Result<Dx7VoiceId, String> {
    if let Some(i) = SHIPPED.iter().position(|(_, s)| *s == v) {
        return Ok(Dx7VoiceId(i as u16));
    }
    match REGISTERED.register(v, REGISTERED_CAP) {
        Some(i) => Ok(Dx7VoiceId((SHIPPED.len() + i) as u16)),
        None => Err(format!(
            "too many different DX7 voices: a game can use {REGISTERED_CAP} besides the shipped \
             ones in one run; restart it to start over"
        )),
    }
}

/// How a `dx7` option names the voice `id`: a shipped voice's name, else
/// the voice's hex digits.
#[cfg(any(desktop, test))]
pub fn option_text(id: Dx7VoiceId) -> String {
    match SHIPPED.get(id.0 as usize) {
        Some((name, _)) => (*name).to_string(),
        None => voice(id).hex(),
    }
}

/// The voice `id` names. Lock-free and allocation-free, for the audio
/// thread; an id no voice was registered under reads as the default voice.
pub fn voice(id: Dx7VoiceId) -> &'static Dx7Voice {
    let i = id.0 as usize;
    if let Some((_, v)) = SHIPPED.get(i) {
        return v;
    }
    REGISTERED.get(i - SHIPPED.len()).unwrap_or(&SHIPPED[0].1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e_piano() -> Dx7Voice {
        SHIPPED[0].1
    }

    #[test]
    fn a_single_voice_syx_file_reads_as_that_voice() {
        let syx = write_syx(&[e_piano()]);
        assert_eq!(syx.len(), 163);
        assert_eq!(read_syx(&syx).unwrap(), vec![e_piano()]);
    }

    #[test]
    fn a_bank_syx_file_reads_as_its_32_voices() {
        let bank: Vec<Dx7Voice> = (0..32).map(|i| SHIPPED[i % SHIPPED.len()].1).collect();
        let syx = write_syx(&bank);
        assert_eq!(syx.len(), 4104);
        assert_eq!(read_syx(&syx).unwrap(), bank);
    }

    #[test]
    fn malformed_syx_files_are_rejected_with_the_reason() {
        let good = write_syx(&[e_piano()]);
        let cases: Vec<(Vec<u8>, &str)> = vec![
            (b"hello".to_vec(), "must start with F0 43"),
            (vec![0xF0, 0x41, 0, 0, 1, 0x1B], "must start with F0 43"),
            (
                {
                    let mut s = good.clone();
                    s[3] = 0x05;
                    s
                },
                "not a DX7 voice dump",
            ),
            (
                good[..100].to_vec(),
                "single-voice dump is 163 bytes, this file has 100",
            ),
            (
                {
                    let mut s = good.clone();
                    s[162] = 0;
                    s
                },
                "doesn't end with F7",
            ),
            (
                {
                    let mut s = good.clone();
                    s[10] ^= 1;
                    s
                },
                "corrupt",
            ),
        ];
        for (data, reason) in cases {
            let err = read_syx(&data).unwrap_err();
            assert!(err.contains(reason), "{err:?} should say {reason:?}");
        }
    }

    #[test]
    fn out_of_range_values_are_clamped_as_the_dx7_reads_them() {
        let mut bytes = [0x7Fu8; VOICE_BYTES];
        bytes[0] = 0xFF;
        let v = Dx7Voice::from_vced(&bytes);
        assert_eq!(v.vced()[0], 99); // a rate
        assert_eq!(v.vced()[11], 3); // a curve
        assert_eq!(v.vced()[20], 14); // detune
        assert_eq!(v.vced()[6 * OP_BYTES + 8], 31); // algorithm
        assert_eq!(v.vced()[6 * OP_BYTES + 18], 48); // transpose
    }

    #[test]
    fn a_voice_round_trips_through_hex() {
        for (_, v) in SHIPPED {
            let hex = v.hex();
            assert_eq!(hex.len(), 310);
            assert_eq!(Dx7Voice::from_hex(&hex).unwrap(), *v);
        }
        assert!(
            Dx7Voice::from_hex("abc")
                .unwrap_err()
                .contains("310 hex digits")
        );
        let bad = "zz".repeat(155);
        assert!(Dx7Voice::from_hex(&bad).unwrap_err().contains("non-hex"));
    }

    #[test]
    fn shipped_voices_have_names_and_are_nekomatas_own() {
        let names: Vec<_> = SHIPPED.iter().map(|(_, v)| v.name()).collect();
        assert_eq!(names, ["NK E.PIANO", "NK BELL", "NK BASS", "NK BRASS"]);
        assert_eq!(shipped_id("bell"), Some(Dx7VoiceId(1)));
        assert_eq!(shipped_id("nope"), None);
    }

    #[test]
    fn a_single_voice_file_converts_to_its_dx7_field() {
        let text = syx_to_lua(&write_syx(&[e_piano()]), None).unwrap();
        assert_eq!(
            text,
            format!("dx7 = \"{}\", -- NK E.PIANO\n", e_piano().hex())
        );
        assert_eq!(syx_to_lua(&write_syx(&[e_piano()]), Some(1)).unwrap(), text);
        assert!(
            syx_to_lua(&write_syx(&[e_piano()]), Some(2))
                .unwrap_err()
                .contains("one voice")
        );
    }

    #[test]
    fn a_bank_lists_its_voices_or_converts_the_one_asked_for() {
        let bank: Vec<Dx7Voice> = (0..32).map(|i| SHIPPED[i % SHIPPED.len()].1).collect();
        let syx = write_syx(&bank);
        let list = syx_to_lua(&syx, None).unwrap();
        assert!(list.starts_with(" 1  NK E.PIANO\n 2  NK BELL\n"), "{list}");
        assert!(list.contains("32  NK BRASS\n"), "{list}");
        assert!(list.contains("--voice"), "{list}");
        let bell = syx_to_lua(&syx, Some(2)).unwrap();
        assert_eq!(
            bell,
            format!("dx7 = \"{}\", -- NK BELL\n", SHIPPED[1].1.hex())
        );
        assert!(syx_to_lua(&syx, Some(33)).unwrap_err().contains("1 to 32"));
    }

    #[test]
    fn a_registered_voice_reads_back_by_its_id_and_registers_once() {
        let mut bytes = *e_piano().vced();
        bytes[VOICE_BYTES - 1] = b'X'; // a different name: a different voice
        let v = Dx7Voice::from_vced(&bytes);
        let id = register(v).unwrap();
        assert_eq!(*voice(id), v);
        assert_eq!(register(v).unwrap(), id);
        // A shipped voice keeps its own id.
        assert_eq!(register(e_piano()).unwrap(), Dx7VoiceId::default());
        assert_eq!(*voice(Dx7VoiceId::default()), e_piano());
    }

    #[test]
    fn a_long_session_registers_thousands_of_different_voices() {
        // Browsing banks and live-reloading for an afternoon.
        let voices: Vec<Dx7Voice> = (0..3000u32)
            .map(|i| {
                let mut bytes = *e_piano().vced();
                bytes[VOICE_BYTES - 3] = b'Y';
                bytes[VOICE_BYTES - 2] = 32 + (i / 90) as u8;
                bytes[VOICE_BYTES - 1] = 32 + (i % 90) as u8;
                Dx7Voice::from_vced(&bytes)
            })
            .collect();
        let ids: Vec<Dx7VoiceId> = voices.iter().map(|v| register(*v).unwrap()).collect();
        for (v, id) in voices.iter().zip(&ids) {
            assert_eq!(voice(*id), v);
        }
    }
}
