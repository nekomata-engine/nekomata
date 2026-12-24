//! **Degrade**: a part's lowering of its sample rate, for a lo-fi crunch
//! (ADR 0033). A [`Hold`] reads a new frame of the part's sound only every
//! so many mixer samples and repeats it in between, for a **sample** part
//! as it reads its file and for a **model** part on what the model renders.

/// How many octaves full degrade lowers the rate: each frame read is held
/// for `2^6 = 64` mixer samples, 750 Hz at 48 kHz.
const DEGRADE_OCTAVES: f32 = 6.0;

/// How many mixer samples a part at `degrade` (`0.0..=1.0`) holds each
/// frame it reads: 1 at 0, doubling each sixth of the way to 64 at 1.
fn hold_samples(degrade: f32) -> f32 {
    (DEGRADE_OCTAVES * degrade).exp2()
}

/// The frame a degraded part holds: a sample's left and right, or a
/// model's main and aux outputs.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Hold {
    held: (f32, f32),
    /// How many mixer samples it holds the frame still; `0` or less reads
    /// a new one.
    left: f32,
}

impl Hold {
    /// Holding nothing: the next degraded frame is read.
    pub(crate) const EMPTY: Self = Self {
        held: (0.0, 0.0),
        left: 0.0,
    };

    /// The frame to play for this mixer sample at `degrade` (clamped to
    /// `0.0..=1.0`): the held one, or a new one from `read` once it has
    /// been held long enough. `None`, holding nothing, when degrade is off
    /// (`0` or less, or a NaN, which would otherwise hold forever).
    #[inline]
    pub(crate) fn next(
        &mut self,
        degrade: f32,
        read: impl FnOnce() -> (f32, f32),
    ) -> Option<(f32, f32)> {
        let on = degrade > 0.0;
        if !on {
            self.left = 0.0;
            return None;
        }
        if self.left <= 0.0 {
            self.held = read();
            self.left += hold_samples(degrade.min(1.0));
        }
        self.left -= 1.0;
        Some(self.held)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a hold plays of a sound counting up from 0, at `degrade`.
    fn played(degrade: f32, n: usize) -> Vec<Option<f32>> {
        let mut hold = Hold::EMPTY;
        (0..n)
            .map(|i| hold.next(degrade, || (i as f32, 0.0)).map(|f| f.0))
            .collect()
    }

    #[test]
    fn each_sixth_of_degrade_doubles_how_long_a_frame_is_held() {
        for (degrade, held) in [(1.0 / 6.0, 2), (0.5, 8), (1.0, 64), (3.0, 64)] {
            let steps: Vec<_> = (0..128).map(|i| Some((i / held * held) as f32)).collect();
            assert_eq!(played(degrade, 128), steps, "{degrade}");
        }
    }

    #[test]
    fn degrade_off_or_not_a_number_holds_nothing() {
        for off in [0.0, -0.5, f32::NAN] {
            assert_eq!(played(off, 3), [None; 3], "{off}");
        }
    }
}
