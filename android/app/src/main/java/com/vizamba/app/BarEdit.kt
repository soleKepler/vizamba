package com.vizamba.app

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp

enum class BarItem(val key: String, val glyph: Char, val label: String) {
    Home("home", Ph.HOUSE, "Home"),
    Library("library", Ph.BOOKS, "Library"),
    Search("search", Ph.SEARCH, "Search"),
    Party("party", Ph.USERS_THREE, "Party"),
    Profile("profile", Ph.USER, "Profile"),
    Artists("artists", Ph.MICROPHONE_STAGE, "Artists"),
    Albums("albums", Ph.VINYL_RECORD, "Albums"),
    Songs("songs", Ph.MUSIC_NOTES, "Songs"),
    Playlists("playlists", Ph.PLAYLIST, "Playlists"),
    Local("local", Ph.FOLDER_OPEN, "Local"),
    Favourites("favourites", Ph.STAR, "Favourites");

    /** The kind of the Library this place opens (null when it is not one). */
    val tab: Int? get() = when (this) { Artists -> 0; Albums -> 1; Songs -> 2; Playlists -> 3; Local -> 4; else -> null }

    fun page(): Page = when (this) {
        Home -> Page.Home
        Library -> Page.Library
        Search -> Page.Search
        Party -> Page.Party
        Profile -> Page.Profile
        Favourites -> Page.Favourites
        else -> Page.LibraryTab(tab ?: 0)
    }
}

/** Which places the bar holds and in which order; chosen in Edit mode and kept on the phone. */
object BarLayout {
    const val MAX = 5
    const val MIN = 2
    val defaults = listOf(BarItem.Home, BarItem.Library, BarItem.Search, BarItem.Party, BarItem.Profile)
    val items = mutableStateListOf<BarItem>().also { it.addAll(defaults) }
    val editing = mutableStateOf(false)
    /** The place being changed (its index; one past the last = a new place). */
    val picking = mutableStateOf<Int?>(null)

    fun shown(): List<BarItem> = items.filter { !(it == BarItem.Party && Settings.dockVisible.value && Settings.dockItem.value == 4) }

    /** The kinds of the Library that have a place of their own. */
    fun kinds(): Set<Int> = items.mapNotNull { it.tab }.toSet()

    fun load(context: Context) {
        val saved = (context.getSharedPreferences("bar", Context.MODE_PRIVATE).getString("items", null) ?: return).split(',').mapNotNull { k -> BarItem.values().firstOrNull { it.key == k } }.distinct()
        if (saved.size in MIN..MAX) { items.clear(); items.addAll(saved) }
    }

    private fun save(context: Context) = context.getSharedPreferences("bar", Context.MODE_PRIVATE).edit().putString("items", items.joinToString(",") { it.key }).apply()

    fun reset(context: Context) { items.clear(); items.addAll(defaults); save(context) }

    /** Puts a bar that was reset back. */
    fun restore(context: Context, before: List<BarItem>) { items.clear(); items.addAll(before); save(context) }

    /** Puts `item` at `index` (or adds it when `index` is past the end); an item that is already in the bar swaps places with the one there. */
    fun place(context: Context, index: Int, item: BarItem) {
        val at = items.indexOf(item)
        if (index >= items.size) { if (at < 0 && items.size < MAX) items.add(item) }
        else if (at >= 0 && at != index) { items[at] = items[index]; items[index] = item }
        else if (at < 0) items[index] = item
        save(context)
    }

    fun move(context: Context, index: Int, by: Int) {
        val to = index + by
        if (index !in items.indices || to !in items.indices) return
        val a = items[index]; items[index] = items[to]; items[to] = a
        picking.value = to
        save(context)
    }

    /** Puts the bar in the order the user dragged it to. */
    fun apply(context: Context, next: List<BarItem>) { if (next.size == items.size && next.toSet() == items.toSet()) { items.clear(); items.addAll(next); save(context) } }

    fun remove(context: Context, index: Int) {
        if (items.size > MIN && index in items.indices) { items.removeAt(index); save(context) }
    }

    /** The place that stands for `page`, if the bar has one: a kind's own place first, else Library for its pages. */
    fun selected(page: Page): BarItem? {
        val own = when (page) {
            Page.Home -> BarItem.Home
            Page.Library -> BarItem.Library
            is Page.LibraryTab -> items.firstOrNull { it.tab == page.tab } ?: BarItem.Library
            is Page.AlbumPage, is Page.ArtistPage, is Page.PlaylistPage -> BarItem.Library
            Page.Favourites -> if (BarItem.Favourites in items) BarItem.Favourites else BarItem.Library
            Page.Search -> BarItem.Search
            Page.Party, is Page.UserPage -> BarItem.Party
            Page.Profile, Page.Settings, Page.Equalizer -> BarItem.Profile
            is Page.People -> if (page.user.isEmpty()) BarItem.Profile else BarItem.Party
        }
        return own.takeIf { it in items }
    }
}

/**
 * The sheet that opens on a place of the bar in Edit mode: choose what stands there, move it, or take it away. A page that is
 * already in the bar swaps places with the one chosen.
 */
@Composable
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
fun BarPicker(index: Int, close: () -> Unit) {
    val context = LocalContext.current
    val adding = index >= BarLayout.items.size
    androidx.compose.material3.ModalBottomSheet(onDismissRequest = close, containerColor = Se.Overlay, shape = sheetShape(), dragHandle = null) {
        SheetBars()
        Column(Modifier.fillMaxWidth().background(Se.Overlay).edge(Se.Strong, top = true).padding(vertical = Se.xs).verticalScroll(rememberScrollState())) {
            Text(if (adding) tr("Add a place to the bar") else trf("Place {0} of {1}", index + 1, BarLayout.items.size), style = Se.Body.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Bold), modifier = Modifier.padding(horizontal = Se.m, vertical = Se.xs))
            Spacer(Modifier.fillMaxWidth().height(Se.Size.Hairline).background(Se.Line))
            // What can be done with this place comes first, so it is in reach without scrolling.
            if (!adding) {
                Row(Modifier.fillMaxWidth().padding(horizontal = Se.xs), horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalAlignment = Alignment.CenterVertically) {
                    IconButton(caretStart(), moveWords(end = false), Se.Primary, enabled = index > 0) { BarLayout.move(context, index, -1) }
                    IconButton(caretEnd(), moveWords(end = true), Se.Primary, enabled = index < BarLayout.items.size - 1) { BarLayout.move(context, index, 1) }
                    Spacer(Modifier.weight(1f))
                    QuietButton(tr("Remove from the bar")) { if (BarLayout.items.size > BarLayout.MIN) { BarLayout.remove(context, index); close() } else Say.it(trf("The bar keeps at least {0} places.", BarLayout.MIN)) }
                }
                Spacer(Modifier.fillMaxWidth().height(Se.Size.Hairline).background(Se.Line))
            }
            BarItem.values().forEach { item ->
                val here = !adding && BarLayout.items.getOrNull(index) == item
                val elsewhere = !here && item in BarLayout.items
                // When adding, a page that is already in the bar cannot be added again.
                val enabled = !(adding && elsewhere)
                Row(Modifier.fillMaxWidth().heightIn(min = Se.Target).then(if (enabled) Modifier.clickable { BarLayout.place(context, index, item); close() } else Modifier).padding(horizontal = Se.m), verticalAlignment = Alignment.CenterVertically) {
                    Icon(item.glyph, if (here) Se.Accent else if (enabled) Se.Secondary else Se.Disabled, Se.Size.IconM)
                    Spacer(Modifier.width(Se.s))
                    Text(tr(item.label), style = Se.Body.copy(color = if (here) Se.Accent else if (enabled) Se.Primary else Se.Disabled), modifier = Modifier.weight(1f))
                    if (here) Icon(Ph.CHECK, Se.Accent, Se.Size.IconS) else if (elsewhere) Text(if (adding) tr("In the bar") else tr("Swap"), style = Se.Caption)
                }
            }
        }
    }
}
