//! Keeps the audio thread off a phone's slow cores (ADR 0046).
//!
//! A phone has a few small in-order cores that save power beside its fast
//! ones, and Android leaves the audio thread on the small ones even when the
//! mix doesn't fit there: the performance hint (`perf_hint`) and its target
//! made no difference on a Galaxy S23. So the audio thread asks for every
//! core but those.
//!
//! The game thread reads which cores are slow from `/proc/cpuinfo`, once
//! ([`prepare`]); their top speeds, in `/sys`, can't be read by an app on
//! every phone. The audio thread asks on its first burst and then once a
//! second ([`Pace`]): Android moves a game in the background to the slow
//! cores, and an older kernel forgets what was asked when the game comes
//! back. Where it is refused, or the cores aren't known, the thread stays
//! where Android puts it.

use crate::synth::SAMPLE_RATE;

/// Arm's own cores, in the `CPU implementer` line.
const ARM: u32 = 0x41;
/// Qualcomm's.
const QUALCOMM: u32 = 0x51;

/// The slow cores: each one's `CPU implementer` and `CPU part`.
const SLOW_CORES: [(u32, u32); 8] = [
    (ARM, 0xd04),      // Cortex-A35
    (ARM, 0xd03),      // Cortex-A53
    (ARM, 0xd05),      // Cortex-A55
    (ARM, 0xd46),      // Cortex-A510
    (ARM, 0xd80),      // Cortex-A520
    (QUALCOMM, 0x801), // Kryo 2xx Silver
    (QUALCOMM, 0x803), // Kryo 3xx Silver
    (QUALCOMM, 0x805), // Kryo 4xx Silver
];

/// The cores that aren't slow in `cpuinfo`, the text of `/proc/cpuinfo`, a
/// bit for each. `None` when there is nothing to choose: every core is slow,
/// or none is.
fn fast_cores(cpuinfo: &str) -> Option<u64> {
    let (mut fast, mut slow) = (0u64, 0u64);
    let (mut core, mut implementer) = (None, None);
    for line in cpuinfo.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match name.trim() {
            "processor" => {
                core = value.parse::<u32>().ok().filter(|&n| n < u64::BITS);
                implementer = None;
            }
            "CPU implementer" => implementer = hex(value),
            "CPU part" => {
                if let (Some(n), Some(by), Some(part)) = (core, implementer, hex(value)) {
                    if SLOW_CORES.contains(&(by, part)) {
                        slow |= 1 << n;
                    } else {
                        fast |= 1 << n;
                    }
                }
            }
            _ => {}
        }
    }
    (fast != 0 && slow != 0).then_some(fast)
}

/// Reads a number written as `0xd46`.
fn hex(value: &str) -> Option<u32> {
    u32::from_str_radix(value.strip_prefix("0x")?, 16).ok()
}

/// Says when the audio thread asks for its cores: on the first burst, then
/// once a second.
struct Pace {
    /// The frames left until it asks again.
    frames_left: u32,
}

impl Pace {
    const fn new() -> Self {
        Self { frames_left: 0 }
    }

    /// Counts a burst of `frames`. True when it is time to ask.
    fn due(&mut self, frames: u32) -> bool {
        let due = self.frames_left == 0;
        if due {
            self.frames_left = SAMPLE_RATE;
        }
        self.frames_left = self.frames_left.saturating_sub(frames);
        due
    }
}

#[cfg(android)]
pub use device::{ask, prepare};

#[cfg(android)]
mod device {
    use super::{Pace, fast_cores};
    use crate::android::{LogPriority, log_static};
    use std::cell::UnsafeCell;
    use std::sync::OnceLock;

    /// The cores to ask for, once [`prepare`] read them.
    static CORES: OnceLock<Option<libc::cpu_set_t>> = OnceLock::new();

    /// What the audio thread keeps between bursts.
    struct AudioThread {
        pace: Pace,
        logged: bool,
    }
    struct AudioThreadOnly(UnsafeCell<AudioThread>);
    // SAFETY: only the audio thread touches it (see `ask`).
    unsafe impl Sync for AudioThreadOnly {}
    static STATE: AudioThreadOnly = AudioThreadOnly(UnsafeCell::new(AudioThread {
        pace: Pace::new(),
        logged: false,
    }));

    /// Reads which cores are fast, once. Call before the mixer is attached.
    pub fn prepare() {
        CORES.get_or_init(|| {
            let cpuinfo = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
            let Some(fast) = fast_cores(&cpuinfo) else {
                crate::msg::info!(
                    "audio: no slow cores to avoid; the audio thread runs where Android puts it"
                );
                return None;
            };
            // SAFETY: an all-zero `cpu_set_t` is the empty set.
            let mut set: libc::cpu_set_t = unsafe { std::mem::zeroed() };
            for core in (0..u64::BITS as usize).filter(|core| fast >> core & 1 == 1) {
                // SAFETY: a set holds 1024 cores on 64-bit and 32 on 32-bit
                // Android, and `CPU_SET` checks the index.
                unsafe { libc::CPU_SET(core, &mut set) };
            }
            Some(set)
        });
    }

    /// Asks for the fast cores when it is time to. One system call a second,
    /// no allocation, no lock.
    ///
    /// # Safety
    /// Audio thread only: raylib's single mixer callback.
    pub unsafe fn ask(frames: u32) {
        let Some(cores) = CORES.get().and_then(Option::as_ref) else {
            return;
        };
        // SAFETY: the audio thread is the only one that touches `STATE`.
        let state = unsafe { &mut *STATE.0.get() };
        if !state.pace.due(frames) {
            return;
        }
        // SAFETY: a valid set and its size; 0 is the calling thread.
        let done = unsafe { libc::sched_setaffinity(0, size_of_val(cores), cores) } == 0;
        if !state.logged {
            state.logged = true;
            if done {
                log_static(
                    LogPriority::Info,
                    c"audio: the audio thread keeps off the slow cores",
                );
            } else {
                log_static(
                    LogPriority::Warn,
                    c"audio: the system refused to keep the audio thread off the slow cores",
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `/proc/cpuinfo` with a core for each implementer and part.
    fn cpuinfo(cores: &[(u32, u32)]) -> String {
        let mut text = String::new();
        for (n, (implementer, part)) in cores.iter().enumerate() {
            text += &format!(
                "processor\t: {n}\nBogoMIPS\t: 38.40\nFeatures\t: fp asimd\n\
                 CPU implementer\t: {implementer:#x}\nCPU architecture: 8\n\
                 CPU variant\t: 0x1\nCPU part\t: {part:#x}\nCPU revision\t: 1\n\n"
            );
        }
        text + "Hardware\t: Qualcomm Technologies, Inc\n"
    }

    #[test]
    fn a_galaxy_s23_keeps_cores_3_to_7() {
        let cores = [
            (ARM, 0xd46),
            (ARM, 0xd46),
            (ARM, 0xd46),
            (ARM, 0xd4d),
            (ARM, 0xd4d),
            (ARM, 0xd47),
            (ARM, 0xd47),
            (ARM, 0xd4e),
        ];
        assert_eq!(fast_cores(&cpuinfo(&cores)), Some(0b1111_1000));
    }

    #[test]
    fn qualcomms_slow_cores_are_known_by_their_maker_too() {
        let cores = [(QUALCOMM, 0x805), (QUALCOMM, 0x804), (ARM, 0x805)];
        assert_eq!(fast_cores(&cpuinfo(&cores)), Some(0b110));
    }

    #[test]
    fn a_phone_with_one_kind_of_core_has_nothing_to_choose() {
        assert_eq!(fast_cores(&cpuinfo(&[(ARM, 0xd03); 8])), None);
        assert_eq!(fast_cores(&cpuinfo(&[(ARM, 0xd4e); 4])), None);
    }

    #[test]
    fn a_text_that_names_no_cores_gives_none() {
        assert_eq!(fast_cores(""), None);
        assert_eq!(fast_cores("processor : 0\nCPU part : what\n"), None);
        assert_eq!(fast_cores("CPU implementer : 0x41\nCPU part : 0xd46"), None);
        assert_eq!(fast_cores("processor : 99\nCPU part : 0xd46"), None);
    }

    #[test]
    fn the_thread_asks_at_once_and_then_every_second() {
        let mut pace = Pace::new();
        let asked: Vec<usize> = (0..600).filter(|_| pace.due(192)).collect();
        assert_eq!(asked, [0, 250, 500]);
    }
}
