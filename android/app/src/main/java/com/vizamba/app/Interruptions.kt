package com.vizamba.app

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.AudioPlaybackConfiguration
import android.os.Build
import android.os.Handler
import android.os.Looper

@androidx.annotation.OptIn(androidx.media3.common.util.UnstableApi::class)
class Interruptions(context: Context, private val player: RustPlayer) {
    /** The choices of "When another app plays" and "At a notification". */
    object OtherApp { const val Pause = 0; const val Quieter = 1; const val Keep = 2 }
    object AtNotification { const val Quieter = 0; const val Pause = 1; const val Ignore = 2 }

    /** Who has the phone's sound: nobody we know of, us, or another app while we go on playing by the user's choice. */
    private enum class Hold { None, Held, Yielded }

    private val audio = context.getSystemService(AudioManager::class.java)
    private val handler = Handler(Looper.getMainLooper())
    private var hold = Hold.None
    private var pausedForSound = false
    private var pausedForCall = false

    /** 1, or less while the music is kept quieter for another sound. */
    var level = 1f
        private set

    private val request: AudioFocusRequest = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
        .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
        .setWillPauseWhenDucked(true)
        .setOnAudioFocusChangeListener({ changed(it) }, handler)
        .build()

    // Another app that took the sound for good never gives it back: the end of its sound is seen in the list of what plays.
    private var watching = false
    private var seenOther = false
    private val othersGone = Runnable { if (watching) { stopWatching(); takeBack() } }
    private val playbacks = object : AudioManager.AudioPlaybackCallback() {
        override fun onPlaybackConfigChanged(configs: MutableList<AudioPlaybackConfiguration>) = look(configs)
    }

    private val modeListener = if (Build.VERSION.SDK_INT >= 31) AudioManager.OnModeChangedListener { mode ->
        if (mode == AudioManager.MODE_NORMAL) { if (pausedForCall) takeBack() } else if (player.wantsSound) call()
    } else null

    init {
        if (Build.VERSION.SDK_INT >= 31) modeListener?.let { audio.addOnModeChangedListener(context.mainExecutor, it) }
    }

    fun inCall() = audio.mode != AudioManager.MODE_NORMAL

    /** The user, or something acting for them, wants music. False: the phone will not give its sound now (a call). */
    fun wanted(): Boolean {
        forget()
        val granted = !inCall() && audio.requestAudioFocus(request) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
        hold = if (granted) Hold.Held else Hold.None
        return granted
    }

    /** Called while music plays, however it was started. */
    fun keep() {
        if (hold == Hold.None && !wanted()) call()
    }

    /** The user paused (or the sleep timer did): nothing starts by itself afterwards. */
    fun userPaused() = forget()

    /** A call is on: the music pauses, and goes on after it where Settings say so. */
    fun call() {
        // A pause that came just before the call was known to be one counts as the call's.
        if (pausedForSound) { pausedForSound = false; pausedForCall = true } else if (player.pauseForSound()) pausedForCall = true
    }

    fun release() {
        forget()
        if (Build.VERSION.SDK_INT >= 31) modeListener?.let { audio.removeOnModeChangedListener(it) }
        audio.abandonAudioFocusRequest(request)
    }

    private fun forget() {
        level = 1f
        pausedForSound = false
        pausedForCall = false
        stopWatching()
    }

    /** The other sound ended: loud again, and what was paused for it goes on where Settings say so. */
    private fun takeBack() {
        val resume = (pausedForSound && Settings.resumeAfterOther.value) || (pausedForCall && Settings.resumeAfterCall.value)
        val notification = pausedForSound && !Settings.resumeAfterOther.value && shortPause
        forget()
        shortPause = false
        if (hold != Hold.Held) hold = if (audio.requestAudioFocus(request) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED) Hold.Held else Hold.None
        if (resume || notification) player.resumeAfterSound()
    }

    /** Paused for a notification only: that one always goes on, whatever "resume afterwards" says about other apps. */
    private var shortPause = false

    private fun pause(short: Boolean) {
        if (player.pauseForSound()) {
            pausedForSound = true
            shortPause = short
        }
    }

    private fun changed(change: Int) {
        when (change) {
            AudioManager.AUDIOFOCUS_GAIN -> { hold = Hold.Held; takeBack() }
            AudioManager.AUDIOFOCUS_LOSS -> {
                hold = Hold.None
                if (!player.wantsSound) return
                if (inCall()) call() else other(forGood = true)
            }
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> if (inCall()) call() else other(forGood = false)
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> if (inCall()) call() else when (Settings.atNotification.value) {
                AtNotification.Quieter -> level = Settings.quietLevel.value / 100f
                AtNotification.Pause -> pause(short = true)
            }
        }
    }

    private fun other(forGood: Boolean) {
        when (Settings.otherApps.value) {
            OtherApp.Pause -> { pause(short = false); if (forGood && Settings.resumeAfterOther.value) watch() }
            OtherApp.Quieter -> { level = Settings.quietLevel.value / 100f; if (forGood) { hold = Hold.Yielded; watch() } }
            OtherApp.Keep -> if (forGood) hold = Hold.Yielded
        }
    }

    private fun watch() {
        if (watching) return
        watching = true
        seenOther = false
        audio.registerAudioPlaybackCallback(playbacks, handler)
        look(audio.activePlaybackConfigurations)
    }

    private fun look(configs: List<AudioPlaybackConfiguration>) {
        // Our own output is one of the media streams while it runs: it does for a while after a pause, then it rests.
        val own = if (Native.isResting()) 0 else 1
        val others = configs.count { it.audioAttributes.usage == AudioAttributes.USAGE_MEDIA || it.audioAttributes.usage == AudioAttributes.USAGE_GAME } > own
        handler.removeCallbacks(othersGone)
        if (others) seenOther = true else if (seenOther) handler.postDelayed(othersGone, SETTLE_MS)
    }

    private fun stopWatching() {
        if (!watching) return
        watching = false
        handler.removeCallbacks(othersGone)
        audio.unregisterAudioPlaybackCallback(playbacks)
    }

    private companion object {
        /** How long the other sound must stay gone: players stop for a moment between two videos. */
        const val SETTLE_MS = 1_500L
    }
}
