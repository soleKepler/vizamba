package com.vizamba.app

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun UserProfileScreen(user: String, refresh: Int = 0, playSong: (String) -> Unit, open: (Page) -> Unit, back: () -> Unit) {
    val scope = rememberCoroutineScope()
    var tick by remember { mutableStateOf(0) }
    val profile by androidx.compose.runtime.produceState<UserProfile?>(null, user, tick, refresh) { value = Activity.profile(user) }
    var blockAsk by remember { mutableStateOf(false) }
    var more by remember { mutableStateOf(false) }
    val file = avatarOf(user)
    val list = androidx.compose.foundation.lazy.rememberLazyListState()
    val now = everySecond()
    val p = profile
    val shared = p != null && !(p.plays == 0 && p.topArtists.isEmpty())
    val playing = Activity.listeners.firstOrNull { it.user == user }?.takeIf { it.songId.isNotEmpty() }
    val colour = if (file == null) Se.Accent else faceColour(file) ?: Se.Accent
    WashFrame(list, colour, PROFILE_WASH, { Header(tr("Profile"), back) }) {
        item(key = "card") { ProfileCard(user, user, when { playing == null -> tr("Not listening"); playing.playing -> tr("Listening now"); else -> tr("Paused") }, colour) }
        // Follow, react and invite are icons in one row (the same icons as in Listening); Block is under More.
        // They stand here for everyone, also for someone who shares nothing: this is where following is taken back.
        if (!Activity.isMe(user)) item(key = "actions") {
            val follows = p?.youFollow ?: (user in Activity.following.value)
            val party = Activity.party.value
            val inviteWhy = when {
                !follows -> tr("You can invite people you follow.")
                party != null && user in party.members -> trf("{0} is in your party already.", user)
                party != null && party.members.size >= PARTY_MAX -> tr("The party is full.")
                else -> null
            }
            Row(Modifier.padding(start = Se.xxs, end = Se.xs, top = Se.xs), horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalAlignment = Alignment.CenterVertically) {
                IconButton(if (follows) Ph.USER_MINUS else Ph.USER_PLUS, if (follows) trf("Stop following {0}", user) else trf("Follow {0}", user), if (follows) Se.Accent else Se.Secondary) {
                    scope.launch { Activity.simple("follow", org.json.JSONObject().put("user", user).put("on", !follows)); withContext(Dispatchers.IO) { Activity.reload() }; tick++ }
                }
                ReactButton(user, playing?.songId ?: "")
                IconButton(Ph.USERS_THREE, trf("Invite {0} to your party", user), enabled = inviteWhy == null, why = inviteWhy) {
                    if (inviteWhy != null) Say.it(inviteWhy)
                    else scope.launch { Activity.simple("partyInvite", org.json.JSONObject().put("user", user)); withContext(Dispatchers.IO) { Activity.reloadParty() }; Say.it(trf("Invited {0} to your party.", user), NoticeKind.Done) }
                }
                Box {
                    IconButton(Ph.DOTS_THREE, tr("More"), Se.Secondary) { more = true }
                    SeMenu(expanded = more, onDismiss = { more = false }) {
                        DropdownMenuItem(text = { Text(trf("Block {0}", user), style = Se.Body) }, leadingIcon = { Icon(Ph.PROHIBIT, Se.Secondary, Se.Size.IconM) }, onClick = { more = false; blockAsk = true })
                    }
                }
            }
        }
        if (p != null) item(key = "counts") {
            StatsLine(
                listOfNotNull(
                    if (shared) ProfileCount(count(p.plays, "play"), p.plays) else null,
                    if (shared) ProfileCount(counted(p.liked, "1 liked", "{0} liked"), p.liked) else null,
                    if (shared) ProfileCount(count(p.playlists, "playlist"), p.playlists) else null,
                    ProfileCount(counted(p.followers, "1 follower", "{0} followers"), p.followers, tr("Show followers")) { open(Page.People(user, true)) },
                    ProfileCount(counted(p.following, "1 following", "{0} following"), p.following, trf("Show who {0} follows", user)) { open(Page.People(user, false)) },
                ),
                Modifier.padding(start = Se.m, end = Se.m, top = Se.s, bottom = Se.s),
            )
        }
        if (playing != null) item(key = "now") {
            val song = songOf(playing.songId)
            SectionHeader(tr("Now playing"))
            SmallCard(
                null, playing.title, playing.artist, coverOf(song?.coverArt, COVER_PX), Modifier.fillMaxWidth().padding(start = Se.m, end = Se.m, bottom = Se.xs), says = tr("Play"), foot = { playing.share(now.value) },
                end = { if (playing.durationMs > 0) Text("${clock(playing.place(now.value))} / ${clock(playing.durationMs)}", style = Se.Clock, modifier = Modifier.padding(end = Se.s)) },
            ) { playSong(playing.songId) }
        }
        item(key = "taste") {
            if (p == null || !shared) Text(tr("Nothing shared. Their liked songs and playlists stay private."), style = Se.Body.copy(color = Se.Secondary), modifier = Modifier.padding(horizontal = Se.m, vertical = Se.s))
            else {
                Taste(p.topArtists, p.topGenres, open)
                if (!Activity.isMe(user) && Mixes.share.value == true) Text(tr("Mixes only pick songs from them, if they share."), style = Se.Caption, modifier = Modifier.padding(horizontal = Se.m))
            }
        }
    }
    if (blockAsk) ConfirmDialog(trf("Block {0}?", user), tr("You stop seeing what they play, and they stop seeing you. They are not told. You can unblock them in Settings."), tr("Block"), { blockAsk = false }) {
        blockAsk = false
        scope.launch { Activity.simple("block", org.json.JSONObject().put("user", user).put("on", true)); withContext(Dispatchers.IO) { Activity.reload(); Activity.reloadChat() }; Say.it(trf("{0} is blocked. Unblock in Profile.", user), NoticeKind.Done); back() }
    }
}
