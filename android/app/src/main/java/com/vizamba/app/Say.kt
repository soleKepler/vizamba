package com.vizamba.app

import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf

enum class NoticeKind { Info, Done, Problem }

/** A short notice: its words, its kind and, when something can be done about it, one button (UNDO, OPEN...). */
/** With a second button (`other`) the two stand under the words; one that `stays` waits for an answer instead of running out. */
class Notice(val id: Long, val words: String, val kind: NoticeKind, val action: Pair<String, () -> Unit>?, val other: Pair<String, () -> Unit>? = null, val stays: Boolean = false, val lasts: Int = Se.Motion.Notice) {
    /** What is left (1 to 0) of its time; kept here because the notice can move from the page to the full player and back. */
    val left = mutableFloatStateOf(1f)
}

/**
 * Short notices from anywhere in the app (a failure, a result). As on the desktop there is one on screen at a time and the newest
 * replaces the one before it, so nothing shows up long after it happened.
 */
object Say {
    val current = mutableStateOf<Notice?>(null)
    private var counter = 0L

    fun it(text: String, kind: NoticeKind = NoticeKind.Info, action: Pair<String, () -> Unit>? = null, lasts: Int = Se.Motion.Notice) {
        if (text.isBlank()) return
        current.value = Notice(++counter, text, kind, action, lasts = lasts)
    }

    /** A question that stays until it is answered; returns its id. */
    fun ask(text: String, action: Pair<String, () -> Unit>?, other: Pair<String, () -> Unit>): Long {
        current.value = Notice(++counter, text, NoticeKind.Problem, action, other, stays = true)
        return counter
    }

    /** News with two answers that runs out by itself after `lasts` ms, shown over the full player too; returns its id. */
    fun offer(text: String, lasts: Int, action: Pair<String, () -> Unit>, other: Pair<String, () -> Unit>): Long {
        current.value = Notice(++counter, text, NoticeKind.Info, action, other, lasts = lasts)
        return counter
    }

    fun clear() { current.value = null }
}
