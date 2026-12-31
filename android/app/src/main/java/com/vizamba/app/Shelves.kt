package com.vizamba.app

import android.os.SystemClock
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalViewConfiguration
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** How the shelves stand: the one that leads, the others side by side (`across` in a row; the last row may have fewer), and the rows at the end. */
data class Shelves(val lead: Int?, val pairs: List<List<Int>>, val rows: List<Int>)

const val RADIO = 5

fun shelves(order: List<Int>, radio: Boolean, across: Int = 2): Shelves {
    val cards = order.filter { it != RADIO }
    val others = cards.drop(1)
    // One card alone on a wide page's last row would be mostly empty: then two stand in a row.
    val row = if (across > 2 && others.size > across && others.size % across == 1) 2 else across
    return Shelves(cards.firstOrNull(), others.chunked(row), order.filter { it == RADIO && radio })
}

/** The page of a kind has the Library under it, unless the bar has a place of its own for it: Back then leads there. */
fun withLibrary(stack: List<Page>, inBar: Set<Int>): List<Page> {
    val root = stack.firstOrNull()
    return if (root is Page.LibraryTab && root.tab !in inBar) listOf(Page.Library) + stack else stack
}

/** The shelf a held one is carried onto: the one whose middle is nearest to its own. */
fun shelfUnder(at: Offset, places: Map<Int, Rect>, order: List<Int>): Int? = order.filter { it in places }.minByOrNull { (places.getValue(it).center - at).getDistanceSquared() }

/** What stands on a shelf: a cover, or an artist's own picture. */
private data class OnShelf(val cover: String? = null, val artist: String? = null)

private class ShelfOf(val line: String, val things: List<OnShelf>)

/** As many different covers as a card's fan holds. */
private const val ON_SHELF = 3

private fun covers(all: List<String?>) = all.filterNotNull().distinct().take(ON_SHELF).map { OnShelf(cover = it) }

private fun shelfOf(id: Int, c: Counts): ShelfOf = when (id) {
    0 -> ShelfOf(count(c.artists, "artist"), Library.artists(0, ON_SHELF.toLong()).map { OnShelf(artist = it.id) })
    1 -> ShelfOf(count(c.albums, "album"), covers(Library.albums(0, 40).map { it.coverArt }))
    2 -> ShelfOf(count(c.songs, "song"), covers(Library.songs(0, 60).map { it.coverArt }))
    3 -> Library.playlists().let { l -> ShelfOf(count(l.size, "playlist"), covers(l.map { it.coverArt })) }
    4 -> if (LocalMusic.folder.value == null) ShelfOf(tr("Music on this phone"), emptyList()) else Library.localSongs().let { l -> ShelfOf(count(l.size, "song"), covers(l.map { it.coverArt })) }
    else -> ShelfOf(if (c.hasServer) Radio.stations().takeIf { it.problem == null }?.let { count(it.list.size, "station") } ?: "" else "", emptyList())
}

@Composable
fun LibraryScreen(refresh: Int, open: (Page) -> Unit) {
    val context = LocalContext.current
    val counts by produceState<Counts?>(null, refresh, LocalMusic.version.intValue) { value = withContext(Dispatchers.IO) { Library.counts() } }
    val editing = BarLayout.editing.value
    val scroll = rememberScrollState()
    ScrollsToTop(scroll)
    Column(Modifier.fillMaxSize()) {
        Header(tr("Library"))
        val c = counts ?: return@Column
        // In Edit mode every kind is there (the hidden ones faded); otherwise those the user chose that hold something: an empty shelf
        // leads nowhere. Playlists always has Favourites, Local its folder.
        val order = if (editing) LibraryTabs.editing() else LibraryTabs.visible.filter { when (it) { 0 -> c.artists > 0; 1 -> c.albums > 0; 2 -> c.songs > 0; else -> true } }
        val stand = shelves(order, !ServerKind.jellyfin.value, if (LocalPageW.current >= Bp.Rail) 3 else 2)
        val filled = remember { mutableStateMapOf<Int, ShelfOf>() }
        order.forEach { id ->
            androidx.compose.runtime.LaunchedEffect(id, refresh, c, LocalMusic.folder.value, Mixes.changed.intValue, I18n.language) { filled[id] = withContext(Dispatchers.IO) { shelfOf(id, c) } }
        }
        // No two cards look alike: another of a card's covers comes to the front, or its colour is turned.
        val cards = order.filter { it != RADIO }
        val tints = cards.map { id ->
            val things = filled[id]?.things.orEmpty()
            List(ON_SHELF) { i -> things.getOrNull(i).let { t -> if (t?.artist != null) faceColour(artistFace(t.artist)) else coverColour(t?.cover) } }.take(things.size)
        }
        val colours = cards.zip(cardColours(tints)).toMap()
        val stacked = stacks()
        val room = LocalPageW.current - Se.m * 2
        val beside = stand.pairs.maxOfOrNull { it.size } ?: 1
        val part = if (stacked) room else (room - Se.s * (beside - 1)) / beside
        val above = !stacked && iconsAbove(stand.pairs.filter { it.size > 1 }.flatten().map { tr(LibraryTabs.of(it).name) }, part)

        val movable = order.filter { it in LibraryTabs.visible && it != RADIO }
        val drag = remember { ShelfDrag() }
        val shelf: @Composable (Int, Modifier, Boolean, Boolean) -> Unit = { id, m, lead, across ->
            key(id) {
                val tab = LibraryTabs.of(id)
                val away = editing && id !in LibraryTabs.visible
                // Only in Edit mode is a shelf held and moved.
                val held = if (editing) Modifier.shelfHold(id, drag, movable, { LibraryTabs.drag(context, id, it) }) { LibraryTabs.picking.value = id } else Modifier
                val press = { if (drag.quiet()) { if (editing) LibraryTabs.picking.value = id else open(Page.LibraryTab(id)) } }
                val on = filled[id]
                val glyph = if (away) Ph.EYE_SLASH else tab.glyph
                val framed = if (editing) Modifier.border(Se.Size.Hairline, Se.Accent.copy(alpha = Se.Tint.Outline), Se.Soft) else Modifier
                if (id == RADIO) Row(m.then(held).songCard().then(framed).clickable(onClick = press).heightIn(min = Se.Size.SongCardSlim).padding(horizontal = Se.s), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
                    Icon(glyph, if (away) Se.Disabled else Se.Accent, Se.l)
                    Text(tr(tab.name), style = Se.Body.copy(color = if (away) Se.Disabled else Se.Primary, fontWeight = FontWeight.Bold), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                    Text(on?.line ?: "", style = Se.Caption, maxLines = 1)
                } else {
                    val (front, colour) = colours[id] ?: (0 to null)
                    val things = fronted(on?.things.orEmpty(), front)
                    val side = Fan.sideFor((if (across) room else part).value - 2 * Se.xxs.value, (if (lead) Se.Size.FanLead else Se.Size.FanSmall).value).dp
                    KindCard(tab.glyph, tr(tab.name), on?.line ?: " ", !away, lead, above && !across, side, m.then(held).then(framed), colour, on?.let { things.size }, null, press, if (editing) Modifier.clickable(onClick = press) else null, glyph) { i, size ->
                        val t = things[i]
                        if (t.artist != null) ArtistCover(t.artist, size) else Cover(coverOf(t.cover, COVER_PX), size)
                    }
                }
            }
        }
        Column(Modifier.fillMaxSize().scrollbar(scroll).verticalScroll(scroll).padding(start = Se.m, end = Se.m, bottom = Se.Size.ListEnd).then(drag.box(movable)), verticalArrangement = Arrangement.spacedBy(Se.s)) {
            if (c.songs == 0 && !editing) EmptyState(Ph.MUSIC_NOTES, tr("No music yet"), tr("Your library is empty. Connect a server in Settings, or play music files from Library > Local."), tr("Settings") to { open(Page.Settings) })
            stand.lead?.let { shelf(it, Modifier.fillMaxWidth(), true, true) }
            stand.pairs.forEach { two ->
                if (stacked || two.size == 1) two.forEach { shelf(it, Modifier.fillMaxWidth(), false, true) }
                else Row(Modifier.height(IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(Se.s)) { two.forEach { shelf(it, Modifier.weight(1f).fillMaxHeight(), false, false) } }
            }
            stand.rows.forEach { shelf(it, Modifier.fillMaxWidth(), false, true) }
        }
    }
}

private class ShelfDrag {
    var id by mutableStateOf<Int?>(null)
    var moved by mutableStateOf(Offset.Zero)
    val places = mutableStateMapOf<Int, Rect>()
    var ground: LayoutCoordinates? = null
    var travelled = 0f
    var lastHold by mutableLongStateOf(0L)

    /** A press that ends a hold is not a tap. */
    fun quiet() = SystemClock.uptimeMillis() - lastHold > TAP_AFTER_HOLD_MS

    fun onto(order: List<Int>): Int? = id?.let { held -> places[held]?.let { shelfUnder(it.center + moved, places, order) } }

    /** Where the shelves stand, with the drop box over the one the held shelf will take the place of. */
    fun box(order: List<Int>): Modifier = Modifier.onGloballyPositioned { ground = it }.drawWithContent {
        drawContent()
        val at = onto(order)?.takeIf { it != id }?.let { places[it] } ?: return@drawWithContent
        drawRoundRect(Se.Accent.copy(alpha = Se.Tint.Drop), at.topLeft, Size(at.width, at.height), CornerRadius(Themes.now.soft.toPx()))
    }
}

/** Held and moved, a shelf goes to another place; held and let go, it opens its sheet. A hidden one stays where it is. */
@Composable
private fun Modifier.shelfHold(id: Int, drag: ShelfDrag, order: List<Int>, move: (Int) -> Unit, sheet: () -> Unit): Modifier {
    val hold = holdHaptic()
    val slop = LocalViewConfiguration.current.touchSlop
    val context = LocalContext.current
    val now by androidx.compose.runtime.rememberUpdatedState(order)
    val go by androidx.compose.runtime.rememberUpdatedState(move)
    val lifted = drag.id == id
    val at = order.indexOf(id)
    val actions = if (at < 0) emptyList() else listOf(
        CustomAccessibilityAction(tr("Move up")) { LibraryTabs.move(context, id, -1); true },
        CustomAccessibilityAction(tr("Move down")) { LibraryTabs.move(context, id, 1); true },
    )
    return this.onGloballyPositioned { me -> drag.ground?.takeIf { it.isAttached }?.localBoundingBoxOf(me, false)?.let { if (drag.id == null && drag.places[id] != it) drag.places[id] = it } }
        .zIndex(if (lifted) 1f else 0f)
        .graphicsLayer { if (drag.id == id) { translationX = drag.moved.x; translationY = drag.moved.y } }
        .then(if (lifted) Modifier.clip(Se.Soft).background(Se.Lifted).border(Se.Size.Rail, Se.Accent.copy(alpha = Se.Tint.Outline), Se.Soft) else Modifier)
        .pointerInput(id) {
            fun end(dropped: Boolean) {
                val to = drag.onto(now)
                if (dropped && drag.travelled < slop) sheet() else if (dropped && drag.id == id && to != null && to != id) go(to)
                drag.lastHold = SystemClock.uptimeMillis()
                drag.id = null; drag.moved = Offset.Zero
            }
            detectDragGesturesAfterLongPress(
                onDragStart = { hold(); drag.travelled = 0f; drag.moved = Offset.Zero; drag.lastHold = SystemClock.uptimeMillis(); if (id in now) drag.id = id },
                onDragEnd = { end(true) },
                onDragCancel = { end(false) },
            ) { change, by ->
                change.consume()
                drag.travelled += by.getDistance()
                if (drag.id == id) drag.moved += by
            }
        }
        .semantics { customActions = actions }
}
