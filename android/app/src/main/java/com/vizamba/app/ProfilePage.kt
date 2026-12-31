package com.vizamba.app

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

@Composable
fun ProfileScreen(refresh: Int, open: (Page) -> Unit, play: Play) {
    val context = LocalContext.current
    val login = remember { Credentials(context).load() }
    val server = login != null
    val stats by androidx.compose.runtime.produceState<Stats?>(null, refresh, CurrentSong.id.value) { value = withContext(Dispatchers.IO) { PlayStats.stats(context) } }
    val playlists by produceList(refresh to Mixes.changed.intValue) { Library.playlists() }
    val liked by produceList(Favourites.count()) { Favourites.songs() }
    val me = Activity.me.value
    val shared by androidx.compose.runtime.produceState<UserProfile?>(null, me, Activity.connected.value, refresh) { value = if (Activity.connected.value && me.isNotEmpty()) Activity.profile(me) else null }
    // Who else is on the server, while the page is open.
    LaunchedEffect(Activity.connected.value) { while (Activity.connected.value) { withContext(Dispatchers.IO) { Activity.reload() }; delay(15_000) } }
    val service = shared?.takeIf { it.plays > 0 || it.topArtists.isNotEmpty() }
    val plays = service?.plays ?: stats?.plays ?: 0
    val likedCount = service?.liked ?: Favourites.count()
    // Mixes are filled by Vizamba: they are neither counted nor shown here.
    val own = playlists.filter { !isMix(it.comment) }
    val playlistCount = service?.playlists ?: own.size
    val topArtists = service?.topArtists ?: stats?.topArtists ?: emptyList()
    val topGenres = service?.topGenres ?: stats?.topGenres ?: emptyList()
    val tab = ProfileTab.selected
    val columns = coverColumns()
    val width = tileWidth(columns)
    // The chosen section arrives as a page does: every row of it together.
    val arrive = Modifier.arriving(tab)
    val list = androidx.compose.foundation.lazy.rememberLazyListState()
    val shareOn = Settings.onlineActivity.value && Activity.connected.value
    WashFrame(list, Se.Accent, PROFILE_WASH, {
        Header(tr("Profile")) {
            if (server) IconButton(Ph.GLOBE, if (shareOn) tr("Online activity is on") else tr("Online activity"), if (shareOn) Se.Accent else Se.Secondary, on = shareOn) {
                if (Settings.activityAddress.value.isBlank()) Say.it(tr("Set the activity service's address in Settings first.")) else Settings.setActivity(context, Settings.activityAddress.value, !Settings.onlineActivity.value)
            }
            IconButton(Ph.GEAR, tr("Settings"), Se.Secondary) { open(Page.Settings) }
        }
    }) {
        item(key = "card") {
            ProfileCard(login?.user ?: "", login?.user ?: tr("This phone"), login?.url?.substringAfter("://")?.trimEnd('/') ?: "", Se.Accent) {
                IconButton(Ph.SHUFFLE, tr("Shuffle liked songs"), enabled = liked.isNotEmpty()) { play(liked.shuffled(), 0) }
                IconButton(Ph.PLAY, tr("Play liked songs"), enabled = liked.isNotEmpty(), size = Se.xl) { play(liked, 0) }
            }
        }
        item(key = "counts") {
            val social = server && Activity.connected.value
            val followers = shared?.followers ?: Activity.followers.value.size
            val following = shared?.following ?: Activity.following.value.size
            StatsLine(
                listOfNotNull(
                    ProfileCount(count(plays, "play"), plays),
                    ProfileCount(counted(likedCount, "1 liked", "{0} liked"), likedCount),
                    ProfileCount(count(playlistCount, "playlist"), playlistCount),
                    if (social) ProfileCount(counted(followers, "1 follower", "{0} followers"), followers, tr("Show followers")) { open(Page.People("", true)) } else null,
                    if (social) ProfileCount(counted(following, "1 following", "{0} following"), following, tr("Show who you follow")) { open(Page.People("", false)) } else null,
                ),
                Modifier.padding(start = Se.m, end = Se.m, top = Se.m, bottom = Se.s),
            )
        }
        item { ProfileTabs() }
        when (tab) {
            1 -> {
                item(key = "room") { Spacer(Modifier.height(Se.s)) }
                if (liked.isEmpty()) item { EmptyState(Ph.STAR, tr("No favourites yet"), tr("Songs you star appear here."), modifier = arrive, compact = true) }
                itemsIndexed(liked.take(PROFILE_LIKED), key = { _, s -> "k" + s.id }) { i, s -> Box(arrive) { SongCard(s) { play(liked, i) } } }
                if (liked.size > PROFILE_LIKED) item { WordsButton(tr("Show all"), small = true, modifier = arrive.padding(start = Se.m, top = Se.xs)) { open(Page.Favourites) } }
            }
            2 -> {
                // As the Library's grid, Favourites first.
                items((listOf<Playlist?>(null) + own).chunked(columns), key = { row -> "p" + (row.first()?.id ?: "favourites") }) { row ->
                    Row(arrive.padding(start = Se.m, end = Se.m, top = Se.m), horizontalArrangement = Arrangement.spacedBy(Se.s)) {
                        row.forEach { p ->
                            if (p == null) Tile(null, tr("Favourites"), count(Favourites.count(), "song"), null, width, Ph.STAR, ink = Se.Accent) { open(Page.Favourites) }
                            else Tile(p.id, p.name, count(p.songs, "song"), coverOf(p.coverArt, COVER_PX), width, Ph.PLAYLIST, item = p.ref(), smart = p.smart) { open(Page.PlaylistPage(p.id)) }
                        }
                    }
                }
            }
            else -> {
                item { Box(arrive) { Taste(topArtists, topGenres, open, if (service != null) tr("From the activity service") else tr("Counted on this phone")) } }
                if (server && Activity.connected.value && Activity.listeners.isNotEmpty()) {
                    item { Box(arrive) { SectionHeader(tr("On this server")) } }
                    items(Activity.listeners.toList(), key = { "u" + it.user }) { l -> PersonCard(l.user, l.words().ifEmpty { tr("Not listening") }, arrive, onClick = { open(Page.UserPage(l.user)) }) }
                }
                if (login == null) item { Text(tr("No server is connected. Music files on this phone play without one."), style = Se.Body.copy(color = Se.Secondary), modifier = arrive.padding(Se.m)) }
            }
        }
    }
}

/** How many liked songs the Profile's tab lists before Show all. */
private const val PROFILE_LIKED = 50
