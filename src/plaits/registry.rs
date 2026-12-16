//! A grow-only registry the game thread adds values to and the audio
//! thread reads by index, lock-free and allocation-free: how a note-on
//! carries a DX7 voice or a word list as a small id instead of the value.
//!
//! Each slot is written once and never changes, so an id a voice holds
//! always reads the same value. Slots live in chunks the registering
//! thread allocates as they fill, so the registry costs little until it is
//! used and still holds [`CAPACITY`] values: room for a long session of
//! browsing banks and live-reloading.

use std::sync::OnceLock;

/// Slots in one chunk.
const CHUNK: usize = 256;
/// Chunks a registry can grow to.
const CHUNKS: usize = 256;
/// Most values a registry holds: every index a `u16` id can name.
pub const CAPACITY: usize = CHUNK * CHUNKS;

/// A grow-only, write-once table of `T` (see the module doc).
pub struct Registry<T: 'static> {
    chunks: [OnceLock<Box<[OnceLock<T>]>>; CHUNKS],
}

impl<T: PartialEq> Registry<T> {
    /// An empty registry, for a `static`.
    pub const fn new() -> Self {
        Self {
            chunks: [const { OnceLock::new() }; CHUNKS],
        }
    }

    /// The value at `index`, if one was registered there. Lock-free and
    /// allocation-free, for the audio thread.
    pub fn get(&self, index: usize) -> Option<&T> {
        self.chunks
            .get(index / CHUNK)?
            .get()?
            .get(index % CHUNK)?
            .get()
    }

    /// The index `value` was registered at before, or a new one among the
    /// first `limit` (at most [`CAPACITY`]); `None` when they are all
    /// taken by other values. Game thread: may allocate a chunk.
    pub fn register(&self, mut value: T, limit: usize) -> Option<usize> {
        for index in 0..limit.min(CAPACITY) {
            let chunk = self.chunks[index / CHUNK]
                .get_or_init(|| (0..CHUNK).map(|_| OnceLock::new()).collect());
            let slot = &chunk[index % CHUNK];
            if slot.get().is_none() {
                // Another thread may fill the slot first, maybe with this
                // value; then compare with what it holds.
                match slot.set(value) {
                    Ok(()) => return Some(index),
                    Err(back) => value = back,
                }
            }
            if slot.get().is_some_and(|held| *held == value) {
                return Some(index);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_registers_once_and_reads_back_from_its_index() {
        static R: Registry<u32> = Registry::new();
        assert_eq!(R.get(0), None);
        let a = R.register(7, CAPACITY).unwrap();
        let b = R.register(9, CAPACITY).unwrap();
        assert_ne!(a, b);
        assert_eq!(R.register(7, CAPACITY), Some(a));
        assert_eq!((R.get(a), R.get(b)), (Some(&7), Some(&9)));
    }

    #[test]
    fn a_full_registry_refuses_a_new_value_but_finds_an_old_one() {
        static R: Registry<u32> = Registry::new();
        for v in 0..300 {
            assert_eq!(R.register(v, 300), Some(v as usize));
        }
        assert_eq!(R.register(300, 300), None);
        assert_eq!(R.register(299, 300), Some(299));
        assert_eq!(R.get(299), Some(&299), "across a chunk boundary");
    }
}
