package com.vizamba.app

import android.content.Context
import android.net.ConnectivityManager
import coil.Coil
import coil.request.CachePolicy
import coil.request.ImageRequest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext

/** The one size covers are shown at in lists, so each picture is fetched from the server once. */
const val COVER_PX = 256

/**
 * Fetches the album covers into the phone's picture cache ahead of the lists, a few at a time, so scrolling finds them already
 * there instead of waiting for the server to scale each one. It takes four at a time (the loader has eight connections, so the
 * pictures on screen are never queued behind it), on mobile data only the first 150, and what is cached is kept (up to the
 * cache's size) between runs.
 */
suspend fun prefetchCovers(context: Context) {
    // With "Wi-Fi only" the pictures wait for a free connection too, and on mobile data nothing is fetched ahead while covers
    // are taken in medium size there.
    if (!Net.mayDownload()) return
    OfflinePrefs.now.value.let { if (!it.keepCovers || it.coversWifi && Net.metered) return }
    val connectivity = context.getSystemService(ConnectivityManager::class.java)
    val ids = withContext(Dispatchers.IO) { Library.coverIds() }
    // On mobile data only a modest number is fetched ahead (a cover is a few tens of KB); on Wi-Fi all of them.
    val metered = connectivity?.isActiveNetworkMetered != false
    val wanted = if (metered) ids.take(150) else ids
    val loader = Coil.imageLoader(context)
    val gate = Semaphore(4)
    val started = System.currentTimeMillis()
    coroutineScope {
        wanted.map { id ->
            async {
                gate.withPermit {
                    // Only the disk cache is filled: the memory cache is left for what is on screen.
                    loader.execute(ImageRequest.Builder(context).data(CoverRef(id, COVER_PX)).memoryCachePolicy(CachePolicy.DISABLED).diskCacheKey("cover:$id:$COVER_PX").build())
                }
            }
        }.awaitAll()
    }
    android.util.Log.i("Vizamba", "covers fetched ahead: ${wanted.size} in ${System.currentTimeMillis() - started} ms")
}

/** The largest a cover is asked for on mobile data with "Medium covers on mobile data" on. */
const val MOBILE_COVER_PX = 384

/** What to ask the server for then: the size, and the name the picture is kept under. */
fun mobileCover(id: String, px: Int): Pair<Int, String> {
    val medium = if (px == ORIGINAL_PX) MOBILE_COVER_PX else minOf(px, MOBILE_COVER_PX)
    // The usual name holds the usual picture: one made smaller than was asked for gets a name of its own.
    return medium to "cover:$id:$medium" + if (medium == px) "" else ":m"
}
