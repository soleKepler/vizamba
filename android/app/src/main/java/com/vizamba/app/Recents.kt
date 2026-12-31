package com.vizamba.app

import android.content.Context
import androidx.compose.runtime.mutableStateListOf

/**
 * Something found by searching: the album, artist, playlist or song that was opened or played. Without a `kind` it is only the words
 * that were typed (kept by versions before 1.1).
 */
data class Recent(val name: String, val kind: ItemKind? = null, val id: String = "", val line: String = "", val cover: String? = null) {
    /** One line of what is stored: the words, or a tab and then the parts with a tab between them. */
    fun write(): String = if (kind == null) one(name) else listOf("", kind.name, id, name, line, cover ?: "").joinToString("\t", transform = ::one)

    /** The same thing, or the same words. */
    fun same(o: Recent) = if (kind == null || o.kind == null) kind == o.kind && name.equals(o.name, ignoreCase = true) else kind == o.kind && id == o.id

    companion object {
        private fun one(words: String) = words.replace(Regex("[\\t\\n\\r]+"), " ")

        fun read(line: String): Recent? {
            if (line.isBlank()) return null
            val parts = line.split('\t')
            if (parts.size < 6) return Recent(line.trim())
            val kind = ItemKind.values().firstOrNull { it.name == parts[1] } ?: return null
            return Recent(parts[3], kind, parts[2], parts[4], parts[5].ifEmpty { null })
        }
    }
}

/** What was found last goes first, once, and at most eight are kept. */
fun withRecent(list: List<Recent>, new: Recent): List<Recent> = (listOf(new) + list.filterNot { it.same(new) }).take(8)

/** What was found by searching, the newest first: what the Search page shows before anything is typed. */
object Recents {
    val list = mutableStateListOf<Recent>()
    private fun prefs(context: Context) = context.getSharedPreferences("recents", Context.MODE_PRIVATE)
    fun load(context: Context) = put((prefs(context).getString("list", "") ?: "").split('\n').mapNotNull { Recent.read(it) })
    private fun put(all: List<Recent>) { list.clear(); list.addAll(all) }
    private fun save(context: Context) = prefs(context).edit().putString("list", list.joinToString("\n") { it.write() }).apply()
    fun add(context: Context, found: Recent) { put(withRecent(list.toList(), found)); save(context) }
    fun remove(context: Context, found: Recent) { list.remove(found); save(context) }
    fun clear(context: Context) { list.clear(); save(context) }
}

fun Artist.recent() = Recent(name, ItemKind.Artist, id, albums.toString())
fun Album.recent() = Recent(name, ItemKind.Album, id, artist, coverArt)
fun Song.recent() = Recent(title, ItemKind.Song, id, artist, coverArt)

/** What a card says under the name: "Album · Ines Calder", "Artist · 3 albums". */
fun Recent.words(): String = if (kind == null) tr("Search") else {
    // An artist's albums are kept as a number, so they are counted in the language of now.
    val more = if (kind == ItemKind.Artist) line.toIntOrNull()?.let { count(it, "album") } ?: line else line
    listOf(kindWord(kind), more).filter { it.isNotEmpty() }.joinToString(" · ")
}

/** What a kind of thing is called on a card: "Album". */
fun kindWord(kind: ItemKind): String = when (kind) {
    ItemKind.Song -> tr("Song")
    ItemKind.Album -> tr("Album")
    ItemKind.Playlist -> tr("Playlist")
    ItemKind.Artist -> tr("Artist")
}
