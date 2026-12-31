package com.vizamba.app

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executors

/**
 * A listener's queue from before the party. It is kept the first time only, empty or not: what stands in the player later
 * is the DJ's, so someone who joined with nothing gets nothing back.
 */
class OwnQueue<T> {
    data class Kept<T>(val items: List<T>, val index: Int, val positionMs: Long)

    private var own: Kept<T>? = null
    val kept: Boolean @Synchronized get() = own != null

    @Synchronized fun keep(items: List<T>, index: Int, positionMs: Long) {
        if (own == null) own = Kept(items, index, positionMs)
    }

    /** The listener is the DJ now, so what they play is theirs: an empty queue of before is forgotten. */
    @Synchronized fun becameDj() {
        if (own?.items?.isEmpty() == true) own = null
    }

    /** What there is to put back now that the party is over; nothing is kept after this. */
    @Synchronized fun take(): Kept<T>? = own?.takeIf { it.items.isNotEmpty() }.also { own = null }

    @Synchronized fun forget() {
        own = null
    }
}

object PartyFollow {
    /** The shared state is in charge (the service keeps it and the DJ writes it). */
    @Volatile var active = false

    /** What the party screens show (`partyInfo`): as DJ the permissions and suggestions, as listener the own level. */
    val info = mutableStateOf<JSONObject?>(null)
    /** The DJ is playing a file of their own: there is nothing to follow until their next song of the server. */
    val djLocal = mutableStateOf(false)

    private fun heardDj(local: Boolean) {
        if (local && !djLocal.value) Say.it(tr("The DJ is playing a file only they have"))
        djLocal.value = local
    }

    /** A listener's level: "nothing", "suggest", "add", or null when not following the shared state. */
    fun level(): String? = info.value?.takeIf { active && !it.optBoolean("dj") && !it.isNull("level") }?.optString("level")

    /** Sends the DJ a song; `sent` is said once it has gone, else why it did not. */
    private fun whisper(song: Song, prefix: String, body: String, sent: String? = null) {
        val dj = Activity.party.value?.leader ?: return
        quiet.execute {
            val answer = Native.activity("suggest", JSONObject().put("body", body).put("user", dj).put("songId", prefix + song.id).toString())
            if (answer.startsWith("ERR:")) Say.it(tr(answer.removePrefix("ERR:")), NoticeKind.Problem)
            else if (sent != null) Say.it(sent)
        }
    }

    /** A listener's song for the DJ, as far as the DJ allows. */
    fun forDj(song: Song) {
        when (level()) {
            "add" -> whisper(song, "add:", "➕ ${song.title} · ${song.artist}", trf("Sent “{0}” to {1}.", song.title, Activity.party.value?.leader ?: ""))
            "suggest" -> {
                val mine = info.value?.optJSONArray("mine")?.length() ?: 0
                if (mine >= (info.value?.optInt("max") ?: 3)) Say.it(trf("You have {0} open suggestions. Wait for the DJ, or take one back in the queue.", "3"))
                else whisper(song, "", "🎵 ${song.title} · ${song.artist}", trf("Suggested “{0}” to {1}.", song.title, Activity.party.value?.leader ?: ""))
            }
            else -> Say.it(tr("The DJ isn't taking songs from the party now."))
        }
    }

    fun withdraw(id: String, title: String) = whisper(Song(id, title, "", "", null, null, 0), "drop:", "↩ $title")

    private fun dj(call: String, args: JSONObject = JSONObject()) = quiet.execute { Native.activity(call, args.toString()); refresh() }

    fun refresh() {
        val me = Activity.partyMe()
        info.value = call("partyInfo", JSONObject().put("me", me))
    }

    fun setLevel(who: String, level: Int) = dj("partyLevel", JSONObject().put("who", who).put("level", level))
    fun reject(id: String) = dj("partyReject", JSONObject().put("id", id))
    /** Clears every open suggestion; the notice offers Undo. */
    fun clear() = quiet.execute {
        val answer = Native.activity("partyClear", "{}")
        refresh()
        val back = runCatching { JSONArray(answer) }.getOrNull() ?: return@execute
        Say.it(trf("Cleared {0} suggestions.", back.length().toString()), NoticeKind.Done, tr("Undo") to { dj("partyRestore", JSONObject().put("suggestions", back)) })
    }

    /** A listener's own queue from before the party, put back when the party ends. */
    private val own = OwnQueue<MediaItem>()

    /**
     * A DJ's queue stands in the player for the listener's own: what is kept on the phone stays their own. Not for a member
     * who has become the DJ: what they play is theirs.
     */
    fun ownStands(): Boolean = own.kept && Activity.party.value?.let { Activity.isMe(it.leader) } != true

    /** The DJ takes a suggestion: next, or at the end of the queue. */
    fun accept(controller: MediaController?, id: String, next: Boolean) {
        quiet.execute {
            val song = call("partySuggestionAccept", JSONObject().put("id", id))
            refresh()
            if (song != null && controller != null) {
                val full = Library.song(song.optString("id")) ?: songOf(song)
                android.os.Handler(android.os.Looper.getMainLooper()).post {
                    val item = mediaItemOf(full)
                    if (next) controller.addMediaItem(if (controller.mediaItemCount == 0) 0 else controller.currentMediaItemIndex + 1, item) else controller.addMediaItem(item)
                }
            }
        }
    }
    private val quiet = Executors.newSingleThreadExecutor()

    private fun call(name: String, args: JSONObject = JSONObject()): JSONObject? {
        val answer = Native.activity(name, args.toString())
        if (answer.startsWith("ERR:")) return null
        return runCatching { JSONObject(answer) }.getOrNull()
    }

    fun userToggled(wasPlaying: Boolean) {
        if (!active) return
        quiet.execute { Native.activity("partyPauseHere", JSONObject().put("on", wasPlaying).toString()) }
    }

    /** A listener's phone paused by itself: the following of the DJ's presence must not start it again. */
    val held = mutableStateOf(false)

    /**
     * A pause (or the return from it) that Vizamba made by itself: headphones pulled out, a call, the sleep timer. Only a
     * listener's counts, or the DJ's state would start the music again; a DJ's own pause goes to the party as it is.
     */
    fun heldByPhone(paused: Boolean) {
        val listening = Activity.followingDj() != null
        held.value = paused && listening
        if (listening) userToggled(paused)
    }

    fun rejoin(): Boolean = held.value.also { held.value = false }

    /** Set while this phone disconnects: nothing of the party touches the player any more. */
    var gone = false
        private set

    /** Before a disconnect stops the music: the follow is over, and the queue from before belongs to the server being left. */
    fun forget() {
        gone = true
        own.forget()
        held.value = false
    }

    private fun partySong(item: MediaItem?): JSONObject? {
        val id = serverId(item?.mediaId) ?: return null
        item ?: return null
        val m = item.mediaMetadata
        val seconds = Library.song(id)?.seconds ?: 0
        return JSONObject().put("id", id).put("title", m.title?.toString() ?: "").put("artist", m.artist?.toString() ?: "")
            .put("album", m.albumTitle?.toString() ?: "").put("duration_ms", seconds * 1000L)
    }

    fun songOf(j: JSONObject): Song {
        val id = j.optString("id")
        return Library.song(id) ?: Song(id, j.optString("title"), j.optString("artist"), j.optString("album"), null, null, (j.optLong("duration_ms") / 1000).toInt())
    }

    /** Runs while connected to the service; ends when the screen goes. */
    suspend fun run(controller: MediaController) = coroutineScope {
        gone = false
        // A question that fails (no network) is asked again; only a clear "no" falls back to following the DJ's presence.
        var answer = withContext(Dispatchers.IO) { Native.activity("partySupported", "{}") }
        while (answer.startsWith("ERR:")) {
            delay(10_000)
            answer = withContext(Dispatchers.IO) { Native.activity("partySupported", "{}") }
        }
        if (answer != "true") {
            active = false
            return@coroutineScope
        }
        // The clock: measured well at first, then a little every 30 s.
        launch(Dispatchers.IO) {
            var times = 8
            while (isActive) {
                if (Activity.party.value != null) {
                    call("partyClock", JSONObject().put("times", times))
                    times = 3
                }
                delay(30_000)
            }
        }
        // Waiting for changes: the answer comes as soon as the party changes.
        launch(Dispatchers.IO) {
            var revision = 0L
            while (isActive) {
                if (Activity.party.value == null) {
                    active = false
                    revision = 0
                    Native.activity("partyReset", "{}")
                    // The listener's own queue comes back, paused, where it was.
                    own.take()?.let { (items, index, position) ->
                        withContext(Dispatchers.Main) {
                            controller.setMediaItems(items, index, position)
                            controller.prepare()
                            controller.pause()
                        }
                        Say.it(tr("The party is over. Your own queue is back."))
                    }
                    delay(1_000)
                    continue
                }
                val answer = call("partyWait", JSONObject().put("after", revision).put("me", Activity.partyMe()))
                if (answer == null) {
                    delay(2_000)
                    continue
                }
                DjLock.heard = System.currentTimeMillis()
                revision = answer.optLong("revision")
                active = answer.optBoolean("hasSync")
                // Members or DJ changed: the party is read again at once (that also tells the user who changed).
                val party = Activity.party.value
                if (party != null && (answer.optString("leader") != party.leader)) Activity.reloadParty()
            }
        }
        // As DJ: the messages from the party (suggestions, songs to add); for everyone: what the screens show.
        launch(Dispatchers.IO) {
            while (isActive) {
                delay(2_000)
                if (Activity.party.value == null) continue
                // A listener hears what the DJ did with their suggestions, and when what they may do changed.
                val news = runCatching { JSONArray(Native.activity("partyNews", JSONObject().put("me", Activity.partyMe()).toString())) }.getOrNull()
                if (news != null) for (i in 0 until news.length()) {
                    val n = news.getJSONObject(i)
                    val dj = n.optString("dj")
                    Say.it(when (n.optString("kind")) {
                        "taken" -> trf("{0} added “{1}” to the queue.", dj, n.optString("title"))
                        "declined" -> trf("{0} turned down “{1}”.", dj, n.optString("title"))
                        else -> when (n.optString("level")) {
                            "nothing" -> trf("{0} isn't taking songs from you now.", dj)
                            "add" -> trf("{0} lets you add songs to the queue now.", dj)
                            else -> trf("{0} lets you suggest songs now.", dj)
                        }
                    })
                }
                if (Activity.isMe(Activity.party.value?.leader)) {
                    // The party's suggestions come as messages, so they are read while the Party page is closed too.
                    Activity.reloadChat()
                    val list = JSONArray()
                    for (m in Activity.chat()) list.put(JSONObject().put("id", m.id).put("from", m.from).put("to", m.to ?: "").put("songId", m.songId ?: JSONObject.NULL).put("body", m.body).put("createdAtMs", m.createdAtMs))
                    val got = call("partyCollect", JSONObject().put("me", Activity.partyMe()).put("members", JSONArray(Activity.party.value?.members ?: emptyList<String>())).put("messages", list))
                    val add = got?.optJSONArray("add")
                    if (add != null) for (i in 0 until add.length()) {
                        val a = add.getJSONObject(i)
                        val full = Library.song(a.getJSONObject("song").optString("id")) ?: songOf(a.getJSONObject("song"))
                        withContext(Dispatchers.Main) { controller.addMediaItem(mediaItemOf(full)) }
                        Say.it(trf("{0} added “{1}” to the queue.", a.optString("from"), full.title))
                    }
                }
                refresh()
            }
        }
        // Following (or, as DJ, writing) a few times a second.
        while (isActive) {
            delay(200)
            if (gone || Activity.party.value == null || Devices.handedOver) { heardDj(false); continue }
            val dj = Activity.isMe(Activity.party.value?.leader)
            if (dj) own.becameDj()
            if (!dj && !active) { heardDj(false); continue }
            val args = JSONObject().put("me", Activity.partyMe())
            val item = controller.currentMediaItem
            if (dj) {
                val next = JSONArray()
                for (i in (controller.currentMediaItemIndex + 1) until minOf(controller.mediaItemCount, controller.currentMediaItemIndex + 11)) partySong(controller.getMediaItemAt(i))?.let { next.put(it) }
                val repeat = when (controller.repeatMode) { Player.REPEAT_MODE_ALL -> 1; Player.REPEAT_MODE_ONE -> 2; else -> 0 }
                args.put("dj", JSONObject().put("song", partySong(item) ?: JSONObject.NULL).put("positionMs", controller.currentPosition).put("playing", controller.isPlaying)
                    .put("next", next).put("repeat", repeat).put("shuffle", controller.shuffleModeEnabled).put("local", item?.mediaId?.let(::isLocal) == true))
            } else {
                // An ended song is no song: when the DJ plays it again it is loaded again.
                val ended = controller.playbackState == Player.STATE_ENDED
                args.put("report", JSONObject().put("song", if (ended) "" else item?.mediaId?.removePrefix("srv:") ?: "").put("positionMs", controller.currentPosition)
                    .put("playing", controller.isPlaying || (controller.playWhenReady && controller.playbackState == Player.STATE_BUFFERING)).put("canSeek", true))
            }
            val answer = withContext(Dispatchers.IO) { call("partyStep", args) } ?: continue
            if (gone) continue
            heardDj(!dj && answer.optBoolean("djLocal"))
            val actions = answer.optJSONArray("actions") ?: continue
            if (actions.length() == 0) continue
            controller.sendCustomCommand(DjLock.Begin, android.os.Bundle.EMPTY)
            try { for (i in 0 until actions.length()) {
                val a = actions.getJSONObject(i)
                when (a.optString("type")) {
                    "load" -> {
                        // The listener's own queue is kept, to come back when the party ends.
                        if (!own.kept) own.keep((0 until controller.mediaItemCount).map { controller.getMediaItemAt(it) }, controller.currentMediaItemIndex, controller.currentPosition)
                        val song = withContext(Dispatchers.IO) { songOf(a.getJSONObject("song")) }
                        // The DJ's next songs come after it (shown read only; they also let a new DJ carry on after a handover).
                        val next = withContext(Dispatchers.IO) { refresh(); info.value?.optJSONArray("next") }
                        val after = if (next != null) (0 until next.length()).map { next.getJSONObject(it) } else emptyList()
                        val items = listOf(mediaItemOf(song)) + after.map { j -> mediaItemOf(withContext(Dispatchers.IO) { Library.song(j.optString("id")) ?: songOf(j) }) }
                        if (gone) break
                        controller.setMediaItems(items, 0, a.optLong("startMs"))
                        controller.prepare()
                        if (a.optBoolean("play")) controller.play() else controller.pause()
                    }
                    "seek" -> controller.seekTo(a.optLong("ms"))
                    "play" -> controller.play()
                    "pause" -> controller.pause()
                    "next" -> {
                        // The song that follows on is the only one after the current, loaded ahead so it joins gaplessly.
                        val count = controller.mediaItemCount
                        val at = controller.currentMediaItemIndex
                        if (count > at + 1) controller.removeMediaItems(at + 1, count)
                        // The DJ's whole list after the current song (shown read only), else the one that follows.
                        val all = withContext(Dispatchers.IO) { refresh(); PartyFollow.info.value?.optJSONArray("next") }
                        val n = a.optJSONObject("song")
                        val songs = if (all != null && all.length() > 0) (0 until all.length()).map { all.getJSONObject(it) } else listOfNotNull(n)
                        for (j in songs) {
                            val item = mediaItemOf(withContext(Dispatchers.IO) { Library.song(j.optString("id")) ?: songOf(j) })
                            if (gone) break
                            controller.addMediaItem(item)
                        }
                    }
                }
            } } finally {
                // Also when this is ended half way (the screen went, the server was left): a mark that stays on would leave the
                // player open to every control while a DJ is followed.
                if (controller.isConnected) controller.sendCustomCommand(DjLock.End, android.os.Bundle.EMPTY) else DjLock.driving = false
            }
        }
    }
}

@Composable
fun partyWords(): String? {
    val party = Activity.party.value?.takeIf { it.members.size > 1 } ?: return null
    return when {
        !Activity.isMe(party.leader) && PartyFollow.djLocal.value -> tr("The DJ is playing a file only they have")
        Activity.isMe(party.leader) -> trf("You're the DJ · {0} listening", (party.members.size - 1).toString())
        else -> trf("Party · {0} listening · DJ: {1}", party.members.size.toString(), party.leader)
    }
}

/** The party strip over the mini player; the full player says the same in its header. */
@Composable
fun PartyStrip(openParty: () -> Unit) {
    val words = partyWords() ?: return
    Row(Modifier.fillMaxWidth().heightIn(min = Se.Size.PartyStrip).background(Se.Accent.copy(alpha = Se.Tint.Current)).clickable(onClickLabel = tr("Open the Party")) { openParty() }.padding(horizontal = Se.m), verticalAlignment = Alignment.CenterVertically) {
        Icon(Ph.USERS_THREE, Se.Accent, Se.Size.IconS)
        Spacer(Modifier.width(Se.xs))
        Text(words, style = Se.Caption.copy(color = Se.Accent, fontWeight = FontWeight.Bold), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** Above the queue in a party: the DJ's search and the suggestions, or a listener's own suggestions. */
@Composable
fun PartyQueueBlock(controller: MediaController?) {
    val info = PartyFollow.info.value ?: return
    if (Activity.party.value == null || !PartyFollow.active && !info.optBoolean("dj")) return
    @Composable
    fun Line(title: String, second: String, buttons: @Composable () -> Unit) {
        // On the queue rows' own edge (the queue list has its padding already).
        Row(Modifier.fillMaxWidth().heightIn(min = Se.Size.Row), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(title, style = Se.Body, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(second, style = Se.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            buttons()
        }
    }
    Column(Modifier.fillMaxWidth().padding(bottom = Se.s)) {
        if (info.optBoolean("dj") && (Activity.party.value?.members?.size ?: 0) > 1) {
            var query by remember { mutableStateOf("") }
            var found by remember { mutableStateOf(emptyList<Song>()) }
            androidx.compose.runtime.LaunchedEffect(query) { found = if (query.isBlank()) emptyList() else withContext(Dispatchers.IO) { Library.search(query).songs.take(3) } }
            Column(Modifier.padding(vertical = Se.xs)) { Field("", query, KeyboardType.Text, placeholder = tr("Add from your library"), leading = Ph.SEARCH, onClear = { query = "" }) { query = it } }
            for (s in found) Line(s.title, s.artist) { IconButton(Ph.QUEUE, tr("Add to the queue")) { controller?.addMediaItem(mediaItemOf(s)); query = "" } }
            val open = info.optJSONArray("suggestions") ?: JSONArray()
            if (open.length() > 0) {
                Row(Modifier.fillMaxWidth().padding(top = Se.s, bottom = Se.xs), verticalAlignment = Alignment.CenterVertically) {
                    SectionLabel(trf("Suggested · {0}", open.length().toString()), Modifier.weight(1f))
                    QuietButton(tr("CLEAR")) { PartyFollow.clear() }
                }
                for (i in 0 until open.length()) {
                    val sug = open.getJSONObject(i)
                    val song = sug.getJSONObject("song")
                    val by = sug.optJSONArray("by") ?: JSONArray()
                    val who = when (by.length()) { 0, 1 -> by.optString(0); 2 -> trf("{0} and 1 other", by.optString(0)); else -> trf("{0} and {1} others", by.optString(0), (by.length() - 1).toString()) }
                    val id = song.optString("id")
                    Line(song.optString("title"), who) {
                        IconButton(Ph.ARROW_ELBOW_DOWN_RIGHT, tr("Play next")) { PartyFollow.accept(controller, id, true) }
                        IconButton(Ph.QUEUE, tr("Add to the end of the queue")) { PartyFollow.accept(controller, id, false) }
                        IconButton(Ph.X, tr("Turn it down")) { PartyFollow.reject(id) }
                    }
                }
            }
        } else when (PartyFollow.level()) {
            "nothing" -> Text(tr("The DJ isn't taking songs from the party now."), style = Se.Caption, modifier = Modifier.padding(vertical = Se.xs))
            null -> {}
            else -> {
                val mine = info.optJSONArray("mine") ?: JSONArray()
                if (mine.length() > 0) {
                    SectionLabel(trf("Your suggestions · {0} of {1}", mine.length().toString(), info.optInt("max", 3).toString()), Modifier.padding(vertical = Se.xs))
                    for (i in 0 until mine.length()) {
                        val song = mine.getJSONObject(i).getJSONObject("song")
                        Line(song.optString("title"), tr("Waiting for the DJ")) { IconButton(Ph.X, tr("Take it back")) { PartyFollow.withdraw(song.optString("id"), song.optString("title")) } }
                    }
                }
            }
        }
    }
}


/** The DJ's "Who may add": everyone, then each member (a sheet from the bottom, like the song menu). */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
fun PermissionsSheet(close: () -> Unit) {
    val info = PartyFollow.info.value ?: return
    val words = listOf(tr("Nothing"), tr("Suggest only"), tr("Add to queue"))
    fun index(name: String) = when (name) { "nothing" -> 0; "add" -> 2; else -> 1 }
    androidx.compose.material3.ModalBottomSheet(onDismissRequest = close, containerColor = Se.Overlay, shape = sheetShape(), dragHandle = null) {
        SheetBars()
        Column(Modifier.fillMaxWidth().background(Se.Overlay).padding(Se.m), verticalArrangement = Arrangement.spacedBy(Se.s)) {
            SectionLabel(tr("Who may add"))
            ChoiceRow(tr("Everyone"), null, index(info.optString("everyone")), words) { PartyFollow.setLevel("", it) }
            val people = info.optJSONObject("people") ?: JSONObject()
            for (name in Activity.party.value?.members.orEmpty().filter { !Activity.isMe(it) }) {
                val current = if (people.has(name)) index(people.optString(name)) + 1 else 0
                ChoiceRow(name, null, current, listOf(tr("Like everyone")) + words) { PartyFollow.setLevel(name, it - 1) }
            }
            Text(tr("Suggestions wait in your queue for you to take or turn down; songs added go straight to its end."), style = Se.Caption)
        }
    }
}
