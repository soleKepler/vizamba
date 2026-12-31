package com.vizamba.app

import android.content.Context
import android.net.Uri
import android.os.Bundle
import android.util.Log
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.Executors

/** What of a saved queue can come back: the songs kept (as places in the saved list), their playing order, and where it was. */
data class Place(val keep: List<Int>, val order: List<Int>, val index: Int, val positionMs: Long)

/** A server's songs come back only for the login they were queued with; the phone's own always do. */
fun placeKept(ids: List<String>, order: List<Int>, index: Int, positionMs: Long, serverToo: Boolean): Place? {
    val sound = order.size == ids.size && order.toSet().size == ids.size && order.all { it in ids.indices }
    val playing = if (sound) order else ids.indices.toList()
    val keep = ids.indices.filter { serverToo || serverId(ids[it]) == null }
    if (keep.isEmpty()) return null
    val at = index.coerceIn(0, playing.size - 1)
    val newOrder = playing.filter { it in keep }.map { keep.indexOf(it) }
    // The same song goes on where it was; another one in its place starts at its beginning.
    val same = at == index && playing[at] in keep
    val newIndex = playing.take(at).count { it in keep }.coerceAtMost(newOrder.size - 1)
    return Place(keep, newOrder, newIndex, if (same) positionMs else 0)
}

fun pageName(page: Page): String = when (page) {
    Page.Home -> "Home"
    Page.Library -> "Library"
    is Page.LibraryTab -> "LibraryTab:${page.tab}"
    Page.Search -> "Search"
    Page.Profile -> "Profile"
    Page.Settings -> "Settings"
    Page.Equalizer -> "Equalizer"
    Page.Favourites -> "Favourites"
    Page.Party -> "Party"
    is Page.UserPage -> "UserPage:${page.user}"
    is Page.People -> "People:${if (page.followers) 1 else 0}:${page.user}"
    is Page.AlbumPage -> "AlbumPage:${page.id}"
    is Page.ArtistPage -> "ArtistPage:${page.id}"
    is Page.PlaylistPage -> "PlaylistPage:${page.id}"
}

fun pageNamed(name: String): Page? {
    val rest = if (':' in name) name.substringAfter(':') else null
    return when (name.substringBefore(':')) {
        "Home" -> Page.Home
        "Library" -> Page.Library
        "LibraryTab" -> rest?.toIntOrNull()?.let { Page.LibraryTab(it) }
        "Search" -> Page.Search
        "Profile" -> Page.Profile
        "Settings" -> Page.Settings
        "Equalizer" -> Page.Equalizer
        "Favourites" -> Page.Favourites
        "Party" -> Page.Party
        "UserPage" -> rest?.let { Page.UserPage(it) }
        "People" -> rest?.takeIf { ':' in it }?.let { Page.People(it.substringAfter(':'), it.startsWith("1")) }
        "AlbumPage" -> rest?.let { Page.AlbumPage(it) }
        "ArtistPage" -> rest?.let { Page.ArtistPage(it) }
        "PlaylistPage" -> rest?.let { Page.PlaylistPage(it) }
        else -> null
    }
}

/**
 * Where the last run left off: the queue, the song and how far into it, and the page. Kept as it changes, because Android
 * ends an app without a word. No address with a login in it is written: covers are kept by their id.
 */
object Resume {
    class Queue(val items: List<MediaItem>, val order: List<Int>, val index: Int, val positionMs: Long, val durationMs: Long, val shuffled: Boolean)

    /** One writer, so that writes land in the order they were made. */
    private val writer = Executors.newSingleThreadExecutor()

    private fun file(context: Context) = File(context.filesDir, "queue.json")
    private fun prefs(context: Context) = context.getSharedPreferences("resume", Context.MODE_PRIVATE)
    private fun login(context: Context) = Credentials(context).load()?.let { "${it.url}\n${it.user}" } ?: ""

    fun has(context: Context) = file(context).exists()

    /** `items` are in the queue's own order, `order` is the order they play in. */
    fun keepQueue(context: Context, items: List<MediaItem>, order: List<Int>, shuffled: Boolean) {
        val app = context.applicationContext
        writer.execute {
            runCatching {
                val list = JSONArray()
                for (item in items) {
                    val m = item.mediaMetadata
                    val song = JSONObject().put("id", item.mediaId).put("title", m.title?.toString() ?: "").put("artist", m.artist?.toString() ?: "").put("album", m.albumTitle?.toString() ?: "")
                    coverIdIn(m.artworkUri?.toString())?.let { song.put("cover", it) }
                    m.extras?.getString("artistId")?.let { song.put("artistId", it) }
                    m.extras?.getString("albumId")?.let { song.put("albumId", it) }
                    if (serverId(item.mediaId) == null && !isLocal(item.mediaId)) item.localConfiguration?.uri?.let { song.put("uri", it.toString()) }
                    list.put(song)
                }
                val all = JSONObject().put("login", login(app)).put("shuffled", shuffled).put("order", JSONArray(order)).put("songs", list)
                val next = File(app.filesDir, "queue.json.new")
                next.writeText(all.toString())
                next.renameTo(file(app))
            }.onFailure { Log.w("Vizamba", "the queue was not kept: $it") }
        }
    }

    fun keepPlace(context: Context, index: Int, positionMs: Long, durationMs: Long) {
        prefs(context).edit().putInt("index", index).putLong("position", positionMs).putLong("duration", durationMs).apply()
    }

    /** The queue was emptied. */
    fun forgetQueue(context: Context) {
        val app = context.applicationContext
        writer.execute { file(app).delete() }
    }

    /** Nothing of a server that was left comes back. */
    fun forget(context: Context) {
        forgetQueue(context)
        prefs(context).edit().clear().apply()
    }

    /** The queue for the login in use, with its covers' addresses made anew (the library has to be open). */
    fun load(context: Context): Queue? = runCatching {
        if (!has(context)) return null
        val all = JSONObject(file(context).readText())
        val songs = all.getJSONArray("songs").let { a -> (0 until a.length()).map { a.getJSONObject(it) } }
        val order = all.getJSONArray("order").let { a -> (0 until a.length()).map { a.getInt(it) } }
        val p = prefs(context)
        val place = placeKept(songs.map { it.getString("id") }, order, p.getInt("index", 0), p.getLong("position", 0), all.optString("login") == login(context)) ?: return null
        val items = place.keep.map { i ->
            val s = songs[i]
            val art = s.optString("cover").takeIf { it.isNotEmpty() }?.let { Library.cover(it, 512) }?.takeIf { it.isNotEmpty() }?.let(Uri::parse)
            val extras = Bundle().apply { s.optString("artistId").takeIf { it.isNotEmpty() }?.let { putString("artistId", it) }; s.optString("albumId").takeIf { it.isNotEmpty() }?.let { putString("albumId", it) } }
            val item = MediaItem.Builder().setMediaId(s.getString("id"))
                .setMediaMetadata(MediaMetadata.Builder().setTitle(s.optString("title")).setArtist(s.optString("artist")).setAlbumTitle(s.optString("album")).setArtworkUri(art).setExtras(extras).build())
            s.optString("uri").takeIf { it.isNotEmpty() }?.let { item.setUri(it) }
            item.build()
        }
        val kept = place.positionMs == p.getLong("position", 0)
        Queue(items, place.order, place.index, place.positionMs, if (kept) p.getLong("duration", 0) else 0, all.optBoolean("shuffled"))
    }.onFailure { Log.w("Vizamba", "the kept queue was not read: $it") }.getOrNull()

    fun keepPages(context: Context, stack: List<Page>, playerOpen: Boolean) {
        prefs(context).edit().putString("pages", JSONArray(stack.map(::pageName)).toString()).putBoolean("player", playerOpen).apply()
    }

    fun pages(context: Context): List<Page> = runCatching {
        val a = JSONArray(prefs(context).getString("pages", "[]"))
        (0 until a.length()).mapNotNull { pageNamed(a.getString(it)) }
    }.getOrDefault(emptyList())

    fun playerWasOpen(context: Context) = prefs(context).getBoolean("player", false)
}
