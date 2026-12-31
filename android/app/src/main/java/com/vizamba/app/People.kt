package com.vizamba.app

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import kotlinx.coroutines.launch

/** A list's names, or the line said instead while there are none to go by; both null from a service too old to name another's. */
private class Names(val list: List<String>?, val waiting: String? = null)

/** One list of a profile (`user` "": your own). */
@Composable
private fun namesOf(user: String, followers: Boolean, refresh: Int): Names {
    if (user.isEmpty()) {
        val own = (if (followers) Activity.followers.value else Activity.following.value).sortedBy { it.lowercase() }
        return Names(own, if (own.isEmpty()) waitingWords(Activity.followsAnswered) else null)
    }
    // Null while the profile is on its way, so that is not taken for a service that is too old.
    val answer by produceState<Pair<UserProfile?, Boolean>?>(null, user, refresh) { value = Activity.profile(user) to true }
    val got = answer ?: return Names(null, tr("Looking…"))
    val profile = got.first ?: return Names(null, tr("This person shares no profile (or the activity service cannot be reached)."))
    val names = if (followers) profile.followerNames else profile.followingNames
    return Names(names?.sortedBy { it.lowercase() })
}

private fun titleOf(followers: Boolean) = if (followers) tr("Followers") else tr("Following")

@Composable
private fun PersonRow(name: String, open: (Page) -> Unit) {
    val scope = rememberCoroutineScope()
    Row(Modifier.fillMaxWidth().heightIn(min = Se.Size.Row).clickable { open(if (Activity.isMe(name)) Page.Profile else Page.UserPage(name)) }.padding(horizontal = Se.m), verticalAlignment = Alignment.CenterVertically) {
        Avatar(name, Se.Size.Avatar)
        Text(name, style = Se.Body, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(horizontal = Se.s))
        if (!Activity.isMe(name)) {
            val on = name in Activity.following.value
            IconButton(if (on) Ph.USER_MINUS else Ph.USER_PLUS, if (on) trf("Stop following {0}", name) else trf("Follow {0}", name), if (on) Se.Accent else Se.Secondary) { scope.launch { Activity.simple("follow", org.json.JSONObject().put("user", name).put("on", !on)); kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { Activity.reload() } } }
        }
    }
}

@Composable
private fun PeopleRows(user: String, answer: Names, followers: Boolean, most: Int, open: (Page) -> Unit) {
    val names = answer.list
    // What cannot be listed yet is one plain line; a list with nobody in it is an empty state.
    val words = when {
        answer.waiting != null -> answer.waiting
        names == null -> tr("The Activity service has to be version 0.5.0 or newer to list another person's followers.")
        else -> null
    }
    if (words != null) Text(words, style = Se.Body.copy(color = Se.Secondary), modifier = Modifier.padding(horizontal = Se.m, vertical = Se.xs))
    else if (names?.isEmpty() == true) {
        val (title, line) = when {
            user.isNotEmpty() -> tr("Nobody yet.") to tr("They show up here.")
            followers -> tr("Nobody follows you yet.") to tr("People who follow you show up here.")
            else -> tr("You follow nobody yet.") to tr("Follow people from the list of who is listening.")
        }
        EmptyState(Ph.USERS, title, line, compact = true)
    }
    names?.take(most)?.forEach { PersonRow(it, open) }
}

/** One list on a page of its own. */
@Composable
fun PeopleScreen(user: String, followers: Boolean, refresh: Int, open: (Page) -> Unit, back: () -> Unit) {
    // Your own lists, when this page is the first to need them (a page restored at start).
    if (user.isEmpty()) androidx.compose.runtime.LaunchedEffect(refresh) { kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { Activity.reload() } }
    val names = namesOf(user, followers, refresh)
    val scroll = rememberScrollState()
    ScrollsToTop(scroll)
    Column(Modifier.fillMaxSize().verticalScroll(scroll)) {
        Header(titleOf(followers), back)
        Text(listOfNotNull(user.ifEmpty { Activity.me.value }, names.list?.takeIf { names.waiting == null }?.size?.toString()).joinToString(" · "), style = Se.Caption, modifier = Modifier.padding(horizontal = Se.m, vertical = Se.xs))
        PeopleRows(user, names, followers, Int.MAX_VALUE, open)
    }
}
