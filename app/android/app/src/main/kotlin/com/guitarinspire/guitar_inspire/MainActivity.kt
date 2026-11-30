package com.guitarinspire.guitar_inspire

import android.os.Bundle
import com.guitarinspire.mc_ffi.AndroidContext
import io.flutter.embedding.android.FlutterActivity

class MainActivity : FlutterActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        // S12: the Rust audio host needs the application Context before the engine starts.
        AndroidContext.init(applicationContext)
        super.onCreate(savedInstanceState)
    }
}
