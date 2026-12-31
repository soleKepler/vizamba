package com.vizamba.app

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

data class OtherDevice(val id: String, val name: String, val computer: Boolean, val playsTitle: String?, val playsArtist: String, val playing: Boolean, val movable: Boolean) {
    val shownName: String get() = name.ifBlank { tr(if (computer) "Computer" else "Phone") }
}

/** The open list of devices; `song` is the one song to play elsewhere (without it the whole queue moves). */
class DeviceSheet(val song: Song?)

object Devices {
    val list = mutableStateOf<List<OtherDevice>>(emptyList())
    /** The service is too old to carry devices. */
    val old = mutableStateOf(false)
    /** The service knows this phone, so its inbox can be asked. */
    val known = mutableStateOf(false)
    val sheet = mutableStateOf<DeviceSheet?>(null)
    /** The list has been answered at least once; and why the last asking failed ("" when it did not). */
    val listed = mutableStateOf(false)
    val error = mutableStateOf("")
    /** The app is on screen (a phone only starts music from the background when it already plays). */
    @Volatile var visible = false
    /** The music was moved to another device: a party's DJ is not followed again until it is played here. */
    @Volatile var handedOver = false
    /** A device that was asked for its music (its id, name, and when): what it sends then plays. */
    private var asked: Triple<String, String, Long>? = null
    /** The service carries devices: until it said so nothing of them is offered. */
    val supported = mutableStateOf(false)
    private var checkedAt = 0L
    /** The notification "tap to play" was pressed: the music that arrived paused starts once the app is on screen. */
    @Volatile var playWhenShown = false
    private const val CHANNEL = "devices"
    private const val NOTE = 7

    fun ready(): Boolean = Activity.connected.value && supported.value

    /** The service or the login changed: what it carries is asked again. */
    fun reset() {
        supported.value = false
        old.value = false
        known.value = false
        listed.value = false
        list.value = emptyList()
        error.value = ""
        asked = null
        checkedAt = 0L
    }

    private fun call(name: String, args: JSONObject): String = Native.activity(name, args.toString())

    /** Tells the service about this phone; false when it could not. */
    fun tell(title: String, artist: String, playing: Boolean, movable: Boolean): Boolean {
        val answer = call("putDevice", JSONObject().put("id", Settings.deviceId.value).put("name", Settings.deviceName.value.trim().take(40)).put("title", title.take(200)).put("artist", artist.take(200)).put("playing", playing).put("movable", movable).put("known", true))
        // The service may have changed under us: what it carries is asked again.
        if (answer.startsWith("ERR:")) { known.value = false; supported.value = false; checkedAt = System.currentTimeMillis(); return false }
        known.value = true
        return true
    }

    private fun check() {
        checkedAt = System.currentTimeMillis()
        val answer = call("devicesSupported", JSONObject())
        if (answer.startsWith("ERR:")) { error.value = tr(answer.removePrefix("ERR:")); return }
        supported.value = answer == "true"
        old.value = answer != "true"
    }

    fun leave() {
        known.value = false
        call("removeDevice", JSONObject().put("id", Settings.deviceId.value))
    }

    fun refresh() {
        val answer = call("devices", JSONObject())
        if (answer.startsWith("ERR:")) { list.value = emptyList(); error.value = tr(answer.removePrefix("ERR:")); listed.value = true; return }
        val array = runCatching { JSONArray(answer) }.getOrNull() ?: return
        error.value = ""
        listed.value = true
        list.value = List(array.length()) { array.getJSONObject(it) }.filter { it.optString("id") != Settings.deviceId.value }.map {
            val now = it.optJSONObject("now")
            OtherDevice(it.optString("id"), it.optString("name"), it.optString("kind") == "computer", now?.optString("title"), now?.optString("artist") ?: "", now?.optBoolean("playing") ?: false, now?.optBoolean("movable", true) ?: false)
        }
    }

    private fun nameOf(id: String) = list.value.firstOrNull { it.id == id }?.shownName ?: tr("Your other device")

    /** Why the queue cannot go to another device, or null when it can. */
    fun whyNot(player: Player?): String? = when {
        player?.currentMediaItem == null -> tr("Nothing is playing here.")
        serverId(player.currentMediaItem?.mediaId) == null -> tr("Music files on this phone cannot move to another device.")
        else -> null
    }

    private class Outgoing(val command: JSONObject, val leftBehind: Int)

    /** What the player's queue (or the one `song`) is, as it goes to another device. Music files on this phone stay. */
    private fun outgoing(player: Player?, song: Song?): Outgoing? {
        fun entry(id: String, title: String, artist: String, album: String, seconds: Int, cover: String?) =
            JSONObject().put("id", id).put("title", title.take(300)).put("artist", artist.take(300)).put("album", album.take(300)).put("duration", seconds).put("cover_art", cover ?: JSONObject.NULL)
        if (song != null) return Outgoing(JSONObject().put("songs", JSONArray().put(entry(song.id, song.title, song.artist, song.album, song.seconds, song.coverArt))).put("index", 0).put("positionMs", 0).put("playing", true), 0)
        val c = player ?: return null
        if (whyNot(c) != null) return null
        val songs = JSONArray()
        var index = 0
        for (i in 0 until c.mediaItemCount) {
            val item = c.getMediaItemAt(i)
            val id = serverId(item.mediaId) ?: continue
            if (i == c.currentMediaItemIndex) index = songs.length()
            val m = item.mediaMetadata
            val cover = m.artworkUri?.toString()?.substringAfter("id=", "")?.substringBefore('&')?.takeIf { it.isNotEmpty() }
            songs.put(entry(id, m.title?.toString() ?: "", m.artist?.toString() ?: "", m.albumTitle?.toString() ?: "", 0, cover))
        }
        val ended = c.playbackState == Player.STATE_ENDED
        // At most 200 songs go (the Rust side picks them around the current one).
        val left = c.mediaItemCount - minOf(songs.length(), 200)
        return Outgoing(JSONObject().put("songs", songs).put("index", index).put("positionMs", if (ended) 0 else c.currentPosition.coerceAtLeast(0)).put("playing", c.playWhenReady && !ended), left)
    }

    /** Moves the queue (or `song`) to the device `to`, then stops here. */
    suspend fun playThere(player: Player?, to: String, song: Song?) {
        val name = nameOf(to)
        val phone = list.value.firstOrNull { it.id == to }?.computer == false
        val out = outgoing(player, song)
        if (out == null) { Say.it(whyNot(player) ?: tr("Nothing is playing here."), NoticeKind.Problem); return }
        val answer = withContext(Dispatchers.IO) { call("sendCommand", out.command.put("to", to).put("from", Settings.deviceId.value).put("kind", "play")) }
        when {
            answer == "true" -> {
                // One song sent with "Play on…" leaves the music here as it is; the whole queue moves.
                if (song == null) { handedOver = true; player?.pause() }
                var words = if (song == null) trf("Sent your music to {0}.", name) else trf("Sent “{0}” to {1}.", song.title, name)
                if (phone) words += " " + tr("If it does not start, open Vizamba there.")
                if (out.leftBehind > 0) words += " " + trf("{0} songs stayed here (music files, or over 200).", out.leftBehind)
                Say.it(words, NoticeKind.Done)
            }
            answer == "false" -> Say.it(trf("{0} is not there any more.", name), NoticeKind.Problem)
            else -> Say.it(trf("Could not reach your other device: {0}", tr(answer.removePrefix("ERR:"))), NoticeKind.Problem)
        }
    }

    /** Asks the device `from` for its music. */
    suspend fun playHere(from: String) {
        val name = nameOf(from)
        // Noted now: the answer may arrive before the word that the question did.
        asked = Triple(from, name, System.currentTimeMillis())
        val answer = withContext(Dispatchers.IO) { call("sendCommand", JSONObject().put("to", from).put("from", Settings.deviceId.value).put("kind", "pull")) }
        when {
            answer == "true" -> if (asked != null) Say.it(trf("Asked {0} for its music.", name))
            answer == "false" -> { asked = null; Say.it(trf("{0} is not there any more.", name), NoticeKind.Problem) }
            else -> { asked = null; Say.it(trf("Could not reach your other device: {0}", tr(answer.removePrefix("ERR:"))), NoticeKind.Problem) }
        }
    }

    private fun checkAsked() {
        val (_, name, at) = asked ?: return
        if (System.currentTimeMillis() - at >= 15_000) { asked = null; Say.it(trf("Nothing came from {0}.", name), NoticeKind.Problem) }
    }

    /** What another device left for this phone. */
    private suspend fun take(context: Context, player: Player, command: JSONObject) {
        val from = command.optString("from")
        if (command.optString("kind") == "pull") {
            withContext(Dispatchers.IO) { refresh() }
            if (whyNot(player) == null) playThere(player, from, null)
            return
        }
        val array = command.optJSONArray("songs") ?: return
        val index = command.optInt("index")
        val songs = withContext(Dispatchers.IO) {
            refresh()
            List(array.length()) { array.getJSONObject(it) }.map { s ->
                val id = s.optString("id")
                Library.song(id) ?: run {
                    // Not in this phone's copy of the library yet: the server is asked what it is, so it can be fetched.
                    Native.query("learnSong", id, 0, 0)
                    Song(id, s.optString("title"), s.optString("artist"), s.optString("album"), null, s.optString("cover_art").takeIf { it.isNotEmpty() && it != "null" }, s.optInt("duration"))
                }
            }
        }
        if (songs.isEmpty()) return
        // What was asked for with "Play here" plays, even when it was paused there.
        val wanted = command.optBoolean("playing") || asked?.first == from
        asked = null
        handedOver = false
        val play = wanted && (visible || player.isPlaying)
        // What was here can come back.
        val before = Before(List(player.mediaItemCount) { player.getMediaItemAt(it) }, player.currentMediaItemIndex, player.currentPosition.coerceAtLeast(0), player.isPlaying, player.shuffleModeEnabled)
        // A queue that arrives paused is paused first, so it makes no sound; one that plays starts once it is in (starting
        // first would sound a queue that had ended here). It keeps the order it was sent in.
        if (!play) player.playWhenReady = false
        player.shuffleModeEnabled = false
        player.setMediaItems(songs.map(::mediaItemOf), index.coerceIn(0, songs.size - 1), command.optLong("position_ms").coerceAtLeast(0))
        player.prepare()
        if (play) player.playWhenReady = true
        val name = nameOf(from)
        val words = trf("{0} sent its music here.", name)
        // A phone does not start music from the background: it asks to be tapped.
        if (wanted && !play) tapToPlay(context, name)
        Say.it(words, NoticeKind.Done, if (before.items.isEmpty()) null else tr("Undo") to { restore(player, before) })
    }

    private class Before(val items: List<MediaItem>, val index: Int, val position: Long, val playing: Boolean, val shuffled: Boolean)

    private fun restore(player: Player, before: Before) {
        playWhenShown = false
        if (!before.playing) player.playWhenReady = false
        player.shuffleModeEnabled = false
        player.setMediaItems(before.items, before.index.coerceIn(0, before.items.size - 1), before.position)
        player.prepare()
        player.shuffleModeEnabled = before.shuffled
        if (before.playing) player.playWhenReady = true
    }

    private fun tapToPlay(context: Context, name: String) {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        manager.createNotificationChannel(NotificationChannel(CHANNEL, tr("Your devices"), NotificationManager.IMPORTANCE_HIGH))
        val open = Intent(context, MainActivity::class.java).putExtra("playSent", true).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        val tap = PendingIntent.getActivity(context, NOTE, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val note = android.app.Notification.Builder(context, CHANNEL).setSmallIcon(R.drawable.ic_notification).setContentTitle(trf("{0} sent its music here.", name)).setContentText(tr("Tap to play it.")).setContentIntent(tap).setAutoCancel(true).setTimeoutAfter(10 * 60_000).build()
        // (Without the permission to notify, the music still waits in the app.)
        runCatching { manager.notify(NOTE, note) }
    }

    /**
     * Runs as long as the playback service does (also when the app's screen is gone and music plays): tells the service about
     * this phone and keeps one request waiting for what another device leaves. Call on the main thread's dispatcher.
     */
    fun run(context: Context, player: Player, scope: CoroutineScope) {
        scope.launch {
            var told = ""
            var at = 0L
            var askedList = 0L
            while (true) {
                if (!Activity.connected.value) {
                    if (supported.value || old.value) reset()
                    at = 0L
                } else if (!supported.value) {
                    // A service without devices is only asked again now and then (it may have been updated).
                    if (System.currentTimeMillis() - checkedAt >= if (old.value) 300_000 else 15_000) withContext(Dispatchers.IO) { check() }
                } else if (!Settings.showDevices.value) {
                    if (known.value) withContext(Dispatchers.IO) { leave() }
                    at = 0L
                } else {
                    val item = player.currentMediaItem
                    val (title, artist) = toldElsewhere(item?.mediaId, item?.mediaMetadata?.title?.toString() ?: "", item?.mediaMetadata?.artist?.toString() ?: "")
                    val playing = player.isPlaying
                    val movable = serverId(item?.mediaId) != null
                    val now = System.currentTimeMillis()
                    val what = "$title\n$artist\n$playing\n${Settings.deviceName.value}"
                    // Told every 15 s, and at once when something changed or the service has to hear of this phone again.
                    if (now - at >= 15_000 || ((what != told || !known.value) && now - at >= 1_000)) {
                        at = now
                        if (withContext(Dispatchers.IO) { tell(title, artist, playing, movable) }) told = what
                    }
                }
                if (ready() && sheet.value != null && System.currentTimeMillis() - askedList >= 3_000) { askedList = System.currentTimeMillis(); withContext(Dispatchers.IO) { refresh() } }
                if (playWhenShown && visible) { playWhenShown = false; player.playWhenReady = true }
                // Whatever started the music, there is nothing left to tap for.
                if (player.playWhenReady) context.getSystemService(NotificationManager::class.java)?.cancel(NOTE)
                checkAsked()
                delay(1_000)
            }
        }
        scope.launch {
            var failures = 0
            while (true) {
                if (!ready() || !Settings.showDevices.value || !known.value) { delay(1_000); continue }
                val answer = withContext(Dispatchers.IO) { Native.activity("inbox", JSONObject().put("id", Settings.deviceId.value).put("wait", 25).toString()) }
                if (answer.startsWith("ERR:")) {
                    // The service may have restarted and forgotten this phone, and a sync ends the request that waits (its
                    // session is replaced): the phone is told again before the next wait. Only a second failure in a row waits long.
                    delay(if (++failures == 1) 1_000 else 10_000)
                    known.value = false
                } else {
                    failures = 0
                    val command = runCatching { JSONObject(answer) }.getOrNull() ?: continue
                    if (Settings.showDevices.value) take(context, player, command)
                }
            }
        }
    }
}

/** Notes whether the app is on screen (the devices themselves run with the playback service, [Devices.run]). */
@Composable
fun DeviceSync() {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, _ -> Devices.visible = lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED) }
        lifecycle.addObserver(observer)
        Devices.visible = lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)
        onDispose { lifecycle.removeObserver(observer); Devices.visible = false }
    }
}

@Composable
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
fun DevicesSheet(controller: MediaController?, sheet: DeviceSheet, scope: CoroutineScope) {
    val close = { Devices.sheet.value = null }
    LaunchedEffect(Unit) { withContext(Dispatchers.IO) { Devices.refresh() } }
    androidx.compose.material3.ModalBottomSheet(onDismissRequest = close, containerColor = Se.Overlay, shape = sheetShape(), dragHandle = null) {
        SheetBars()
        Column(Modifier.fillMaxWidth().background(Se.Overlay).edge(Se.Strong, top = true).heightIn(max = Se.Size.SheetMax).verticalScroll(rememberScrollState()).padding(vertical = Se.xs)) {
            Column(Modifier.padding(horizontal = Se.m, vertical = Se.xs)) {
                Text(sheet.song?.let { trf("Play “{0}” on", it.title) } ?: tr("Play on another device"), style = Se.Body.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Bold), maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            Spacer(Modifier.fillMaxWidth().height(Se.Size.Hairline).background(Se.Line))
            val devices = Devices.list.value
            val note = when {
                Devices.error.value.isNotEmpty() -> Devices.error.value
                !Devices.listed.value && devices.isEmpty() -> tr("Looking for your devices…")
                devices.isEmpty() -> tr("No other device is here. Open Vizamba on your computer, signed in as you.")
                else -> null
            }
            // Why nothing can go over, said once above the list.
            val why = if (sheet.song == null) Devices.whyNot(controller) else null
            Column(Modifier.padding(horizontal = Se.m, vertical = Se.xs), verticalArrangement = Arrangement.spacedBy(Se.xs)) {
                if (note != null) Text(note, style = Se.Caption.copy(color = Se.Secondary))
                else {
                    if (why != null) Text(why, style = Se.Caption.copy(color = Se.Secondary))
                    // Each device is one group: its name and its buttons stand closer than two devices do.
                    Column(verticalArrangement = Arrangement.spacedBy(Se.m)) {
                        for (d in devices) Column(verticalArrangement = Arrangement.spacedBy(Se.xs)) {
                            Row(Modifier.fillMaxWidth().heightIn(min = Se.Target), verticalAlignment = Alignment.CenterVertically) {
                                Icon(if (d.computer) Ph.LAPTOP else Ph.DEVICE_MOBILE, size = Se.Size.ButtonIcon)
                                Spacer(Modifier.width(Se.s))
                                Column(Modifier.weight(1f)) {
                                    Text(d.shownName, style = Se.Body, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    val now = when {
                                        d.playsTitle == null -> tr("Nothing playing")
                                        d.playing -> listOf(d.playsTitle, d.playsArtist).filter { it.isNotEmpty() }.joinToString(" — ")
                                        else -> trf("Paused: {0}", d.playsTitle)
                                    }
                                    Text(now, style = Se.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                }
                            }
                            // The buttons start in the name's column, past the icon and its gap.
                            androidx.compose.foundation.layout.FlowRow(Modifier.padding(start = Se.Size.ButtonIcon + Se.s), horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalArrangement = Arrangement.spacedBy(Se.xs)) {
                                WordsButton(tr("Play there"), enabled = why == null) { close(); scope.launch { Devices.playThere(controller, d.id, sheet.song) } }
                                // (A hidden phone can send, but nothing can be sent back to it.)
                                if (sheet.song == null && Settings.showDevices.value && d.playsTitle != null && d.movable) WordsButton(tr("Play here")) { close(); scope.launch { Devices.playHere(d.id) } }
                            }
                        }
                    }
                }
            }
        }
    }
}
