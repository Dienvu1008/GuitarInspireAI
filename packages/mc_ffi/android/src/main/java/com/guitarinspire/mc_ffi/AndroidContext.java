package com.guitarinspire.mc_ffi;

import android.content.Context;

/**
 * Gives the Rust library the application Context (S12). cpal needs it to ask the Android
 * AudioManager for devices. The app calls {@link #init} once, before the audio engine starts.
 */
public final class AndroidContext {
    static {
        System.loadLibrary("mc_ffi");
    }

    private AndroidContext() {}

    /** Implemented in crates/mc-ffi/src/android_context.rs. */
    public static native void init(Context context);
}
