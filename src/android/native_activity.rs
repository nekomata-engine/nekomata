//! The NDK's `ANativeActivity`, as far as the engine reads it.

use jni_sys::{JNIEnv, JavaVM, jobject};
use std::ffi::{c_int, c_void};

/// The head of `ANativeActivity` from `android/native_activity.h`, up to
/// the fields used here.
#[repr(C)]
pub struct NativeActivity {
    pub callbacks: *mut NativeActivityCallbacks,
    _vm: *mut JavaVM,
    /// The UI thread's JNI env: only valid in callbacks, which run there.
    pub env: *mut JNIEnv,
    /// The `android.app.NativeActivity` Java object.
    pub clazz: jobject,
}

pub type ActivityFn = unsafe extern "C" fn(*mut NativeActivity);
pub type FocusFn = unsafe extern "C" fn(*mut NativeActivity, c_int);

/// The head of `ANativeActivityCallbacks`, up to `onWindowFocusChanged`.
#[repr(C)]
pub struct NativeActivityCallbacks {
    _on_start: Option<ActivityFn>,
    pub on_resume: Option<ActivityFn>,
    _on_save_instance_state:
        Option<unsafe extern "C" fn(*mut NativeActivity, *mut usize) -> *mut c_void>,
    pub on_pause: Option<ActivityFn>,
    _on_stop: Option<ActivityFn>,
    _on_destroy: Option<ActivityFn>,
    pub on_window_focus_changed: Option<FocusFn>,
}
