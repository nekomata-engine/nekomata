//! Immersive mode on Android: the game runs full-screen with the status
//! and navigation bars hidden, always.
//!
//! raylib asks for `AWINDOW_FLAG_FULLSCREEN`, which hides only the status
//! bar. Hiding the navigation bar takes a call on the activity's decor
//! view, and views may only be touched from the UI thread. A
//! NativeActivity runs no Java of ours there, but the framework calls the
//! activity's native callbacks on it. So [`install`], run from
//! `ANativeActivity_onCreate` (on the UI thread), hides the bars at once
//! and wraps the glue's `onResume` and `onWindowFocusChanged` callbacks to
//! hide them again whenever the game comes back: the system shows them on
//! a task switch, a swipe from the edge, or a dialog. The same wrapping
//! carries `onPause` and `onResume` to the background pause
//! ([`super::background`]).
//!
//! The call is `View.setSystemUiVisibility` with the sticky-immersive
//! flags, deprecated from API 30 but honoured through at least 35, and
//! the one way that works from API 28 (the engine's minimum) up.

use super::jni::{call_object, call_void_int, delete_local};
use jni_sys::{JNIEnv, JavaVM, jint, jobject};
use std::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The head of `ANativeActivity` from `android/native_activity.h`, up to
/// the fields used here.
#[repr(C)]
pub(super) struct NativeActivity {
    callbacks: *mut NativeActivityCallbacks,
    _vm: *mut JavaVM,
    /// The UI thread's JNI env: only valid in callbacks, which run there.
    pub(super) env: *mut JNIEnv,
    /// The `android.app.NativeActivity` Java object.
    pub(super) clazz: jobject,
}

type ActivityFn = unsafe extern "C" fn(*mut NativeActivity);
type FocusFn = unsafe extern "C" fn(*mut NativeActivity, c_int);

/// The head of `ANativeActivityCallbacks`, up to `onWindowFocusChanged`.
#[repr(C)]
struct NativeActivityCallbacks {
    _on_start: Option<ActivityFn>,
    on_resume: Option<ActivityFn>,
    _on_save_instance_state:
        Option<unsafe extern "C" fn(*mut NativeActivity, *mut usize) -> *mut c_void>,
    on_pause: Option<ActivityFn>,
    _on_stop: Option<ActivityFn>,
    _on_destroy: Option<ActivityFn>,
    on_window_focus_changed: Option<FocusFn>,
}

/// `View.SYSTEM_UI_FLAG_*`: hide both bars, keep the layout stable and
/// full-screen under them, and let a swipe show them only briefly.
const IMMERSIVE_STICKY: jint = 0x0002 // HIDE_NAVIGATION
    | 0x0004 // FULLSCREEN
    | 0x0100 // LAYOUT_STABLE
    | 0x0200 // LAYOUT_HIDE_NAVIGATION
    | 0x0400 // LAYOUT_FULLSCREEN
    | 0x1000; // IMMERSIVE_STICKY

/// The glue's own callbacks, which the wrappers call first. Stored as
/// addresses; zero means none. The glue sets the same functions on every
/// activity, so a relaunch storing them again changes nothing.
static GLUE_ON_RESUME: AtomicUsize = AtomicUsize::new(0);
static GLUE_ON_FOCUS: AtomicUsize = AtomicUsize::new(0);
static GLUE_ON_PAUSE: AtomicUsize = AtomicUsize::new(0);

/// Hides the system bars now and whenever the activity resumes or
/// regains focus. Call on the UI thread, after the glue's
/// `ANativeActivity_onCreate` has set its callbacks.
///
/// # Safety
///
/// `activity` is the live `ANativeActivity*` the framework passed to
/// `ANativeActivity_onCreate`.
pub unsafe fn install(activity: *mut c_void) {
    let activity = activity.cast::<NativeActivity>();
    // SAFETY: the caller passes the framework's activity, whose callback
    // table lives as long as it does.
    unsafe {
        let Some(callbacks) = (*activity).callbacks.as_mut() else {
            return;
        };
        GLUE_ON_RESUME.store(
            callbacks.on_resume.map_or(0, |f| f as usize),
            Ordering::Relaxed,
        );
        GLUE_ON_FOCUS.store(
            callbacks.on_window_focus_changed.map_or(0, |f| f as usize),
            Ordering::Relaxed,
        );
        GLUE_ON_PAUSE.store(
            callbacks.on_pause.map_or(0, |f| f as usize),
            Ordering::Relaxed,
        );
        callbacks.on_resume = Some(on_resume);
        callbacks.on_pause = Some(on_pause);
        callbacks.on_window_focus_changed = Some(on_window_focus_changed);
        hide_system_bars(activity);
    }
}

unsafe extern "C" fn on_resume(activity: *mut NativeActivity) {
    let glue = GLUE_ON_RESUME.load(Ordering::Relaxed);
    // SAFETY: the framework calls this on the UI thread with its live
    // activity; `glue` is the glue's own `onResume`, stored by `install`.
    unsafe {
        if glue != 0 {
            std::mem::transmute::<usize, ActivityFn>(glue)(activity);
        }
        hide_system_bars(activity);
    }
    super::background::leave();
}

unsafe extern "C" fn on_pause(activity: *mut NativeActivity) {
    super::background::enter();
    let glue = GLUE_ON_PAUSE.load(Ordering::Relaxed);
    // SAFETY: as in `on_resume`.
    unsafe {
        if glue != 0 {
            std::mem::transmute::<usize, ActivityFn>(glue)(activity);
        }
    }
}

unsafe extern "C" fn on_window_focus_changed(activity: *mut NativeActivity, has_focus: c_int) {
    let glue = GLUE_ON_FOCUS.load(Ordering::Relaxed);
    // SAFETY: as in `on_resume`.
    unsafe {
        if glue != 0 {
            std::mem::transmute::<usize, FocusFn>(glue)(activity, has_focus);
        }
        if has_focus != 0 {
            hide_system_bars(activity);
        }
    }
}

/// `activity.getWindow().getDecorView().setSystemUiVisibility(flags)`.
/// A failed step is logged and clears its Java exception, leaving the
/// bars as they were rather than taking the app down.
///
/// # Safety
///
/// On the UI thread, with the framework's live activity.
unsafe fn hide_system_bars(activity: *mut NativeActivity) {
    // SAFETY: the UI thread's env and the activity object are valid for
    // this callback; every local reference is released before returning.
    unsafe {
        let env = (*activity).env;
        if env.is_null() {
            return;
        }
        let window = call_object(
            env,
            (*activity).clazz,
            c"getWindow",
            c"()Landroid/view/Window;",
        );
        let decor = window.and_then(|w| {
            let decor = call_object(env, w, c"getDecorView", c"()Landroid/view/View;");
            delete_local(env, w);
            decor
        });
        let Some(decor) = decor else {
            crate::msg::warn!("immersive: couldn't reach the decor view; system bars stay");
            return;
        };
        let hidden = call_void_int(env, decor, c"setSystemUiVisibility", IMMERSIVE_STICKY);
        delete_local(env, decor);
        if hidden.is_none() {
            crate::msg::warn!("immersive: setSystemUiVisibility failed; system bars stay");
        }
    }
}
