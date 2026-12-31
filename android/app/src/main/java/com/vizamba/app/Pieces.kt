package com.vizamba.app

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/* The parts pages are made of: headers, rows, tiles and carousels. */

// ---- shared pieces ----

@Composable
fun headerStart(rest: androidx.compose.ui.unit.Dp) = if (Settings.dockVisible.value && Settings.dockCorner.value == 0) Se.Size.DockRoom else rest

@Composable
fun headerEnd(rest: androidx.compose.ui.unit.Dp) = if (Settings.dockVisible.value && Settings.dockCorner.value == 1) Se.Size.DockRoom else rest

@Composable
fun Header(title: String, onBack: (() -> Unit)? = null, actions: @Composable RowScope.() -> Unit = {}) {
    Row(Modifier.fillMaxWidth().heightIn(min = Se.Size.HeaderH).padding(start = headerStart(if (onBack != null) Se.xxs else Se.m), end = headerEnd(Se.xs)), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
        if (onBack != null) IconButton(caretStart(), tr("Back"), Se.Primary, onClick = onBack)
        Text(title.upper(), style = Se.Label.copy(color = Se.Primary), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).semantics { heading() })
        actions()
    }
}

@Composable
fun TextRow(id: String?, title: String, subtitle: String, cover: CoverRef?, placeholder: Char = Ph.MUSIC_NOTES, artist: String? = null, onClick: () -> Unit) {
    val marked = labelled(id)
    Row(Modifier.fillMaxWidth().heightIn(min = Se.Size.SongRow).clickable(onClick = onClick).padding(end = Se.m), verticalAlignment = Alignment.CenterVertically) {
        Spacer(Modifier.width(Se.m))
        if (artist != null) ArtistCover(artist, Se.Size.RowArt) else Cover(cover, Se.Size.RowArt, placeholder)
        Column(Modifier.weight(1f).padding(start = Se.s, end = Se.xs)) {
            // The label follows the second line, or the name where there is none.
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
                Text(title, style = Se.Body, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                if (marked && subtitle.isEmpty()) LocalMark(onClick)
            }
            if (subtitle.isNotEmpty()) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
                Text(subtitle, style = Se.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                if (marked) LocalMark(onClick)
            }
        }
    }
}

/** A press opens an album, playlist or artist; a press and hold opens its sheet; in selection mode a press picks it. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Modifier.pressItem(item: ItemRef?, onClick: () -> Unit): Modifier {
    val pool = LocalSelectPool.current
    val hold = holdHaptic()
    val picking = item != null && Selection.active
    val picked = picking && item != null && Selection.has(item)
    return pickedWash(picked).combinedClickable(onClick = { if (picking && item != null) Selection.toggle(item) else onClick() }, onLongClick = item?.let { ref -> { hold(); if (picking) Selection.toggle(ref) else { Selection.menuPool = pool; ItemMenu.open.value = ref } } })
}

@Composable
fun Tile(id: String?, title: String, line: String, cover: CoverRef?, width: androidx.compose.ui.unit.Dp, placeholder: Char = Ph.MUSIC_NOTES, artist: String? = null, item: ItemRef? = null, smart: Boolean = false, ink: androidx.compose.ui.graphics.Color = Se.Muted, onClick: () -> Unit) {
    val picking = item != null && Selection.active
    Column(Modifier.width(width).pressItem(item, onClick)) {
        Box {
            if (artist != null) ArtistCover(artist, width) else Cover(cover, width, placeholder, ink = ink)
            if (labelled(id)) LocalTag(Modifier.align(Alignment.TopEnd).padding(Se.xs), onClick)
            if (picking && item != null) SelectMark(Selection.has(item), Modifier.align(Alignment.TopStart).padding(Se.xs))
        }
        Spacer(Modifier.height(Se.xs))
        Text(title, style = Se.Body, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (line.isNotEmpty()) {
            // A playlist that fills itself (a Navidrome smart playlist) carries its marker before the count.
            if (smart) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
                Icon(Ph.LIST_MAGNIFYING_GLASS, Se.Muted, Se.Size.IconXS, Modifier.semantics { contentDescription = tr("Smart playlist") })
                Text(line, style = Se.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis)
            } else Text(line, style = Se.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** The head of a section: its name in small spaced capitals, and its actions at the end (Show all, or the icons of a list). */
@Composable
fun SectionHeader(title: String, actions: @Composable RowScope.() -> Unit = {}) {
    Row(Modifier.fillMaxWidth().heightIn(min = Se.Target).padding(start = Se.m, end = Se.xxs), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
        // Two lines before anything is cut: a long heading beside its icons does not fit one in every language.
        Text(title.upper(), style = Se.Label, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).semantics { heading() })
        actions()
    }
}

/** Two cards side by side go under each other: with large text, or on a very narrow page. */
@Composable
fun stacks(): Boolean = androidx.compose.ui.platform.LocalDensity.current.fontScale >= Se.TextLarge || LocalPageW.current < Bp.Narrow

/** A row of tiles that runs to the page's edges and scrolls sideways. */
@Composable
fun Carousel(width: androidx.compose.ui.unit.Dp, state: androidx.compose.foundation.lazy.LazyListState = androidx.compose.foundation.lazy.rememberLazyListState(), content: androidx.compose.foundation.lazy.LazyListScope.() -> Unit) {
    val snap = androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior(state, androidx.compose.foundation.gestures.snapping.SnapPosition.Start)
    LazyRow(state = state, flingBehavior = snap, contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = Se.m), horizontalArrangement = Arrangement.spacedBy(Se.s), content = content)
}

@Composable
fun <T> produceList(key: Any, load: () -> List<T>): androidx.compose.runtime.State<List<T>> =
    androidx.compose.runtime.produceState(emptyList(), key) { value = withContext(Dispatchers.IO) { load() } }

/** Covers in a grid: three in a row on a phone (two with large text or on a narrow one), as many as fit on a wider page. */
@Composable
fun coverColumns(): Int {
    val pageW = LocalPageW.current
    return if (stacks() || pageW < Bp.Phone) 2 else ((pageW - Se.m * 2 + Se.s) / (Se.Size.GridTile + Se.s)).toInt().coerceIn(3, 6)
}

/** How wide each of `columns` is on this page. */
@Composable
fun tileWidth(columns: Int) = (LocalPageW.current - Se.m * 2 - Se.s * (columns - 1)) / columns

/** A grid with its title (how many there are) over it, each of its things as wide as its column. */
@Composable
fun TileGrid(columns: Int, title: String?, gap: androidx.compose.ui.unit.Dp = Se.m, content: androidx.compose.foundation.lazy.grid.LazyGridScope.(androidx.compose.ui.unit.Dp) -> Unit) {
    val pageW = LocalPageW.current
    val width = (pageW - Se.m * 2 - Se.s * (columns - 1)) / columns
    val state = androidx.compose.foundation.lazy.grid.rememberLazyGridState()
    ScrollsToTop(state)
    androidx.compose.runtime.LaunchedEffect(state.isScrollInProgress) { ListMotion.moving.value = state.isScrollInProgress }
    // (A list that goes away while it moves is not moving any more.)
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { ListMotion.moving.value = false } }
    androidx.compose.foundation.lazy.grid.LazyVerticalGrid(
        columns = androidx.compose.foundation.lazy.grid.GridCells.Fixed(columns),
        state = state,
        modifier = Modifier.fillMaxSize(),
        contentPadding = androidx.compose.foundation.layout.PaddingValues(start = Se.m, end = Se.m, bottom = Se.Size.ListEnd),
        horizontalArrangement = Arrangement.spacedBy(Se.s),
        verticalArrangement = Arrangement.spacedBy(gap),
    ) {
        // (The grid's own gap follows it, so it is no higher than its words need.)
        if (title != null) item(key = "title", span = { androidx.compose.foundation.lazy.grid.GridItemSpan(maxLineSpan) }) { Text(title.upper(), style = Se.Label, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = Se.s).semantics { heading() }) }
        content(width)
    }
}

/** A line under the results about the lyrics still being gathered, so a missing lyric match is not a mystery. */
/** Tiles in rows inside a list that also holds other things. */
fun <T> androidx.compose.foundation.lazy.LazyListScope.tileRows(all: List<T>, columns: Int, width: androidx.compose.ui.unit.Dp, tile: @Composable (T, androidx.compose.ui.unit.Dp) -> Unit) {
    items(all.chunked(columns)) { row ->
        Row(Modifier.padding(horizontal = Se.m).padding(bottom = Se.m), horizontalArrangement = Arrangement.spacedBy(Se.s)) { row.forEach { tile(it, width) } }
    }
}
