package com.vizamba.app

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PageSize
import androidx.compose.foundation.pager.PagerDefaults
import androidx.compose.foundation.pager.PagerSnapDistance
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.shape.CornerSize
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import kotlin.math.abs
import kotlin.math.max

/** Where an album of the row stands: `from` its place in the row, its side, and how much it is the front one (0 to 1). */
data class FrontPlace(val from: Float, val side: Float, val front: Float)

/**
 * The album `ahead` places after the front one (between two places while the row moves). `from` is measured from where the album
 * would stand in a row of small ones: those after the front album make room for it.
 */
fun frontPlace(ahead: Float, large: Float, small: Float): FrontPlace {
    val front = 1f - abs(ahead).coerceAtMost(1f)
    return FrontPlace((large - small) * ahead.coerceIn(0f, 1f), small + (large - small) * front, front)
}

@Composable
fun FrontAlbums(albums: List<Album>, state: PagerState, open: (String) -> Unit, play: (String) -> Unit) {
    val step = Se.Size.HomeBeside + Se.s
    HorizontalPager(
        state,
        Modifier.fillMaxWidth(),
        // The last album too can come to the front.
        contentPadding = PaddingValues(start = Se.m, end = (LocalPageW.current - Se.m - step).coerceAtLeast(Se.m)),
        pageSize = PageSize.Fixed(step),
        beyondViewportPageCount = 1,
        verticalAlignment = Alignment.CenterVertically,
        flingBehavior = PagerDefaults.flingBehavior(state, PagerSnapDistance.atMost(albums.size)),
        key = { albums.getOrNull(it)?.id ?: it },
    ) { page ->
        val album = albums.getOrNull(page) ?: return@HorizontalPager
        val leads by remember(state, page) { derivedStateOf { state.currentPage == page } }
        val ahead = { page - state.currentPage - state.currentPageOffsetFraction }
        val round = coverShape(Se.Size.HomeFront)
        val go = { open(album.id) }
        Layout({
            Column(Modifier.width(Se.Size.HomeFront).clip(round).clickable(onClickLabel = tr("Open"), onClick = go).then(if (leads) Modifier else Modifier.semantics { contentDescription = listOf(album.name, album.artist).filter { it.isNotEmpty() }.joinToString(", ") })) {
                Box(Modifier.graphicsLayer {
                    // Square where the box hangs from it, round where there is none.
                    val f = boxShare(ahead())
                    shape = round.copy(bottomStart = shrunk(round.bottomStart, 1f - f), bottomEnd = shrunk(round.bottomEnd, 1f - f))
                    clip = true
                }) {
                    SharpCover(album.coverArt, Se.Size.HomeFront, shape = RectangleShape)
                    if (labelled(album.id)) LocalTag(Modifier.align(Alignment.TopEnd).padding(Se.xs), go)
                }
                NameBox(
                    album.name, album.artist, coverColour(album.coverArt),
                    Modifier.fillMaxWidth().graphicsLayer { alpha = boxShare(ahead()) }.then(if (leads) Modifier else Modifier.clearAndSetSemantics {}),
                    style = Se.Body.copy(fontWeight = FontWeight.Bold), lineStyle = Se.Caption, least = Se.Size.UnderCover, live = leads,
                ) { if (leads) IconButton(Ph.PLAY, tr("Play"), enabled = !DjLock.on(), why = DjLock.why()) { play(album.id) } }
            }
            Column(Modifier.width(Se.Size.HomeBeside).clickable(onClick = go).clearAndSetSemantics {}) {
                Text(album.name, style = Se.Body.copy(fontWeight = FontWeight.Bold), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(album.artist, style = Se.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }) { parts, _ ->
            val large = Se.Size.HomeFront.roundToPx()
            val small = Se.Size.HomeBeside.roundToPx()
            val gap = Se.xs.roundToPx()
            val card = parts[0].measure(Constraints())
            val words = parts[1].measure(Constraints())
            val high = max(card.height, small + gap + words.height)
            layout(step.roundToPx(), high) {
                val at = ahead()
                val place = frontPlace(at, large.toFloat(), small.toFloat())
                val under = (gap + words.height) + (card.height - large - gap - words.height) * place.front
                val top = (high - place.side - under) / 2f
                card.placeRelativeWithLayer(place.from.toInt(), top.toInt()) {
                    transformOrigin = TransformOrigin(0f, 0f)
                    scaleX = place.side / large
                    scaleY = scaleX
                }
                words.placeRelativeWithLayer(place.from.toInt(), (top + place.side + gap).toInt()) { alpha = 1f - (2f * place.front).coerceAtMost(1f) }
            }
        }
    }
}

/** How much of the box is seen on an album `ahead` places away: the names under it go first, then the box comes. */
private fun boxShare(ahead: Float): Float = (2f * (1f - abs(ahead).coerceAtMost(1f)) - 1f).coerceAtLeast(0f)

private fun shrunk(of: CornerSize, share: Float) = CornerSize(0).let { none -> if (share <= 0f) none else object : CornerSize {
    override fun toPx(shapeSize: androidx.compose.ui.geometry.Size, density: androidx.compose.ui.unit.Density) = of.toPx(shapeSize, density) * share
} }

/** The row while it is still on its way: the front album and those beside it, as large as they will be. */
@Composable
fun FrontSkeleton() {
    Row(Modifier.padding(start = Se.m), horizontalArrangement = Arrangement.spacedBy(Se.s), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.width(Se.Size.HomeFront).height(Se.Size.HomeFront + Se.Size.UnderCover).clip(coverShape(Se.Size.HomeFront)).shimmer())
        SkeletonTiles(Se.Size.HomeBeside, 2, inset = false)
    }
}
