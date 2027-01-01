//! The live output trace in the Instruments tab's INSTRUMENT strip: a mixed
//! processor attached after the synth mixer copies what the audio device
//! plays into a small lock-free ring, and the strip reads the latest samples
//! back.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// Samples the ring keeps (mono), about 43 ms at 48 kHz.
const LEN: usize = 2048;

/// A ring of the latest mono output samples. One writer (the audio
/// thread), any number of readers; a reader racing the writer may see a
/// few samples from the next buffer, which a trace doesn't mind.
pub(crate) struct Scope {
    samples: [AtomicU32; LEN],
    /// Samples written so far; the next write goes at `head % LEN`.
    head: AtomicUsize,
}

impl Scope {
    pub(crate) const fn new() -> Self {
        Scope {
            samples: [const { AtomicU32::new(0) }; LEN],
            head: AtomicUsize::new(0),
        }
    }

    /// Adds interleaved stereo `frames`, one mono sample per frame.
    pub(crate) fn push(&self, frames: &[f32]) {
        let mut head = self.head.load(Ordering::Relaxed);
        for [left, right] in frames.as_chunks::<2>().0 {
            let mono = (left + right) * 0.5;
            self.samples[head % LEN].store(mono.to_bits(), Ordering::Relaxed);
            head = head.wrapping_add(1);
        }
        self.head.store(head, Ordering::Release);
    }

    /// Fills `out` (at most the ring's length) with the latest samples,
    /// oldest first.
    pub(crate) fn latest(&self, out: &mut [f32]) {
        let head = self.head.load(Ordering::Acquire);
        let n = out.len().min(LEN);
        for (i, slot) in out[..n].iter_mut().enumerate() {
            let at = head.wrapping_sub(n - i) % LEN;
            *slot = f32::from_bits(self.samples[at].load(Ordering::Relaxed));
        }
    }
}

/// What the tools window's audio device last played.
static OUTPUT: Scope = Scope::new();

/// The mixed processor: copies the device's final mix into [`OUTPUT`].
///
/// # Safety
/// Invoked by raylib on the audio thread; `buffer` holds `frames * 2` f32
/// samples for the call.
unsafe extern "C" fn tap(buffer: *mut std::ffi::c_void, frames: u32) {
    let buf = unsafe { std::slice::from_raw_parts(buffer as *const f32, frames as usize * 2) };
    OUTPUT.push(buf);
}

/// Starts tracing `audio`'s output. Attach it after the synth mixer so
/// the trace sees the synth voices (raylib runs mixed processors in
/// attach order).
pub(super) fn attach(audio: &'static sola_raylib::prelude::RaylibAudio) {
    // SAFETY: `tap` is a plain function and `audio` is 'static; `tap`
    // never allocates, locks or panics.
    unsafe { audio.attach_audio_mixed_processor(tap) };
}

/// Fills `out` with the latest output samples, oldest first.
pub(super) fn latest(out: &mut [f32]) {
    OUTPUT.latest(out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_latest_samples_mixed_to_mono_oldest_first() {
        let scope = Scope::new();
        // Frames (L, R): mono 0.1, 0.2, 0.3, 0.4.
        scope.push(&[0.1, 0.1, 0.0, 0.4, 0.3, 0.3, 0.8, 0.0]);
        let mut out = [9.0; 3];
        scope.latest(&mut out);
        assert_eq!(out, [0.2, 0.3, 0.4]);
    }

    #[test]
    fn wraps_around_the_ring() {
        let scope = Scope::new();
        let frames: Vec<f32> = (0..LEN + 10).flat_map(|i| [i as f32, i as f32]).collect();
        scope.push(&frames);
        let mut out = [0.0; 2];
        scope.latest(&mut out);
        assert_eq!(out, [(LEN + 8) as f32, (LEN + 9) as f32]);
    }
}
