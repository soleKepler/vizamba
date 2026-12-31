package com.vizamba.app

import androidx.compose.ui.draw.clip
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Which tab of your own profile is open: Overview, Liked songs or Playlists. Kept while the app runs. */
object ProfileTab {
    var selected by mutableIntStateOf(0)
}

/**
 * The Profile's three sections across the page: the icon above the words, in the larger size where every label fits its third on
 * one line, else in the body size on two lines at most. Where a single word would be cut even then (very large text), the plain
 * strip takes over: each tab at its own width, scrolling.
 */
@Composable
fun ProfileTabs() {
    val tabs = listOf(Ph.USER to tr("Overview"), Ph.STAR to tr("Liked"), Ph.PLAYLIST to tr("Playlists"))
    val measure = rememberTextMeasurer()
    val large = Se.Subtitle
    val body = Se.Body.copy(fontWeight = FontWeight.Bold)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val cell = maxWidth / tabs.size - Se.xs * 2
        val (whole, word) = with(LocalDensity.current) {
            val widest = tabs.maxOf { measure.measure(it.second, large, maxLines = 1).size.width }.toDp()
            val longest = tabs.flatMap { it.second.split(' ') }.maxOf { measure.measure(it, body, maxLines = 1).size.width }.toDp()
            widest to longest
        }
        if (word <= cell) TabStrip(tabs, ProfileTab.selected, fill = true, sections = if (whole <= cell) large else body) { ProfileTab.selected = it }
        else TabStrip(tabs, ProfileTab.selected) { ProfileTab.selected = it }
    }
}

/** The drift of the gradient behind a profile's head, its own like every other page's. */
const val PROFILE_WASH = 17

@Composable
fun ProfileCard(user: String, name: String, line: String, colour: androidx.compose.ui.graphics.Color?, actions: (@Composable androidx.compose.foundation.layout.RowScope.() -> Unit)? = null) {
    val inks = boxInksOf(colour)
    val left = LocalPageW.current - Se.Size.ProfileCard - Se.Target * 2 - Se.xs * 2 - Se.m
    Row(Modifier.fillMaxWidth().clip(fullCardShape()).nameBoxFill(inks).heightIn(min = Se.Size.ProfileCard).padding(start = Se.m), verticalAlignment = Alignment.CenterVertically) {
        Avatar(user, Se.Size.ProfileCard - Se.m * 2)
        NameBox(
            breakable(name), line, colour, Modifier.weight(1f), style = Se.Display, lineStyle = Se.Caption.copy(fontWeight = FontWeight.Bold), lines = 2, filled = false,
            under = actions != null && left < Se.Size.NameLeast, actions = actions ?: {},
        )
    }
}

/** A long user name may also break after a hyphen, an underscore or a dot, never in the middle of a word while it can help it. */
fun breakable(name: String): String = name.replace(Regex("[-_.]"), "$0\u200B")

/** One count of a profile: the words with the number in them, and (when it leads somewhere) what pressing it opens. */
data class ProfileCount(val words: String, val number: Int, val opens: String? = null, val onOpen: (() -> Unit)? = null)

/** "1 follower", "{0} liked": the number in its place, in the language's way of writing it. */
fun counted(n: Int, one: String, many: String): String = if (n == 1) tr(one) else trf(many, grouped(n))

/**
 * The counts of a profile on one line with a dot between two. Where they do not fit, the ones that open a list (followers,
 * following) move to a line of their own together; a line never starts or ends with a dot.
 */
@Composable
fun StatsLine(counts: List<ProfileCount>, modifier: Modifier = Modifier) {
    Layout(
        content = {
            counts.forEach { count ->
                val open = count.onOpen
                Box(
                    Modifier.heightIn(min = if (open != null) Se.Target else Se.l).then(if (open != null) Modifier.clickable(onClickLabel = count.opens, role = Role.Button, onClick = open).padding(horizontal = Se.xs) else Modifier),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    val number = grouped(count.number)
                    val at = count.words.indexOf(number)
                    Text(
                        buildAnnotatedString {
                            append(count.words)
                            if (at >= 0) addStyle(SpanStyle(color = Se.Primary, fontWeight = FontWeight.Bold), at, at + number.length)
                        },
                        style = Se.Body.copy(color = if (open != null) Se.Primary else Se.Secondary),
                        maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            // One dot for each gap; a gap where the line breaks leaves its dot out.
            repeat((counts.size - 1).coerceAtLeast(0)) {
                Box(Modifier.heightIn(min = Se.l), contentAlignment = Alignment.Center) { Text("·", style = Se.Body.copy(color = Se.Secondary)) }
            }
        },
        modifier = modifier,
    ) { measurables, constraints ->
        val loose = Constraints(maxWidth = constraints.maxWidth)
        val items = measurables.map { it.measure(loose) }
        val words = items.take(counts.size)
        val dots = items.drop(counts.size)
        val gap = Se.xs.roundToPx()
        val between = Se.xxs.roundToPx()
        // Beside a button the dot stands closer, since the button's own room is there too.
        fun beside(i: Int) = if (counts[i].onOpen != null) between else gap
        // Too long for one line: the lists' counts start the second one.
        val whole = words.sumOf { it.width } + dots.indices.sumOf { dots[it].width + beside(it) + beside(it + 1) }
        val lists = if (whole > constraints.maxWidth) counts.indexOfFirst { it.onOpen != null } else -1
        // Which counts stand on which line.
        val lines = mutableListOf(mutableListOf<Int>())
        var x = 0
        words.forEachIndexed { i, item ->
            val more = if (lines.last().isEmpty()) item.width else beside(i - 1) + dots[i - 1].width + beside(i) + item.width
            if (lines.last().isNotEmpty() && (i == lists || x + more > constraints.maxWidth)) {
                lines += mutableListOf(i)
                x = item.width
            } else {
                lines.last() += i
                x += more
            }
        }
        // A line is as high as its words. A list's count is a full target around them, reaching into the room above and below;
        // two such lines in a row are moved apart so that their targets do not meet.
        val text = dots.firstOrNull()?.height ?: Se.l.roundToPx()
        val tops = IntArray(lines.size)
        fun presses(line: List<Int>) = line.any { counts[it].onOpen != null }
        for (n in 1 until lines.size) {
            val apart = if (presses(lines[n - 1]) && presses(lines[n])) Se.Target.roundToPx() else text + between
            tops[n] = tops[n - 1] + apart
        }
        layout(constraints.maxWidth, tops.last() + text) {
            lines.forEachIndexed { n, line ->
                val y = tops[n]
                // A button that starts a line reaches out by its side room, so its words stay on the name's edge.
                var at = if (counts[line.first()].onOpen != null) -gap else 0
                line.forEachIndexed { j, i ->
                    if (j > 0) {
                        val dot = dots[i - 1]
                        dot.placeRelative(at + beside(i - 1), y + (text - dot.height) / 2)
                        at += beside(i - 1) + dot.width + beside(i)
                    }
                    words[i].placeRelative(at, y + (text - words[i].height) / 2)
                    at += words[i].width
                }
            }
        }
    }
}

/** What you (or they) play most: the artists ranked, the first on their picture, and the genres as tags; side by side on a wide page. `note` says where the numbers come from. */
@Composable
fun Taste(artists: List<Pair<String, Int>>, genres: List<Pair<String, Int>>, open: (Page) -> Unit, note: String = "") {
    if (artists.isEmpty() && genres.isEmpty()) {
        EmptyState(Ph.MUSIC_NOTES, tr("Nothing played yet."), tr("Play some songs and what you listen to most appears here."), compact = true)
        return
    }
    // The library's artists by name, for their pictures and pages.
    val known by produceState(emptyMap<String, Artist>(), artists) {
        value = withContext(Dispatchers.IO) {
            val wanted = artists.map { it.first.lowercase() }.toSet()
            Library.artists(0, 100_000).filter { it.name.lowercase() in wanted }.associateBy { it.name.lowercase() }
        }
    }
    val ranked: @Composable () -> Unit = {
        if (artists.isNotEmpty()) Column(Modifier.fillMaxWidth()) {
            SectionHeader(tr("Top artists"))
            if (note.isNotEmpty()) Text(note, style = Se.Caption, modifier = Modifier.padding(start = Se.m, end = Se.m, bottom = Se.xs))
            artists.forEachIndexed { i, (name, plays) -> known[name.lowercase()].let { a -> if (i == 0 && a != null) FirstArtist(a, plays, open) else RankedArtist(i + 1, name, plays, a, open) } }
        }
    }
    val tags: @Composable () -> Unit = {
        if (genres.isNotEmpty()) Column(Modifier.fillMaxWidth()) {
            SectionHeader(tr("Top genres"))
            GenreTags(genres)
        }
    }
    if (LocalPageW.current >= Bp.Wide) Row(Modifier.fillMaxWidth().padding(bottom = Se.s), horizontalArrangement = Arrangement.spacedBy(Se.m)) {
        Box(Modifier.weight(3f)) { ranked() }
        Box(Modifier.weight(2f)) { tags() }
    } else Column(Modifier.fillMaxWidth().padding(bottom = Se.s)) {
        ranked()
        Spacer(Modifier.height(Se.s))
        tags()
    }
}

/** The artist played most, on their picture. */
@Composable
private fun FirstArtist(artist: Artist, plays: Int, open: (Page) -> Unit) {
    val file = artistFace(artist.id)
    val bare = file.isNullOrEmpty()
    Box(Modifier.padding(start = Se.m, end = Se.m, bottom = Se.xs).fillMaxWidth().heightIn(min = Se.Size.FirstArtist).clip(coverShape(Se.Size.CoverLarge)).clickable { open(Page.ArtistPage(artist.id)) }, contentAlignment = Alignment.BottomStart) {
        Face(file, Modifier.matchParentSize(), Se.Size.GlyphEmpty, androidx.compose.ui.BiasAlignment(0f, Se.Size.FaceBias))
        Row(Modifier.fillMaxWidth().then(if (bare) Modifier else Modifier.pictureVeil()).padding(start = Se.s, end = Se.s, top = Se.xl, bottom = Se.s), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.s)) {
            // The rank reads over the brightest a picture gets under the veil (the darkest, in a light theme).
            val ground = androidx.compose.ui.graphics.lerp(if (Themes.now.light) androidx.compose.ui.graphics.Color.Black else androidx.compose.ui.graphics.Color.White, Se.Base, Se.Tint.PictureWords)
            Text("1", style = Se.Title.copy(color = if (bare) Se.Accent else held(Se.Accent, Se.Base, ground, 3f)))
            Text(artist.name, style = Se.Title, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            Text(count(plays, "play"), style = Se.Clock.copy(color = Se.Primary, fontWeight = FontWeight.Bold), maxLines = 1)
        }
    }
}

/** A rank, the artist's picture, the name and how often they were played, on a card. It opens the artist when the library has them. */
@Composable
private fun RankedArtist(rank: Int, name: String, plays: Int, artist: Artist?, open: (Page) -> Unit) {
    Row(
        Modifier.padding(start = Se.m, end = Se.m, bottom = Se.xs).fillMaxWidth().songCard().then(if (artist != null) Modifier.clickable { open(Page.ArtistPage(artist.id)) } else Modifier).heightIn(min = Se.Size.SongCard).padding(end = Se.s),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(Se.Size.RankW), contentAlignment = Alignment.Center) { Text("$rank", style = Se.Clock, maxLines = 1) }
        if (artist != null) ArtistCover(artist.id, Se.Size.RowArt)
        else Box(Modifier.size(Se.Size.RowArt).background(Se.Field, coverShape(Se.Size.RowArt)), contentAlignment = Alignment.Center) { Icon(Ph.USER, Se.Muted, Se.Size.IconM) }
        Text(name, style = Se.Body.copy(fontWeight = FontWeight.Bold), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(horizontal = Se.s))
        Text(count(plays, "play"), style = Se.Clock, maxLines = 1)
    }
}

/** The genres as tags with their plays. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun GenreTags(genres: List<Pair<String, Int>>) {
    FlowRow(Modifier.fillMaxWidth().padding(horizontal = Se.m), horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalArrangement = Arrangement.spacedBy(Se.xs)) {
        genres.forEach { (name, plays) ->
            Row(Modifier.border(Se.Size.Hairline, Se.Strong, Se.Soft).padding(horizontal = Se.s, vertical = Se.xs), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
                Text(name, style = Se.Body, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(grouped(plays), style = Se.Clock.copy(color = Se.Secondary))
            }
        }
    }
}
