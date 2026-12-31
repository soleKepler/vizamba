package com.vizamba.app

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import coil.compose.AsyncImage

/* Covers: where they come from and how they are drawn. */

/** Is a picture `side` pixels wide, made smaller while it was read or not, as sharp as it can be in a place of `need` pixels (null: not known)? */
fun coverSharp(side: Int, sampled: Boolean, need: Int?): Boolean = !sampled || need != null && side >= need

private fun storedCover(context: android.content.Context, cover: CoverRef, need: Int?): android.graphics.Bitmap? {
    val found = coil.Coil.imageLoader(context).memoryCache?.get(coil.memory.MemoryCache.Key(coverKey(cover))) ?: return null
    // (Coil writes down whether it read the picture smaller than it is.)
    val sampled = found.extras["coil#is_sampled"] as? Boolean ?: true
    if (!coverSharp(minOf(found.bitmap.width, found.bitmap.height), sampled, need)) return null
    return found.bitmap
}

/** How a picture of `w` by `h` fills a place without being stretched: its scale, and where its left and top edges lie (what reaches past is cut off evenly). */
fun cropOf(w: Int, h: Int, wide: Float, tall: Float): Triple<Float, Float, Float> {
    val scale = maxOf(wide / w, tall / h)
    return Triple(scale, (wide - w * scale) / 2f, (tall - h * scale) / 2f)
}

/** A picture filling the place, its corners cut by the drawing itself: a list draws many, and a clip around each costs the phone more than the picture. */
private fun Modifier.picture(bitmap: android.graphics.Bitmap, shape: androidx.compose.ui.graphics.Shape): Modifier = drawWithCache {
    val outline = shape.createOutline(size, layoutDirection, this)
    val (scale, left, top) = cropOf(bitmap.width, bitmap.height, size.width, size.height)
    val shader = android.graphics.BitmapShader(bitmap, android.graphics.Shader.TileMode.CLAMP, android.graphics.Shader.TileMode.CLAMP)
    shader.setLocalMatrix(android.graphics.Matrix().apply { setScale(scale, scale); postTranslate(left, top) })
    val brush = androidx.compose.ui.graphics.ShaderBrush(shader)
    onDrawBehind {
        if (bitmap.hasAlpha()) drawOutline(outline, Se.Field)
        drawOutline(outline, brush)
    }
}

/** What a cover is remembered under, in the memory and on the phone. */
fun coverKey(cover: CoverRef) = "cover:${cover.id}:${cover.px}"

/**
 * A cover. The address has a fresh login token every time it is made, so the picture is remembered under the cover's own id and
 * size instead: scrolling back finds it in the cache and asks the server for nothing.
 */
@Composable
fun Cover(cover: CoverRef?, size: androidx.compose.ui.unit.Dp, placeholder: Char = Ph.MUSIC_NOTES, fill: Boolean = false, ink: Color = Se.Muted, shape: androidx.compose.ui.graphics.Shape = coverShape(if (fill) Se.Size.CoverLarge else size)) {
    val context = LocalContext.current
    // One that is in the memory is drawn at once, as it is: nothing is asked for, waited for or made twice.
    val need = if (fill || size == androidx.compose.ui.unit.Dp.Unspecified) null else with(androidx.compose.ui.platform.LocalDensity.current) { size.roundToPx() }
    var shown by remember(cover) { mutableStateOf(false) }
    val stored = remember(cover, need, shown) { cover?.let { storedCover(context, it, need) } }
    if (stored != null) {
        Box((if (fill) Modifier.fillMaxSize() else Modifier.size(size)).picture(stored, shape))
        return
    }
    var loading by remember(cover) { mutableStateOf(cover != null) }
    // A cover that did not come is asked for again on the next round (the app is back, the connection changed).
    val round = CoverRounds.now.intValue
    var asked by remember(cover) { mutableIntStateOf(round) }
    if (!shown && asked != round) asked = round
    Box((if (fill) Modifier.fillMaxSize() else Modifier.size(size)).clip(shape).then(if (loading) Modifier.shimmer() else Modifier.background(Se.Field)), contentAlignment = Alignment.Center) {
        // While the picture is on its way a band sweeps over the tile; if there is none (or it failed) the kind of thing it is shows in a grey tile.
        if (!loading && !shown) Icon(placeholder, ink, if (fill) Se.Size.GlyphCover else size / 2)
        if (cover != null) {
            val request = remember(cover, asked) {
                val key = coverKey(cover)
                coil.request.ImageRequest.Builder(context)
                    .data(cover)
                    .memoryCacheKey(key)
                    .diskCacheKey(key)
                    // Makes this round's request a new one for the picture's loader.
                    .setParameter("round", asked, memoryCacheKey = null)
                    .listener(onError = { _, result -> loading = false; android.util.Log.w("Vizamba", "cover ${cover.id} failed: ${result.throwable}") }, onSuccess = { _, _ -> loading = false; shown = true })
                    .build()
            }
            AsyncImage(model = request, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        }
    }
}

/**
 * A sharper picture of a server's cover, laid over the one that is there once it has come: for a cover as wide as the screen. The
 * picture under it is the one that is kept for listening without a connection; on mobile data nothing larger is asked for.
 */
@Composable
fun SharpCover(id: String?, modifier: Modifier, px: Int = SHARP_PX) {
    if (id == null || OfflinePrefs.now.value.coversWifi && Net.meteredState.value) return
    val context = LocalContext.current
    val request = remember(id, px) { CoverRef(id, px).let { coil.request.ImageRequest.Builder(context).data(it).memoryCacheKey(coverKey(it)).diskCacheKey(coverKey(it)).build() } }
    AsyncImage(model = request, imageLoader = if (px == ORIGINAL_PX) LargeCovers.loader(context) else coil.Coil.imageLoader(context), contentDescription = null, contentScale = ContentScale.Crop, modifier = modifier)
}

/** A cover as wide as a phone's screen. */
const val SHARP_PX = 1024

/** The picture as the server keeps it, whatever its size. */
const val ORIGINAL_PX = 0

/** What the full player asks for (Settings > Kept offline > Images > Original cover in the player). */
fun playerCoverPx(original: Boolean) = if (original) ORIGINAL_PX else SHARP_PX

/** Originals are megabytes each, so they are kept in a place of their own: they never push the lists' small covers out. */
object LargeCovers {
    @Volatile private var made: coil.ImageLoader? = null

    fun loader(context: android.content.Context): coil.ImageLoader = made ?: synchronized(this) {
        made ?: coil.Coil.imageLoader(context).newBuilder()
            .diskCache { coil.disk.DiskCache.Builder().directory(context.applicationContext.cacheDir.resolve("covers-large")).maxSizeBytes(256L * 1024 * 1024).build() }
            .build().also { made = it }
    }
}

data class CoverRef(val id: String, val px: Int, val url: String? = null)

/** Counts the moments a missing cover is worth asking for again. */
object CoverRounds {
    val now = androidx.compose.runtime.mutableIntStateOf(0)
    fun again() { now.intValue++ }
}

internal fun coverOf(id: String?, px: Int): CoverRef? = id?.let { CoverRef(it, px) }

/** A large cover: the stored small one at once (also offline), the sharp one over it when it can be had. */
@Composable
fun SharpCover(id: String?, side: androidx.compose.ui.unit.Dp, animated: Boolean = false, shape: androidx.compose.ui.graphics.Shape = coverShape(side)) {
    Box(Modifier.size(side)) {
        Cover(coverOf(id, COVER_PX), side, shape = shape)
        if (id != null) {
            val context = LocalContext.current
            val request = remember(id) { coil.request.ImageRequest.Builder(context).data(CoverRef(id, 512)).memoryCacheKey("cover:$id:512").diskCacheKey("cover:$id:512").build() }
            AsyncImage(model = request, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize().clip(shape))
            // An album's large cover moves when its file does (off at first); lists never ask.
            if (animated) AnimatedCoverOverlay(id, shape)
        }
    }
}
