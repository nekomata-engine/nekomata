//! Calls into Java, on the raw JNI bindings. Each one clears the Java
//! exception it caused and answers `None`, so that a call Android refuses
//! never takes the app down.
//!
//! Every function here wants the current thread's own `env` and live
//! references.

use jni_sys::{JNIEnv, jint, jmethodID, jobject, jvalue};

/// Looks up the instance method `name` with signature `sig` on `obj`'s
/// class. `None` when the env lacks a JNI function this needs, or on a
/// missing method (its Java exception is cleared).
unsafe fn method_id(
    env: *mut JNIEnv,
    obj: jobject,
    name: &std::ffi::CStr,
    sig: &std::ffi::CStr,
) -> Option<jmethodID> {
    // SAFETY: `env` is the current thread's env and `obj` a live
    // reference; the class reference is released before returning.
    unsafe {
        let f = &**env;
        let (get_class, get_method) = (f.GetObjectClass?, f.GetMethodID?);
        let class = get_class(env, obj);
        let method = get_method(env, class, name.as_ptr(), sig.as_ptr());
        delete_local(env, class);
        if clear_exception(env) || method.is_null() {
            return None;
        }
        Some(method)
    }
}

/// Calls the no-argument method `name` returning an object on `obj`.
/// `None` when a JNI function is missing, on a null result, or on a Java
/// exception, which is cleared.
pub unsafe fn call_object(
    env: *mut JNIEnv,
    obj: jobject,
    name: &std::ffi::CStr,
    sig: &std::ffi::CStr,
) -> Option<jobject> {
    // SAFETY: as in `method_id`.
    unsafe {
        let call = (**env).CallObjectMethodA?;
        let method = method_id(env, obj, name, sig)?;
        let result = call(env, obj, method, std::ptr::null());
        if clear_exception(env) || result.is_null() {
            return None;
        }
        Some(result)
    }
}

/// Calls the `void name(int)` method on `obj`. `None` when a JNI function
/// is missing or on a Java exception, which is cleared.
pub unsafe fn call_void_int(
    env: *mut JNIEnv,
    obj: jobject,
    name: &std::ffi::CStr,
    arg: jint,
) -> Option<()> {
    // SAFETY: as in `method_id`.
    unsafe {
        let call = (**env).CallVoidMethodA?;
        let method = method_id(env, obj, name, c"(I)V")?;
        let args = [jvalue { i: arg }];
        call(env, obj, method, args.as_ptr());
        (!clear_exception(env)).then_some(())
    }
}

/// Calls the no-argument `void` method `name` on `obj`. `None` as in
/// [`call_void_int`].
unsafe fn call_void(env: *mut JNIEnv, obj: jobject, name: &std::ffi::CStr) -> Option<()> {
    // SAFETY: as in `method_id`.
    unsafe {
        let call = (**env).CallVoidMethodA?;
        let method = method_id(env, obj, name, c"()V")?;
        call(env, obj, method, std::ptr::null());
        (!clear_exception(env)).then_some(())
    }
}

/// `Toast.LENGTH_LONG`, about three and a half seconds.
const LENGTH_LONG: jint = 1;

/// Shows `text` over whatever is on screen, in the system's own small box:
/// `Toast.makeText(context, text, LENGTH_LONG).show()`. It stays there when
/// the activity ends. `None` when Android refused it. Call on the UI thread.
pub unsafe fn show_toast(env: *mut JNIEnv, context: jobject, text: &std::ffi::CStr) -> Option<()> {
    // SAFETY: as in `method_id`; every local reference made here is
    // released, and `text` outlives the call that copies it.
    unsafe {
        let f = &**env;
        let (find_class, get_static) = (f.FindClass?, f.GetStaticMethodID?);
        let (new_string, call_static) = (f.NewStringUTF?, f.CallStaticObjectMethodA?);
        let class = find_class(env, c"android/widget/Toast".as_ptr());
        if clear_exception(env) || class.is_null() {
            return None;
        }
        let make = get_static(
            env,
            class,
            c"makeText".as_ptr(),
            c"(Landroid/content/Context;Ljava/lang/CharSequence;I)Landroid/widget/Toast;".as_ptr(),
        );
        let string = if clear_exception(env) || make.is_null() {
            std::ptr::null_mut()
        } else {
            new_string(env, text.as_ptr())
        };
        let toast = if clear_exception(env) || string.is_null() {
            std::ptr::null_mut()
        } else {
            let args = [
                jvalue { l: context },
                jvalue { l: string },
                jvalue { i: LENGTH_LONG },
            ];
            call_static(env, class, make, args.as_ptr())
        };
        let shown = if clear_exception(env) || toast.is_null() {
            None
        } else {
            call_void(env, toast, c"show")
        };
        delete_local(env, toast);
        delete_local(env, string);
        delete_local(env, class);
        shown
    }
}

/// Clears a pending Java exception, saying whether there was one.
unsafe fn clear_exception(env: *mut JNIEnv) -> bool {
    // SAFETY: `env` is the current thread's env.
    unsafe {
        let f = &**env;
        let pending = f.ExceptionCheck.is_some_and(|check| check(env) != 0);
        if pending && let Some(clear) = f.ExceptionClear {
            clear(env);
        }
        pending
    }
}

/// Releases a local reference; null is fine.
pub unsafe fn delete_local(env: *mut JNIEnv, obj: jobject) {
    // SAFETY: `obj` is a local reference the caller owns.
    unsafe {
        if !obj.is_null()
            && let Some(delete) = (**env).DeleteLocalRef
        {
            delete(env, obj);
        }
    }
}
