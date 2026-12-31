package com.vizamba.app

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** How far into their song a person is at `now`: their last word on it, moved on by its age while they play. */
fun Listener.place(now: Long): Long = (positionMs + if (playing) (now - updatedAtMs).coerceAtLeast(0) else 0).coerceIn(0, durationMs.coerceAtLeast(0))

/** The same as a share of the song; null where its length is not known. */
fun Listener.share(now: Long): Float? = if (durationMs <= 0) null else place(now).toFloat() / durationMs

/** Who the list of Listening shows: not the ones in your party, whose song the card above already says. */
fun listeningShown(all: List<Listener>, party: List<String>): List<Listener> = all.filter { it.user !in party }

/** The time, a second at a time, read where a place in a song is drawn. */
@Composable
fun everySecond(): State<Long> {
    val now = remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(Unit) { while (true) { delay(1_000); now.longValue = System.currentTimeMillis() } }
    return now
}

/** The line along the foot of a card: how far a song is, read as it is drawn. */
fun Modifier.progressFoot(share: () -> Float?): Modifier = drawWithContent {
    drawContent()
    val at = share() ?: return@drawWithContent
    val high = Se.Size.SeekBar.toPx()
    val top = size.height - high
    val done = size.width * at.coerceIn(0f, 1f)
    drawRect(Se.Primary.copy(alpha = Se.Tint.EdgeOff), Offset(0f, top), Size(size.width, high))
    drawRect(Se.Accent, Offset(if (layoutDirection == LayoutDirection.Rtl) size.width - done else 0f, top), Size(done, high))
}

/** A person on a card like a song's: their round picture (it opens their profile), their name, a line, and what can be done at the end. */
@Composable
fun PersonCard(user: String, line: String, modifier: Modifier = Modifier, profile: (() -> Unit)? = null, says: String? = null, foot: () -> Float? = { null }, onClick: (() -> Unit)?, end: @Composable RowScope.() -> Unit = {}) {
    Row(
        modifier.padding(start = Se.m, end = Se.m, bottom = Se.xs).fillMaxWidth().songCard().then(if (onClick != null) Modifier.clickable(onClickLabel = says, onClick = onClick) else Modifier)
            .progressFoot(foot).heightIn(min = Se.Size.ListenRow).padding(start = Se.s - Se.Size.Rail, end = Se.xs),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.clip(CircleShape).then(if (profile != null) Modifier.clickable(onClickLabel = tr("Open profile"), role = Role.Button, onClick = profile) else Modifier)) { Avatar(user, Se.Size.AvatarL) }
        Column(Modifier.weight(1f).padding(start = Se.s, end = Se.xs, top = Se.xxs, bottom = Se.xxs)) {
            Text(user, style = Se.Body.copy(fontWeight = FontWeight.Bold), maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (line.isNotEmpty()) Text(line, style = Se.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalAlignment = Alignment.CenterVertically, content = end)
    }
}

/** What a person plays in words: the song and artist, and that it is paused when it is. */
fun Listener.words(): String {
    val song = listOf(title, artist).filter { it.isNotEmpty() }.joinToString(" · ")
    return if (playing || song.isEmpty()) song else trf("Paused · {0}", song)
}

/** Someone listening: a press plays their song here. Follow stands only on people you do not follow yet; it is taken back on their profile. */
@Composable
fun ListeningCard(l: Listener, now: State<Long>, modifier: Modifier, openProfile: (String) -> Unit, playSong: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    val song = songOf(l.songId)
    PersonCard(l.user, l.words(), modifier, { openProfile(l.user) }, tr("Play"), { l.share(now.value) }, { if (l.songId.isNotEmpty()) playSong(l.songId) }) {
        if (l.user !in Activity.following.value) IconButton(Ph.USER_PLUS, trf("Follow {0}", l.user), Se.Secondary) {
            scope.launch { Activity.simple("follow", org.json.JSONObject().put("user", l.user).put("on", true)); withContext(Dispatchers.IO) { Activity.reload() } }
        }
        ReactButton(l.user, l.songId)
        Cover(coverOf(song?.coverArt, COVER_PX), Se.Size.RowArt)
    }
}

/** The library's copy of a song someone plays, once it is found. */
@Composable
fun songOf(id: String): Song? {
    val song by produceState<Song?>(null, id) { value = if (id.isEmpty()) null else withContext(Dispatchers.IO) { Library.song(id) } }
    return song
}

private val quick = listOf("like" to "😊", "fire" to "🔥", "sad" to "😢", "laugh" to "😂")

/** Sends one of four faces to someone for the song they play (`songId`); with none it is faded and says why. */
@Composable
fun ReactButton(user: String, songId: String) {
    val scope = rememberCoroutineScope()
    var react by remember { mutableStateOf(false) }
    val silent = trf("{0} is not playing a song right now.", user)
    Box {
        IconButton(Ph.SMILEY, trf("React to {0}", user), Se.Secondary, enabled = songId.isNotEmpty(), why = silent) { if (songId.isNotEmpty()) react = true else Say.it(silent) }
        SeMenu(expanded = react && songId.isNotEmpty(), onDismiss = { react = false }) {
            quick.forEach { (kind, emoji) ->
                DropdownMenuItem(text = { Text(emoji, style = Se.Title) }, onClick = {
                    react = false
                    scope.launch { Activity.simple("react", org.json.JSONObject().put("user", user).put("songId", songId).put("kind", kind)) }
                })
            }
        }
    }
}
