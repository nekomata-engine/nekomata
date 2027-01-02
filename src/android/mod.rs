//! Android (ADR 0009). Android loads the engine as `libnekomata.so` from
//! a NativeActivity; `entry` holds its C `main` and the Android-only
//! FFI (asset manager, data path, logcat), with the crash report and
//! immersive mode beside it. `perf_hint` asks the system for a core
//! fast enough for the audio thread, and `fast_cores` keeps it off the slow
//! ones. `gles_version` finds a phone that can't draw the game.
//!
//! The desktop build compiles this module too, for [`apk_layout`]: the
//! APK and template paths that `nekomata export --target android` writes
//! and the runtime reads must agree, so both sides take them from there.

pub mod apk_layout;
// Its file handling is plain POSIX, so the host's `cargo test` runs its
// tests too.
#[cfg(android)]
pub mod background;
#[cfg(any(android, all(test, unix)))]
mod crash_report;
#[cfg(android)]
mod entry;
// Which cores are slow is read from text, so the host's `cargo test` runs
// its tests too.
#[cfg(any(android, test))]
pub mod fast_cores;
// The version is read from text, so the host's `cargo test` runs its tests
// too.
#[cfg(any(android, test))]
mod gles_version;
#[cfg(android)]
mod immersive;
#[cfg(android)]
mod jni;
#[cfg(android)]
mod native_activity;
// Its session bookkeeping is plain Rust over a stand-in for the NDK
// calls, so the host's `cargo test` runs its tests too.
#[cfg(any(android, test))]
pub mod perf_hint;

#[cfg(android)]
pub use entry::{LogPriority, data_path, log, log_static};
