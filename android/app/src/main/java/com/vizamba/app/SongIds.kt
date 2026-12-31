package com.vizamba.app

import android.provider.DocumentsContract

// The ids songs travel under, and the walk over the folder of the phone's own music.

/** Is this the id of something that exists only on this phone (a `local:` song, artist, album or playlist, a `local-` cover)? */
fun isLocal(id: String): Boolean = id.startsWith("local:") || id.startsWith("local-")

/** Is the LOCAL tag shown for this id? Only for what is on the phone alone, beside a server's library, while the label is on. */
fun showsLocal(id: String, hasServer: Boolean, labelOn: Boolean): Boolean = hasServer && labelOn && isLocal(id)

/** The player's id for a song of the library: a server's song is `srv:<id>`, a file of the phone keeps its own. */
fun mediaIdOf(songId: String): String = if (isLocal(songId)) songId else "srv:$songId"

/** The song of the library an item of the player is, wherever it comes from. */
fun libraryId(mediaId: String?): String? = serverId(mediaId) ?: mediaId?.takeIf { it.startsWith("local:s:") }

/** The server's id of an item of the player: the only one that may leave the phone. */
fun serverId(mediaId: String?): String? = mediaId?.takeIf { it.startsWith("srv:") }?.removePrefix("srv:")

/** The cover id of a picture taken out of a file (`…/localcovers/<hash>.jpg`). */
fun localCoverId(path: String): String = "local-" + path.substringAfterLast('/').substringBeforeLast('.')

/** The cover id inside the address of a picture, a server's or a file's. */
fun coverIdIn(address: String?): String? = when {
    address == null -> null
    "/localcovers/" in address -> localCoverId(address)
    // A Jellyfin server's picture address has the id in its path (`.../Items/<id>/Images/Primary?...`).
    "/Images/Primary" in address -> address.substringBefore("/Images/Primary").substringAfterLast('/').ifEmpty { null }
    else -> address.substringAfter("id=", "").substringBefore('&').ifEmpty { null }
}

/** A track or disc number as a tag gives it: "3", or "3/12". */
fun trackNumber(tag: String?): Int? = tag?.substringBefore('/')?.trim()?.toIntOrNull()?.takeIf { it > 0 }

/** The year a tag gives: "1999", or the start of a date. */
fun yearNumber(tag: String?): Int? = tag?.take(4)?.toIntOrNull()?.takeIf { it > 0 }

/** What the lyrics view says when there are none (the words, to be translated): a file of this phone has no server to speak of. */
fun noLyricsWords(songId: String, lrclib: Boolean): String = when {
    lrclib -> "No lyrics for this song."
    isLocal(songId) -> "No lyrics for this file. Switch on Lyrics from LRCLIB in Settings > Online to look online."
    else -> "No lyrics from your server. Switch on Lyrics from LRCLIB in Settings > Online to look online."
}

/** The title and artist your other devices are told play here: nothing about a file of this phone. */
fun toldElsewhere(mediaId: String?, title: String, artist: String): Pair<String, String> =
    if (mediaId != null && isLocal(mediaId)) "" to "" else title to artist

/** One entry of a folder as the system's file picker lists it; `modified` in seconds. */
data class Doc(val id: String, val name: String, val mime: String?, val modified: Long)

private val audioEndings = listOf(".mp3", ".mp2", ".flac", ".ogg", ".oga", ".opus", ".m4a", ".m4b", ".aac", ".wav", ".mka", ".webm", ".aif", ".aiff", ".caf")

/** Formats the engine cannot decode: such files are left out, although the phone calls them audio. */
private val unplayable = listOf(".wma", ".wv", ".ape", ".dsf", ".dff", ".tta", ".mpc", ".amr", ".mid", ".midi")

private fun plays(doc: Doc): Boolean {
    val name = doc.name.lowercase()
    return unplayable.none { name.endsWith(it) } && (doc.mime?.startsWith("audio/") == true || audioEndings.any { name.endsWith(it) })
}

/**
 * Every audio file below `root`, hidden entries left out. `list` answers a folder's entries, or null when it cannot be read.
 * Null when `root` itself cannot be read, which is not the same as a folder without music; a folder further down that cannot
 * is passed over.
 */
fun audioFiles(root: String, list: (String) -> List<Doc>?): List<Doc>? {
    val found = mutableListOf<Doc>()
    val pending = ArrayDeque(listOf(root))
    while (pending.isNotEmpty()) {
        val folder = pending.removeFirst()
        val entries = list(folder) ?: if (folder == root) return null else continue
        for (doc in entries) {
            if (doc.name.startsWith(".")) continue
            if (doc.mime == DocumentsContract.Document.MIME_TYPE_DIR) pending.add(doc.id) else if (plays(doc)) found.add(doc)
        }
    }
    return found
}

/** One music file as it is handed to the library (the Rust side's `ScannedFile`). */
data class ScannedRow(
    val key: String,
    val title: String,
    val artist: String? = null,
    val album: String? = null,
    val albumArtist: String? = null,
    val genre: String? = null,
    val cover: String? = null,
    val track: Int? = null,
    val disc: Int? = null,
    val year: Int? = null,
    val secs: Int = 0,
    val modified: Long = 0,
)

/** A row of the list an earlier version kept; `cover` was the picture's path. */
fun fromOldRow(uri: String, title: String, artist: String, album: String, seconds: Int, cover: String?): ScannedRow =
    ScannedRow(uri, title, artist = artist.ifBlank { null }, album = album.ifBlank { null }, cover = cover?.let(::localCoverId), secs = seconds)
