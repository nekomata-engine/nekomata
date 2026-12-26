//! The script errors of the `nekomata dev`s running on a project (#526).
//! Not built yet: it finds none.

use std::time::Duration;

use super::marks::Marks;

#[derive(Default)]
pub(super) struct RunningGames {}

impl RunningGames {
    /// How often to call [`Self::poll`] when nothing else happens. `None`
    /// is never.
    pub(super) fn poll_every(&self) -> Option<Duration> {
        None
    }

    /// Puts what the running games' records say now in `marks`. Also
    /// called after each message and while a check runs, so it has to be
    /// quick.
    pub(super) fn poll(&mut self, _marks: &mut Marks) {}
}
