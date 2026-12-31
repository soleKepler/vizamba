package com.vizamba.app

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil.compose.AsyncImage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File

/** Goes up when something about an artist was fetched, so that what shows it asks again. */
val ArtistsChanged = mutableIntStateOf(0)

private val faces = java.util.concurrent.ConcurrentHashMap<String, String>()

/** Something about artists was fetched: what had no picture is asked about again, and what shows it looks once more. */
fun artistsChanged() {
    faces.values.removeIf { it.isEmpty() }
    ArtistsChanged.intValue++
}

// What an artist's page was last told, so a part of it that scrolls back into view (it is built anew) shows it at once.
private val backdrops = java.util.concurrent.ConcurrentHashMap<String, BackdropAnswer>()
private val biographies = java.util.concurrent.ConcurrentHashMap<String, AboutAnswer>()

private fun quoted(answer: String): String? = if (answer == "null" || answer.isEmpty()) null else runCatching { org.json.JSONTokener(answer).nextValue() as? String }.getOrNull()

/** What is kept about an artist. */
data class ArtistAbout(val text: String, val source: String, val title: String, val url: String, val edited: Boolean)

/** 1 when large pictures may be fetched now: not on mobile data while "Medium covers on mobile data" is on. */
private fun mayFetch(): Long = if (OfflinePrefs.now.value.coversWifi && Net.meteredState.value) 0L else 1L

private fun aboutOf(id: String): ArtistAbout? = runCatching {
    val o = JSONObject(Native.query("artistAbout", id, 0, 0))
    ArtistAbout(o.optString("text"), o.optString("source"), o.optString("title"), o.optString("url"), o.optBoolean("edited"))
}.getOrNull()

/** The sources that may be asked: 1 the server, 2 Wikipedia, 4 TheAudioDB. */
private fun sources(): Int = (if (Settings.bioServer.value) 1 else 0) or (if (Settings.bioWikipedia.value) 2 else 0) or (if (Settings.pictureAudioDb.value) 4 else 0)

/** Asks about an artist and keeps the answer; an empty string, or why nothing came. Blocks while it asks. */
private fun lookUp(id: String, flags: Int): String {
    val languages = listOf(java.util.Locale.getDefault().language, "en").distinct().joinToString(",")
    val problem = quoted(Native.query("artistLookup", "$id\n$languages", flags.toLong(), 0)) ?: ""
    faces.remove(id)
    return problem
}

/** The file of an artist's picture: the server's real one, else the one that was fetched; empty for none, null while it is looked for. */
@Composable
fun artistFace(id: String): String? {
    // A list's picture is small, so it is fetched on any connection.
    val path by produceState(faces[id], id, ArtistsChanged.intValue) {
        value = faces[id] ?: withContext(Dispatchers.IO) { quoted(Native.query("artistPicture", id, 1, 0)) ?: "" }.also { faces[id] = it }
    }
    return path
}

/** An artist's picture, or the grey tile with the person. */
@Composable
fun ArtistCover(id: String, size: Dp) = Face(artistFace(id), Modifier.size(size).clip(coverShape(size)), size / 2)

/** A picture's file filling its place, a band sweeping over it while it is looked for, the person where there is none. */
@Composable
fun Face(file: String?, modifier: Modifier, glyph: Dp = Se.Size.GlyphCover, keep: Alignment = Alignment.Center) {
    Box(modifier.then(if (file == null) Modifier.shimmer() else Modifier.background(Se.Field)), contentAlignment = Alignment.Center) {
        if (file == "") Icon(Ph.USER, Se.Muted, glyph)
        else if (file != null) AsyncImage(model = File(file), contentDescription = null, contentScale = ContentScale.Crop, alignment = keep, modifier = Modifier.fillMaxSize())
    }
}

/** An artist in a wide picture with the name on it, over a veil of the page's ground so that it is read on any picture. */
@Composable
fun WidePicture(id: String, name: String, line: String, modifier: Modifier, item: ItemRef? = null, onClick: () -> Unit) {
    val file = artistFace(id)
    val bare = file.isNullOrEmpty()
    Box(modifier.clip(coverShape(Se.Size.CoverLarge)).pressItem(item, onClick), contentAlignment = Alignment.BottomStart) {
        // A portrait's face is in its upper part, and the name lies over the lower one.
        Face(file, Modifier.fillMaxSize(), Se.Size.GlyphEmpty, androidx.compose.ui.BiasAlignment(0f, Se.Size.FaceBias))
        Column(Modifier.fillMaxWidth().then(if (bare) Modifier else Modifier.pictureVeil()).padding(start = Se.s, end = Se.s, top = Se.xl, bottom = Se.s)) {
            Text(name, style = Se.Subtitle, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(line, style = Se.Caption.copy(color = Se.Primary), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (item != null && Selection.active) SelectMark(Selection.has(item), Modifier.align(Alignment.TopStart).padding(Se.xs))
    }
}

/** The veil under words at the foot of a picture: nothing at its top, thick enough where the words start (`Se.xl` down); flat with Gradients off. */
fun Modifier.pictureVeil(): Modifier = drawBehind {
    val from = (Se.xl.toPx() / size.height).coerceIn(0f, 1f)
    if (!Settings.gradients.value || !Themes.now.gradients) drawRect(Se.Base, topLeft = androidx.compose.ui.geometry.Offset(0f, Se.l.toPx()), alpha = Se.Tint.PictureFoot)
    else drawRect(Brush.verticalGradient(0f to Se.Base.copy(alpha = 0f), from to Se.Base.copy(alpha = Se.Tint.PictureWords), 1f to Se.Base.copy(alpha = Se.Tint.PictureFoot)))
}

private val faceColours = java.util.concurrent.ConcurrentHashMap<String, Color>()

/** The colour of a picture's file, as the accent reads it; null while there is none. */
@Composable
fun faceColour(file: String?): Color? {
    val context = LocalContext.current
    val colour by produceState(file?.let { faceColours[it] }, file) {
        value = file?.let { faceColours[it] }
        if (!file.isNullOrEmpty() && value == null) dominant(context, CoverRef(file, COVER_PX, File(file).toURI().toString()))?.also { faceColours[file] = it; value = it }
    }
    return colour
}

/** What was found for the head of an artist's page: the file of a picture large enough to go across it, or none. */
data class BackdropAnswer(val picture: String?)

/** The large picture for an artist's page; null while that is not known yet. */
@Composable
fun artistBackdrop(id: String): BackdropAnswer? {
    val fetch = mayFetch()
    var answer by remember(id) { mutableStateOf(backdrops[id]) }
    LaunchedEffect(id, ArtistsChanged.intValue, fetch) {
        val found = withContext(Dispatchers.IO) {
            runCatching {
                JSONObject(Native.query("artistBackdrop", id, fetch, 0)).getString("file")
            }.getOrNull()
        }
        val now = BackdropAnswer(found)
        answer = now
        // "None" is remembered only when the server could be asked.
        if (found != null || fetch == 1L) backdrops[id] = now else backdrops.remove(id)
    }
    return answer
}

/** What is kept about an artist: a biography, or none. */
private data class AboutAnswer(val about: ArtistAbout?)

/** About: the biography, where it came from, and a button that asks (again). */
@Composable
fun AboutArtist(id: String) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var looking by remember(id) { mutableStateOf(false) }
    var answer by remember(id) { mutableStateOf(biographies[id]) }
    LaunchedEffect(id, ArtistsChanged.intValue) {
        val now = AboutAnswer(withContext(Dispatchers.IO) { aboutOf(id) })
        answer = now
        biographies[id] = now
    }
    fun ask(flags: Int, tell: Boolean) = scope.launch {
        looking = true
        val problem = withContext(Dispatchers.IO) { lookUp(id, flags) }
        looking = false
        artistsChanged()
        if (tell && problem.isNotEmpty()) Say.it(trf("Could not get the biography: {0}", problem), NoticeKind.Problem)
    }
    // An artist only the phone's files know has no server to ask.
    val mine = isLocal(id)
    val asked = if (mine) sources() and 1.inv() else sources()
    val canAsk = if (mine) Settings.bioWikipedia.value else asked != 0
    // The server's own is asked by itself when nothing is kept, as on the computer.
    LaunchedEffect(id) { if (!mine && Settings.bioServer.value && withContext(Dispatchers.IO) { aboutOf(id) } == null && askedServer.add(id)) ask(1, false) }
    Column(Modifier.fillMaxWidth().padding(horizontal = Se.m, vertical = Se.xs), verticalArrangement = Arrangement.spacedBy(Se.xs)) {
        SectionLabel(tr("About"))
        // Nothing is claimed before the answer is there.
        val known = answer ?: return@Column
        val kept = known.about
        if (kept != null) {
            Text(kept.text, style = Se.Body)
            if (!kept.edited) Text(listOf(tr(kept.source.trimEnd(':')), kept.title).filter { it.isNotEmpty() }.joinToString(": "), style = Se.Caption,
                modifier = if (kept.url.startsWith("https://")) Modifier.heightIn(min = Se.Target).clickable { open(context, kept.url) }.wrapContentHeight() else Modifier)
        } else {
            Text(tr(if (mine && !canAsk) "Get one from Wikipedia: Settings > Online" else if (asked == 0) "Biographies are switched off." else "There is no biography for this artist yet."), style = Se.Body.copy(color = Se.Secondary))
        }
        if (looking) Text(tr("Looking…"), style = Se.Caption)
        // The small button keeps `Se.xs` of touch room at its sides: moved by it, its frame starts on the words' edge.
        else if (canAsk) WordsButton(tr(if (kept == null) "Get the biography" else "Refresh"), small = true, modifier = Modifier.offset(x = -Se.xs)) { ask(asked, true) }
    }
}

private val askedServer = java.util.Collections.synchronizedSet(HashSet<String>())

private fun open(context: Context, url: String) {
    Links.ask(url)
}
