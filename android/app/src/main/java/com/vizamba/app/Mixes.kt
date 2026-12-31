package com.vizamba.app

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.time.LocalDate

/** The playlist comment that marks today's mix. */
const val MIX_TODAY = "vizamba:mix:today"

// What playlists made before the rename carry: read, never written.
private const val OLD_MARK = "soundera:mix:"

/** Is a playlist the mix of the day? */
fun isTodayMix(comment: String?): Boolean = comment == MIX_TODAY || comment == "${OLD_MARK}today"

/** Is a playlist one that Vizamba fills? */
fun isMix(comment: String?): Boolean = comment != null && (comment.startsWith("vizamba:mix:") || comment.startsWith(OLD_MARK))

/** Is the question due? A service that can make mixes, sharing off, and not asked yet. */
fun mustAskMixes(share: Boolean?, asked: Boolean, shown: Boolean): Boolean = share == false && !asked && !shown

/** Why the switch cannot be used now, as the English text ({0}: the failure), or null while it can. */
fun mixesWhy(usable: Boolean, reason: String, share: Boolean?, error: String): String? = when {
    ServerKind.jellyfin.value -> "Mixes need a Navidrome server."
    !usable -> "Needs a server and the Activity service."
    reason == "old" -> "The Activity service is too old for mixes."
    reason == "server" -> "Mixes need a Navidrome server."
    share != null -> null
    error.isNotEmpty() -> "{0}"
    else -> "Checking the activity service…"
}

/** The switch could not be read: the service did not answer, and asking again may. */
fun mixesCanRetry(usable: Boolean, reason: String, share: Boolean?, error: String): Boolean = mixesWhy(usable, reason, share, error) == "{0}"

/** The line under the switch while today's list cannot be made yet, as the English text, or null. */
fun mixesNote(share: Boolean?, waiting: Boolean, mayDownload: Boolean): String? =
    if (share == true && waiting && !mayDownload) "Waiting for Wi-Fi to make today's playlist." else null

/** The login an answer to the question belongs to. */
fun loginKey(user: String, url: String): String = "$user@${url.trim().trimEnd('/')}"

/**
 * The line under the switch while it can be used, as the English text ({0}: the failure): what the last run came to, else
 * what the switch does.
 */
fun mixesLine(share: Boolean?, error: String, making: Boolean, empty: Boolean): String = when {
    error.isNotEmpty() -> "{0}"
    share == true && making -> "Making today's playlist…"
    share == true && empty -> "There is nothing to make today's playlist from yet."
    else -> "Sends your favourites and play counts to the Activity service. Others only see the songs a mix picks."
}

/** What a run was for; anything else here means another run. */
data class MixDue(val date: String, val sync: Int, val mayRead: Boolean)

fun mixesDue(last: MixDue?, now: MixDue, retryAt: Long?, nowMs: Long): Boolean = last != now || (retryAt != null && nowMs >= retryAt)

/** How long after a failed run it is tried once more, without another reason to. */
private const val RETRY_MS = 15 * 60 * 1000L

object Mixes {
    /** Whether this user shares, as the service last said. */
    val share = mutableStateOf<Boolean?>(null)
    val ask = mutableStateOf(false)
    val keeping = mutableStateOf(false)
    /** Goes up when a stored playlist was written or taken away, so the lists are read again. */
    val changed = mutableIntStateOf(0)
    private val reason = mutableStateOf("")
    /** The last run could not make today's list because what may be read was not read. */
    private val waiting = mutableStateOf(false)
    private val error = mutableStateOf("")
    /** Sharing was just switched on and its first list is not here yet. */
    private val making = mutableStateOf(false)
    /** Sharing is on, and the last run found nothing to make a list from. */
    private val empty = mutableStateOf(false)
    /** The login in use ([loginKey]), set whenever its session is joined: the question is answered for each of them. */
    var login = ""
    /** The question was shown since the app started (swiping it away leaves it for the next start). */
    private var shown = false
    private var busy = false
    /** Rises when an answer still on its way no longer counts. */
    private var turn = 0
    private var ran: MixDue? = null
    private var retryAt: Long? = null
    private var sync = 0
    private val scope = CoroutineScope(Dispatchers.Main + SupervisorJob())

    /** Another login or service: what was known belongs to the one before. */
    fun forget() {
        share.value = null
        ask.value = false
        reason.value = ""
        waiting.value = false
        error.value = ""
        making.value = false
        empty.value = false
        ran = null
        retryAt = null
        shown = false
        busy = false
        turn++
    }

    /** The line under a faded switch, or null while the switch can be used. */
    fun why(): String? = mixesWhy(Activity.connected.value && !Settings.serverLater.value, reason.value, share.value, error.value)?.let { trf(it, error.value) }

    fun canRetry(): Boolean = mixesCanRetry(Activity.connected.value && !Settings.serverLater.value, reason.value, share.value, error.value)

    /** Asks the service for the switch's value again. */
    fun retry(context: Context) {
        if (busy) return
        error.value = ""
        ran = null
        retryAt = null
        step(context, sync)
    }

    /** The line under the switch while it can be used. */
    fun line(): String = trf(mixesLine(share.value, error.value, making.value, empty.value), error.value)

    /** The line under the switch while today's list waits for Wi-Fi, or null. */
    fun note(): String? = mixesNote(share.value, waiting.value, Net.mayDownload())?.let { tr(it) }

    /** Runs when the day, the library or what may be read has changed since the last run. `sync` rises with the library. */
    fun step(context: Context, sync: Int) {
        this.sync = sync
        if (busy || !Activity.connected.value || Settings.serverLater.value) return
        // Reading the favourites of the whole library waits for Wi-Fi where downloads do.
        val due = MixDue(LocalDate.now().toString(), sync, Net.mayDownload())
        val now = System.currentTimeMillis()
        if (!mixesDue(ran, due, retryAt, now)) {
            offer(context)
            return
        }
        ran = due
        retryAt = null
        busy = true
        val mine = turn
        val args = JSONObject().put("date", due.date).put("mayRead", due.mayRead).put("name", tr("Today's playlist"))
        scope.launch {
            val answer = withContext(Dispatchers.IO) { call("mixesRun", args) }
            // Whoever moved the turn on has the busy flag now.
            if (mine != turn) return@launch
            busy = false
            making.value = false
            val done = answer.getOrElse {
                error.value = tr(it.message.orEmpty())
                retryAt = System.currentTimeMillis() + RETRY_MS
                return@launch
            }
            val state = done.optString("state")
            waiting.value = state == "waiting"
            when (state) {
                "old", "server" -> { share.value = null; reason.value = state }
                else -> {
                    share.value = state != "off"
                    reason.value = ""
                    empty.value = state == "done" && done.isNull("playlist")
                    if (done.optBoolean("changed")) changed.intValue++
                }
            }
            error.value = ""
            offer(context)
        }
    }

    private fun offer(context: Context) {
        if (share.value == true) answered(context)
        // With no login known there is nobody to ask: the answer could not be kept.
        if (mustAskMixes(share.value, login.isEmpty() || login in Settings.mixesAsked.value, shown)) {
            shown = true
            ask.value = true
        }
    }

    fun switch(context: Context, on: Boolean) {
        share.value = on
        waiting.value = false
        making.value = on
        empty.value = false
        error.value = ""
        ask.value = false
        answered(context)
        val mine = ++turn
        busy = true
        scope.launch {
            val answer = withContext(Dispatchers.IO) { call("mixesSwitch", JSONObject().put("on", on)) }
            if (mine != turn) return@launch
            busy = false
            answer.onSuccess { if (it.optBoolean("changed")) changed.intValue++ }
                .onFailure {
                    share.value = !on
                    making.value = false
                    Say.it(tr(it.message.orEmpty()), NoticeKind.Problem)
                }
            // The run that follows fills the list, or takes away what is left of it.
            ran = null
            step(context, sync)
        }
    }

    fun notNow(context: Context) {
        ask.value = false
        answered(context)
    }

    private fun answered(context: Context) {
        if (login.isNotEmpty() && login !in Settings.mixesAsked.value) Settings.setMixesAsked(context, login)
    }

    /** Copies the mix into an ordinary playlist of the server, which stays: one copy a day. */
    fun keep(id: String, open: (String) -> Unit) {
        if (keeping.value) return
        keeping.value = true
        val name = "${tr("Today's playlist")} ${LocalDate.now()}"
        scope.launch {
            val answer = withContext(Dispatchers.IO) { call("mixesKeep", JSONObject().put("id", id).put("name", name)) }
            keeping.value = false
            val made = answer.getOrNull()
            if (made != null) {
                changed.intValue++
                val playlist = made.optString("playlist")
                Say.it(trf(if (made.optBoolean("already")) "“{0}” is already kept." else "Created “{0}”.", name), NoticeKind.Done, tr("Open") to { open(playlist) })
            } else Say.it(tr("Could not create the playlist."), NoticeKind.Problem)
        }
    }

    private fun call(name: String, args: JSONObject): Result<JSONObject> {
        val answer = Native.activity(name, args.toString())
        return if (answer.startsWith("ERR:")) Result.failure(Exception(answer.removePrefix("ERR:"))) else runCatching { JSONObject(answer) }
    }
}

/** "Share my listening for mixes", on Settings > Online > Activity. */
@Composable
fun MixesRow() {
    val context = LocalContext.current
    val why = Mixes.why()
    val note = Mixes.note()
    var stopping by remember { mutableStateOf(false) }
    // One row of the box, so the line stays with its switch; the switch is not the whole of it.
    Column { OutsideBoxes {
        SwitchRow(
            tr("Share my listening for mixes"), Mixes.share.value == true,
            why ?: Mixes.line(), enabled = why == null,
        ) { if (it) Mixes.switch(context, true) else stopping = true }
        if (Mixes.canRetry()) WordsButton(tr("Try again"), modifier = Modifier.padding(top = Se.xs)) { Mixes.retry(context) }
        if (note != null) Text(note, style = Se.Caption, modifier = Modifier.padding(top = Se.xs))
    } }
    // Stopping takes away what the service holds, so it asks first.
    if (stopping) ConfirmDialog(tr("Stop sharing your listening for mixes?"), "Today's playlist is deleted, and the Activity service forgets what you shared.", "Switch off", { stopping = false }) {
        stopping = false
        Mixes.switch(context, false)
    }
}

/** The question, as a sheet from the bottom edge. Swiping it away asks again at the next start. */
@Composable
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
fun MixQuestion() {
    if (!Mixes.ask.value) return
    val context = LocalContext.current
    androidx.compose.material3.ModalBottomSheet(onDismissRequest = { Mixes.ask.value = false }, containerColor = Se.Overlay, shape = sheetShape(), dragHandle = null) {
        SheetBars()
        Column(Modifier.fillMaxWidth().background(Se.Overlay).edge(Se.Strong, top = true).verticalScroll(rememberScrollState()).padding(Se.m), verticalArrangement = Arrangement.spacedBy(Se.s)) {
            Text(tr("Make mixes from your listening?"), style = Se.Body)
            Text(tr("Sends your favourites and play counts to the Activity service. Others only see the songs a mix picks."), style = Se.Caption)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalArrangement = Arrangement.spacedBy(Se.xs)) {
                WordsButton(tr("Switch on"), primary = true) { Mixes.switch(context, true) }
                QuietButton(tr("No thanks")) { Mixes.notNow(context) }
            }
        }
    }
}

/** Today's playlist at the top of Home, while it exists; Play starts it, the rest of the card opens it. */
@Composable
fun MixCard(cover: CoverRef?, songs: Int, play: () -> Unit, onClick: () -> Unit) =
    SmallCard(null, tr("Today's playlist"), count(songs, "song"), cover, Modifier.fillMaxWidth().padding(start = Se.m, end = Se.m, bottom = Se.xs), Ph.PLAYLIST, end = { IconButton(Ph.PLAY, tr("Play"), Se.Accent, onClick = play) }, onClick = onClick)
