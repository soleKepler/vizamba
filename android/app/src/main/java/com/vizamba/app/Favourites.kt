package com.vizamba.app

import androidx.compose.runtime.mutableStateOf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray

/** The favourite songs, kept in step with the server (the Rust side asks it and keeps the local copy). */
object Favourites {
    /** Replaced as a whole: several threads read the list at once, and one entry twice would end the app (the pages' keys). */
    private val ids = mutableStateOf<Set<String>>(emptySet())
    val version = mutableStateOf(0)

    fun reload() {
        val list = runCatching { JSONArray(Native.query("favourites", "", 0, 0)).let { a -> List(a.length()) { a.getString(it) } } }.getOrDefault(emptyList())
        take(list)
    }

    /** The whole list at once. */
    @Synchronized
    internal fun take(list: List<String>) {
        ids.value = list.toSet()
    }

    @Synchronized
    private fun mark(songId: String, on: Boolean) {
        ids.value = if (on) ids.value + songId else ids.value - songId
    }

    fun has(songId: String): Boolean = songId in ids.value

    fun count(): Int = ids.value.size

    /** The favourite songs of the library, by title. Call off the main thread. */
    fun songs(): List<Song> = ids.value.mapNotNull { Library.song(it) }.sortedBy { it.title.lowercase() }

    /** Flips it; the star changes at once and goes back if the server refuses. Returns the reason when it did. */
    suspend fun toggle(songId: String): String {
        val on = !has(songId)
        mark(songId, on)
        val problem = withContext(Dispatchers.IO) { Native.star(songId, on) }
        if (problem.isNotEmpty()) {
            mark(songId, !on)
        } else if (Upkeep.rules.value.favourites) Upkeep.applyRules()
        return problem
    }
}
