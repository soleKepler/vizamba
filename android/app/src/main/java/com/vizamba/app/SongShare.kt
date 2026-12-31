package com.vizamba.app

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.window.Dialog
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** The song whose "Suggest to someone" list is open, asked for from a song's menu. */
val suggestingSong = androidx.compose.runtime.mutableStateOf<Song?>(null)

/** Whether `id` can be passed on: a server's song, and the service is there to carry it. */
fun canPassOn(id: String?): Boolean = id != null && !isLocal(id) && Activity.connected.value

/** The line a suggestion carries for a song. */
fun songLine(title: String, artist: String): String = "🎵 " + listOf(title, artist).filter { it.isNotEmpty() }.joinToString(" · ")

/**
 * Who a song can be suggested to: the party's other members while there is a party, else the people you follow; never yourself
 * and never someone you blocked.
 */
fun suggestees(me: String, party: Party?, following: Set<String>, blocked: Set<String>): List<String> =
    (party?.members?.takeIf { it.size > 1 } ?: following.toList()).filter { it != me && it !in blocked }.distinct().sortedBy { it.lowercase() }

/** Sends the song to `user` as a suggestion: it shows on their Party page with play and queue. */
fun suggestTo(scope: CoroutineScope, id: String, title: String, artist: String, user: String) {
    scope.launch {
        val answer = withContext(Dispatchers.IO) { Native.activity("suggest", JSONObject().put("body", songLine(title, artist)).put("user", user).put("songId", id).toString()) }
        if (answer.startsWith("ERR:")) Say.it(tr(answer.removePrefix("ERR:")), NoticeKind.Problem)
        else Say.it(trf("Suggested “{0}” to {1}.", title, user), NoticeKind.Done)
    }
}

/** The people a song can be suggested to, as a small dialog like the party's invitation list. */
@Composable
fun SuggestDialog(id: String, title: String, artist: String, scope: CoroutineScope, close: () -> Unit) {
    val people = suggestees(Activity.partyMe(), Activity.party.value, Activity.following.value, Activity.blocked.value)
    Dialog(onDismissRequest = close) {
        Column(Modifier.fillMaxWidth().background(Se.Overlay, Se.Soft).border(Se.Size.Hairline, Se.Strong, Se.Soft).padding(Se.m)) {
            Text(tr("Suggest to someone"), style = Se.Body.copy(fontWeight = FontWeight.Bold), maxLines = 2, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.height(Se.xs))
            if (people.isEmpty()) Text(tr("Follow someone in Listening first, or join a party."), style = Se.Caption)
            Column(Modifier.heightIn(max = Se.Size.SheetMax).verticalScroll(androidx.compose.foundation.rememberScrollState())) {
                people.forEach { who ->
                    Row(Modifier.fillMaxWidth().heightIn(min = Se.Target).clickable { close(); suggestTo(scope, id, title, artist, who) }, verticalAlignment = Alignment.CenterVertically) {
                        Avatar(who, Se.Size.AvatarS)
                        Spacer(Modifier.width(Se.s))
                        Text(who, style = Se.Body, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}
