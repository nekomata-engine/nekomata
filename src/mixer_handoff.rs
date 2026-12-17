//! The game thread's side of handing memory to the mixer, which the
//! pattern and song registries share. The mixer can't allocate or free, so
//! what a registry hands it (a player, a copy of what it plays) stays the
//! registry's: events carry raw pointers through the audio engine's ring,
//! and whatever the mixer lets go of is freed here once the engine reports
//! it has applied the event that let go of it (ADR 0017).

use crate::audio_engine::{Event, engine};
use std::collections::VecDeque;

/// One registry's events on their way to the mixer, and the memory waiting
/// for the mixer to be done with it.
pub(crate) struct MixerHandoff {
    /// Events waiting for room in the ring, oldest first. Never dropped:
    /// they carry memory the mixer must get or let go of.
    outbox: VecDeque<Event>,
    /// The sequence number of the last event this hand-off got into the
    /// ring.
    last_posted: Option<usize>,
    retired: Vec<Retired>,
}

/// A `Box` the mixer let go of, freed once it has applied the event
/// numbered `after`. `None` until the events queued before it reach the
/// ring.
struct Retired {
    after: Option<usize>,
    ptr: *mut (),
    /// Frees `ptr` as the `Box` it came from.
    free: unsafe fn(*mut ()),
}

// SAFETY: the raw pointers are the registry's own allocations, shared only
// with the mixer under the hand-off rules above.
unsafe impl Send for MixerHandoff {}

impl MixerHandoff {
    pub(crate) fn new() -> Self {
        Self {
            outbox: VecDeque::new(),
            last_posted: None,
            retired: Vec::new(),
        }
    }

    /// Queues `ev` for the mixer, sends what fits and frees what the mixer
    /// is done with.
    pub(crate) fn post(&mut self, ev: Event) {
        self.outbox.push_back(ev);
        self.pump();
    }

    /// Sends the queued events that fit in the ring now and frees what the
    /// mixer is done with. Call once a frame.
    pub(crate) fn pump(&mut self) {
        self.flush();
        self.free_retired();
    }

    /// Frees `ptr` once the mixer is done with it: after it applies every
    /// event posted so far.
    ///
    /// # Safety
    /// `ptr` came from `Box::into_raw`, nothing else frees it, and the
    /// events posted so far end the mixer's use of it.
    pub(crate) unsafe fn retire<T>(&mut self, ptr: *mut T) {
        /// # Safety
        /// `ptr` is a `*mut T` from `Box::into_raw`, freed once.
        unsafe fn free_box<T>(ptr: *mut ()) {
            drop(unsafe { Box::from_raw(ptr.cast::<T>()) });
        }
        let after = if self.outbox.is_empty() {
            self.last_posted
        } else {
            None
        };
        self.retired.push(Retired {
            after,
            ptr: ptr.cast(),
            free: free_box::<T>,
        });
    }

    fn flush(&mut self) {
        while let Some(&ev) = self.outbox.front() {
            let Some(seq) = engine().post_counted(ev) else {
                return;
            };
            self.outbox.pop_front();
            self.last_posted = Some(seq);
        }
        for r in self.retired.iter_mut().filter(|r| r.after.is_none()) {
            r.after = self.last_posted;
        }
    }

    fn free_retired(&mut self) {
        self.retired.retain(|r| {
            let done = r.after.is_some_and(|seq| engine().has_applied(seq));
            if done {
                // SAFETY: `retire`'s contract, and the mixer has applied
                // the event that let go of it.
                unsafe { (r.free)(r.ptr) };
            }
            !done
        });
    }
}
