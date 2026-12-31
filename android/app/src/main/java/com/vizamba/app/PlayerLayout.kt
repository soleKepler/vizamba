package com.vizamba.app

/** `cover` high, `under` left under the name box; `small`: there is no room for a cover worth the name, so the small card stands instead. */
data class PlayerRoom(val cover: Float, val under: Float, val small: Boolean)

/** `fixed` is what the header, the box, the progress line and the panel take together; a cover less than `least` high is not shown. */
fun playerRoom(width: Float, height: Float, fixed: Float, least: Float): PlayerRoom {
    val left = (height - fixed).coerceAtLeast(0f)
    if (left < minOf(least, width)) return PlayerRoom(0f, left, true)
    val cover = minOf(width, left)
    return PlayerRoom(cover, left - cover, false)
}

/** What the player's header has room for: its words, and how wide the visualizer's drop-down is there (0: not shown). */
data class HeadRoom(val words: Boolean, val pick: Float)

/** `icons` at the header's end, a close button where it `closes`; in a `party` the way to its page keeps its place. */
fun headRoom(width: Float, icons: Int, closes: Boolean, party: Boolean, picks: Boolean): HeadRoom {
    val target = Se.Target.value
    val gap = Se.xs.value
    // What the sides, the icons and the way out leave.
    val left = width - 2 * gap - icons * (target + gap) - if (closes) target + gap else gap
    val pick = if (picks) (left - gap - if (party) target else 0f).coerceIn(target, Se.Viz.PickW.value) else 0f
    val words = left - (if (picks) pick + gap else 0f)
    return HeadRoom(words >= Se.Size.ModeName.value, pick)
}

/** How many lines of the song, each `line` high, fit under the box in `room` with `air` round them: one or two, none under `least`. */
fun underLines(room: Float, least: Float, line: Float, air: Float): Int = if (room < least) 0 else ((room - air) / line).toInt().coerceIn(1, 2)

/** What the player shows under its cover, where a phone has the room. */
enum class UnderCover(val stored: String) { Lyrics("lyrics"), Next("next") }

/** The saved choice; what was never chosen or is not known is Lyrics. */
fun underCoverOf(stored: String?): UnderCover = UnderCover.values().firstOrNull { it.stored == stored } ?: UnderCover.Lyrics

/** Whole seconds left of the pause between two songs, never 0 while it runs; null when none runs. */
fun pauseSeconds(leftMs: Long): Int? = if (leftMs < 0) null else ((leftMs + 999) / 1000).toInt().coerceAtLeast(1)
