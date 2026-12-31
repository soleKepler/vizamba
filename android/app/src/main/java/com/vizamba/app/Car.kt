package com.vizamba.app

import android.content.Context
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata

/** The choices of Playback > Android Auto, with their defaults. `shown`: the sections at the car's top level, in order. */
data class CarChoices(val shown: List<CarSection> = listOf(CarSection.Recent, CarSection.Favourites, CarSection.Playlists, CarSection.Albums), val longest: Int = 100, val covers: Boolean = true, val playOnConnect: Boolean = false, val voice: Boolean = true)

enum class CarSection(val key: String, val words: () -> String) {
    Recent("recent", { tr("Recently added") }),
    Favourites("favourites", { tr("Favourites") }),
    Playlists("playlists", { tr("Playlists") }),
    Albums("albums", { tr("Albums") }),
    Artists("artists", { tr("Artists") }),
}

/** The sections after one is switched on or off: the last one shown stays, or the car would have nothing to show. */
fun switchSection(shown: List<CarSection>, section: CarSection, on: Boolean): List<CarSection> =
    if (on) (shown - section) + section else (shown - section).ifEmpty { shown }

/**
 * The library as the car sees it. Ids: `root`, a section's key, `album:<id>`, `playlist:<id>`, `artist:<id>`, and a song as
 * `car:<list it is in>|<song id>`, so that choosing it plays that list from there. Every call reads the library: off the main
 * thread.
 */
object Car {
    val now = mutableStateOf(CarChoices())
    private val Lengths = listOf(50, 100, 200)

    private fun prefs(context: Context) = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    fun load(context: Context) {
        val p = prefs(context)
        // (An earlier version could hide every section: the defaults come back.)
        val shown = p.getString("carShown", null)?.split(',')?.mapNotNull { k -> CarSection.values().firstOrNull { it.key == k } }?.takeIf { it.isNotEmpty() }
        now.value = CarChoices(shown ?: CarChoices().shown, p.getInt("carLongest", 100).takeIf { it in Lengths } ?: 100, p.getBoolean("carCovers", true), p.getBoolean("carPlay", false), p.getBoolean("carVoice", true))
    }

    fun set(context: Context, c: CarChoices) {
        now.value = c
        prefs(context).edit().putString("carShown", c.shown.joinToString(",") { it.key }).putInt("carLongest", c.longest).putBoolean("carCovers", c.covers).putBoolean("carPlay", c.playOnConnect).putBoolean("carVoice", c.voice).apply()
    }

    private fun folder(id: String, title: String, cover: String? = null, type: Int = MediaMetadata.MEDIA_TYPE_FOLDER_MIXED) = MediaItem.Builder().setMediaId(id)
        .setMediaMetadata(MediaMetadata.Builder().setTitle(title).setIsBrowsable(true).setIsPlayable(false).setMediaType(type).setArtworkUri(art(cover)).build()).build()

    // A picture taken out of a file lies among the app's own files, which the car cannot read.
    private fun art(cover: String?) = cover?.takeIf { now.value.covers && !isLocal(it) }?.let { android.net.Uri.parse(Library.cover(it, 256)) }

    private fun songItem(list: String, song: Song): MediaItem {
        val item = mediaItemOf(song)
        val metadata = item.mediaMetadata.buildUpon().setIsBrowsable(false).setIsPlayable(true).setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
        if (!now.value.covers || song.coverArt?.let(::isLocal) == true) metadata.setArtworkUri(null)
        return item.buildUpon().setMediaId("car:$list|${song.id}").setMediaMetadata(metadata.build()).build()
    }

    fun root() = folder("root", "Vizamba")

    private fun songsOf(list: String): List<Song> = when {
        list == CarSection.Favourites.key -> { Favourites.reload(); Favourites.songs() }
        list.startsWith("album:") -> Library.album(list.removePrefix("album:"))?.second ?: emptyList()
        list.startsWith("playlist:") -> Library.playlistSongs(list.removePrefix("playlist:"))
        else -> emptyList()
    }

    fun children(parent: String): List<MediaItem> {
        val most = now.value.longest
        val albums = { found: List<Album> -> found.take(most).map { folder("album:${it.id}", it.name, it.coverArt, MediaMetadata.MEDIA_TYPE_ALBUM) } }
        return when {
            parent == "root" -> now.value.shown.map { folder(it.key, it.words()) }
            parent == CarSection.Recent.key -> albums(Library.newestAlbums(most.toLong()))
            parent == CarSection.Albums.key -> albums(Library.albums(0, most.toLong()))
            parent == CarSection.Playlists.key -> Library.playlists().take(most).map { folder("playlist:${it.id}", it.name, it.coverArt, MediaMetadata.MEDIA_TYPE_PLAYLIST) }
            parent == CarSection.Artists.key -> Library.artists(0, most.toLong()).map { folder("artist:${it.id}", it.name, it.coverArt, MediaMetadata.MEDIA_TYPE_ARTIST) }
            parent.startsWith("artist:") -> albums(Library.artistAlbums(parent.removePrefix("artist:")))
            else -> songsOf(parent).take(most).map { songItem(parent, it) }
        }
    }

    fun found(query: String): List<MediaItem> = Library.search(query).songs.take(now.value.longest).map { songItem("search:$query", it) }

    /** What a choice in the car, or a spoken request, plays: the queue and where in it to start. Null: not one of ours. */
    fun queue(chosen: MediaItem): Pair<List<MediaItem>, Int>? {
        val spoken = chosen.requestMetadata.searchQuery
        if (!spoken.isNullOrBlank()) {
            if (!now.value.voice) return null
            val results = Library.search(spoken)
            val songs = results.albums.firstOrNull { it.name.equals(spoken, ignoreCase = true) }?.let { Library.album(it.id)?.second }
                ?: results.artists.firstOrNull { it.name.equals(spoken, ignoreCase = true) }?.let { Library.artistSongs(it.id) }
                ?: results.songs
            return songs.take(now.value.longest).map(::mediaItemOf).takeIf { it.isNotEmpty() }?.let { it to 0 }
        }
        if (!chosen.mediaId.startsWith("car:")) return null
        val (list, id) = chosen.mediaId.removePrefix("car:").let { it.substringBeforeLast('|') to it.substringAfterLast('|') }
        val songs = if (list.startsWith("search:")) Library.search(list.removePrefix("search:")).songs else songsOf(list)
        val at = songs.indexOfFirst { it.id == id }
        return if (at < 0) null else songs.map(::mediaItemOf) to at
    }
}

@Composable
fun CarRows() {
    val context = LocalContext.current
    val c = Car.now.value
    fun set(next: CarChoices) = Car.set(context, next)
    BatteryNotice()
    Text(modifier = Modifier.apart(), text = tr("Vizamba is not from Google Play, so in Android Auto's developer settings switch on Unknown sources."), style = Se.Caption)
    GroupLabel(tr("Shown at the top"))
    // The shown sections in their order, each movable up; then the hidden ones.
    (c.shown + CarSection.values().filter { it !in c.shown }).forEach { s ->
        val place = c.shown.indexOf(s)
        Row(Modifier.fillMaxWidth().rowRoom().heightIn(min = Se.Target), verticalAlignment = Alignment.CenterVertically) {
            Text(s.words(), style = Se.Body.copy(color = if (place >= 0) Se.Primary else Se.Secondary), modifier = Modifier.weight(1f))
            if (place > 0) IconButton(Ph.CARET_UP, tr("Move up"), Se.Secondary) { set(c.copy(shown = c.shown.toMutableList().apply { removeAt(place); add(place - 1, s) })) }
            SeSwitch(place >= 0, enabled = place < 0 || c.shown.size > 1, label = s.words()) { on -> set(c.copy(shown = switchSection(c.shown, s, on))) }
        }
    }
    if (c.shown.size == 1) Text(tr("At least one section stays shown."), style = Se.Caption, modifier = Modifier.apart()) else BoxEnd()
    val lengths = listOf(50, 100, 200)
    ChoiceRow(tr("Longest list"), tr("Items per list in the car."), lengths.indexOf(c.longest).coerceAtLeast(0), lengths.map { "$it" }) { set(c.copy(longest = lengths[it])) }
    SwitchRow(tr("Covers in the car"), c.covers, tr("Shows album art.")) { set(c.copy(covers = it)) }
    SwitchRow(tr("Play when the car connects"), c.playOnConnect, tr("Goes on with the queue.")) { set(c.copy(playOnConnect = it)) }
    SwitchRow(tr("Voice requests"), c.voice, tr("\"Play …\" finds music in your library.")) { set(c.copy(voice = it)) }
}
