package com.vizamba.app

import android.app.Application
import coil.Coil
import coil.ImageLoader
import coil.disk.DiskCache
import coil.memory.MemoryCache
import okhttp3.Dispatcher
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import java.io.IOException
import java.util.concurrent.TimeUnit

class VizambaApp : Application() {
    companion object {
        lateinit var app: Application
        /** The one HTTP client of covers (Coil's too), also for the large animated ones. */
        lateinit var http: OkHttpClient
    }

    override fun onCreate() {
        super.onCreate()
        app = this
        I18n.load(this)
        // Widgets that were placed earlier are drawn at once (after the process was stopped they would show their empty layout).
        Widgets.Kind.values().forEach { Widgets.update(this, it) }
        // Covers come from the user's own server, which has to scale each picture: few requests at a time, a longer wait and a
        // second try (a picture that fails once is asked again), and every picture is kept on the phone after the first time.
        val http = OkHttpClient.Builder()
            .dispatcher(Dispatcher().apply { maxRequests = 32; maxRequestsPerHost = 8 })
            .connectTimeout(15, TimeUnit.SECONDS)
            .readTimeout(45, TimeUnit.SECONDS)
            .addInterceptor(Retry(2))
            .build()
        VizambaApp.http = http
        Coil.setImageLoader(
            ImageLoader.Builder(this)
                .okHttpClient(http)
                .memoryCache { MemoryCache.Builder(this).maxSizePercent(0.25).build() }
                .diskCache { DiskCache.Builder().directory(cacheDir.resolve("covers")).maxSizeBytes(256L * 1024 * 1024).build() }
                // The address of a cover is made here, off the main thread (it carries a fresh login token each time).
                .components {
                    add(coil.map.Mapper<CoverRef, String> { ref, _ -> ref.url ?: Library.cover(ref.id, ref.px) })
                    // "Keep covers" off and "Medium covers on mobile data" (Settings > Kept offline > Images).
                    add(object : coil.intercept.Interceptor {
                        override suspend fun intercept(chain: coil.intercept.Interceptor.Chain): coil.request.ImageResult {
                            val c = OfflinePrefs.now.value
                            val request = chain.request.newBuilder()
                            if (!c.keepCovers) request.diskCachePolicy(coil.request.CachePolicy.DISABLED)
                            if (c.coversWifi && Net.metered) {
                                // On mobile data a cover that is not stored yet comes in medium size.
                                val ref = chain.request.data as? CoverRef
                                val key = chain.request.diskCacheKey
                                if (ref != null && ref.url == null && key != null) {
                                    val (px, name) = mobileCover(ref.id, ref.px)
                                    // The disk is looked at only when that would change something: this runs on the main thread.
                                    if (name != key && !stored(key)) request.data(ref.copy(px = px)).diskCacheKey(name).memoryCacheKey(name)
                                }
                            }
                            return chain.proceed(request.build())
                        }
                    })
                }
                .crossfade(false)
                // A cover's id changes when its picture does, so a stored one is always right: the server's cache headers
                // are not asked, and a stored cover shows without a connection.
                .respectCacheHeaders(false)
                .build(),
        )
    }
}

@OptIn(coil.annotation.ExperimentalCoilApi::class)
private fun stored(key: String): Boolean = Coil.imageLoader(VizambaApp.app).diskCache?.openSnapshot(key)?.use { true } ?: false

/** Asks again (up to `times` more) when a request fails or the server answers with an error. */
private class Retry(private val times: Int) : Interceptor {
    override fun intercept(chain: Interceptor.Chain): okhttp3.Response {
        var attempt = 0
        while (true) {
            try {
                val started = System.nanoTime()
                val response = chain.proceed(chain.request())
                val slow = (System.nanoTime() - started) / 1_000_000 > 1500
                if (chain.request().url.encodedPath.endsWith("getCoverArt") && (slow || !response.isSuccessful)) {
                    android.util.Log.w("Vizamba", "cover ${chain.request().url.queryParameter("id")} size=${chain.request().url.queryParameter("size")}: ${response.code} after ${(System.nanoTime() - started) / 1_000_000} ms")
                }
                if (response.isSuccessful || attempt >= times) return response
                response.close()
            } catch (e: IOException) {
                if (attempt >= times) throw e
            }
            attempt++
            Thread.sleep(300L * attempt)
        }
    }
}
