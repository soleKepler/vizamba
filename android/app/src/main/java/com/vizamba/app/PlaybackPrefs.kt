package com.vizamba.app

import android.content.Context
import androidx.compose.runtime.mutableStateOf

/** The choices of Playback > Transitions, with their defaults. Seconds; a fade and an overlap are never both on. */
data class Joins(val pause: Int = 0, val fade: Int = 0, val overlap: Int = 0, val smart: Boolean = false, val smartMost: Int = 8)

/** The choices of Playback > Sound quality. `levelling`: 0 by track, 1 by album, 2 off. A quality of 0 asks for the original. */
data class Quality(val levelling: Int = 0, val preamp: Int = 0, val wifi: Int = 0, val wifiCustom: Boolean = false, val mobile: Int = 0, val mobileCustom: Boolean = false, val mp3: Boolean = false, val kept: Int = 0, val keptCustom: Boolean = false)

/** The choices of Playback > Automatic actions. */
data class Automatic(
    val playOnPlug: Boolean = false,
    val playOnBluetooth: Boolean = false,
    val pauseOnLoss: Boolean = true,
    val pauseOnSwipe: Boolean = false,
    val skipKeepsPause: Boolean = false,
    /** What a skip does to Repeat One: 0 keeps it, 1 repeats all. */
    val skipRepeatOne: Int = 0,
    /** Repeat One after closing: 0 remembered, 1 off. */
    val closeRepeatOne: Int = 0,
    val ignoreStop: Boolean = false,
    val volumeAutoplay: Boolean = false,
    /** A new output takes the sound over (headphones in, a Bluetooth device connecting): pause instead of going on there. */
    val pauseOnChange: Boolean = false,
)

/** What one, two, three presses and a long press of a headset's button do (places in `HeadsetAction`). */
data class Presses(val one: Int = HeadsetAction.PlayPause, val two: Int = HeadsetAction.Next, val three: Int = HeadsetAction.Previous, val long: Int = HeadsetAction.Nothing)

object HeadsetAction { const val PlayPause = 0; const val Next = 1; const val Previous = 2; const val Favourite = 3; const val Repeat = 4; const val Shuffle = 5; const val Nothing = 6 }

/** The ranges of the numbers on these pages. */
object Ranges {
    val Pause = 0..300
    val Preamp = -12..12
    val SmartMost = 2..12
    val Bitrate = 32..320
    val Rates = listOf(320, 256, 192, 160, 128, 96, 64)
}

/** The playback settings that came with the settings pages, kept in the same file as the others and handed to the engine. */
object PlaybackPrefs {
    val joins = mutableStateOf(Joins())
    val quality = mutableStateOf(Quality())
    val automatic = mutableStateOf(Automatic())
    val presses = mutableStateOf(Presses())
    /** Repeat as it was when the app last closed. */
    var repeat = 0
        private set

    private fun prefs(context: Context) = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    fun load(context: Context, existingInstall: Boolean) {
        val p = prefs(context)
        // Skipping while paused stayed paused on the phone before it was a choice: phones that already have the app keep that.
        if (!p.contains("skipKeepsPause")) p.edit().putBoolean("skipKeepsPause", existingInstall).apply()
        joins.value = Joins(
            p.getInt("pause", 0).coerceIn(Ranges.Pause), p.getInt("fade", 0), p.getInt("overlap", 0),
            p.getBoolean("smartFade", false), p.getInt("smartMost", 8).coerceIn(Ranges.SmartMost),
        )
        fun rate(key: String) = p.getInt(key, 0).let { if (it == 0) 0 else it.coerceIn(Ranges.Bitrate) }
        quality.value = Quality(
            p.getInt("levelling", 0).coerceIn(0, 2), p.getInt("preamp", 0).coerceIn(Ranges.Preamp),
            rate("wifiKbps"), p.getBoolean("wifiCustom", false), rate("mobileKbps"), p.getBoolean("mobileCustom", false),
            p.getBoolean("mp3", false), rate("keptKbps"), p.getBoolean("keptCustom", false),
        )
        automatic.value = Automatic(
            p.getBoolean("playOnPlug", false), p.getBoolean("playOnBluetooth", false), p.getBoolean("pauseOnOutputLoss", true),
            p.getBoolean("pauseOnSwipe", false), p.getBoolean("skipKeepsPause", false), p.getInt("skipRepeatOne", 0).coerceIn(0, 1),
            p.getInt("closeRepeatOne", 0).coerceIn(0, 1), p.getBoolean("ignoreStop", false), p.getBoolean("volumeAutoplay", false),
            p.getBoolean("pauseOnOutputChange", false),
        )
        fun action(key: String, otherwise: Int) = p.getInt(key, otherwise).coerceIn(0, HeadsetAction.Nothing)
        presses.value = Presses(action("press1", HeadsetAction.PlayPause), action("press2", HeadsetAction.Next), action("press3", HeadsetAction.Previous), action("pressLong", HeadsetAction.Nothing))
        repeat = p.getInt("repeat", 0)
        if (repeat == androidx.media3.common.Player.REPEAT_MODE_ONE && automatic.value.closeRepeatOne == 1) repeat = 0
    }

    fun setJoins(context: Context, j: Joins) {
        joins.value = j
        prefs(context).edit().putInt("pause", j.pause).putInt("fade", j.fade).putInt("overlap", j.overlap).putBoolean("smartFade", j.smart).putInt("smartMost", j.smartMost).apply()
        applyEngine()
    }

    fun setQuality(context: Context, q: Quality) {
        val kept = quality.value.kept != q.kept || quality.value.mp3 != q.mp3
        quality.value = q
        prefs(context).edit().putInt("levelling", q.levelling).putInt("preamp", q.preamp).putInt("wifiKbps", q.wifi).putBoolean("wifiCustom", q.wifiCustom)
            .putInt("mobileKbps", q.mobile).putBoolean("mobileCustom", q.mobileCustom).putBoolean("mp3", q.mp3).putInt("keptKbps", q.kept).putBoolean("keptCustom", q.keptCustom).apply()
        applyEngine()
        // Kept songs are fetched again at their new quality.
        if (kept) runCatching { Native.cache("resume", 0) }
    }

    fun setAutomatic(context: Context, a: Automatic) {
        automatic.value = a
        prefs(context).edit().putBoolean("playOnPlug", a.playOnPlug).putBoolean("playOnBluetooth", a.playOnBluetooth).putBoolean("pauseOnOutputLoss", a.pauseOnLoss)
            .putBoolean("pauseOnSwipe", a.pauseOnSwipe).putBoolean("skipKeepsPause", a.skipKeepsPause).putInt("skipRepeatOne", a.skipRepeatOne)
            .putInt("closeRepeatOne", a.closeRepeatOne).putBoolean("ignoreStop", a.ignoreStop).putBoolean("volumeAutoplay", a.volumeAutoplay).putBoolean("pauseOnOutputChange", a.pauseOnChange).apply()
    }

    fun setPresses(context: Context, p: Presses) {
        presses.value = p
        prefs(context).edit().putInt("press1", p.one).putInt("press2", p.two).putInt("press3", p.three).putInt("pressLong", p.long).apply()
    }

    fun keepRepeat(context: Context, mode: Int) {
        repeat = mode
        prefs(context).edit().putInt("repeat", mode).apply()
    }

    /** Hand the engine the joins, the levelling and the quality for the connection in use. */
    fun applyEngine() {
        val s = Outputs.inForce()
        val j = s.joins
        val q = quality.value
        runCatching {
            Native.setEqualizer(s.eqOn, s.eqGains.toFloatArray())
            // A pause between songs stops them overlapping; smart fade makes its own joins over the overlap choice.
            Native.setJoins((if (j.fade > 0) j.fade else j.overlap) * 1000L, j.fade > 0, j.pause * 1000L)
            Native.setLevelling(s.levelling, s.preamp.toFloat())
            Native.setQuality(if (Net.metered) q.mobile else q.wifi, q.kept, q.mp3)
        }
    }

    /** The longest smart join now, in milliseconds (0: smart fade is off or something rules it out). */
    fun smartMostMs(repeatOne: Boolean): Long = Outputs.inForce().joins.let { if (it.smart && it.pause == 0 && it.fade == 0 && !repeatOne) it.smartMost * 1000L else 0L }
}
