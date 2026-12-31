package com.vizamba.app

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.window.Dialog
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The file of a person's picture; null while there is none. */
@Composable
fun avatarOf(user: String): String? {
    val context = LocalContext.current
    val path by androidx.compose.runtime.produceState<String?>(null, user) { value = Activity.avatar(user, context.cacheDir.resolve("avatars").absolutePath) }
    return path
}

/** A person's picture (from the service, else the server) or a grey tile with their initial: round, except the party's squares. */
@Composable
fun Avatar(user: String, size: androidx.compose.ui.unit.Dp = Se.Size.Avatar, square: Boolean = false) {
    val path = avatarOf(user)
    Box(Modifier.size(size).clip(if (square) androidx.compose.ui.graphics.RectangleShape else androidx.compose.foundation.shape.CircleShape).background(Se.Field), contentAlignment = Alignment.Center) {
        val file = path
        if (file != null) coil.compose.AsyncImage(model = "file://$file", contentDescription = null, contentScale = androidx.compose.ui.layout.ContentScale.Crop, modifier = Modifier.fillMaxSize())
        else if (user.isEmpty()) Icon(Ph.USER, Se.Muted, size / 2)
        // (The name stands beside it, so a screen reader is not told the letter.)
        else Text(user.take(1).upper(), style = (if (size > Se.Size.PartySlot) Se.Display else Se.Body).copy(color = Se.Secondary, fontWeight = FontWeight.Bold), modifier = Modifier.clearAndSetSemantics {})
    }
}

/** How many can be in one party. */
const val PARTY_MAX = 5

@Composable
fun PartyScreen(openProfile: (String) -> Unit, playSong: (String) -> Unit, headless: Boolean = false, openSettings: (() -> Unit)? = null, open: ((Page) -> Unit)? = null) {
    var perms by remember { mutableStateOf(false) }
    // While the party is on screen an invitation shows here, so its notice needs no buttons.
    androidx.compose.runtime.DisposableEffect(Unit) { PartyInvites.inView++; onDispose { PartyInvites.inView-- } }
    if (!Activity.connected.value) {
        Column(Modifier.fillMaxSize()) {
            if (!headless) Header(tr("Party"))
            Column(Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.Center) {
                EmptyState(Ph.USERS_THREE, tr("The Activity service"), tr("Parties and who is listening need a Vizamba Activity service next to your server. Set its address in Settings."), openSettings?.let { tr("Open Settings") to it })
                if (Activity.error.value.isNotEmpty() && Settings.activityAddress.value.isNotBlank()) Text(Activity.error.value, style = Se.Caption, modifier = Modifier.padding(horizontal = Se.l))
            }
        }
        return
    }
    // The party is asked for often; suggestions and who is listening less so.
    LaunchedEffect(Unit) { while (true) { withContext(Dispatchers.IO) { Activity.reloadParty() }; delay(4000) } }
    LaunchedEffect(Unit) { while (true) { withContext(Dispatchers.IO) { Activity.reload(); Activity.reloadChat() }; delay(8000) } }
    val party = Activity.party.value
    val leads = party != null && Activity.isMe(party.leader)
    // The DJ decides who may add to the queue.
    val gear: @Composable () -> Unit = { if (party != null && leads && party.members.size > 1 && PartyFollow.active) IconButton(Ph.USER_GEAR, tr("Who may add to your queue"), Se.Secondary) { perms = true } }
    val suggested = suggestedTo(Activity.chat(), Activity.me.value, if (leads) party?.members.orEmpty() else emptyList(), Activity.blocked.value).take(SuggestedShown).filter { it.songId != null }
    val everyone = Activity.listeners.toList()
    val listening = listeningShown(everyone, party?.members.orEmpty())
    val now = everySecond()
    Column(Modifier.fillMaxSize()) {
        if (!headless) Header(tr("Party")) { gear() }
        SeLazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = Se.Size.ListEnd)) {
            itemsOf(Activity.invites.value) { n, i -> InviteCard(i, primary = n == 0) }
            item(key = "party") { PartyCard(openProfile, if (headless) gear else null) }
            if (suggested.isNotEmpty()) {
                item(key = "suggested") { SectionHeader(tr("Suggested to you")) }
                items(suggested, key = { "s" + it.id }) { SuggestedCard(it, playSong, open) }
            }
            if (listening.isNotEmpty() || everyone.isEmpty()) item(key = "listening") { SectionHeader(if (listening.isEmpty()) tr("Listening") else "${tr("Listening")} · ${listening.size}") }
            if (everyone.isEmpty()) item(key = "nobody") {
                val wait = waitingWords(Activity.presenceAnswered)
                if (wait != null) Text(wait, style = Se.Caption, modifier = Modifier.padding(horizontal = Se.m))
                else EmptyState(Ph.USERS, tr("Nobody is listening right now."), tr("People on your server show here while their music plays."), compact = true)
            }
            items(listening, key = { it.user }) { ListeningCard(it, now, rowMotion(), openProfile, playSong) }
        }
        if (perms) PermissionsSheet { perms = false }
    }
}

private fun androidx.compose.foundation.lazy.LazyListScope.itemsOf(all: List<Invite>, card: @Composable (Int, Invite) -> Unit) =
    items(all.size, key = { "i" + all[it].partyId }) { card(it, all[it]) }

/** Someone's invitation: the words, and the answers under them in their column, so neither cuts the other. */
@Composable
private fun InviteCard(i: Invite, primary: Boolean) {
    val scope = rememberCoroutineScope()
    Row(Modifier.fillMaxWidth().padding(start = Se.m, end = Se.m, bottom = Se.xs).songCard().padding(Se.s), verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(Se.s)) {
        Avatar(i.from, Se.Size.AvatarL)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Se.xs)) {
            Text(trf("{0} invites you to a party", i.from), style = Se.Body.copy(fontWeight = FontWeight.Bold), maxLines = 2, overflow = TextOverflow.Ellipsis)
            Row(horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
                WordsButton(tr("Accept"), primary = primary) { PartyInvites.join(i) }
                QuietButton(tr("Decline")) { scope.launch { Activity.simple("partyDecline", org.json.JSONObject().put("id", i.partyId)); withContext(Dispatchers.IO) { Activity.reloadParty() } } }
            }
        }
    }
}

/** How many suggestions sent to you the Party page lists. */
private const val SuggestedShown = 3

/** A song (album, playlist, artist) someone suggested to you; the service keeps it two days. */
@Composable
private fun SuggestedCard(m: Chat, playSong: (String) -> Unit, open: ((Page) -> Unit)?) {
    val id = m.songId ?: return
    val controller = LocalPlayerController.current
    val scope = rememberCoroutineScope()
    val bare = id.substringAfter(':')
    val (kind, page) = when {
        id.startsWith("album:") -> ItemKind.Album to Page.AlbumPage(bare)
        id.startsWith("playlist:") -> ItemKind.Playlist to Page.PlaylistPage(bare)
        id.startsWith("artist:") -> ItemKind.Artist to Page.ArtistPage(bare)
        else -> ItemKind.Song to null
    }
    val song = if (kind == ItemKind.Song) songOf(id) else null
    val album by androidx.compose.runtime.produceState<Album?>(null, id) { value = if (kind == ItemKind.Album) withContext(Dispatchers.IO) { Library.album(bare)?.first } else null }
    // The message's words are an emoji and then the name (and, for a song, the artist).
    val name = song?.title ?: m.body.substringAfter(' ')
    val line = listOf(trf("From {0}", m.from), song?.artist ?: album?.artist ?: "").filter { it.isNotEmpty() }.joinToString(" · ")
    val items = listOf(ItemRef(kind, bare, name))
    val playIt = { if (song != null) playSong(song.id) else if (kind != ItemKind.Song) scope.launch { ItemActions.play(controller, items) } }
    SmallCard(
        null, name, line, coverOf(song?.coverArt ?: album?.coverArt, COVER_PX), Modifier.fillMaxWidth().padding(start = Se.m, end = Se.m, bottom = Se.xs), if (kind == ItemKind.Playlist) Ph.PLAYLIST else Ph.MUSIC_NOTES,
        artist = bare.takeIf { kind == ItemKind.Artist },
        end = {
            Row(horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
                if (song != null || kind != ItemKind.Song) IconButton(Ph.PLAY, tr("Play"), Se.Primary) { playIt() }
                // An artist has no list of its own to add (as on the computer).
                if (song != null && controller != null) IconButton(Ph.QUEUE, tr("Add to the queue"), Se.Secondary) { addToQueue(controller, song) }
                else if (kind == ItemKind.Album || kind == ItemKind.Playlist) IconButton(Ph.QUEUE, tr("Add to the queue"), Se.Secondary) { scope.launch { ItemActions.enqueue(controller, items) } }
            }
        },
    ) { if (page != null && open != null) open(page) else playIt() }
}

/** The drift of the party card's gradient. */
private const val PARTY_WASH = 40

/** The party: who is the DJ, its five places and the way out; without one, the way to start it. */
@Composable
private fun PartyCard(openProfile: (String) -> Unit, gear: (@Composable () -> Unit)?) {
    val scope = rememberCoroutineScope()
    val party = Activity.party.value
    var invite by remember { mutableStateOf(false) }
    // The DJ of a party with others is asked first, and told who carries on (the longest-standing member).
    var leaveAsk by remember { mutableStateOf<String?>(null) }
    fun leave() {
        val p = Activity.party.value
        val next = p?.members?.firstOrNull { !Activity.isMe(it) }
        if (p != null && Activity.isMe(p.leader) && next != null) leaveAsk = next
        else scope.launch { Activity.simple("partyLeave"); withContext(Dispatchers.IO) { Activity.reloadParty() } }
    }
    leaveAsk?.let { next -> ConfirmDialog(trf("Leave the party? {0} becomes the DJ.", next), "", tr("Leave"), { leaveAsk = null }) { leaveAsk = null; scope.launch { Activity.simple("partyLeave"); withContext(Dispatchers.IO) { Activity.reloadParty() } } } }
    Column(Modifier.fillMaxWidth().padding(start = Se.m, end = Se.m, bottom = Se.xs).washCard(Se.Accent, PARTY_WASH)) {
        Row(Modifier.fillMaxWidth().padding(start = Se.m, end = Se.xxs, top = Se.xxs).heightIn(min = Se.Target), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
            val title = when { party == null -> tr("Start a party"); Activity.isMe(party.leader) -> tr("You're the DJ"); else -> trf("{0} is the DJ", party.leader) }
            Text(title, style = Se.Title, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            if (party != null) {
                Text(trf("{0} of {1}", party.members.size, PARTY_MAX), style = Se.Clock.copy(color = Se.Primary))
                gear?.invoke()
                IconButton(Ph.SIGN_OUT, tr("Leave the party"), Se.Primary) { leave() }
            }
        }
        if (party == null) Text(trf("Up to {0} people hear the same song.", PARTY_MAX), style = Se.Caption.copy(color = Se.Primary), modifier = Modifier.padding(horizontal = Se.m))
        BoxWithConstraints(Modifier.fillMaxWidth().padding(start = Se.m, end = Se.m, top = if (party == null) Se.l else Se.s, bottom = Se.m)) {
            val side = minOf((maxWidth - Se.xs * (PARTY_MAX - 1)) / PARTY_MAX, Se.Size.PartySlot)
            val members = party?.members ?: listOf(Activity.me.value)
            Row(horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
                members.forEach { m -> Member(m, party, side, openProfile, ::leave) }
                repeat(PARTY_MAX - members.size) { n -> FreePlace(side, n == 0, if (party != null && n == 0) tr("Invite") else "") { invite = true } }
            }
        }
    }
    if (invite) {
        // Who you follow may not have been asked for yet on this page.
        LaunchedEffect(Unit) { withContext(Dispatchers.IO) { Activity.reload() } }
        Dialog(onDismissRequest = { invite = false }) {
            Column(Modifier.fillMaxWidth().background(Se.Overlay, Se.Soft).border(Se.Size.Hairline, Se.Strong, Se.Soft).padding(Se.m)) {
                Text(tr("Invite someone you follow"), style = Se.Body.copy(fontWeight = FontWeight.Bold))
                Spacer(Modifier.height(Se.xs))
                val people = Activity.following.value.filter { !Activity.isMe(it) && (party == null || it !in party.members) }.sorted()
                if (people.isEmpty()) Text(waitingWords(Activity.followsAnswered) ?: tr("Follow someone in Listening first."), style = Se.Caption)
                Column(Modifier.heightIn(max = Se.Size.SheetMax).verticalScroll(androidx.compose.foundation.rememberScrollState())) {
                    people.forEach { u ->
                        Row(Modifier.fillMaxWidth().heightIn(min = Se.Target).clickable { invite = false; scope.launch { Activity.simple("partyInvite", org.json.JSONObject().put("user", u)); withContext(Dispatchers.IO) { Activity.reloadParty() } } }, verticalAlignment = Alignment.CenterVertically) {
                            Avatar(u, Se.Size.AvatarS)
                            Spacer(Modifier.width(Se.s))
                            Text(u, style = Se.Body)
                        }
                    }
                }
            }
        }
    }
}

/** A member's square: their picture and name, the DJ's framed in the accent with a crown. It opens what can be done with them. */
@Composable
private fun Member(m: String, party: Party?, side: Dp, openProfile: (String) -> Unit, leave: () -> Unit) {
    val scope = rememberCoroutineScope()
    var menu by remember { mutableStateOf(false) }
    val dj = party != null && m == party.leader
    val ink = if (dj) heldOnWash(Se.Accent) else Se.Primary
    Column(Modifier.width(side), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(side).clip(Se.Soft).border(if (dj) Se.Size.Rail else Se.Size.Hairline, if (dj) Se.Accent else Se.Strong, Se.Soft).semantics { contentDescription = m }.clickable(enabled = party != null) { menu = true }.padding(if (dj) Se.Size.Rail else Se.Size.Hairline), contentAlignment = Alignment.Center) {
            Avatar(m, side, square = true)
            if (menu && party != null) SeMenu(expanded = true, onDismiss = { menu = false }) {
                DropdownMenuItem(text = { Text(tr("Open profile"), style = Se.Body) }, onClick = { menu = false; openProfile(m) })
                if (Activity.isMe(m)) DropdownMenuItem(text = { Text(tr("Leave the party"), style = Se.Body) }, onClick = { menu = false; leave() })
                else if (Activity.isMe(party.leader)) {
                    DropdownMenuItem(text = { Text(tr("Make the DJ"), style = Se.Body) }, onClick = { menu = false; scope.launch { Activity.simple("partyMakeDj", org.json.JSONObject().put("user", m)); withContext(Dispatchers.IO) { Activity.reloadParty() } } })
                    DropdownMenuItem(text = { Text(tr("Remove from the party"), style = Se.Body) }, onClick = { menu = false; scope.launch { Activity.simple("partyRemove", org.json.JSONObject().put("user", m)); withContext(Dispatchers.IO) { Activity.reloadParty() } } })
                }
            }
        }
        if (party != null) Row(Modifier.padding(top = Se.xxs).clearAndSetSemantics {}, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xxs)) {
            if (dj) Icon(Ph.CROWN, ink, Se.Size.IconXS)
            Text(if (Activity.isMe(m)) tr("You") else m, style = Se.Caption.copy(color = ink, fontWeight = FontWeight.Bold), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** A place nobody has taken: a press invites someone. Only the first one is told to a screen reader. */
@Composable
private fun FreePlace(side: Dp, first: Boolean, words: String, onClick: () -> Unit) {
    val invite = tr("Invite someone you follow")
    Column(Modifier.width(side).then(if (first) Modifier else Modifier.clearAndSetSemantics {}), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(side).clip(Se.Soft).dashed().semantics { contentDescription = invite }.clickable(onClick = onClick), contentAlignment = Alignment.Center) { Icon(Ph.PLUS, Se.Primary, Se.Size.IconL) }
        if (words.isNotEmpty()) Text(words, style = Se.Caption.copy(color = Se.Primary, fontWeight = FontWeight.Bold), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = Se.xxs).clearAndSetSemantics {})
    }
}

/** The dashed frame of an empty place. */
private fun Modifier.dashed(): Modifier = drawBehind {
    val line = Se.Size.Hairline.toPx()
    val dash = Se.xxs.toPx()
    val round = Themes.now.soft.toPx()
    drawRoundRect(Se.Primary.copy(alpha = Se.Tint.Outline), Offset(line / 2, line / 2), Size(size.width - line, size.height - line), CornerRadius(round), Stroke(line, pathEffect = PathEffect.dashPathEffect(floatArrayOf(dash, dash))))
}
