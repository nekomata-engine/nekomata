//! Background pause: while the app is off screen, the game and all its
//! audio stop, and they resume when it returns.
//!
//! Off screen, raylib's loop blocks waiting for events, so the game
//! thread can't act: music starves and stops by itself, but the audio
//! thread keeps rendering whatever synth voice was sounding. So
//! [`enter`], called on the UI thread from the activity's `onPause`,
//! silences synth and patterns directly (both switches are thread-safe).
//! Resuming waits for the game thread ([`take_returned`]), which knows
//! whether the pause menu still holds the audio.

use std::sync::atomic::{AtomicBool, Ordering};

/// Whether the app is off screen.
static BACKGROUNDED: AtomicBool = AtomicBool::new(false);
/// Set when the app comes back, until the game thread takes it.
static RETURNED: AtomicBool = AtomicBool::new(false);

/// The app left the screen: silence synth voices and pause music
/// sequencing (patterns and songs) now.
pub fn enter() {
    if !BACKGROUNDED.swap(true, Ordering::SeqCst) {
        crate::audio_engine::engine().set_paused(true);
        crate::audio_engine::engine().set_sequencing_paused(true);
        crate::msg::info!("lifecycle: background pause");
    }
}

/// The app is back on screen. The game thread resumes audio on its next
/// frame.
pub fn leave() {
    if BACKGROUNDED.swap(false, Ordering::SeqCst) {
        RETURNED.store(true, Ordering::SeqCst);
        crate::msg::info!("lifecycle: back from background pause");
    }
}

/// Whether the app came back since the last call. Game thread only.
pub fn take_returned() -> bool {
    RETURNED.swap(false, Ordering::SeqCst)
}
