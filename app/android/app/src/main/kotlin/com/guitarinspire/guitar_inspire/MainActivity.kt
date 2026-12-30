package com.guitarinspire.guitar_inspire

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import com.guitarinspire.mc_ffi.AndroidContext
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

class MainActivity : FlutterActivity() {
    private var pending: MethodChannel.Result? = null
    private val documents = DocumentsBridge(this)

    override fun onCreate(savedInstanceState: Bundle?) {
        // S12: the Rust audio host needs the application Context before the engine starts.
        AndroidContext.init(applicationContext)
        super.onCreate(savedInstanceState)
    }

    // S12 A6: the microphone permission, as one small channel (Phase 7 decides the final form).
    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        // Playback session (ADR-044 7-2): Dart reports play and stop; this side keeps the
        // process in the foreground, holds audio focus, and reports focus loss and the
        // notification's Stop button back.
        val audio = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, AUDIO_CHANNEL)
        AudioBridge.send = { event -> audio.invokeMethod(event, null) }
        audio.setMethodCallHandler { call, result ->
            when (call.method) {
                "playbackStarted" -> {
                    var granted = AudioBridge.requestFocus(this)
                    if (granted) {
                        try {
                            PlaybackService.start(this)
                        } catch (e: IllegalStateException) {
                            // Android 12 and later refuse to start a foreground service while the
                            // app is in the background (ForegroundServiceStartNotAllowedException).
                            // Without the service the process would be frozen soon after, so the
                            // start is refused; Dart stops the engine, as for refused focus.
                            AudioBridge.abandonFocus(this)
                            granted = false
                        }
                    }
                    result.success(granted)
                }
                "playbackStopped" -> {
                    PlaybackService.stop(this)
                    result.success(null)
                }
                else -> result.notImplemented()
            }
        }
        // Files (ADR-046): the Storage Access Framework pickers and document I/O.
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, DOCUMENTS_CHANNEL)
            .setMethodCallHandler(documents::handle)
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, CHANNEL)
            .setMethodCallHandler { call, result ->
                when (call.method) {
                    "microphoneStatus" -> result.success(micStatus())
                    "requestMicrophone" -> {
                        if (micStatus() == "granted") {
                            result.success("granted")
                        } else {
                            pending?.success(micStatus())
                            pending = result
                            requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), REQUEST_MIC)
                        }
                    }
                    "openAppSettings" -> {
                        startActivity(
                            Intent(
                                Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                                Uri.fromParts("package", packageName, null),
                            ),
                        )
                        result.success(null)
                    }
                    else -> result.notImplemented()
                }
            }
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == REQUEST_MIC) {
            prefs().edit().putBoolean(KEY_ASKED, true).apply()
            pending?.success(micStatus())
            pending = null
        }
    }

    // FlutterActivity is a plain Activity, so picker results arrive here.
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (!documents.onActivityResult(requestCode, resultCode, data)) {
            super.onActivityResult(requestCode, resultCode, data)
        }
    }

    override fun onDestroy() {
        documents.onDestroy()
        if (isFinishing) AudioBridge.send = null
        super.onDestroy()
    }

    private fun prefs() =
 getSharedPreferences("permissions", MODE_PRIVATE)

    /**
     * "granted", "notAsked" (never requested), "denied" (the system will show the dialog
     * again) or "permanentlyDenied" (the dialog no longer appears; only Settings helps).
     */
    private fun micStatus(): String = when {
        checkSelfPermission(Manifest.permission.RECORD_AUDIO) ==
            PackageManager.PERMISSION_GRANTED -> "granted"
        !prefs().getBoolean(KEY_ASKED, false) -> "notAsked"
        shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO) -> "denied"
        else -> "permanentlyDenied"
    }

    private companion object {
        const val CHANNEL = "guitarinspire/permissions"
        const val AUDIO_CHANNEL = "guitarinspire/audio"
        const val DOCUMENTS_CHANNEL = "guitarinspire/documents"
        const val REQUEST_MIC = 4201
        const val KEY_ASKED = "mic_asked"
    }
}
