//! The audio thread's performance hint (ADR 0021, amendment of
//! 2026-12-21): the system is told how long each burst of the synth mix
//! may take and how long it took, so the scheduler gives the audio thread
//! a core and clock that keep up with real time.
//!
//! `APerformanceHint` exists from API 33 and the APK's minimum is API 28,
//! so its calls are looked up at runtime ([`prepare`], on the game thread
//! before the mixer is attached, keeping the loader's lock off the audio
//! thread). Where they are missing, the game plays as before.
//!
//! The audio thread opens the session on its first burst ([`time_burst`]),
//! for its own thread id, with the burst's duration as the target. From
//! then on each burst reports its work time: two clock reads and one
//! report call, no allocation, no lock. When the burst size changes the
//! target follows; when the audio thread changes (the device's stream was
//! closed and a new one started), the old session closes and a new one
//! opens for the new thread. The mixer is never detached and the device
//! only closes at process exit, which ends the session with it.
//!
//! One logcat line says what happened: no hint (and why), the session
//! opened, or the system refused one. Nothing is retried.
//!
//! Each render also runs inside an `ATrace` section when tracing is on,
//! so a Perfetto trace times the mix exactly.
//!
//! [`Hint`] is the bookkeeping over a stand-in for the NDK calls
//! ([`Hints`]), and [`Api::load`] the lookup, so both are tested on the
//! host.

use std::ffi::{CStr, c_int, c_void};
use std::ptr::NonNull;

/// A burst's duration in nanoseconds, the session's target: `frames` at
/// `sample_rate`. At least 1, as the system takes only positive targets.
pub fn target_nanos(frames: u32, sample_rate: u32) -> i64 {
    let nanos = i64::from(frames) * 1_000_000_000 / i64::from(sample_rate.max(1));
    nanos.max(1)
}

/// The calls a performance hint session takes: `APerformanceHint`'s on
/// Android, a recording stand-in in tests.
pub trait Hints {
    /// An open session.
    type Session: Copy;
    /// Opens a session for thread `tid`, or `None` if the system refuses.
    fn open(&self, tid: i32, target_nanos: i64) -> Option<Self::Session>;
    /// Changes the session's target.
    fn retarget(&self, session: Self::Session, target_nanos: i64);
    /// Reports one burst's work time.
    fn report(&self, session: Self::Session, work_nanos: i64);
    /// Closes the session.
    fn close(&self, session: Self::Session);
}

/// What one burst did with the session, for the log line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// No session, and none is tried: the calls are missing, or the
    /// system refused one before.
    Skipped,
    /// The first burst opened the session and reported.
    Opened,
    /// The system refused the session; no other is tried.
    Refused,
    /// The audio thread changed: the old session closed, a new one opened
    /// for the new thread and reported.
    Reopened,
    /// The open session took the burst's report.
    Reported,
}

/// The audio thread's session, from its first burst on.
pub struct Hint<S> {
    state: State<S>,
}

enum State<S> {
    /// No burst yet.
    Untried,
    /// No session, for good.
    Off,
    /// A session for thread `tid`, targeting bursts of `frames`.
    On { session: S, tid: i32, frames: u32 },
}

impl<S: Copy> Hint<S> {
    pub const fn new() -> Self {
        Self {
            state: State::Untried,
        }
    }

    /// Accounts for one burst of `frames` at `sample_rate` that took
    /// `work_nanos` on thread `tid`. `hints` is `None` when the calls are
    /// missing. Opens the session on the first burst (or for a new
    /// thread), follows a change of burst size, and reports.
    pub fn burst<H: Hints<Session = S>>(
        &mut self,
        hints: Option<&H>,
        tid: i32,
        frames: u32,
        sample_rate: u32,
        work_nanos: i64,
    ) -> Outcome {
        let work_nanos = work_nanos.max(1);
        let target = target_nanos(frames, sample_rate);
        match self.state {
            State::Off => Outcome::Skipped,
            State::Untried => {
                let Some(h) = hints else {
                    self.state = State::Off;
                    return Outcome::Skipped;
                };
                self.open(h, tid, frames, target, work_nanos, Outcome::Opened)
            }
            State::On {
                session,
                tid: session_tid,
                ..
            } if session_tid != tid => {
                // `hints` opened `session`, so it is there.
                let Some(h) = hints else {
                    self.state = State::Off;
                    return Outcome::Skipped;
                };
                h.close(session);
                self.open(h, tid, frames, target, work_nanos, Outcome::Reopened)
            }
            State::On {
                session,
                frames: ref mut session_frames,
                ..
            } => {
                let Some(h) = hints else {
                    return Outcome::Skipped;
                };
                if *session_frames != frames {
                    h.retarget(session, target);
                    *session_frames = frames;
                }
                h.report(session, work_nanos);
                Outcome::Reported
            }
        }
    }

    fn open<H: Hints<Session = S>>(
        &mut self,
        h: &H,
        tid: i32,
        frames: u32,
        target: i64,
        work_nanos: i64,
        opened: Outcome,
    ) -> Outcome {
        match h.open(tid, target) {
            Some(session) => {
                self.state = State::On {
                    session,
                    tid,
                    frames,
                };
                h.report(session, work_nanos);
                opened
            }
            None => {
                self.state = State::Off;
                Outcome::Refused
            }
        }
    }
}

type GetManager = unsafe extern "C" fn() -> *mut c_void;
type CreateSession = unsafe extern "C" fn(*mut c_void, *const i32, usize, i64) -> *mut c_void;
type SetDuration = unsafe extern "C" fn(*mut c_void, i64) -> c_int;
type CloseSession = unsafe extern "C" fn(*mut c_void);

/// `APerformanceHint`'s calls and the process's hint manager.
pub struct Api {
    manager: NonNull<c_void>,
    create_session: CreateSession,
    update_target: SetDuration,
    report_actual: SetDuration,
    close_session: CloseSession,
}

// SAFETY: the manager is a process-wide singleton the NDK hands to any
// thread; each session is only used by one thread at a time (the audio
// thread, or the next one after it is gone).
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

impl Api {
    /// Looks the calls up through `lookup` (a `dlsym`) and gets the
    /// manager. `Err` names what is missing.
    ///
    /// # Safety
    /// Each non-null pointer `lookup` returns for a name must be the
    /// NDK function of that name.
    pub unsafe fn load(lookup: impl Fn(&CStr) -> *mut c_void) -> Result<Self, &'static str> {
        let find = |name: &'static CStr| {
            let p = lookup(name);
            if p.is_null() {
                Err(name.to_str().unwrap_or("a call"))
            } else {
                Ok(p)
            }
        };
        let get_manager = find(c"APerformanceHint_getManager")?;
        let create_session = find(c"APerformanceHint_createSession")?;
        let update_target = find(c"APerformanceHint_updateTargetWorkDuration")?;
        let report_actual = find(c"APerformanceHint_reportActualWorkDuration")?;
        let close_session = find(c"APerformanceHint_closeSession")?;
        // SAFETY: per this function's contract, each pointer is the NDK
        // function of its name, whose signature these types spell.
        unsafe {
            let get_manager: GetManager = std::mem::transmute(get_manager);
            let manager = NonNull::new(get_manager()).ok_or("the hint manager")?;
            Ok(Self {
                manager,
                create_session: std::mem::transmute::<*mut c_void, CreateSession>(create_session),
                update_target: std::mem::transmute::<*mut c_void, SetDuration>(update_target),
                report_actual: std::mem::transmute::<*mut c_void, SetDuration>(report_actual),
                close_session: std::mem::transmute::<*mut c_void, CloseSession>(close_session),
            })
        }
    }
}

impl Hints for Api {
    type Session = NonNull<c_void>;

    fn open(&self, tid: i32, target_nanos: i64) -> Option<Self::Session> {
        let tids = [tid];
        // SAFETY: the manager is live for the process; `tids` holds one id.
        NonNull::new(unsafe {
            (self.create_session)(self.manager.as_ptr(), tids.as_ptr(), 1, target_nanos)
        })
    }

    fn retarget(&self, session: Self::Session, target_nanos: i64) {
        // SAFETY: `session` came from `open` and isn't closed.
        unsafe { (self.update_target)(session.as_ptr(), target_nanos) };
    }

    fn report(&self, session: Self::Session, work_nanos: i64) {
        // SAFETY: `session` came from `open` and isn't closed.
        unsafe { (self.report_actual)(session.as_ptr(), work_nanos) };
    }

    fn close(&self, session: Self::Session) {
        // SAFETY: `session` came from `open`; `Hint` never uses it again.
        unsafe { (self.close_session)(session.as_ptr()) };
    }
}

#[cfg(android)]
mod device {
    use super::{Api, Hint, Outcome};
    use crate::android::{LogPriority, log_static};
    use std::cell::UnsafeCell;
    use std::ffi::{CStr, c_char, c_void};
    use std::ptr::NonNull;
    use std::sync::OnceLock;
    use std::time::Instant;

    unsafe extern "C" {
        // libandroid, API 23.
        fn ATrace_isEnabled() -> bool;
        fn ATrace_beginSection(section_name: *const c_char);
        fn ATrace_endSection();
    }

    /// The calls, once [`prepare`] looked them up; `None` inside if any is
    /// missing.
    static API: OnceLock<Option<Api>> = OnceLock::new();

    /// The audio thread's session.
    struct AudioThreadOnly(UnsafeCell<Hint<NonNull<c_void>>>);
    // SAFETY: only the audio thread touches it (see `time_burst`).
    unsafe impl Sync for AudioThreadOnly {}
    static HINT: AudioThreadOnly = AudioThreadOnly(UnsafeCell::new(Hint::new()));

    /// Looks `APerformanceHint` up in `libandroid.so`, once, and logs if
    /// it is missing. Call before the mixer is attached.
    pub fn prepare() {
        API.get_or_init(|| {
            // SAFETY: `dlopen` of a system library by name; `dlsym` with
            // the handle it returned (never closed) and a C string.
            let loaded = unsafe {
                let lib = libc::dlopen(c"libandroid.so".as_ptr(), libc::RTLD_NOW);
                if lib.is_null() {
                    Err("libandroid.so")
                } else {
                    Api::load(|name: &CStr| libc::dlsym(lib, name.as_ptr()))
                }
            };
            match loaded {
                Ok(api) => Some(api),
                Err(missing) => {
                    crate::msg::info!(
                        "audio: no performance hint ({missing} is missing, API 33+); the audio thread runs without one"
                    );
                    None
                }
            }
        });
    }

    /// Runs `render`, one burst of `frames`, timing it for the session
    /// (opened on the first burst) and inside an `ATrace` section when
    /// tracing is on.
    ///
    /// # Safety
    /// Audio thread only: raylib's single mixer callback.
    pub unsafe fn time_burst(frames: u32, render: impl FnOnce()) {
        // SAFETY: plain NDK calls with a NUL-terminated name.
        let tracing = unsafe { ATrace_isEnabled() };
        if tracing {
            unsafe { ATrace_beginSection(c"nekomata mix".as_ptr()) };
        }
        let start = Instant::now();
        render();
        let work = i64::try_from(start.elapsed().as_nanos()).unwrap_or(i64::MAX);
        if tracing {
            unsafe { ATrace_endSection() };
        }
        // SAFETY: bionic's `gettid` reads the thread's cached id.
        let tid = unsafe { libc::gettid() };
        let api = API.get().and_then(Option::as_ref);
        // SAFETY: the audio thread is the only one that touches `HINT`.
        let hint = unsafe { &mut *HINT.0.get() };
        let sample_rate = crate::synth::SAMPLE_RATE;
        match hint.burst(api, tid, frames, sample_rate, work) {
            Outcome::Skipped | Outcome::Reported => {}
            Outcome::Opened => log_static(
                LogPriority::Info,
                c"audio: performance hint session open for the audio thread",
            ),
            Outcome::Reopened => log_static(
                LogPriority::Info,
                c"audio: the audio thread changed; performance hint session reopened for it",
            ),
            Outcome::Refused => log_static(
                LogPriority::Warn,
                c"audio: the system refused a performance hint session; the audio thread runs without one",
            ),
        }
    }
}

#[cfg(android)]
pub use device::{prepare, time_burst};

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Debug, PartialEq)]
    enum Call {
        Open(i32, i64),
        Retarget(u32, i64),
        Report(u32, i64),
        Close(u32),
    }

    /// Records each call; sessions are numbered from 1. Refuses every
    /// session when `refuse` is set.
    #[derive(Default)]
    struct Fake {
        calls: RefCell<Vec<Call>>,
        refuse: bool,
    }

    impl Hints for Fake {
        type Session = u32;
        fn open(&self, tid: i32, target_nanos: i64) -> Option<u32> {
            let mut calls = self.calls.borrow_mut();
            calls.push(Call::Open(tid, target_nanos));
            let n = calls.iter().filter(|c| matches!(c, Call::Open(..))).count();
            (!self.refuse).then_some(n as u32)
        }
        fn retarget(&self, s: u32, t: i64) {
            self.calls.borrow_mut().push(Call::Retarget(s, t));
        }
        fn report(&self, s: u32, w: i64) {
            self.calls.borrow_mut().push(Call::Report(s, w));
        }
        fn close(&self, s: u32) {
            self.calls.borrow_mut().push(Call::Close(s));
        }
    }

    const RATE: u32 = 48_000;

    #[test]
    fn the_target_is_the_bursts_duration() {
        assert_eq!(target_nanos(480, RATE), 10_000_000);
        assert_eq!(target_nanos(192, RATE), 4_000_000);
        assert_eq!(target_nanos(1, RATE), 20_833);
    }

    #[test]
    fn the_target_is_never_zero() {
        assert_eq!(target_nanos(0, RATE), 1);
        assert_eq!(target_nanos(480, 0), 480_000_000_000);
    }

    #[test]
    fn the_first_burst_opens_a_session_for_its_thread_and_reports() {
        let fake = Fake::default();
        let mut hint = Hint::new();
        assert_eq!(hint.burst(Some(&fake), 7, 192, RATE, 900), Outcome::Opened);
        assert_eq!(
            hint.burst(Some(&fake), 7, 192, RATE, 1_100),
            Outcome::Reported
        );
        assert_eq!(
            *fake.calls.borrow(),
            [
                Call::Open(7, 4_000_000),
                Call::Report(1, 900),
                Call::Report(1, 1_100)
            ]
        );
    }

    #[test]
    fn missing_calls_mean_no_session_and_no_retry() {
        let fake = Fake::default();
        let mut hint = Hint::new();
        assert_eq!(
            hint.burst(None::<&Fake>, 7, 192, RATE, 900),
            Outcome::Skipped
        );
        assert_eq!(hint.burst(Some(&fake), 7, 192, RATE, 900), Outcome::Skipped);
        assert!(fake.calls.borrow().is_empty());
    }

    #[test]
    fn a_refused_session_is_not_asked_for_again() {
        let fake = Fake {
            refuse: true,
            ..Fake::default()
        };
        let mut hint = Hint::new();
        assert_eq!(hint.burst(Some(&fake), 7, 192, RATE, 900), Outcome::Refused);
        assert_eq!(hint.burst(Some(&fake), 7, 192, RATE, 900), Outcome::Skipped);
        assert_eq!(*fake.calls.borrow(), [Call::Open(7, 4_000_000)]);
    }

    #[test]
    fn the_target_follows_the_burst_size() {
        let fake = Fake::default();
        let mut hint = Hint::new();
        hint.burst(Some(&fake), 7, 192, RATE, 900);
        hint.burst(Some(&fake), 7, 480, RATE, 2_000);
        hint.burst(Some(&fake), 7, 480, RATE, 2_100);
        assert_eq!(
            fake.calls.borrow()[2..],
            [
                Call::Retarget(1, 10_000_000),
                Call::Report(1, 2_000),
                Call::Report(1, 2_100)
            ]
        );
    }

    #[test]
    fn a_new_audio_thread_closes_the_old_session_and_opens_its_own() {
        let fake = Fake::default();
        let mut hint = Hint::new();
        hint.burst(Some(&fake), 7, 192, RATE, 900);
        assert_eq!(
            hint.burst(Some(&fake), 9, 192, RATE, 800),
            Outcome::Reopened
        );
        assert_eq!(
            fake.calls.borrow()[2..],
            [
                Call::Close(1),
                Call::Open(9, 4_000_000),
                Call::Report(2, 800)
            ]
        );
    }

    #[test]
    fn a_burst_too_quick_to_measure_reports_one_nanosecond() {
        let fake = Fake::default();
        let mut hint = Hint::new();
        hint.burst(Some(&fake), 7, 192, RATE, 0);
        assert_eq!(fake.calls.borrow()[1], Call::Report(1, 1));
    }

    // Stand-ins for the NDK calls, for `Api::load`.
    static TARGET: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
    static REPORTED: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
    unsafe extern "C" fn fake_manager() -> *mut c_void {
        NonNull::dangling().as_ptr()
    }
    unsafe extern "C" fn no_manager() -> *mut c_void {
        std::ptr::null_mut()
    }
    unsafe extern "C" fn fake_create(
        _: *mut c_void,
        _: *const i32,
        n: usize,
        t: i64,
    ) -> *mut c_void {
        assert_eq!(n, 1);
        TARGET.store(t, std::sync::atomic::Ordering::SeqCst);
        NonNull::dangling().as_ptr()
    }
    unsafe extern "C" fn fake_set(_: *mut c_void, d: i64) -> c_int {
        REPORTED.store(d, std::sync::atomic::Ordering::SeqCst);
        0
    }
    unsafe extern "C" fn fake_close(_: *mut c_void) {}

    fn lookup(name: &CStr, manager: GetManager) -> *mut c_void {
        match name.to_bytes() {
            b"APerformanceHint_getManager" => manager as *mut c_void,
            b"APerformanceHint_createSession" => fake_create as CreateSession as *mut c_void,
            b"APerformanceHint_updateTargetWorkDuration"
            | b"APerformanceHint_reportActualWorkDuration" => {
                fake_set as SetDuration as *mut c_void
            }
            b"APerformanceHint_closeSession" => fake_close as CloseSession as *mut c_void,
            _ => std::ptr::null_mut(),
        }
    }

    #[test]
    fn loading_fails_on_the_first_missing_call() {
        // SAFETY: the lookup finds nothing, so nothing is called.
        let api = unsafe { Api::load(|_| std::ptr::null_mut()) };
        assert_eq!(api.err(), Some("APerformanceHint_getManager"));
        // SAFETY: each pointer found is the stand-in for its name.
        let api = unsafe {
            Api::load(|name| {
                if name == c"APerformanceHint_closeSession" {
                    std::ptr::null_mut()
                } else {
                    lookup(name, fake_manager)
                }
            })
        };
        assert_eq!(api.err(), Some("APerformanceHint_closeSession"));
    }

    #[test]
    fn loading_fails_without_a_manager() {
        // SAFETY: each pointer found is the stand-in for its name.
        let api = unsafe { Api::load(|name| lookup(name, no_manager)) };
        assert_eq!(api.err(), Some("the hint manager"));
    }

    #[test]
    fn a_loaded_api_drives_the_session() {
        // SAFETY: each pointer found is the stand-in for its name.
        let api = unsafe { Api::load(|name| lookup(name, fake_manager)) }.unwrap();
        let mut hint = Hint::new();
        assert_eq!(hint.burst(Some(&api), 7, 192, RATE, 900), Outcome::Opened);
        assert_eq!(TARGET.load(std::sync::atomic::Ordering::SeqCst), 4_000_000);
        assert_eq!(REPORTED.load(std::sync::atomic::Ordering::SeqCst), 900);
    }
}
