//! Android (ADR 0009). Android loads the engine as `libnekomata.so` from
//! a NativeActivity; `entry` holds its C `main` and the Android-only
//! FFI (asset manager, data path, logcat), with the crash report and
//! immersive mode beside it.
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
#[cfg(android)]
mod immersive;

#[cfg(android)]
pub use entry::{LogPriority, data_path, log};
