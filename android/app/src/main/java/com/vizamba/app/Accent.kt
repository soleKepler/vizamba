package com.vizamba.app

import android.content.Context
import android.graphics.Bitmap
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import coil.Coil
import coil.request.ImageRequest
import coil.request.SuccessResult
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

suspend fun dominant(context: Context, cover: CoverRef): Color? = withContext(Dispatchers.IO) {
    // The same key as the cover on screen: the address carries a new token each time, the stored file does not.
    val request = ImageRequest.Builder(context).data(cover).diskCacheKey("cover:${cover.id}:${cover.px}").size(128).allowHardware(false).build()
    val bitmap: Bitmap = ((Coil.imageLoader(context).execute(request) as? SuccessResult)?.drawable as? android.graphics.drawable.BitmapDrawable)?.bitmap ?: return@withContext null
    val pixels = IntArray(bitmap.width * bitmap.height)
    bitmap.getPixels(pixels, 0, bitmap.width, 0, 0, bitmap.width, bitmap.height)
    Native.accent(pixels, bitmap.width, bitmap.height).takeIf { it != 0 }?.let { Color(it) }
}

/** The colour of the playing cover, as read from it; null before the first. */
object Accents {
    val cover = mutableStateOf<Color?>(null)

    /** The accent in a theme: the cover's, made to show on its background, while the accent follows the cover; else the theme's. */
    fun shown(theme: Pal): Color {
        val c = cover.value
        return when {
            c == null || !Settings.accentFromCover.value -> theme.accent
            theme == VizambaPal -> c
            else -> shownOn(c, theme.base)
        }
    }
}

/**
 * Follows the playing song's cover: the accent crossfades to its colour (`motion.accent`, 800 ms). A song `without` one gives the
 * light grey a grey cover gives, so it never wears the colour of the song before it.
 */
@Composable
fun AccentFollows(context: Context, cover: CoverRef?, without: Boolean) {
    LaunchedEffect(cover, without) {
        if (cover == null && without) {
            // A song's cover may be told a moment after the song.
            kotlinx.coroutines.delay(Se.Motion.State.toLong())
            Accents.cover.value = VizambaPal.secondary
            Widgets.setAccent(context.applicationContext, VizambaPal.secondary.toArgb())
        } else if (cover != null) dominant(context, cover)?.let { Accents.cover.value = it; Widgets.setAccent(context.applicationContext, it.toArgb()) }
    }
    val shown by animateColorAsState(Accents.shown(Themes.now), seTween(Se.Motion.Accent, androidx.compose.animation.core.FastOutSlowInEasing), label = "accent")
    // Read while composing, so that every frame of the crossfade comes through here and the accent reaches its colour.
    val now = shown
    // Everything in the accent is made anew for each of its steps, so it takes one every other frame or so, never each.
    val end = Accents.shown(Themes.now)
    val last = androidx.compose.runtime.remember { longArrayOf(0L) }
    SideEffect {
        val t = android.os.SystemClock.uptimeMillis()
        if (now == end || t - last[0] >= Se.Motion.QuickBeat) { Se.accent.value = now; last[0] = t }
    }
}
