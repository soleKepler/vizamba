package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The lyrics maths is the desktop app's (`karaoke.rs`, `sung_progress`, `sweep_weights`, `current_lyric_line`). */
class LyricsTest {
    private val plain = LyricLine(1000, "hello world", emptyList())

    @Test
    fun nothingIsSungBeforeTheLineStarts() {
        assertEquals(0f, sungProgress(plain, 3000, 500)!!, 0f)
    }

    @Test
    fun aLineWithoutWordTimesIsEstimatedFromItsSyllables() {
        // "hello world": 3 syllables of 220 ms, in a 2000 ms window of which at least 70% is sung: 1400 ms.
        assertEquals(660L, estimateMs("hello world"))
        assertEquals(0.5f, sungProgress(plain, 3000, 1700)!!, 0.001f)
        assertEquals(1f, sungProgress(plain, 3000, 3500)!!, 0f)
    }

    @Test
    fun wordTimesFillWordByWord() {
        val line = LyricLine(1000, "one two three", listOf(WordTime(1000, 0), WordTime(1500, 4), WordTime(2000, 8)))
        assertEquals(0f, sungProgress(line, 3000, 1000)!!, 0f)
        assertEquals(1.5f / 13f, sungProgress(line, 3000, 1250)!!, 0.01f) // half of "one"
        assertEquals(4f / 13f, sungProgress(line, 3000, 1500)!!, 0.01f)
        assertEquals(1f, sungProgress(line, 3000, 4000)!!, 0f)
    }

    @Test
    fun aLineWithoutATimeIsNeverFilled() {
        assertNull(sungProgress(LyricLine(null, "plain", emptyList()), null, 10_000))
    }

    @Test
    fun theFillHasASoftEdge() {
        assertEquals(0 to emptyList<Float>(), sweepWeights(10, 0f, 4f))
        assertEquals(10 to emptyList<Float>(), sweepWeights(10, 1f, 4f))
        val (full, blend) = sweepWeights(10, 0.5f, 4f)
        assertTrue(full in 1..9 && blend.isNotEmpty() && blend.all { it in 0f..1f })
    }

    @Test
    fun anEmptyLineIsNeverTheCurrentOne() {
        val lines = listOf(LyricLine(1000, "a", emptyList()), LyricLine(2000, "", emptyList()), LyricLine(3000, "b", emptyList()))
        assertNull(currentLine(lines, 500))
        assertEquals(0, currentLine(lines, 2500))
        assertEquals(2, currentLine(lines, 3500))
    }

    /** Only the lines in sight and a few beyond are laid out: at the ends of the song the view stands still, so there it takes twice as many to one side. */
    @Test
    fun onlyTheLinesAroundTheSungOneAreLaidOut() {
        assertEquals(14..26, lyricWindow(20, 60, 6))
        assertEquals(0..12, lyricWindow(0, 60, 6))
        assertEquals(47..59, lyricWindow(59, 60, 6))
        assertEquals(0..4, lyricWindow(2, 5, 6))
        assertEquals(0..0, lyricWindow(0, 1, 6))
    }
}
