package com.guitarinspire.guitar_inspire

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import kotlin.math.PI
import kotlin.math.sin
import com.guitarinspire.mc_ffi.AndroidContext
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

class MainActivity : FlutterActivity() {
    private var pending: MethodChannel.Result? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        // S12: the Rust audio host needs the application Context before the engine starts.
        AndroidContext.init(applicationContext)
        super.onCreate(savedInstanceState)
    }

    // S12 A6: the microphone permission, as one small channel (Phase 7 decides the final form).
    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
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
                    // S12 A7: a pure tone from the speaker, so the tuner can be checked on the
                    // phone alone. Returns the wall-clock time (ms) when the first sample was written.
                    "playTone" -> {
                        val hz = call.argument<Double>("hz") ?: 440.0
                        val ms = call.argument<Int>("ms") ?: 2000
                        Thread {
                            val startedAt = playTone(hz, ms)
                            runOnUiThread { result.success(startedAt) }
                        }.start()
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

    /** Plays a sine of [hz] for [ms] and blocks until it is written; returns the start time. */
    private fun playTone(hz: Double, ms: Int): Long {
        val rate = 48000
        val frames = rate * ms / 1000
        val fade = rate / 100
        val pcm = ShortArray(frames) { i ->
            val edge = minOf(i, frames - 1 - i, fade).toDouble() / fade
            (sin(2.0 * PI * hz * i / rate) * 0.8 * edge * Short.MAX_VALUE).toInt().toShort()
        }
        val track = AudioTrack.Builder()
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build(),
            )
            .setAudioFormat(
                AudioFormat.Builder()
                    .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                    .setSampleRate(rate)
                    .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                    .build(),
            )
            .setBufferSizeInBytes(pcm.size * 2)
            .setTransferMode(AudioTrack.MODE_STATIC)
            .build()
        track.write(pcm, 0, pcm.size)
        val startedAt = System.currentTimeMillis()
        track.play()
        Thread.sleep(ms.toLong() + 100)
        track.release()
        return startedAt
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
        const val REQUEST_MIC = 4201
        const val KEY_ASKED = "mic_asked"
    }
}
