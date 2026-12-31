package com.vizamba.app

import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription

/** "1:23 of 3:45": where the song is, in words. */
fun seekWords(positionMs: Long, durationMs: Long): String {
    fun clock(ms: Long): String {
        val s = (ms / 1000).coerceAtLeast(0)
        return "%d:%02d".format(s / 60, s % 60)
    }
    return trf("{0} of {1}", clock(positionMs), clock(durationMs))
}

/** The line after a step of [stepMs] back or forward (a fraction of the song), never outside it. 0 for a song of no length. */
fun seekStep(fraction: Float, durationMs: Long, forward: Boolean, stepMs: Long = 5000): Float {
    if (durationMs <= 0) return 0f
    val moved = fraction + (if (forward) 1 else -1) * stepMs.toFloat() / durationMs
    return moved.coerceIn(0f, 1f)
}

/** "+3 dB", "0 dB", "-2.5 dB": an equalizer band's gain, in words (a half step shows its half). */
fun gainWords(db: Float): String {
    val whole = db == Math.rint(db.toDouble()).toFloat()
    val number = if (whole) "%.0f".format(db) else "%.1f".format(db)
    val signed = if (db > 0) "+$number" else number
    return "$signed dB"
}

/** A band's gain after one step up or down (half a decibel, as dragging does), kept between -[max] and [max]. */
fun gainStep(db: Float, up: Boolean, max: Float, step: Float = 0.5f): Float = (db + if (up) step else -step).coerceIn(-max, max)

/** The progress line as a slider for a screen reader: its name, where it is in words, and a way to move it by a step. */
fun Modifier.seekSemantics(fraction: Float, positionMs: Long, durationMs: Long, locked: Boolean, onSeek: (Float) -> Unit): Modifier = semantics {
    contentDescription = tr("Seek")
    stateDescription = seekWords(positionMs, durationMs)
    progressBarRangeInfo = ProgressBarRangeInfo(fraction.coerceIn(0f, 1f), 0f..1f)
    // A party member's line is the DJ's: it says so rather than moving.
    setProgress { target -> if (locked || durationMs <= 0) false else { onSeek(target.coerceIn(0f, 1f)); true } }
    if (!locked && durationMs > 0) {
        customActions = listOf(
            CustomAccessibilityAction(tr("Rewind 5 s")) { onSeek(seekStep(fraction, durationMs, forward = false)); true },
            CustomAccessibilityAction(tr("Forward 5 s")) { onSeek(seekStep(fraction, durationMs, forward = true)); true },
        )
    }
}

/** One equalizer band as a slider: its frequency, its gain in words and one step up or down. */
fun Modifier.bandSemantics(label: String, gain: Float, max: Float, set: (Float) -> Unit): Modifier = semantics {
    contentDescription = label
    stateDescription = gainWords(gain)
    progressBarRangeInfo = ProgressBarRangeInfo(gain.coerceIn(-max, max), -max..max, steps = (max * 4).toInt() - 1)
    setProgress { target -> set(Math.round(target.coerceIn(-max, max) * 2f) / 2f); true }
    customActions = listOf(
        CustomAccessibilityAction(tr("Louder")) { set(gainStep(gain, up = true, max = max)); true },
        CustomAccessibilityAction(tr("Quieter")) { set(gainStep(gain, up = false, max = max)); true },
    )
}

/** A queue row's actions for a screen reader, which cannot drag its handle: move it one place up or down. */
fun Modifier.queueRowActions(index: Int, count: Int, locked: Boolean, move: (from: Int, to: Int) -> Unit): Modifier = semantics {
    if (locked) return@semantics
    val actions = mutableListOf<CustomAccessibilityAction>()
    if (index > 0) actions += CustomAccessibilityAction(tr("Move up in the queue")) { move(index, index - 1); true }
    if (index < count - 1) actions += CustomAccessibilityAction(tr("Move down in the queue")) { move(index, index + 1); true }
    customActions = actions
}
