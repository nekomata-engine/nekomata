//! The Android entry (ADR 0009). Android loads the engine as
//! `libnekomata.so` from a NativeActivity. raylib's `native_app_glue`
//! runs `android_main` on the app thread, which calls the C `main`
//! exported here; the window comes later, when the session opens it.
//!
//! This module is the only Android entry and holds the Android-only FFI.
//! `main` reads the game's bundle from the APK's `assets/game.neko` and
//! runs it through the same path fused mode uses.

use super::apk_layout::BUNDLE_ASSET;
use super::crash_report::{CAUGHT_SIGNALS, REPORT_FILE, ReportFile, SIGNAL_LINE_MAX, signal_line};
use crate::bundle::Bundle;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

/// `AASSET_MODE_STREAMING` from `android/asset_manager.h`.
const AASSET_MODE_STREAMING: c_int = 2;

/// Logcat tag for every engine message.
const LOG_TAG: &CStr = c"nekomata";

/// Logcat priorities, as `android/log.h` numbers them.
#[derive(Clone, Copy, Debug)]
#[repr(i32)]
pub enum LogPriority {
    Debug = 3,
    Info = 4,
    Warn = 5,
    Error = 6,
}

unsafe extern "C" {
    // liblog and libandroid, which sola-raylib links on Android.
    fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    fn AAssetManager_open(mgr: *mut c_void, filename: *const c_char, mode: c_int) -> *mut c_void;
    fn AAsset_getLength64(asset: *mut c_void) -> i64;
    fn AAsset_read(asset: *mut c_void, buf: *mut c_void, count: usize) -> c_int;
    fn AAsset_close(asset: *mut c_void);
    fn ANativeActivity_finish(activity: *mut c_void);
}

/// Whether an activity in this process owns the session: set when the
/// glue takes an activity, cleared when its `main` returns. raylib keeps
/// one window and one `android_app` per process, so a second activity
/// can't run alongside the first.
static SESSION_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Writes one message to logcat under the `nekomata` tag. A message
/// with an interior NUL is cut at it rather than dropped.
pub fn log(priority: LogPriority, message: &str) {
    let text = CString::new(message).unwrap_or_else(|e| {
        let end = e.nul_position();
        CString::new(&message[..end]).expect("cut before the first NUL")
    });
    // SAFETY: both pointers are valid NUL-terminated strings for the call.
    unsafe {
        __android_log_write(priority as c_int, LOG_TAG.as_ptr(), text.as_ptr());
    }
}

/// Writes a fixed `message` to logcat without allocating, for the audio
/// thread (see `perf_hint`).
pub fn log_static(priority: LogPriority, message: &CStr) {
    // SAFETY: both pointers are valid NUL-terminated strings for the call.
    unsafe {
        __android_log_write(priority as c_int, LOG_TAG.as_ptr(), message.as_ptr());
    }
}

/// The C `main` raylib's `android_main` calls. There may be no native
/// window yet: raylib waits for one when the session opens. Returning
/// ends the app. The glue's `argc` / `argv` carry nothing and are
/// ignored.
///
/// The glue can call it more than once in one process: when the system
/// relaunches the activity (a config change it can't absorb), the old
/// `main` returns and a new one starts on a new thread. Everything here
/// is safe to run again. Two at once never happens: see
/// [`ANativeActivity_onCreate`].
///
/// `nekomata-synth-bench` (the `synth-bench` feature) is a program with a
/// `main` of its own, so there this one is not exported.
#[cfg_attr(not(feature = "synth-bench"), unsafe(no_mangle))]
#[cfg_attr(feature = "synth-bench", expect(dead_code))]
pub extern "C" fn main(_argc: c_int, _argv: *mut *mut c_char) -> c_int {
    // The first breadcrumb: if it's missing from logcat, the library
    // never loaded (see the symbol audit in DEVELOPING.md).
    crate::msg::info!("boot: nekomata {} android", env!("CARGO_PKG_VERSION"));
    install_crash_loggers();
    arm_report();
    #[cfg(feature = "android-crash-test")]
    crash_on_request();
    let result = load_bundle().and_then(|bundle| {
        crate::msg::info!(
            "bundle: {} file(s), {} bytes (from APK assets)",
            bundle.file_count(),
            bundle.total_bytes()
        );
        crate::run_bundled(bundle, false)
    });
    let code = match result {
        Ok(()) => 0,
        // No window is coming, so there's nothing to show an error on.
        Err(e @ crate::Error::ActivityDestroyed) => {
            crate::msg::info!("boot: {e}");
            0
        }
        Err(e) => {
            let text = e.to_string();
            crate::msg::err!("{text}");
            record(format!("{text}\n").as_bytes());
            show_boot_error(&text);
            1
        }
    };
    disarm_report();
    SESSION_ACTIVE.store(false, Ordering::SeqCst);
    code
}

/// This boot's report file, shared with the panic hook and the signal
/// handler. Null while no boot is armed (or the data folder is missing).
static REPORT: AtomicPtr<ReportFile> = AtomicPtr::new(std::ptr::null_mut());

/// Removes the last launch's `error.txt` and opens this boot's report.
fn arm_report() {
    let Some(dir) = data_path() else {
        crate::msg::warn!("boot: no app data folder, crashes won't be saved to error.txt");
        return;
    };
    crate::msg::info!("boot: data path = {}", dir.display());
    match ReportFile::arm(&dir) {
        Ok(report) => swap_report(Some(report)),
        Err(e) => crate::msg::warn!("boot: can't open {}: {e}", dir.join(REPORT_FILE).display()),
    }
}

/// Closes this boot's report; a clean run leaves no `error.txt`.
fn disarm_report() {
    swap_report(None);
}

fn swap_report(next: Option<ReportFile>) {
    let next = next.map_or(std::ptr::null_mut(), |r| Box::into_raw(Box::new(r)));
    let old = REPORT.swap(next, Ordering::AcqRel);
    if !old.is_null() {
        // SAFETY: every non-null value came from `Box::into_raw` above
        // and the swap took it out of the slot. A signal handler that
        // loaded it just before is a race we accept: the process is
        // between boots and about to exit or start over.
        unsafe { Box::from_raw(old) }.disarm();
    }
}

/// Appends to this boot's `error.txt`, if a boot is armed.
/// Async-signal-safe.
fn record(text: &[u8]) {
    let report = REPORT.load(Ordering::Acquire);
    if !report.is_null() {
        // SAFETY: the slot only holds live boxes (see `swap_report`).
        unsafe { &*report }.record(text);
    }
}

/// The handler each caught signal had before ours (bionic installs
/// debuggerd's at startup), in [`CAUGHT_SIGNALS`] order. Set once, before
/// ours goes in, and only read after.
static PREVIOUS_ACTIONS: [OnceLock<libc::sigaction>; CAUGHT_SIGNALS.len()] =
    [const { OnceLock::new() }; CAUGHT_SIGNALS.len()];

/// A three-argument (`SA_SIGINFO`) signal handler.
type SigInfoHandler = extern "C" fn(c_int, *mut libc::siginfo_t, *mut c_void);

/// Installs the panic hook and the fatal-signal logger, once per process.
fn install_crash_loggers() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let text = format!("panic: {info}");
            log(LogPriority::Error, &text);
            record(format!("{text}\n").as_bytes());
            prev(info);
        }));
        for (i, &(sig, _)) in CAUGHT_SIGNALS.iter().enumerate() {
            // SAFETY: plain sigaction calls on zeroed-then-filled structs.
            // The previous action is saved before ours goes in, so the
            // handler never finds its slot empty.
            unsafe {
                let mut previous: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(sig, std::ptr::null(), &mut previous) != 0 {
                    crate::msg::warn!("boot: can't read the handler for signal {sig}");
                    continue;
                }
                let _ = PREVIOUS_ACTIONS[i].set(previous);
                let mut ours: libc::sigaction = std::mem::zeroed();
                ours.sa_sigaction = on_fatal_signal as SigInfoHandler as libc::sighandler_t;
                ours.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
                libc::sigemptyset(&mut ours.sa_mask);
                if libc::sigaction(sig, &ours, std::ptr::null_mut()) != 0 {
                    crate::msg::warn!("boot: can't catch signal {sig}");
                }
            }
        }
    });
}

/// The program counter at the crash, read from the kernel's `ucontext`,
/// or `None` without one or on an ABI we don't read. Plain loads from
/// the signal frame, so async-signal-safe.
fn crash_pc(context: *mut c_void) -> Option<u64> {
    if context.is_null() {
        return None;
    }
    // SAFETY: with SA_SIGINFO, the third handler argument is the
    // interrupted thread's `ucontext_t`, live for the handler's duration.
    let uc = unsafe { &*context.cast::<libc::ucontext_t>() };
    #[cfg(target_arch = "aarch64")]
    return Some(uc.uc_mcontext.pc);
    #[cfg(target_arch = "arm")]
    return Some(uc.uc_mcontext.arm_pc.into());
    #[cfg(target_arch = "x86_64")]
    return Some(uc.uc_mcontext.gregs[libc::REG_RIP as usize] as u64);
    #[cfg(not(any(target_arch = "aarch64", target_arch = "arm", target_arch = "x86_64")))]
    {
        let _ = uc;
        None
    }
}

/// The faulting address (`si_addr`), or `None` when the signal wasn't a
/// fault the kernel raised (an `abort`, a `kill`), whose `siginfo` holds a
/// sender instead of an address.
fn fault_address(info: *mut libc::siginfo_t) -> Option<u64> {
    if info.is_null() {
        return None;
    }
    // SAFETY: with SA_SIGINFO, the second handler argument is the
    // kernel's `siginfo_t`, live for the handler's duration.
    let info = unsafe { &*info };
    // Codes above zero come from the kernel (SEGV_MAPERR, BUS_ADRALN,
    // …); `si_addr` is only meaningful for those.
    if info.si_code <= 0 {
        return None;
    }
    // SAFETY: a kernel-raised SIGSEGV/SIGBUS/SIGILL/SIGFPE fills `si_addr`.
    Some(unsafe { info.si_addr() } as usize as u64)
}

/// Writes the signal to `error.txt`, then hands it to the handler that
/// was there before (debuggerd's), so the tombstone, the crash dump in
/// logcat and the system crash dialog still happen. Without one it
/// restores the default action and re-raises. Async-signal-safe: no
/// allocation, no locks, no formatting.
extern "C" fn on_fatal_signal(sig: c_int, info: *mut libc::siginfo_t, context: *mut c_void) {
    let mut buf = [0u8; SIGNAL_LINE_MAX];
    let n = signal_line(sig, crash_pc(context), fault_address(info), &mut buf);
    record(&buf[..n]);
    let previous = CAUGHT_SIGNALS
        .iter()
        .position(|&(caught, _)| caught == sig)
        .and_then(|i| PREVIOUS_ACTIONS[i].get());
    // SAFETY: chaining means calling the saved handler with the kernel's
    // own arguments, typed by its own SA_SIGINFO flag. `signal` and
    // `raise` are async-signal-safe.
    unsafe {
        match previous.map(|p| (p.sa_sigaction, p.sa_flags)) {
            Some((handler, flags)) if handler != libc::SIG_DFL && handler != libc::SIG_IGN => {
                if flags & libc::SA_SIGINFO != 0 {
                    std::mem::transmute::<libc::sighandler_t, SigInfoHandler>(handler)(
                        sig, info, context,
                    );
                } else {
                    std::mem::transmute::<libc::sighandler_t, extern "C" fn(c_int)>(handler)(sig);
                }
            }
            _ => {
                libc::signal(sig, libc::SIG_DFL);
                libc::raise(sig);
            }
        }
    }
}

/// Crashes on purpose when the `debug.nekomata.crash` system property
/// asks for it, so the crash reports can be checked on a device:
/// `adb shell setprop debug.nekomata.crash panic` (or `segv`). Only adb
/// can set `debug.*` properties. Only in libraries built with the
/// `android-crash-test` feature (DEVELOPING.md), never in a game's.
#[cfg(feature = "android-crash-test")]
fn crash_on_request() {
    let mut value = [0 as c_char; libc::PROP_VALUE_MAX as usize];
    // SAFETY: the name is NUL-terminated and `value` has PROP_VALUE_MAX bytes.
    let len = unsafe {
        libc::__system_property_get(c"debug.nekomata.crash".as_ptr(), value.as_mut_ptr())
    };
    if len <= 0 {
        return;
    }
    // SAFETY: the call NUL-terminates what it wrote.
    let value = unsafe { std::ffi::CStr::from_ptr(value.as_ptr()) };
    match value.to_bytes() {
        b"panic" => panic!("forced by debug.nekomata.crash"),
        // A real fault rather than `raise(SIGSEGV)`, so it reaches the
        // handlers the way a native crash does.
        // SAFETY: none; this crashes the process on purpose.
        b"segv" => unsafe {
            std::ptr::without_provenance_mut::<u8>(16).write_volatile(1);
        },
        _ => {}
    }
}

/// How long a boot error stays on screen.
const BOOT_ERROR_SECONDS: f64 = 12.0;

/// Shows a boot error the engine survived (no bundle, a corrupt one,
/// a script that won't load) on screen, so a player without adb sees
/// why the game didn't start. Ends after [`BOOT_ERROR_SECONDS`] or when
/// the activity closes.
fn show_boot_error(text: &str) {
    use sola_raylib::ffi;
    let color = |r, g, b| ffi::Color { r, g, b, a: 255 };
    // SAFETY: raylib's C API on the thread the glue runs `main` on. The
    // session's window (if it got that far) was closed when it dropped.
    unsafe {
        if !ffi::IsWindowReady() {
            // The size is advisory: Android fills the activity.
            ffi::InitWindow(640, 480, c"nekomata".as_ptr());
        }
        if !ffi::IsWindowReady() {
            return;
        }
        ffi::SetTargetFPS(30);
        let (w, h) = (ffi::GetScreenWidth(), ffi::GetScreenHeight());
        let size = (w.min(h) / 24).max(10);
        let margin = size;
        let char_w = ffi::MeasureText(c"M".as_ptr(), size).max(1) + size / 10;
        let cols = ((w - 2 * margin) / char_w).max(8) as usize;
        let max_lines = ((h - 2 * margin) / (size + size / 2) - 3).max(1) as usize;
        let lines: Vec<CString> = super::crash_report::boot_error_lines(text, cols, max_lines)
            .into_iter()
            .filter_map(|l| CString::new(l).ok())
            .collect();
        let start = ffi::GetTime();
        while !ffi::WindowShouldClose() && ffi::GetTime() - start < BOOT_ERROR_SECONDS {
            ffi::BeginDrawing();
            ffi::ClearBackground(color(16, 16, 24));
            let step = size + size / 2;
            let mut y = margin;
            ffi::DrawText(
                c"The game couldn't start".as_ptr(),
                margin,
                y,
                size,
                color(255, 80, 80),
            );
            y += step * 2;
            for line in &lines {
                ffi::DrawText(line.as_ptr(), margin, y, size, color(230, 230, 230));
                y += step;
            }
            y += step;
            ffi::DrawText(
                c"Also saved to the app's files/error.txt".as_ptr(),
                margin,
                y,
                size,
                color(140, 140, 160),
            );
            ffi::EndDrawing();
        }
        ffi::CloseWindow();
    }
}

/// Reads and parses the bundle export packed into the APK.
fn load_bundle() -> crate::Result<Bundle> {
    let bytes = read_asset(BUNDLE_ASSET)
        .map_err(|e| crate::Error::Cli(format!("reading APK asset {BUNDLE_ASSET}: {e}")))?;
    Bundle::deserialize(&mut std::io::Cursor::new(bytes))
        .map_err(|e| crate::Error::Cli(format!("loading bundle {BUNDLE_ASSET}: {e}")))
}

/// Reads a whole file from the APK's `assets/` folder.
fn read_asset(name: &str) -> std::io::Result<Vec<u8>> {
    // SAFETY: plain call; null until `android_main` has run, which is
    // always before `main`.
    let mgr = unsafe { sola_raylib::ffi::android::sola_android_asset_manager() };
    if mgr.is_null() {
        return Err(std::io::Error::other("no asset manager"));
    }
    let c_name = CString::new(name).map_err(|_| std::io::Error::other("NUL in asset name"))?;
    // SAFETY: `mgr` is the activity's live asset manager, `c_name` is a
    // valid C string, and the asset is closed on every path below.
    unsafe {
        let asset = AAssetManager_open(mgr, c_name.as_ptr(), AASSET_MODE_STREAMING);
        if asset.is_null() {
            return Err(std::io::Error::from(std::io::ErrorKind::NotFound));
        }
        let mut bytes = Vec::with_capacity(AAsset_getLength64(asset).max(0) as usize);
        let mut chunk = [0u8; 16 * 1024];
        let result = loop {
            let n = AAsset_read(asset, chunk.as_mut_ptr().cast(), chunk.len());
            match n {
                0 => break Ok(bytes),
                n if n < 0 => break Err(std::io::Error::other("read failed")),
                n => bytes.extend_from_slice(&chunk[..n as usize]),
            }
        };
        AAsset_close(asset);
        result
    }
}

/// The app's private data folder (`/data/user/0/<package>/files`), which
/// holds save data, settings and remaps. `None` before `android_main`
/// has run or if the platform gave no folder.
pub fn data_path() -> Option<PathBuf> {
    // SAFETY: plain call; returns null or the activity's
    // `internalDataPath`, a NUL-terminated string the activity owns for
    // its lifetime. It's copied out before returning.
    let ptr = unsafe { sola_raylib::ffi::android::sola_android_data_path() };
    if ptr.is_null() {
        return None;
    }
    // SAFETY: non-null, NUL-terminated (see above).
    let path = unsafe { CStr::from_ptr(ptr) }.to_str().ok()?;
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// The framework's entry into the app, which it looks up after loading
/// the library. The NDK glue defines it inside raylib's static archive,
/// where the cdylib's version script would hide it, so sola-raylib
/// compiles the glue's copy under another name and this exports the
/// real one.
///
/// An activity created while another one still runs the session (the
/// manifest's `singleTask` should prevent it) is finished at once and
/// never reaches the glue. Letting it through would overwrite the glue's
/// per-process app state under the running session and start a second
/// raylib window, which aborts.
///
/// # Safety
///
/// Called only by the Android framework, with its own activity and
/// saved-state pointers, which are passed through unchanged.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ANativeActivity_onCreate(
    activity: *mut c_void,
    saved_state: *mut c_void,
    saved_state_size: usize,
) {
    if SESSION_ACTIVE.swap(true, Ordering::SeqCst) {
        crate::msg::warn!("boot: a game session is already running; closing the extra activity");
        // SAFETY: `activity` is the framework's live activity for this
        // call. With no callbacks installed, it only receives the finish.
        unsafe { ANativeActivity_finish(activity) };
        return;
    }
    // SAFETY: the framework calls this on the UI thread with its live
    // activity, which has no callbacks installed yet, as above.
    unsafe {
        if super::gles_version::refuse_old_device(activity) {
            SESSION_ACTIVE.store(false, Ordering::SeqCst);
            ANativeActivity_finish(activity);
            return;
        }
    }
    // SAFETY: forwards the framework's arguments to the glue unchanged.
    unsafe {
        sola_raylib::ffi::android::__sola_anative_activity_on_create(
            activity,
            saved_state,
            saved_state_size,
        );
        // Runs on the UI thread, the one place the system bars can be
        // hidden from.
        super::immersive::install(activity);
    }
}
