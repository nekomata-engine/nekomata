//! The synth's output rate. Sound comes from the Plaits models in
//! [`crate::plaits`], voiced and mixed by `audio_engine`; the waveform
//! oscillator they replaced is gone (ADR 0021).

/// Output sample rate, Hz. The synth renders inside raylib's audio callback,
/// which runs at the device rate, so the device is pinned to this rate on
/// every target at build time (sola-raylib's `audio_48khz` feature);
/// miniaudio converts where the hardware runs at another (ADR 0021).
pub const SAMPLE_RATE: u32 = 48_000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raylib_opens_the_audio_device_at_the_synth_rate() {
        // raylib takes its device rate from sola-raylib's `audio_48khz`
        // feature, not from Rust: this keeps the two in step.
        assert_eq!(SAMPLE_RATE, 48_000, "change the sola-raylib feature too");
        let manifest = include_str!("../Cargo.toml");
        assert!(
            manifest
                .lines()
                .any(|l| l.starts_with("sola-raylib = ") && l.contains("\"audio_48khz\"")),
            "Cargo.toml must enable sola-raylib's `audio_48khz` feature"
        );
    }
}
