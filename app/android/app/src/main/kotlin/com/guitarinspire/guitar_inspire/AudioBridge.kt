package com.guitarinspire.guitar_inspire

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Handler
import android.os.Looper

/**
 * The link between the Android audio services and the Dart side (ADR-044 slice 7-2).
 *
 * It owns the audio-focus request and carries two events to Dart: focus was lost, and the
 * user asked to stop from the notification. Dart owns the decision (the Rust engine plays
 * and stops); this class only reports. It lives in the process, so the foreground service
 * and the activity share it.
 */
object AudioBridge {
    /** Set by the activity while its Flutter engine is alive. Called on the main thread. */
    @Volatile
    var send: ((event: String) -> Unit)? = null

    private val main = Handler(Looper.getMainLooper())
    private var request: AudioFocusRequest? = null

    private val focusListener = AudioManager.OnAudioFocusChangeListener { change ->
        // C5 (ADR-044): any loss pauses playback and it stays paused. A practising player does
        // not want playback to restart by itself, so a gain is ignored.
        if (change == AudioManager.AUDIOFOCUS_LOSS ||
            change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT ||
            change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK
        ) {
            emit("focusLost")
        }
    }

    /** Asks for audio focus. Returns true when it was granted. */
    fun requestFocus(context: Context): Boolean {
        val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
        val attributes = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
            .build()
        val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(attributes)
            .setOnAudioFocusChangeListener(focusListener, main)
            .setWillPauseWhenDucked(false)
            .build()
        request = focus
        return audio.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
    }

    fun abandonFocus(context: Context) {
        val focus = request ?: return
        val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
        audio.abandonAudioFocusRequest(focus)
        request = null
    }

    /** Reports an event to Dart on the main thread (a no-op when no engine is attached). */
    fun emit(event: String) {
        main.post { send?.invoke(event) }
    }
}
