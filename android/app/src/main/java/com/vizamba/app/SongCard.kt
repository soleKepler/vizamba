package com.vizamba.app

import androidx.compose.foundation.clickable
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

/**
 * The face of a card in a list (the computer's `song_card`): the raised surface with a faint hairline, rounded as a large picture
 * is; the wash of what is `on` (playing) takes its place. A card nothing reaches the corners of needs no clip (`clipped`): a long
 * list draws faster without one around every row.
 */
fun Modifier.songCard(on: Boolean = false, clipped: Boolean = true): Modifier {
    val shape = coverShape(Se.Size.CoverLarge)
    val heavy = Themes.now.frame > Se.Size.Hairline
    return (if (clipped) clip(shape) else this).background(if (on) Se.Accent.copy(alpha = Se.Tint.Current) else Se.Primary.copy(alpha = Se.Tint.Surface), shape)
        .border(if (heavy) Themes.now.frame else Se.Size.Hairline, if (heavy) Se.Line else Se.Primary.copy(alpha = Se.Tint.EdgeOff), shape)
}

/**
 * A song in a list. With a `number` it is the slimmer card of an album's own page: the number stands where the cover would, and the
 * artist only where it is another one than the page's (`pageArtist`); a card with a cover names its album there. A swipe to one side queues it, to the other stars it.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun SongCard(song: Song, extra: String? = null, number: Int? = null, pageArtist: String? = null, onClick: () -> Unit) {
    val menu = LocalSongMenu.current
    val compact = LocalPageW.current < Bp.Compact
    val scope = rememberCoroutineScope()
    val hold = holdHaptic()
    val favourite = Favourites.has(song.id)
    val like = SwipeAction(Ph.STAR, if (favourite) tr("Remove from favourites") else tr("Add to favourites")) {
        scope.launch { Favourites.toggle(song.id).takeIf { it.isNotEmpty() }?.let { Say.it(it) } }
    }
    // In selection mode a press picks the card instead of playing it, and there is nothing to swipe.
    val pool = LocalSelectPool.current
    val ref = remember(song) { song.ref() }
    val picking = Selection.active
    val picked = picking && Selection.has(ref)
    val current = CurrentSong.id.value == song.id
    // The gap to the next card belongs to this one, so a list counts whole rows.
    Box(Modifier.padding(start = Se.m, end = Se.m, bottom = Se.xs)) {
        SwipeRow(right = if (picking) null else queueSwipe(song, LocalPlayerController.current), left = if (picking) null else like, shape = coverShape(Se.Size.CoverLarge)) {
            Row(
                Modifier.fillMaxWidth().songCard(current, clipped = false).pickedWash(picked, coverShape(Se.Size.CoverLarge))
                    .combinedClickable(interactionSource = null, indication = CardWash, onClick = { if (picking) Selection.toggle(ref) else onClick() }, onLongClick = { hold(); if (picking) Selection.toggle(ref) else { Selection.menuPool = pool; menu(song) } })
                    .heightIn(min = if (number == null) Se.Size.SongCard else Se.Size.SongCardSlim)
                    .padding(start = if (number == null) Se.s - Se.Size.Rail else 0.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (number == null) Box {
                    Cover(coverOf(song.coverArt, COVER_PX), Se.Size.RowArt)
                    if (picking) SelectMark(picked, Modifier.align(Alignment.TopStart).padding(Se.xxs))
                    if (current) Box(Modifier.matchParentSize().clip(coverShape(Se.Size.RowArt)).background(Se.Base.copy(alpha = Se.Tint.Scrim)), contentAlignment = Alignment.Center) { PlayingBars(CurrentSong.playing.value) }
                } else Box(Modifier.widthIn(min = Se.Size.RowArt), contentAlignment = Alignment.Center) {
                    if (picking) SelectMark(picked) else if (current) PlayingBars(CurrentSong.playing.value) else Text(number.toString(), style = Se.Clock, maxLines = 1)
                }
                Column(Modifier.weight(1f).padding(start = if (number == null) Se.s else 0.dp, end = Se.xs, top = Se.xxs, bottom = Se.xxs)) {
                    val open = LocalOpen.current
                    val names = listOfNotNull(
                        song.artist.takeIf { it.isNotEmpty() && it != pageArtist }?.let { it to song.artistId?.let { id -> { open(Page.ArtistPage(id)) } } },
                        song.album.takeIf { it.isNotEmpty() && number == null && (!compact || song.artist == pageArtist) }?.let { it to song.albumId?.let { id -> { open(Page.AlbumPage(id)) } } },
                    )
                    val marked = labelled(song.id)
                    NameLine(song.title, Se.Body.copy(color = if (current) Se.Accent else Se.Primary, fontWeight = FontWeight.Bold), if (marked && names.isEmpty()) { -> LocalMark(onClick) } else null)
                    if (names.isNotEmpty()) LinkLine(names, mark = if (marked) { -> LocalMark(onClick) } else null)
                }
                if (extra != null) Text(extra, style = Se.Caption, modifier = Modifier.padding(end = Se.xs))
                if (song.id in Offline.readyIds.value) { val kept = tr("Kept offline"); Icon(Ph.DOWNLOAD, Se.Secondary, Se.m, Modifier.padding(end = Se.xs).semantics { contentDescription = kept }) }
                if (favourite) { val liked = tr("Favourite"); Icon(Ph.STAR, Se.Accent, Se.m, Modifier.padding(end = Se.xs).semantics { contentDescription = liked }) }
                // The length gives way to the marks on a small page, never to the title.
                if (!compact || (!favourite && song.id !in Offline.readyIds.value)) Text(tr("%d:%02d").format(song.seconds / 60, song.seconds % 60), style = Se.Clock)
                IconButton(Ph.DOTS_THREE, tr("More"), Se.Muted) { if (picking) Selection.toggle(ref) else { Selection.menuPool = pool; menu(song) } }
            }
        }
    }
}

/** An album (or another thing with a cover) on a card like a song's: its cover, its name and a line under it. */
@Composable
fun SmallCard(id: String?, title: String, line: String, cover: CoverRef?, modifier: Modifier = Modifier, placeholder: Char = Ph.MUSIC_NOTES, on: Boolean = false, says: String? = null, artist: String? = null, foot: () -> Float? = { null }, end: (@Composable () -> Unit)? = null, onClick: () -> Unit) {
    val ink = if (on) Se.Accent else Se.Primary
    Row(modifier.songCard(on).clickable(onClickLabel = says, onClick = onClick).progressFoot(foot).heightIn(min = Se.Size.SongCard).padding(start = Se.s - Se.Size.Rail, end = if (end == null) Se.s else 0.dp), verticalAlignment = Alignment.CenterVertically) {
        if (artist != null) ArtistCover(artist, Se.Size.RowArt) else Cover(cover, Se.Size.RowArt, placeholder)
        Column(Modifier.weight(1f).padding(start = Se.s, top = Se.xxs, bottom = Se.xxs)) {
            val marked = labelled(id)
            NameLine(title, Se.Body.copy(color = ink, fontWeight = FontWeight.Bold), if (marked && line.isEmpty()) { -> LocalMark(onClick) } else null)
            if (line.isNotEmpty()) LinkLine(listOf(line to null), if (on) Se.Caption.copy(color = Se.Accent) else Se.Caption, mark = if (marked) { -> LocalMark(onClick) } else null)
        }
        end?.invoke()
    }
}

/** A song card that is still on its way, as high as it will be, so a long list does not jump as its songs arrive. */
@Composable
fun PlaceholderCard(number: Boolean = false) {
    val height = if (number) Se.Size.SongCardSlim else Se.Size.SongCard
    Box(Modifier.padding(start = Se.m, end = Se.m, bottom = Se.xs)) {
        Row(Modifier.fillMaxWidth().songCard().heightIn(min = height).padding(start = Se.s - Se.Size.Rail), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(if (number) Se.Size.IconL else Se.Size.RowArt).clip(Se.Soft).shimmer())
            Column(Modifier.padding(start = Se.s), verticalArrangement = Arrangement.spacedBy(Se.xs)) {
                Box(Modifier.fillMaxWidth(0.5f).height(Se.s).shimmer())
                if (!number) Box(Modifier.fillMaxWidth(0.3f).height(Se.xs).shimmer())
            }
        }
    }
}
