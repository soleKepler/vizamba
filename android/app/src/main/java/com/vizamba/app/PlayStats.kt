package com.vizamba.app

import android.content.Context
import org.json.JSONObject

/** How often each song was played on this phone (a play counts after half of the song): Home's most played songs. */
object PlayStats {
    private fun prefs(context: Context) = context.getSharedPreferences("plays", Context.MODE_PRIVATE)

    fun add(context: Context, songId: String) {
        val p = prefs(context)
        val all = JSONObject(p.getString("counts", "{}") ?: "{}")
        all.put(songId, all.optInt(songId) + 1)
        p.edit().putString("counts", all.toString()).apply()
    }

    /** The ids played most, with their counts. */
    fun top(context: Context, n: Int): List<Pair<String, Int>> {
        val all = JSONObject(prefs(context).getString("counts", "{}") ?: "{}")
        return all.keys().asSequence().map { it to all.optInt(it) }.sortedByDescending { it.second }.take(n).toList()
    }

    /** The songs played most, with their counts; files kept apart from the library are left out. Call off the main thread. */
    fun topSongs(context: Context, n: Int): List<Pair<Song, Int>> {
        val apart = keptApart(Library.counts()?.hasServer == true, Settings.localInclude.intValue)
        return top(context, Int.MAX_VALUE).asSequence().filter { !apart || !isLocal(it.first) }.mapNotNull { (id, plays) -> Library.song(id)?.let { it to plays } }.take(n).toList()
    }

    /** How often each album's songs were played on this phone. Call off the main thread. */
    fun albumPlays(context: Context): Map<String, Int> {
        val out = HashMap<String, Int>()
        for ((id, plays) in top(context, Int.MAX_VALUE)) Library.song(id)?.albumId?.let { out.merge(it, plays, Int::plus) }
        return out
    }

    /** What was played on this phone, worked out from the counts and the library (call off the main thread). */
    fun stats(context: Context): Stats {
        val all = JSONObject(prefs(context).getString("counts", "{}") ?: "{}")
        var plays = 0
        var seconds = 0L
        val artists = HashMap<String, Int>()
        val albums = HashMap<String, Int>()
        val genres = HashMap<String, Int>()
        val songs = ArrayList<Pair<String, Int>>()
        for (id in all.keys()) {
            val n = all.optInt(id)
            val song = Library.song(id) ?: continue
            plays += n
            seconds += n.toLong() * song.seconds
            songs += song.title to n
            if (song.artist.isNotEmpty()) artists.merge(song.artist, n, Int::plus)
            if (song.album.isNotEmpty()) albums.merge(song.album, n, Int::plus)
            song.genre?.let { genres.merge(it, n, Int::plus) }
        }
        fun top(m: Map<String, Int>, k: Int = 5) = m.entries.sortedByDescending { it.value }.take(k).map { it.key to it.value }
        return Stats(plays, seconds, songs.size, songs.sortedByDescending { it.second }.take(5), top(artists), top(albums), top(genres))
    }
}

/** The numbers of the Profile page: plays and listening time on this phone, and what was played most. */
data class Stats(val plays: Int, val seconds: Long, val songs: Int, val topSongs: List<Pair<String, Int>>, val topArtists: List<Pair<String, Int>>, val topAlbums: List<Pair<String, Int>>, val topGenres: List<Pair<String, Int>>)
