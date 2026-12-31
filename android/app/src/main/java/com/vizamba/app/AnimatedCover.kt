package com.vizamba.app

import android.content.Context
import android.graphics.ImageDecoder
import android.graphics.drawable.AnimatedImageDrawable
import android.graphics.drawable.Drawable
import android.widget.ImageView
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

/** The limits, as `vizamba_core::animcover` has them. */
object AnimLimits {
    const val MaxBytes = 10L * 1024 * 1024
    const val MaxSourceFrames = 240
    const val MaxSourceSide = 2048
    const val MaxSourcePixels = 4L * 1024 * 1024
    const val MaxFrameSide = 512
    const val ProbeBytes = 32
}

enum class AnimKind { Gif, Webp }

/** Why a file is not shown moving: every one of them leaves the ordinary still cover. */
enum class AnimRefusal { NotAnimated, TooLarge, TooManyFrames, TooManyPixels }

/** What a file says about itself: its size and the delay of every frame in milliseconds, as written. */
data class AnimScan(val kind: AnimKind, val width: Int, val height: Int, val delaysMs: List<Int>) {
    val frames get() = delaysMs.size
}

private fun le16(b: ByteArray, at: Int): Int? = if (at >= 0 && at + 1 < b.size) (b[at].toInt() and 0xFF) or ((b[at + 1].toInt() and 0xFF) shl 8) else null
private fun le24(b: ByteArray, at: Int): Int? = le16(b, at)?.let { lo -> if (at + 2 < b.size) lo or ((b[at + 2].toInt() and 0xFF) shl 16) else null }
private fun le32(b: ByteArray, at: Int): Long? = le24(b, at)?.let { lo -> if (at + 3 < b.size) lo.toLong() or ((b[at + 3].toLong() and 0xFF) shl 24) else null }
private fun starts(b: ByteArray, text: String, at: Int = 0): Boolean = b.size >= at + text.length && text.indices.all { b[at + it] == text[it].code.toByte() }

private fun isGif(b: ByteArray) = starts(b, "GIF87a") || starts(b, "GIF89a")
private fun isWebp(b: ByteArray) = b.size >= 12 && starts(b, "RIFF") && starts(b, "WEBP", 8)

/** Could the first bytes be an animated file: a GIF (only its whole body says how many frames), or a WebP whose header says it moves. */
fun couldBeAnimated(head: ByteArray): Boolean = isGif(head) || (isWebp(head) && head.size >= 21 && starts(head, "VP8X", 12) && head[20].toInt() and 0x02 != 0)

/** Reads a file's frames and sizes from its container. Nothing is decoded; counting stops one frame past the limit. */
fun scanAnimated(b: ByteArray): AnimScan? = when {
    isGif(b) -> scanGif(b)
    isWebp(b) -> scanWebp(b)
    else -> null
}

private fun skipSubBlocks(b: ByteArray, from: Int): Int? {
    var at = from
    while (true) {
        val n = (b.getOrNull(at) ?: return null).toInt() and 0xFF
        at += 1 + n
        if (n == 0) return at
    }
}

private fun scanGif(b: ByteArray): AnimScan? {
    val width = le16(b, 6) ?: return null
    val height = le16(b, 8) ?: return null
    val packed = (b.getOrNull(10) ?: return null).toInt() and 0xFF
    var at = 13 + if (packed and 0x80 != 0) 3 shl ((packed and 7) + 1) else 0
    val delays = ArrayList<Int>()
    var next = 0
    while (true) {
        when ((b.getOrNull(at) ?: return null).toInt() and 0xFF) {
            0x2C -> {
                val local = (b.getOrNull(at + 9) ?: return null).toInt() and 0xFF
                at += 10 + (if (local and 0x80 != 0) 3 shl ((local and 7) + 1) else 0) + 1
                at = skipSubBlocks(b, at) ?: return null
                delays.add(next * 10)
                next = 0
                if (delays.size > AnimLimits.MaxSourceFrames) break
            }
            0x21 -> {
                if ((b.getOrNull(at + 1) ?: return null).toInt() and 0xFF == 0xF9 && ((b.getOrNull(at + 2) ?: return null).toInt() and 0xFF) >= 4) next = le16(b, at + 4) ?: return null
                at = skipSubBlocks(b, at + 2) ?: return null
            }
            0x3B -> break
            else -> return null
        }
    }
    return AnimScan(AnimKind.Gif, width, height, delays)
}

private fun scanWebp(b: ByteArray): AnimScan? {
    var width = 0
    var height = 0
    var animated = false
    val delays = ArrayList<Int>()
    var at = 12
    while (at + 8 <= b.size) {
        val size = le32(b, at + 4) ?: return null
        val body = at + 8
        when {
            starts(b, "VP8X", at) -> {
                animated = ((b.getOrNull(body) ?: return null).toInt() and 0x02) != 0
                width = (le24(b, body + 4) ?: return null) + 1
                height = (le24(b, body + 7) ?: return null) + 1
            }
            starts(b, "ANMF", at) -> {
                delays.add(le24(b, body + 12) ?: return null)
                if (delays.size > AnimLimits.MaxSourceFrames) break
            }
            starts(b, "VP8 ", at) && width == 0 -> {
                width = (le16(b, body + 6) ?: return null) and 0x3FFF
                height = (le16(b, body + 8) ?: return null) and 0x3FFF
            }
            starts(b, "VP8L", at) && width == 0 -> {
                val bits = le32(b, body + 1) ?: return null
                width = ((bits and 0x3FFF) + 1).toInt()
                height = (((bits shr 14) and 0x3FFF) + 1).toInt()
            }
        }
        // Chunks are padded to an even length.
        val next = body.toLong() + size + (size and 1)
        if (next > Int.MAX_VALUE) return null
        at = next.toInt()
    }
    if (!animated) delays.clear()
    return AnimScan(AnimKind.Webp, width, height, delays)
}

/** Judged before anything is decoded; null is fine. */
fun judgeAnimated(len: Long, scan: AnimScan): AnimRefusal? = when {
    len > AnimLimits.MaxBytes -> AnimRefusal.TooLarge
    scan.frames < 2 -> AnimRefusal.NotAnimated
    scan.frames > AnimLimits.MaxSourceFrames -> AnimRefusal.TooManyFrames
    scan.width <= 0 || scan.height <= 0 || scan.width > AnimLimits.MaxSourceSide || scan.height > AnimLimits.MaxSourceSide || scan.width.toLong() * scan.height > AnimLimits.MaxSourcePixels -> AnimRefusal.TooManyPixels
    else -> null
}

/** The size the frames are decoded at: the file's own, shrunk (keeping its shape) so that neither side passes `MaxFrameSide`. */
fun animFrameSize(width: Int, height: Int): Pair<Int, Int> {
    val longest = maxOf(width, height, 1)
    if (longest <= AnimLimits.MaxFrameSide) return maxOf(width, 1) to maxOf(height, 1)
    fun scale(side: Int) = maxOf(((side.toLong() * AnimLimits.MaxFrameSide + longest / 2) / longest).toInt(), 1)
    return scale(width) to scale(height)
}

/** May a cover move now: the switch is on, and so are our Animations and Android's own ("remove animations" stops it). */
fun animatedCoverAllowed(on: Boolean, ours: Boolean, system: Float): Boolean = on && motionMillis(1, ours, system) > 0

fun serverCoverId(id: String?): String? =
    id?.takeIf { it.isNotEmpty() && !isLocal(it) && '/' !in it && '\\' !in it && "://" !in it && !it.startsWith("file") }

/** Fetching and keeping the animated pictures. */
object AnimatedCovers {
    /** The file kept for a cover id, if it is animated and within the limits; null: it stays still. Off the main thread. */
    fun file(context: Context, id: String): File? {
        if (serverCoverId(id) == null) return null
        val dir = File(context.cacheDir, "animcovers").apply { mkdirs() }
        val stem = id.replace(Regex("[^A-Za-z0-9._-]"), "_")
        val kept = File(dir, "$stem.anim")
        val still = File(dir, "$stem.still")
        if (kept.exists() && check(kept)) return kept
        if (still.exists()) return null
        // On mobile data with covers kept to Wi-Fi, an original is not asked for (a stored one still shows).
        if (OfflinePrefs.now.value.coversWifi && Net.metered) return null
        val url = Library.cover(id, 0).takeIf { it.isNotEmpty() } ?: return null
        return when (val answer = runCatching { fetch(url) }.getOrDefault(Answer.NoAnswer)) {
            is Answer.Moves -> kept.apply { writeBytes(answer.bytes) }.takeIf { check(it) }
            // Remembered, so the next visit to this album costs nothing.
            Answer.Still -> { still.writeBytes(ByteArray(0)); null }
            // A failed ask leaves no mark: it is asked again the next time.
            Answer.NoAnswer -> null
        }
    }

    /** What the server said: an animated picture, an ordinary (or too big) one, or nothing that could be used. */
    private sealed interface Answer {
        class Moves(val bytes: ByteArray) : Answer
        object Still : Answer
        object NoAnswer : Answer
    }

    private fun check(file: File): Boolean {
        if (file.length() > AnimLimits.MaxBytes) return false
        val scan = runCatching { scanAnimated(file.readBytes()) }.getOrNull() ?: return false
        return judgeAnimated(file.length(), scan) == null
    }

    /** The first bytes decide, so a still picture costs a few. */
    private fun fetch(url: String): Answer {
        val request = okhttp3.Request.Builder().url(url).build()
        VizambaApp.http.newCall(request).execute().use { response ->
            if (!response.isSuccessful) return Answer.NoAnswer
            val body = response.body ?: return Answer.NoAnswer
            if (body.contentLength() > AnimLimits.MaxBytes) return Answer.Still
            val out = java.io.ByteArrayOutputStream()
            val chunk = ByteArray(8192)
            var decided = false
            val source = body.byteStream()
            while (true) {
                val n = source.read(chunk)
                if (n < 0) break
                if (out.size() + n > AnimLimits.MaxBytes) return Answer.Still
                out.write(chunk, 0, n)
                if (!decided && out.size() >= AnimLimits.ProbeBytes) {
                    if (!couldBeAnimated(out.toByteArray())) return Answer.Still
                    decided = true
                }
            }
            val all = out.toByteArray()
            return if (decided && scanAnimated(all)?.let { judgeAnimated(all.size.toLong(), it) } == null) Answer.Moves(all) else Answer.Still
        }
    }
}

/**
 * The moving cover, drawn over the still one that stands under it (so the still shows at once, and stays if the file is not
 * animated, is over a limit, or cannot be had). Nothing is drawn while the switch is off or things may not move.
 */
@Composable
fun AnimatedCoverOverlay(id: String?, shape: androidx.compose.ui.graphics.Shape, modifier: Modifier = Modifier.fillMaxSize()) {
    val allowed = animatedCoverAllowed(Settings.animatedCovers.value, Settings.animations.value, Settings.systemScale.floatValue)
    if (!allowed || serverCoverId(id) == null) return
    id ?: return
    val context = LocalContext.current
    val drawable by produceState<Drawable?>(null, id) {
        value = withContext(Dispatchers.IO) {
            // (A full disk is no reason to end the app over a picture.)
            val file = runCatching { AnimatedCovers.file(context, id) }.getOrNull() ?: return@withContext null
            runCatching {
                ImageDecoder.decodeDrawable(ImageDecoder.createSource(file)) { decoder, info, _ ->
                    // Frames are decoded at the capped size, never the file's own.
                    val (w, h) = animFrameSize(info.size.width, info.size.height)
                    decoder.setTargetSize(w, h)
                }
            }.getOrNull()
        }
    }
    val moving = drawable as? AnimatedImageDrawable ?: return
    DisposableEffect(moving) {
        moving.repeatCount = AnimatedImageDrawable.REPEAT_INFINITE
        moving.start()
        onDispose { moving.stop() }
    }
    AndroidView(
        factory = { ImageView(it).apply { scaleType = ImageView.ScaleType.CENTER_CROP } },
        update = { it.setImageDrawable(moving) },
        modifier = modifier.clip(shape),
    )
}
