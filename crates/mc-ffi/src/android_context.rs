//! Android only (S12): gives `ndk-context` the JavaVM and the application Context.
//!
//! cpal's AAudio host reads both from `ndk_context::android_context()` to ask the Java
//! `AudioManager` for the devices. A Flutter app has no `android-activity` glue to set
//! them, so without this the first call panics and the audio control thread dies (seen
//! on a Galaxy Note 10+: "the audio engine has stopped").
//!
//! The Java class `com.guitarinspire.mc_ffi.AndroidContext` (in `packages/mc_ffi/android`)
//! calls [`Java_com_guitarinspire_mc_1ffi_AndroidContext_init`] once, from the main
//! activity, before the engine starts. This is the only hand-written `unsafe` in `mc-ffi`;
//! it needs its own ADR and an FF-34 change before it can leave the spike branch.
use jni::sys::{JNIEnv, JavaVM, jclass, jobject};
use std::ffi::c_void;

/// JNI entry point for `AndroidContext.init(Context)`.
///
/// # Safety
/// Called by the Java VM with a valid `env` and a valid `context` reference.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_com_guitarinspire_mc_1ffi_AndroidContext_init(
    env: *mut JNIEnv,
    _class: jclass,
    context: jobject,
) {
    // SAFETY: `env` and `context` come from the VM for the current call. The global
    // reference keeps the context alive for the life of the process, as ndk-context
    // requires. Calling this twice is harmless for the spike: the second call is ignored.
    unsafe {
        let functions = &**env;
        let mut vm: *mut JavaVM = std::ptr::null_mut();
        (functions.v1_1.GetJavaVM)(env, &mut vm);
        let global = (functions.v1_1.NewGlobalRef)(env, context);
        ndk_context::initialize_android_context(vm.cast::<c_void>(), global.cast::<c_void>());
    }
}
