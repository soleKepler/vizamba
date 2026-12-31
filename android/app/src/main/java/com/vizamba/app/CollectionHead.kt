package com.vizamba.app

import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
import kotlin.math.max
import kotlin.math.roundToInt

/** How far a head has drawn together after `offset` pixels of the `room` it has for it: 0 whole, 1 small. */
fun headShrink(offset: Float, room: Float): Float = if (room <= 0f) (if (offset > 0f) 1f else 0f) else (offset / room).coerceIn(0f, 1f)

/**
 * Where a head comes to rest when a scroll ends `offset` pixels down, its words changing from `from` to `room`: at the nearer end,
 * never half way between two looks. `whole`: the list is too short to go on, so it goes back. Null where it may stay.
 */
fun headRest(offset: Int, from: Int, room: Int, whole: Boolean): Int? =
    if (offset <= from || offset >= room) null else if (whole || offset - from < room - offset) from else room

/** The scroll place of a head: read while it is laid out and drawn, never while composing. */
private class HeadPlace(val list: LazyListState) {
    /** The heights of the header, of the card whole and small, in pixels, and where the card's words begin to change. */
    var header by mutableIntStateOf(0)
    var whole by mutableIntStateOf(0)
    var small by mutableIntStateOf(0)
    var turn by mutableIntStateOf(0)
    val room get() = (whole - small).coerceAtLeast(0)

    /** The first item is the head's own place in the list and higher than `room`, so what is past it is small. */
    val offset get() = if (list.firstVisibleItemIndex > 0) room else list.firstVisibleItemScrollOffset.coerceAtMost(room)
    val shrink get() = headShrink(offset.toFloat(), room.toFloat())
}

/** What a collection's head shows. `picture` and `wide` fill the place they are given. */
class HeadContent(
    val kind: String,
    val name: String,
    /** Under the name: the artist, or what an artist has; `lineGo` where it leads. */
    val line: String = "",
    val lineGo: (() -> Unit)? = null,
    /** A third line, on the whole card only. */
    val more: String = "",
    val colour: androidx.compose.ui.graphics.Color?,
    val picture: @Composable () -> Unit,
    /** A picture across the page with the box under it, where the page is tall enough. */
    val wide: (@Composable () -> Unit)? = null,
    val actions: @Composable RowScope.() -> Unit,
)

/** The head, and the page's list under it. */
@Composable
fun CollectionPage(head: HeadContent, state: LazyListState, back: () -> Unit, content: LazyListScope.() -> Unit) {
    val place = remember(state) { HeadPlace(state) }
    val pageW = LocalPageW.current
    // Beside the picture the name needs room; without it the box goes under the picture.
    val narrow = pageW - Se.Size.AlbumCard - Se.m - Se.xs < Se.Size.NameLeast
    val above = when {
        head.wide != null && tallPage() -> head.wide
        narrow -> head.picture
        else -> null
    }
    val moving = moves()
    val settle = seTween<Float>(Se.Motion.State)
    LaunchedEffect(state, moving) {
        snapshotFlow { state.isScrollInProgress }.collect { scrolling ->
            if (scrolling) return@collect
            val at = place.offset
            val to = headRest(at, place.turn, place.room, whole = !state.canScrollForward) ?: return@collect
            if (moving) state.animateScrollBy((to - at).toFloat(), settle) else state.scrollBy((to - at).toFloat())
        }
    }
    Layout({
        HeadGlow(head.colour, place)
        SeLazyColumn(Modifier.fillMaxSize(), state = state, contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = Se.Size.ListEnd)) {
            // As high as the head is while whole: the list starts under it.
            item { Box(Modifier.fillMaxWidth().layout { m, c -> (place.header + place.whole).let { h -> m.measure(Constraints.fixed(c.maxWidth, h)).let { p -> layout(p.width, h) { p.place(0, 0) } } } }) }
            content()
        }
        // Over the list once rows pass under it; while the head is whole its ground lets the colour through.
        Box(Modifier.drawBehind { drawRect(Se.Base, alpha = place.shrink) }) { Header(tr(head.kind), back) }
        HeadCard(head, above, place, minOf(pageW, Se.Size.ArtistPicture))
    }, Modifier.fillMaxSize()) { parts, room ->
        val loose = room.copy(minWidth = 0, minHeight = 0)
        // The head first: the list's first item is as high as the head says it is.
        val header = parts[2].measure(loose.copy(minWidth = room.maxWidth))
        if (place.header != header.height) place.header = header.height
        val card = parts[3].measure(loose.copy(minWidth = room.maxWidth))
        val list = parts[1].measure(room)
        val glow = parts[0].measure(loose)
        layout(room.maxWidth, room.maxHeight) {
            glow.place(0, 0)
            list.place(0, 0)
            header.place(0, 0)
            card.place(0, header.height)
        }
    }
}

@Composable
private fun HeadGlow(colour: androidx.compose.ui.graphics.Color?, place: HeadPlace) {
    val seen by remember(place) { derivedStateOf { place.shrink < 1f } }
    val density = LocalDensity.current
    val bar = WindowInsets.statusBars.getTop(density)
    if (!seen || !Settings.gradients.value || !Themes.now.gradients) { Box(Modifier); return }
    val wash by androidx.compose.animation.animateColorAsState(colour ?: Se.Track, seTween(Se.Motion.Accent), label = "head-wash")
    // One field behind the header, as strong as its own bright words allow, and one behind the first songs, held for the quiet
    // words there. The card lies over where they meet.
    val lap = with(density) { cardTop().roundToPx() }
    Box(Modifier.graphicsLayer { alpha = 1f - place.shrink; compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.ModulateAlpha }) {
        Box(Modifier.span { -bar to bar + place.header + lap }.flowField(wash, Se.Base, flowLimit(Se.Base, Se.Primary), COLLECTION_WASH))
        Box(Modifier.span { place.header + lap to place.whole - lap + Se.Size.HeadGlow.roundToPx() }.flowField(wash, Se.Base, flowLimit(Se.Base, Se.Secondary), COLLECTION_WASH, Se.FlowField.HomeFadeFrom))
    }
}

/** As wide as the page, from one height and so high, both read while it is laid out; it takes no room itself. */
private fun Modifier.span(place: androidx.compose.ui.unit.Density.() -> Pair<Int, Int>): Modifier = layout { m, c ->
    val (top, high) = place()
    val p = m.measure(Constraints.fixed(c.maxWidth, high.coerceAtLeast(0)))
    layout(p.width, 0) { p.place(0, top) }
}

/** The drift of the gradient behind a collection's head (Home's is 0, its cards have their own). */
private const val COLLECTION_WASH = 16

/**
 * The card between its two looks. The picture beside the box draws together with it; one `above` the box slides away under it, and
 * the small picture comes in from the side on the last stretch. The words change from the whole card's to the small one's.
 */
@Composable
private fun HeadCard(head: HeadContent, above: (@Composable () -> Unit)?, place: HeadPlace, aboveH: androidx.compose.ui.unit.Dp) {
    val inks = boxInksOf(head.colour)
    Layout({
        Box(propagateMinConstraints = true) { above?.invoke() }
        Box(propagateMinConstraints = true) { head.picture() }
        Box(Modifier.nameBoxFill(inks))
        NameBox(
            head.name, head.line, head.colour, Modifier, more = head.more, style = Se.Display.takeIf { above != null } ?: Se.Title, lines = 2,
            under = above == null, lineGo = head.lineGo, filled = false, actions = head.actions,
        )
        NameBox(head.name, head.line, head.colour, Modifier, style = Se.Title, lineGo = head.lineGo, filled = false, actions = head.actions)
    }, Modifier.clip(fullCardShape())) { parts, room ->
        val w = room.maxWidth
        val beside = if (above != null) 0 else Se.Size.AlbumCard.roundToPx()
        val small = Se.Size.SmallCard.roundToPx()
        val picH = if (above != null) aboveH.roundToPx() else 0
        fun words(i: Int, side: Int, least: Int) = parts[i].measure(Constraints((w - side).coerceAtLeast(0), (w - side).coerceAtLeast(0), least, Constraints.Infinity))
        val long = words(3, beside, if (above != null) Se.Size.NameBoxLarge.roundToPx() else beside)
        val short = words(4, small, small)
        val whole = max(picH + long.height, short.height)
        if (place.whole != whole) place.whole = whole
        if (place.small != short.height) place.small = short.height
        val turn = if (above != null) (whole - short.height - small).coerceAtLeast(0) else 0
        if (place.turn != turn) place.turn = turn
        val offset = place.offset
        val h = whole - offset
        val k = headShrink((offset - turn).toFloat(), (whole - short.height - turn).toFloat())
        val side = lerp(beside, small, k)
        val boxH = if (above != null) lerp(long.height, short.height, k).coerceAtMost(h) else h
        val top = h - boxH
        val wide = if (above != null) parts[0].measure(Constraints.fixed(w, picH)) else null
        val picture = if (side > 0) parts[1].measure(Constraints.fixed(side, boxH)) else null
        val fill = parts[2].measure(Constraints.fixed((w - side).coerceAtLeast(0), boxH))
        layout(w, h) {
            // It gives way evenly above and below, so its middle stays in view the longest.
            if (top > 0) wide?.place(0, (top - picH) / 2)
            picture?.placeRelative(0, top)
            fill.placeRelative(side, top)
            // Only the words that are seen are there to be pressed or read out.
            if (k < 0.5f) long.placeRelativeWithLayer(w - long.width, top) { alpha = 1f - k * 2f }
            else short.placeRelativeWithLayer(w - short.width, top + (boxH - short.height)) { alpha = k * 2f - 1f }
        }
    }
}

/** Pictures of a collection fill the place the head gives them; the card's own corners round them. */
@Composable
fun HeadCover(cover: String?, placeholder: Char = Ph.MUSIC_NOTES, animated: Boolean = false) {
    Box {
        Cover(coverOf(cover, COVER_PX), 0.dp, placeholder, fill = true, shape = androidx.compose.ui.graphics.RectangleShape)
        if (cover != null) {
            SharpCover(cover, Modifier.fillMaxSize())
            if (animated) AnimatedCoverOverlay(cover, androidx.compose.ui.graphics.RectangleShape)
        }
    }
}

/** Shuffle and Play in a name box, Play last and largest. */
@Composable
fun RowScope.HeadPlay(songs: List<Song>, play: Play) {
    IconButton(Ph.SHUFFLE, tr("Shuffle"), enabled = songs.isNotEmpty()) { play(songs.shuffled(), 0) }
    IconButton(Ph.PLAY, tr("Play"), enabled = songs.isNotEmpty(), size = Se.xl) { play(songs, 0) }
}

/** "8 songs · 29 min", as the line over a list's songs says it. */
fun songsLine(songs: List<Song>): String = listOfNotNull(count(songs.size, "song"), lengthWords(songs.sumOf { it.seconds })).joinToString(" · ")

/** A length in words, to the minute; null for nothing. */
fun lengthWords(seconds: Int): String? {
    val minutes = (seconds / 60f).roundToInt()
    return when {
        minutes <= 0 -> null
        minutes < 60 -> trf("{0} min", minutes)
        minutes % 60 == 0 -> trf("{0} h", minutes / 60)
        else -> trf("{0} h", minutes / 60) + " " + trf("{0} min", minutes % 60)
    }
}
