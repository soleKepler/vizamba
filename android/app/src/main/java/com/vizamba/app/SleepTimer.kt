package com.vizamba.app

import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf

/** The minutes a timer that ends at `endsAt` still has at `now` (both in milliseconds), a started minute counting whole. */
fun minutesLeft(endsAt: Long, now: Long): Long = ((endsAt - now + 59_999L) / 60_000L).coerceAtLeast(1L)

/**
 * The sleep timer: playback stops after a set time (the last seconds fade out) or at the end of the song. The app and the media
 * service live in one process, so they share this.
 */
object SleepTimer {
    /** When it stops, in `SystemClock.elapsedRealtime()` milliseconds; 0 when off. */
    val endsAt = mutableLongStateOf(0L)
    val afterSong = mutableStateOf(false)
    /** Counts changes, so the player notices (it re-plans which song follows). */
    val version = mutableLongStateOf(0L)

    private const val FADE_MS = 15_000L

    fun setMinutes(minutes: Int) {
        endsAt.longValue = android.os.SystemClock.elapsedRealtime() + minutes * 60_000L
        afterSong.value = false
        version.longValue++
    }

    fun setAfterSong() {
        endsAt.longValue = 0L
        afterSong.value = true
        version.longValue++
    }

    fun off() {
        endsAt.longValue = 0L
        afterSong.value = false
        version.longValue++
    }

    fun active() = endsAt.longValue > 0L || afterSong.value

    /** The volume the engine should have now (1 normally, falling to nearly 0 over the last seconds), and whether time is up. */
    fun step(): Pair<Float, Boolean> {
        val end = endsAt.longValue
        if (end == 0L) return 1f to false
        val left = end - android.os.SystemClock.elapsedRealtime()
        if (left <= 0L) return 1f to true
        return (if (left < FADE_MS) (left.toFloat() / FADE_MS).coerceIn(0.03f, 1f) else 1f) to false
    }
}
