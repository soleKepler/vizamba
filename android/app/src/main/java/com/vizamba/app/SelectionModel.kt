package com.vizamba.app

enum class ItemKind { Song, Album, Playlist, Artist }

/** One thing in a list that can be pressed and held, or selected: what the sheet and the bars need to know about it. */
data class ItemRef(
    val kind: ItemKind,
    val id: String,
    val title: String,
    val line: String = "",
    val cover: String? = null,
    val artistId: String? = null,
    val mix: Boolean = false,
    val song: Song? = null,
) {
    val key: String get() = "${kind.name}:$id"
    val local: Boolean get() = isLocal(id)
    /** The name the offline records use for this kind (`song:id`, `album:id`, `playlist:id`); null for an artist. */
    val offlineKind: String? get() = when (kind) { ItemKind.Song -> "song"; ItemKind.Album -> "album"; ItemKind.Playlist -> "playlist"; ItemKind.Artist -> null }
}

fun Song.ref() = ItemRef(ItemKind.Song, id, title, listOf(artist, album).filter { it.isNotEmpty() }.joinToString(" · "), coverArt, artistId, song = this)
fun Album.ref() = ItemRef(ItemKind.Album, id, name, artist, coverArt, artistId)
fun Playlist.ref() = ItemRef(ItemKind.Playlist, id, name, count(songs, "song"), coverArt, mix = isMix(comment))
fun Artist.ref() = ItemRef(ItemKind.Artist, id, name, count(albums, "album"), coverArt)

/**
 * The things picked in selection mode. One kind at a time (a list holds one kind); it ends by itself when the last one is let
 * go of. `pool` is every item of the list it began in when the list is wholly known, which is what "select all" means.
 */
data class SelectionState(val items: List<ItemRef> = emptyList(), val pool: List<ItemRef> = emptyList()) {
    val active: Boolean get() = items.isNotEmpty()
    val count: Int get() = items.size
    fun has(ref: ItemRef) = items.any { it.key == ref.key }

    fun begin(first: ItemRef, pool: List<ItemRef> = emptyList()) = SelectionState(listOf(first), pool.filter { it.kind == first.kind })

    /** Picks `ref`, or lets go of it; a thing of another kind than the first is not picked. */
    fun toggle(ref: ItemRef): SelectionState = when {
        items.isEmpty() -> begin(ref)
        ref.kind != items.first().kind -> this
        has(ref) -> copy(items = items.filterNot { it.key == ref.key })
        else -> copy(items = items + ref)
    }

    val canSelectAll: Boolean get() = active && pool.size > 1
    val allSelected: Boolean get() = pool.isNotEmpty() && pool.all { has(it) }

    /** Everything of the list is picked; when it all is already, nothing is (which ends the mode). */
    fun selectAll(): SelectionState = if (allSelected) SelectionState() else copy(items = items + pool.filterNot { has(it) })
}

data class SelectionActions(val play: Boolean = false, val queue: Boolean = false, val playlist: Boolean = false, val favourite: Boolean = false, val keep: Boolean = false, val delete: Boolean = false)

/**
 * `following`: a member of a party follows the DJ, so what changes the player is not offered (the DJ lock). Songs of this
 * phone cannot be kept offline (nothing holds them but the phone) and only they can go on a playlist of the phone; a mix that is
 * not kept cannot be deleted; favourites are songs.
 */
fun selectionActions(items: List<ItemRef>, following: Boolean): SelectionActions {
    val first = items.firstOrNull() ?: return SelectionActions()
    val kind = first.kind
    return SelectionActions(
        play = !following,
        queue = !following,
        playlist = (kind == ItemKind.Song || kind == ItemKind.Album) && items.all { it.local },
        favourite = kind == ItemKind.Song,
        keep = kind != ItemKind.Artist && items.any { !it.local },
        delete = kind == ItemKind.Playlist && items.none { it.mix },
    )
}

/** Whether keeping offline means letting go: every server thing of the selection is kept already. */
fun keepMeansLetGo(items: List<ItemRef>, isKept: (String) -> Boolean): Boolean {
    val servers = items.filter { !it.local && it.offlineKind != null }
    return servers.isNotEmpty() && servers.all { isKept("${it.offlineKind}:${it.id}") }
}
