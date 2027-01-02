//! Whether the phone has the OpenGL ES version the engine draws with. One
//! that doesn't can't open the game's window, and the player would look at a
//! black screen. The app says so instead, and ends.

#[cfg(android)]
use super::{jni, native_activity::NativeActivity};

/// What the player reads. Android may cut a toast after two lines.
#[cfg(android)]
const MESSAGE: &std::ffi::CStr = c"This game needs OpenGL ES 3, and this device doesn't have it.";

/// The OpenGL ES version the device says it has: the property that
/// Android's own `ActivityManager` reads for an app.
#[cfg(android)]
fn device_version() -> String {
    let mut value = [0 as std::ffi::c_char; libc::PROP_VALUE_MAX as usize];
    // SAFETY: the name is NUL-terminated and `value` has PROP_VALUE_MAX
    // bytes. The call leaves a NUL-terminated string, empty if there is no
    // such property.
    unsafe {
        libc::__system_property_get(c"ro.opengles.version".as_ptr(), value.as_mut_ptr());
        std::ffi::CStr::from_ptr(value.as_ptr())
    }
    .to_string_lossy()
    .into_owned()
}

/// Tells the player when this device can't draw the game, in a toast, which
/// stays after the activity ends. Whether it is so.
///
/// # Safety
///
/// On the UI thread, with the framework's live activity.
#[cfg(android)]
pub unsafe fn refuse_old_device(activity: *mut std::ffi::c_void) -> bool {
    let version = device_version();
    if !is_too_old(&version) {
        return false;
    }
    crate::msg::err!("boot: no OpenGL ES 3 on this device (ro.opengles.version = {version})");
    let activity = activity.cast::<NativeActivity>();
    // SAFETY: the caller's activity, whose env is the UI thread's.
    let shown = unsafe {
        let env = (*activity).env;
        !env.is_null() && jni::show_toast(env, (*activity).clazz, MESSAGE).is_some()
    };
    if !shown {
        crate::msg::warn!("boot: couldn't show why the game doesn't start");
    }
    true
}

/// Whether the value of `ro.opengles.version` says that the device has no
/// OpenGL ES 3. The major version is in its upper 16 bits. A device that
/// doesn't say is tried.
fn is_too_old(property: &str) -> bool {
    let version = property.parse().unwrap_or(0_u32);
    version != 0 && version >> 16 < 3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_without_opengl_es_3_is_too_old() {
        assert!(is_too_old("131072"), "ES 2.0");
        assert!(is_too_old("65537"), "ES 1.1");
        assert!(!is_too_old("196608"), "ES 3.0");
        assert!(!is_too_old("196610"), "ES 3.2");
    }

    #[test]
    fn a_device_that_doesnt_say_its_version_is_tried() {
        assert!(!is_too_old(""));
        assert!(!is_too_old("unknown"));
        assert!(!is_too_old("0"), "ActivityManager's word for not known");
    }
}
