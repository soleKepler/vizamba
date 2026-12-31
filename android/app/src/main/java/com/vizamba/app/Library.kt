package com.vizamba.app

import org.json.JSONArray
import org.json.JSONObject

data class Song(val id: String, val title: String, val artist: String, val album: String, val albumId: String?, val coverArt: String?, val seconds: Int, val artistId: String? = null, val genre: String? = null)
data class Album(val id: String, val name: String, val artist: String, val year: Int?, val coverArt: String?, val artistId: String? = null)
data class Artist(val id: String, val name: String, val albums: Int, val coverArt: String? = null)
data class Playlist(val id: String, val name: String, val songs: Int, val coverArt: String? = null, val comment: String? = null, val madeForYou: Boolean = false, val shortName: String? = null, val fromPlugin: Boolean = false, val smart: Boolean = false)
data class Counts(val artists: Int, val albums: Int, val songs: Int, val lastSync: Long = 0, val serverSongs: Int = 0, val localSongs: Int = 0, val hasServer: Boolean = false)
/** A song whose lyrics hold the search: the line it is on, the lines around it, how often it is found and when the line starts. */
data class LyricHit(val song: Song, val matches: Int, val before: String, val text: String, val after: String, val startMs: Long?)
data class LyricsStatus(val asked: Int, val withLyrics: Int, val total: Int)
data class SearchResults(val artists: List<Artist>, val albums: List<Album>, val songs: List<Song>)

/**
 * The most played albums: the server's list in its order, and each album of the phone that was played here goes before the
 * first of them played less on this phone. Without a server's list, the albums of `all` played here, most played first.
 */
fun mostPlayed(server: List<Album>, all: List<Album>, plays: Map<String, Int>, n: Int): List<Album> {
    fun count(a: Album) = plays[a.id] ?: 0
    if (server.isEmpty()) return all.filter { count(it) > 0 }.sortedByDescending(::count).take(n)
    val out = server.toMutableList()
    for (album in all.filter { isLocal(it.id) && count(it) > 0 }.sortedByDescending(::count)) {
        val before = out.indexOfFirst { count(it) < count(album) }
        out.add(if (before < 0) out.size else before, album)
    }
    return out.take(n)
}

private fun JSONObject.text(key: String): String? = if (isNull(key)) null else optString(key).ifEmpty { null }

private fun <T> JSONArray?.map(f: (JSONObject) -> T): List<T> = if (this == null) emptyList() else List(length()) { f(getJSONObject(it)) }

private fun song(o: JSONObject) = Song(o.getString("id"), o.optString("title"), o.text("artist") ?: "", o.text("album") ?: "", o.text("albumId"), o.text("coverArt"), o.optInt("duration"), o.text("artistId"), o.text("genre"))
private fun album(o: JSONObject) = Album(o.getString("id"), o.optString("name"), o.text("artist") ?: "", if (o.isNull("year")) null else o.optInt("year"), o.text("coverArt"), o.text("artistId"))
private fun artist(o: JSONObject) = Artist(o.getString("id"), o.optString("name"), o.optInt("albumCount"), o.text("coverArt"))

/** What making a share link came to: the link and its id, or what went wrong (`kind`: "unsupported", "denied" or "other"). */
data class ShareAnswer(val id: String = "", val url: String? = null, val kind: String = "other", val error: String? = null)

/** What a change to a playlist of this phone came to: whether a song was added, or why nothing changed. */
data class PlaylistChange(val added: Boolean, val problem: String?)

/** The local copy of the library, asked from the Rust side (the same code as the desktop app). Call off the main thread for big lists. */
object Library {
    private fun ask(kind: String, arg: String = "", offset: Long = 0, limit: Long = 0) = Native.query(kind, arg, offset, limit)

    fun counts(): Counts? = runCatching { JSONObject(ask("counts")).let { Counts(it.optInt("artists"), it.optInt("albums"), it.optInt("songs"), it.optLong("lastSync"), it.optInt("serverSongs"), it.optInt("localSongs"), it.optBoolean("hasServer")) } }.getOrNull()
    fun artists(offset: Long = 0, limit: Long = 100_000): List<Artist> = runCatching { JSONArray(ask("artists", "", offset, limit)).map(::artist) }.getOrDefault(emptyList())
    fun albums(offset: Long = 0, limit: Long = 100_000): List<Album> = runCatching { JSONArray(ask("albums", "", offset, limit)).map(::album) }.getOrDefault(emptyList())
    /** The server's most played albums, its newest ones and a few at random (empty without a server or when it cannot be asked). */
    fun frequentAlbums(n: Long = 20): List<Album> = runCatching { JSONArray(ask("frequentAlbums", "", 0, n)).map(::album).distinctBy { it.id } }.getOrDefault(emptyList())
    fun newestAlbums(n: Long = 20): List<Album> = runCatching { JSONArray(ask("newestAlbums", "", 0, n)).map(::album).distinctBy { it.id } }.getOrDefault(emptyList())
    /** Albums at random: from the copy on the phone when it lists music files of the phone, else the server's. */
    fun randomAlbums(n: Long = 1): List<Album> = if (holdsLocal()) albums().shuffled().take(n.toInt()) else runCatching { JSONArray(ask("randomAlbums", "", 0, n)).map(::album).distinctBy { it.id } }.getOrDefault(emptyList())
    /** Does the library list music files of the phone? */
    fun holdsLocal(): Boolean = counts()?.let { it.localSongs > 0 && !keptApart(it.hasServer, Settings.localInclude.intValue) } == true
    fun songs(offset: Long = 0, limit: Long = 100_000): List<Song> = runCatching { JSONArray(ask("songs", "", offset, limit)).map(::song) }.getOrDefault(emptyList())
    /** One song of the library, by its id. */
    fun song(id: String): Song? = runCatching { song(JSONObject(ask("songInfo", id))).takeIf { id.isNotEmpty() } }.getOrNull()

    /** The title of a song of the library ('' when it is not there). */
    fun songTitle(id: String): String = runCatching { JSONObject(ask("songInfo", id)).optString("title") }.getOrDefault("")

    /** Every music file of the phone as a song, also when they are kept apart from the library. */
    fun localSongs(): List<Song> = runCatching { JSONArray(ask("localSongs")).map(::song) }.getOrDefault(emptyList())
    /** The file (its address in the system's picker) a local song is. */
    fun localKey(id: String): String? = runCatching { org.json.JSONTokener(ask("localKey", id)).nextValue() as? String }.getOrNull()

    /** Every cover id the library mentions, once each. */
    fun coverIds(): List<String> = runCatching { JSONArray(ask("covers")).let { a -> List(a.length()) { a.getString(it) } } }.getOrDefault(emptyList())
    fun artist(id: String): Artist? = runCatching { artist(JSONObject(ask("artist", id))) }.getOrNull()
    fun playlists(): List<Playlist> = runCatching { JSONArray(ask("playlists")).map { Playlist(it.getString("id"), it.optString("name"), it.optInt("songCount"), it.text("coverArt"), it.text("comment"), it.optBoolean("madeForYou"), it.text("shortName"), it.optBoolean("fromPlugin"), it.optBoolean("smart")) } }.getOrDefault(emptyList())
    /** Songs like a song, album or artist (`kind`: "song", "album" or "artist"), asked of the server; the problem in words when it failed. Blocks. */
    fun similar(kind: String, id: String): Pair<List<Song>, String?> = runCatching {
        val value = org.json.JSONTokener(ask("similar", "$kind\n$id")).nextValue()
        if (value is JSONArray) value.map(::song) to null else emptyList<Song>() to ((value as? JSONObject)?.text("error") ?: tr("no answer"))
    }.getOrDefault(emptyList<Song>() to tr("no answer"))
    /** Makes a share link for a song, album or playlist of the server. Blocks. */
    fun shareCreate(id: String, name: String): ShareAnswer = runCatching { JSONObject(ask("shareCreate", "$id\n$name")).let { ShareAnswer(it.optString("id"), it.text("url"), it.optString("kind", "other"), it.text("error")) } }.getOrDefault(ShareAnswer(error = tr("no answer")))
    /** Takes a share link back; the problem in words when it failed, null when it worked. Blocks. */
    fun shareDelete(shareId: String): String? = runCatching { JSONObject(ask("shareDelete", shareId)).text("error") }.getOrDefault(tr("no answer"))
    fun playlistSongs(id: String): List<Song> = runCatching { JSONArray(ask("playlist", id)).map(::song) }.getOrDefault(emptyList())
    private fun change(kind: String, arg: String): PlaylistChange = runCatching { JSONObject(ask(kind, arg)).let { PlaylistChange(it.optBoolean("added", true), it.text("error")) } }.getOrDefault(PlaylistChange(false, "Could not save the playlist."))
    /** Changes to the playlists kept on this phone. Call off the main thread. */
    fun newPlaylist(songId: String, name: String) = change("playlistNew", "$songId\n$name")
    fun addToPlaylist(playlistId: String, songId: String) = change("playlistAdd", "$playlistId\n$songId")
    fun removeFromPlaylist(playlistId: String, songId: String) = change("playlistRemove", "$playlistId\n$songId")
    /** Deletes a playlist: one of this phone's, or one of the server's (not Today's playlist while it is unkept). */
    fun deletePlaylist(playlistId: String) = change("playlistDelete", playlistId)
    /** A new playlist of this phone holding these songs. */
    fun newPlaylistWith(songIds: List<String>, name: String): PlaylistChange {
        val first = songIds.firstOrNull() ?: return PlaylistChange(false, "Could not save the playlist.")
        val made = runCatching { JSONObject(ask("playlistNew", "$first\n$name")) }.getOrNull() ?: return PlaylistChange(false, "Could not save the playlist.")
        made.text("error")?.let { return PlaylistChange(false, it) }
        songIds.drop(1).forEach { addToPlaylist(made.optString("id"), it) }
        return PlaylistChange(true, null)
    }
    /** Puts songs at the end of a playlist of this phone; says how many were new to it, or why none were added. */
    fun addAllToPlaylist(playlistId: String, songIds: List<String>): Pair<Int, String?> {
        var added = 0
        for (id in songIds) {
            val change = addToPlaylist(playlistId, id)
            if (change.problem != null) return added to change.problem
            if (change.added) added++
        }
        return added to null
    }
    fun artistSongs(id: String): List<Song> = runCatching { JSONArray(ask("artistSongs", id)).map(::song) }.getOrDefault(emptyList())
    fun artistAlbums(id: String): List<Album> = runCatching { JSONArray(ask("artistAlbums", id)).map(::album) }.getOrDefault(emptyList())
    fun album(id: String): Pair<Album, List<Song>>? = runCatching { JSONObject(ask("album", id)).let { album(it.getJSONObject("album")) to it.getJSONArray("songs").map(::song) } }.getOrNull()
    fun search(query: String): SearchResults = runCatching {
        JSONObject(ask("search", query)).let { SearchResults(it.getJSONArray("artists").map(::artist), it.getJSONArray("albums").map(::album), it.getJSONArray("songs").map(::song)) }
    }.getOrDefault(SearchResults(emptyList(), emptyList(), emptyList()))

    /** The songs whose lyrics hold `query`, best first (empty while the lyrics are still being gathered). Call off the main thread. */
    fun lyricsSearch(query: String): List<LyricHit> = runCatching {
        JSONArray(ask("lyricsSearch", query)).map { LyricHit(song(it.getJSONObject("song")), it.optInt("matches"), it.optString("before"), it.optString("text"), it.optString("after"), if (it.isNull("startMs")) null else it.getLong("startMs")) }
    }.getOrDefault(emptyList())
    fun lyricsStatus(): LyricsStatus? = runCatching { JSONObject(ask("lyricsStatus")).let { LyricsStatus(it.optInt("asked"), it.optInt("withLyrics"), it.optInt("total")) } }.getOrNull()
    /** Lets the phone ask the server for the lyrics of the library (a little at a time, in the background), or not. */
    fun gatherLyrics(on: Boolean) { runCatching { ask("lyricsGather", "", if (on) 1 else 0) } }

    /** The address of a cover picture (with the login in it), `size` pixels. */
    fun cover(id: String, size: Int): String = runCatching { JSONObject("{\"u\":${ask("cover", id, 0, size.toLong())}}").getString("u") }.getOrDefault("")
}


data class WordTime(val atMs: Long, val atChar: Int)
data class LyricLine(val startMs: Long?, val text: String, val words: List<WordTime>)
data class Lyrics(val source: String, val synced: Boolean, val lines: List<LyricLine>)

/** Goes up when lyrics are taken off a song or brought back, so that what is on screen is asked for again. */
val LyricsChanged = androidx.compose.runtime.mutableIntStateOf(0)

/** Whether a song has lyrics to take off it, and whether some were. */
data class LyricsState(val has: Boolean = false, val removed: Boolean = false)

fun lyricsState(songId: String): LyricsState = runCatching { JSONObject(Native.query("lyricsState", songId, 0, 0)).let { LyricsState(it.optBoolean("has"), it.optBoolean("removed")) } }.getOrDefault(LyricsState())

/** Takes a song's lyrics off it (`bringBack` false) or allows them again. Says whether it was done. */
fun changeLyrics(songId: String, bringBack: Boolean): Boolean = Native.query(if (bringBack) "lyricsBack" else "lyricsRemove", songId, 0, 0) == "true"

/** Asks the Rust side for the lyrics (the server's, and LRCLIB's when `lrclib` is on). Blocks while it asks: call off the main thread. */
fun fetchLyrics(songId: String, lrclib: Boolean): Lyrics? = runCatching {
    val text = Native.query("lyrics", songId, ((if (lrclib) 1 else 0) + (if (Settings.lyricsAhead.value) 2 else 0)).toLong(), 0)
    if (text == "null") return@runCatching null
    val o = JSONObject(text)
    Lyrics(
        o.optString("source"),
        o.optBoolean("synced"),
        o.getJSONArray("lines").map { l ->
            LyricLine(
                if (l.isNull("startMs")) null else l.getLong("startMs"),
                l.optString("text"),
                l.getJSONArray("words").map { w -> WordTime(w.getLong("atMs"), w.getInt("atChar")) },
            )
        },
    )
}.getOrNull()
