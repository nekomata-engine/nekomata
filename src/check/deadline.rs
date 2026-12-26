//! How long each phase of a **check** may run before the game fails as a
//! hang, and the two things that stop it then.
//!
//! Lua code is stopped where it is by an error ([`crate::lua_limit`]), and
//! the check goes on to its end. A game can also be stuck inside one call of
//! a C function, such as `os.execute` or a slow `string.find`, where no
//! error can reach it. The [`watch_over`] thread ends the whole process
//! then, so that no check outlives its limit and keeps the others waiting.

use std::ffi::{c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use mlua::prelude::*;

use super::{Failure, conclude};
use crate::game::PhaseWatch;
use crate::script_error::ScriptError;

/// How long after the deadline the process ends. A game that Lua's limit
/// stops has reached the end of its check long before.
const GRACE: Duration = Duration::from_secs(3);

/// How often [`watch_over`] looks at the deadline.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// How long each phase of a check may run: the initial load, `_config`,
/// `_init`, then each `_update` and each `_draw`. The engine's own work
/// before and between them doesn't count.
pub(super) struct Deadline {
    within: Duration,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// What runs. `None` while only the engine does.
    running: Option<Running>,
    /// The phase that Lua's limit stopped. The check ends with it.
    ran_out: Option<Running>,
    /// The check has its result.
    over: bool,
}

#[derive(Clone, Copy)]
struct Running {
    /// As an error's text names it.
    phase: &'static str,
    /// 0 before the first one.
    frame: u32,
    until: Instant,
}

impl Deadline {
    pub(super) fn new(within: Duration) -> Arc<Self> {
        Arc::new(Self {
            within,
            state: Mutex::default(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// `phase` of `frame` starts, with all of its time. Once one ran out,
    /// the code after it gets none.
    pub(super) fn start(&self, phase: &'static str, frame: u32) {
        let mut state = self.state();
        if state.ran_out.is_none() {
            state.running = Some(Running {
                phase,
                frame,
                until: Instant::now() + self.within,
            });
        }
    }

    /// The check has its result: from here on, nothing else gives it one.
    /// Doesn't return when [`watch_over`] is ending the process.
    pub(super) fn over(&self) {
        self.state().over = true;
    }

    /// Whether Lua code that still runs has to stop.
    fn passed(&self) -> bool {
        let mut state = self.state();
        if let Some(running) = state.running
            && Instant::now() >= running.until
        {
            state.ran_out.get_or_insert(running);
        }
        state.ran_out.is_some()
    }

    /// The failure of the phase that Lua's limit stopped, if it did.
    pub(super) fn hang(&self) -> Option<Failure> {
        let ran_out = self.state().ran_out?;
        Some(self.failure(ran_out))
    }

    fn failure(&self, running: Running) -> Failure {
        let error = format!("{}: {}", running.phase, self.message());
        Failure::Script {
            // The line it was stopped at isn't what is wrong with the game.
            parts: ScriptError::parse(&error, &[], |_| None),
            error,
            frame: running.frame,
        }
    }

    fn message(&self) -> String {
        format!("check timed out after {} s", self.within.as_secs_f64())
    }
}

impl PhaseWatch for Arc<Deadline> {
    /// Makes Lua code that still runs past the deadline raise `check timed
    /// out after <within> s`.
    fn prepare(&self, lua: &Lua) -> LuaResult<()> {
        let deadline = self.clone();
        crate::lua_limit::limit(lua, &self.message(), move || deadline.passed())
    }

    fn enter(&self, phase: &'static str) {
        self.start(phase, 0);
    }

    fn leave(&self) {
        self.state().running = None;
    }
}

/// Ends the process, as a check that failed, when a phase still runs a
/// little past `deadline`, with the hang in `report`. It looks until the
/// check is over.
pub(super) fn watch_over(deadline: Arc<Deadline>, report: Option<PathBuf>) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(LOOK_EVERY);
            // Held to the end, so the check can't give a result any more.
            let state = deadline.state();
            if state.over {
                return;
            }
            if let Some(running) = state.running
                && Instant::now() >= running.until + GRACE
            {
                end_process(deadline.failure(running), report.as_deref());
            }
        }
    });
}

/// Ends the process while the game's thread is still inside its call.
fn end_process(hang: Failure, report: Option<&Path>) -> ! {
    unsafe extern "C" {
        fn fflush(stream: *mut c_void) -> c_int;
        fn _exit(status: c_int) -> !;
    }
    let mut lines = Vec::new();
    if let Failure::Script { error, .. } = &hang {
        lines.push(error.clone());
    }
    if let Err(e) = conclude(Err(hang), report) {
        lines.push(e.to_string());
    }
    // The game's thread can hold a standard stream, such as in a read from
    // the terminal, and then these wait for it.
    let (sender, printed) = channel();
    std::thread::spawn(move || {
        for line in lines {
            crate::msg::err!("{line}");
        }
        // What the game wrote. SAFETY: null stands for every open stream.
        unsafe { fflush(std::ptr::null_mut()) };
        let _ = sender.send(());
    });
    let _ = printed.recv_timeout(Duration::from_secs(1));
    // `exit` would tear down what that thread still uses.
    // SAFETY: it only ends the process.
    unsafe { _exit(1) }
}
