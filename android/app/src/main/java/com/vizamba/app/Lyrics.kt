package com.vizamba.app

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.media3.session.MediaController
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

// The lyrics animation is the desktop app's (`ui::theme::lyrics`, `karaoke.rs`, `lyrics_view_in` in main.rs), line for line.
private const val FEATHER_CHARS = 4f
private const val LAST_LINE_MS = 4000L
private const val LAST_WORD_MS = 2000L
private const val SYLLABLE_MS = 220L
private const val WIDE_CHAR_MS = 200L
private const val CLOSE_LINE_MS = 8000L
private const val CLOSE_LINE_SHARE = 70L
/** Lines fade out towards the top and bottom edge over this many lines (`LYRICS_FADE_LINES_FULL`). */
private const val FADE_LINES = 3f

private fun isWide(c: Char): Boolean = c.code in 0x1100..0x11FF || c.code in 0x2E80..0xA4CF || c.code in 0xAC00..0xD7AF || c.code in 0xF900..0xFAFF || c.code in 0xFE30..0xFE4F || c.code in 0xFF00..0xFF60
private fun hasVowels(c: Char): Boolean = c.code < 128 || c.code in 0xC0..0x24F || c.code in 0x370..0x3FF || c.code in 0x400..0x52F
private fun isConsonantScript(c: Char): Boolean = !hasVowels(c) && c.isLetter()
private fun isVowel(c: Char): Boolean = "aeiouyàáâãäåæèéêëìíîïòóôõöøùúûüýÿœāēīōūăĕĭŏŭαεηιουωάέήίόύώаеёиоуыэюяіїє".contains(c.lowercaseChar())

/** How long a line takes to sing, guessed from its syllables (`karaoke::estimate_ms`). */
fun estimateMs(text: String): Long {
    var syllables = 0L
    var wide = 0L
    var other = 0L
    for (word in text.split(Regex("\\s+")).filter { it.isNotEmpty() }) {
        var inVowels = false
        var found = false
        var letters = false
        for (c in word) {
            if (isWide(c) && c.isLetterOrDigit()) {
                wide++
                inVowels = false
                continue
            }
            if (!c.isLetterOrDigit()) {
                inVowels = false
                continue
            }
            letters = true
            if (!hasVowels(c)) {
                if (!isConsonantScript(c)) {
                    inVowels = false
                    continue
                }
                other++
                inVowels = false
                found = true
                continue
            }
            val vowel = isVowel(c)
            if (vowel && !inVowels) {
                syllables++
                found = true
            }
            inVowels = vowel
        }
        if (letters && !found) syllables++
    }
    return max(syllables * SYLLABLE_MS + wide * WIDE_CHAR_MS + other * SYLLABLE_MS / 2, SYLLABLE_MS)
}

/** Where a line's singing window ends: the next line's start, or a guess for the last line. */
fun windowEnd(start: Long, nextStart: Long?, text: String): Long =
    if (nextStart != null && nextStart > start) nextStart else start + max(estimateMs(text) * 2, LAST_LINE_MS)

fun estimatedProgress(start: Long, end: Long, now: Long, text: String): Float {
    val window = max(end - start, 1L)
    var sing = estimateMs(text)
    if (window <= CLOSE_LINE_MS) sing = max(sing, window * CLOSE_LINE_SHARE / 100)
    sing = min(sing, window)
    return ((now - start).toFloat() / sing).coerceIn(0f, 1f)
}

/** How much of a line is sung at `now`, 0 to 1: word by word when the lyrics carry word times, else estimated (`sung_progress`). */
fun sungProgress(line: LyricLine, nextStart: Long?, now: Long): Float? {
    val start = line.startMs ?: return null
    val n = line.text.length
    if (n == 0) return null
    if (line.words.isNotEmpty()) {
        fun at(w: WordTime) = min(w.atChar, n)
        val k = line.words.indexOfLast { it.atMs <= now }
        if (k < 0) return 0f
        val word = line.words[k]
        val from = at(word)
        val upto = max(line.words.getOrNull(k + 1)?.let(::at) ?: n, from)
        val to = from + line.text.substring(from, upto).trimEnd().length
        val ends = line.words.getOrNull(k + 1)?.atMs
            ?: nextStart?.takeIf { it > word.atMs }?.let { min(it, word.atMs + LAST_WORD_MS) }
            ?: (word.atMs + LAST_WORD_MS)
        val through = ((now - word.atMs).toFloat() / max(ends - word.atMs, 1L)).coerceIn(0f, 1f)
        return ((from + (to - from) * through) / n).coerceIn(0f, 1f)
    }
    val end = windowEnd(start, nextStart, line.text)
    return estimatedProgress(start, end, now, line.text)
}

/** The soft edge of the fill: how many characters are fully sung, and how far each of the next few is (`sweep_weights`). */
fun sweepWeights(n: Int, progress: Float, feather: Float): Pair<Int, List<Float>> {
    val head = progress.coerceIn(0f, 1f) * (n + feather)
    fun weight(i: Int) = ((head - i) / feather).coerceIn(0f, 1f)
    val full = (0 until n).takeWhile { weight(it) >= 1f }.size
    val blend = (full until n).map(::weight).takeWhile { it > 0f }
    return full to blend
}

/**
 * The line that is current at `now`, if any: before the first timed line there is none. An empty line (a gap between verses) is
 * never the current one: the line before it stays (`current_lyric_line`).
 */
fun currentLine(lines: List<LyricLine>, now: Long): Int? {
    val last = lines.indexOfLast { (it.startMs ?: Long.MAX_VALUE) <= now }
    if (last < 0) return null
    val same = { i: Int -> lines[i].startMs == lines[last].startMs }
    val blank = { i: Int -> lines[i].text.isBlank() }
    var current = lines.indices.filter(same).firstOrNull { !blank(it) } ?: lines.indices.take(last + 1).firstOrNull(same) ?: last
    while (lines[current].text.isBlank()) {
        if (current == 0) return null
        current--
    }
    return current
}

private fun smoothstep(x: Float): Float {
    val t = x.coerceIn(0f, 1f)
    return t * t * (3f - 2f * t)
}

@Composable
fun LyricsView(lyrics: Lyrics?, loaded: Boolean, controller: MediaController?, songId: String) {
    if (lyrics == null) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text(if (!loaded) tr("Looking for lyrics…") else tr(noLyricsWords(songId, Settings.lrclib.value)), style = Se.Body.copy(color = Se.Secondary, textAlign = TextAlign.Center), modifier = Modifier.padding(Se.l))
        }
        return
    }
    if (!lyrics.synced) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(vertical = Se.xl), verticalArrangement = Arrangement.spacedBy(Se.l)) {
            // Words without times are read at one's own pace: start-aligned, like a page.
            for (line in lyrics.lines) Text(line.text, style = Se.Title, modifier = Modifier.fillMaxWidth())
        }
        return
    }
    // Built anew for each song: kept lyrics can arrive before the empty state between two songs was ever drawn, and the lines
    // would go on with the place and the heights of the song before.
    androidx.compose.runtime.key(lyrics) { SyncedLyrics(lyrics, controller) }
}

/** When the line after the `i`th one starts, past any that start with it; null when none follows. */
fun nextStart(lines: List<LyricLine>, i: Int): Long? =
    lines.drop(i + 1).firstNotNullOfOrNull { l -> l.startMs?.takeIf { it > (lines[i].startMs ?: Long.MIN_VALUE) } }

/** A line as far as it is sung at `now`: the sung characters in `colour`, a soft edge of a few, and the rest in `ahead`. */
fun sungText(line: LyricLine, nextStart: Long?, now: Long, colour: Color, ahead: Color): AnnotatedString {
    val progress = sungProgress(line, nextStart, now) ?: return AnnotatedString(line.text)
    val (full, blend) = sweepWeights(line.text.length, progress, FEATHER_CHARS)
    return buildAnnotatedString {
        pushStyle(SpanStyle(color = colour)); append(line.text.substring(0, full)); pop()
        blend.forEachIndexed { k, w ->
            pushStyle(SpanStyle(color = mix(ahead, colour, w))); append(line.text[full + k].toString()); pop()
        }
        pushStyle(SpanStyle(color = ahead)); append(line.text.substring(full + blend.size)); pop()
    }
}

/** The lines laid out while line `at` of `count` is sung: `many` to each side, and as many in all where the view stands still at an end. */
fun lyricWindow(at: Int, count: Int, many: Int): IntRange {
    val from = (at - many).coerceAtMost(count - 1 - 2 * many).coerceAtLeast(0)
    return from..(at + many).coerceAtLeast(2 * many).coerceAtMost(count - 1)
}

@Composable
private fun SyncedLyrics(lyrics: Lyrics, controller: MediaController?) {
    val lines = lyrics.lines
    // The line position `p` glides towards the current line (fast at first, settling softly); after a long jump it catches up at once.
    val p = remember(lyrics) { mutableFloatStateOf((currentLine(lines, controller?.currentPosition ?: 0L) ?: 0).toFloat().coerceAtLeast(0f)) }
    val now = remember(lyrics) { mutableLongStateOf(controller?.currentPosition ?: 0L) }

    LaunchedEffect(lyrics, controller) {
        var last = 0L
        while (true) {
            val t = withFrameNanos { it }
            val dt = if (last == 0L) 0f else (t - last) / 1e9f
            last = t
            val position = controller?.currentPosition ?: 0L
            // (The words are laid out anew for every step of their fill; the gliding stays at the screen's own rate.)
            if (abs(position - now.longValue) >= Se.Motion.QuickBeat) now.longValue = position
            val target = (currentLine(lines, position) ?: -1).toFloat().coerceAtLeast(0f)
            var d = target - p.floatValue
            if (abs(d) > 3f) p.floatValue = target - Math.signum(d) * 2f
            d = target - p.floatValue
            if (!moves() || abs(d) < 0.002f) {
                p.floatValue = target
                // Nothing glides: no frame is asked for until the fill takes its next step.
                last = 0L
                delay(untilBeat(android.os.SystemClock.uptimeMillis(), Se.Motion.QuickBeat))
            } else p.floatValue += d * (1f - exp(-dt * 7f))
        }
    }

    BoxWithConstraints(Modifier.fillMaxSize().clipToBounds()) {
        val area = constraints.maxHeight.toFloat()
        val density = LocalDensity.current
        val gap = with(density) { Se.l.toPx() }
        // A place under three lines high takes smaller words, so that a line of two rows still fits in it.
        val low = area < with(density) { Se.LyricsLine.toPx() } * 3f
        val face = if (low) Se.Subtitle.copy(lineHeight = Se.LyricsLineSmall) else Se.Display.copy(lineHeight = Se.LyricsLine)
        val slot = with(density) { face.lineHeight.toPx() } + gap
        val laid by remember(lyrics, area, slot) { derivedStateOf { lyricWindow(p.floatValue.roundToInt().coerceIn(lines.indices), lines.size, ceil(area / slot / 2f).toInt() + 2) } }
        val window = laid
        Layout({ for (i in window) key(i) { SyncedLine(lines, i, { p.floatValue }, { now.longValue }, face, controller) } }, Modifier.fillMaxSize()) { parts, room ->
            val placed = parts.map { it.measure(Constraints.fixedWidth(room.maxWidth)) }
            val tops = FloatArray(placed.size)
            var total = 0f
            placed.forEachIndexed { k, line -> tops[k] = total; total += line.height + gap }
            fun centre(k: Int) = tops[k] + placed[k].height / 2f
            // Where the view is, from the top of the first line laid out: centred on the gliding line.
            fun viewTop(): Float {
                val at = (p.floatValue - window.first).coerceIn(0f, (placed.size - 1).toFloat())
                val k = at.toInt()
                val followed = centre(k) + (centre(min(k + 1, placed.size - 1)) - centre(k)) * (at - k) - area / 2f
                // The first line of the song keeps a gap above it, as the last keeps one below.
                val under = if (window.last == lines.size - 1) min(followed, max(total - area, -gap)) else followed
                return if (window.first == 0) max(under, -gap) else under
            }
            // Lines fade out towards the top and bottom edge (3 lines deep); the active line never fades.
            val zone = FADE_LINES * total / placed.size
            layout(room.maxWidth, room.maxHeight) {
                placed.forEachIndexed { k, line ->
                    val i = window.first + k
                    line.placeWithLayer(0, 0) {
                        val top = viewTop()
                        val middle = centre(k) - top
                        translationY = tops[k] - top
                        alpha = 1f - (1f - min(middle, area - middle) / zone).coerceIn(0f, 1f) * (1f - smoothstep(1f - abs(i - p.floatValue)))
                        // Words do not overlap, so each is drawn fainter instead of the line first being drawn beside the screen.
                        compositingStrategy = CompositingStrategy.ModulateAlpha
                    }
                }
            }
        }
    }
}

/** One line of [SyncedLyrics]. It alone hears of the time, and only while it is the one that is sung. */
@Composable
private fun SyncedLine(lines: List<LyricLine>, i: Int, p: () -> Float, now: () -> Long, face: TextStyle, controller: MediaController?) {
    val line = lines[i]
    val next = remember(lines, i) { nextStart(lines, i) }
    val focus by remember(i) { derivedStateOf { smoothstep(1f - abs(i - p())) } }
    val resting = Se.Secondary
    val colour = mix(resting, Se.Accent, focus)
    Text(
        if (focus > 0f) sungText(line, next, now(), colour, mix(resting, Se.Primary, focus)) else remember(line) { AnnotatedString(line.text) },
        style = face.copy(color = colour, fontWeight = FontWeight.Bold, textAlign = TextAlign.Start),
        modifier = Modifier.fillMaxWidth().clickable(enabled = line.startMs != null) { line.startMs?.let { if (!DjLock.refuse()) controller?.seekTo(it) } },
    )
}
