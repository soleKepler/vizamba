package com.vizamba.app

import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.SimpleBasePlayer.PositionSupplier
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import com.google.common.util.concurrent.SettableFuture

val TRANSPORT_COMMANDS = intArrayOf(
    Player.COMMAND_PLAY_PAUSE,
    Player.COMMAND_PREPARE,
    Player.COMMAND_STOP,
    Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
    Player.COMMAND_SEEK_TO_NEXT,
    Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
    Player.COMMAND_SEEK_TO_PREVIOUS,
    Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
    Player.COMMAND_SEEK_TO_MEDIA_ITEM,
    Player.COMMAND_SET_REPEAT_MODE,
    Player.COMMAND_SET_SHUFFLE_MODE,
    Player.COMMAND_GET_CURRENT_MEDIA_ITEM,
    Player.COMMAND_GET_TIMELINE,
    Player.COMMAND_GET_METADATA,
    Player.COMMAND_SET_MEDIA_ITEM,
    Player.COMMAND_CHANGE_MEDIA_ITEMS,
)


/**
 * Android's view of the Rust engine: a media3 [Player] whose playback is done by `vizamba-android`. Being a media3 player
 * gives the media notification, the lock screen and the headset buttons without more code.
 *
 * The queue is `items` in the order it plays (shuffling puts it in a new order and keeps the old to give back). The engine is
 * always given the current song and, ahead of time, the one after it, so the join between songs is gapless; when the engine
 * says the next one became audible, this moves on and gives it the one after that.
 */
@UnstableApi
class RustPlayer(looper: Looper) : SimpleBasePlayer(looper) {
    private val handler = Handler(looper)

    private companion object {
        const val OUTPUT_RETRY_MS = 2_000L
        /** A second reopen this soon after one carries on from where the first left the song. */
        const val REOPEN_SETTLE_MS = 3_000L
        const val KEEP_EVERY_MS = 5_000L
        const val JOIN_EVERY = 6
        const val FAILURES_MOST = 3
        const val HANDED_MOST = 8
    }

    private class Entry(var item: MediaItem, val id: Long)

    private var entries = listOf<Entry>()
    private var original = listOf<Entry>()
    private var index = 0
    private var shuffled = false
    private var repeat = PlaybackPrefs.repeat
    private var playWhenReady = false
    private var ended = false
    /** The current song could not be opened: the engine holds nothing of it, and a Play press tries again. */
    private var unopened = false
    /** The queue came back from the last run and the engine holds nothing yet: where its song is to start (-1: no). */
    private var held = -1L
    private var heldDuration = 0L
    private var counter = 0L
    /** What of the queue and its place has been written down. */
    private var keptEntries: List<Entry>? = null
    private var keptState = ""
    private var keptPosition = 0L

    /** What the engine plays now and what it was given to play after it (its track ids). */
    private var currentTrack = 0L
    private var nextTrack = 0L
    private var nextIndex = -1
    /** Every song handed to the engine to follow, by the id it was given: a queue change may come after the engine has taken one. */
    private val handed = mutableMapOf<Long, Entry>()
    /** Songs in a row that could not be opened; after [FAILURES_MOST] no more are tried. */
    private var failures = 0

    private var sleepVersion = -1L
    /** The play that goes on, for its count: a new one with every start of a song, the same one on a new output. */
    private var play = 0L
    // What the widgets were last told (a first value that is never equal, so the first tick draws them).
    private var widgetShown: Widgets.Now? = Widgets.Now("\u0000", "", false, null)

    private val ticker = object : Runnable {
        override fun run() {
            // The sleep timer: fades the volume in the last seconds and pauses when the time is up; "after this song" stops the queue.
            if (sleepVersion != SleepTimer.version.longValue) {
                sleepVersion = SleepTimer.version.longValue
                if (entries.isNotEmpty() && !ended) arm()
            }
            val (volume, up) = SleepTimer.step()
            if (wantsSound) interruptions.keep()
            Native.setVolume(volume * interruptions.level)
            if (up) {
                SleepTimer.off()
                // Or a party's DJ would start the music again.
                PartyFollow.heldByPhone(true)
                playWhenReady = false
                interruptions.userPaused()
                Native.setPaused(true)
                Native.setVolume(1f)
            }
            for (event in Native.poll().lineSequence().filter { it.isNotEmpty() }) handle(event)
            if (Native.outputLost()) outputWasLost()
            // Nothing to hear: the engine stops the sound after a moment. A silent stream left running makes Android end the app
            // in the background (the notification's buttons then go dead).
            if (!playWhenReady || ended) Native.rest()
            keep()
            // Measuring takes a while: the join and the loudness are looked at again now and then.
            if (++ticks % JOIN_EVERY == 0 && wantsSound) join()
            showRadioTitle()
            invalidateState()
            val playingEntry = entries.getOrNull(index)
            val playingId = libraryId(playingEntry?.item?.mediaId)
            // Others hear of a server's song only: a file of this phone is nobody's business.
            Activity.sendPresence(serverId(playingEntry?.item?.mediaId).takeIf { playWhenReady || !ended && entries.isNotEmpty() }, playingEntry?.item?.mediaMetadata?.title?.toString() ?: "", playingEntry?.item?.mediaMetadata?.artist?.toString() ?: "", playingEntry?.item?.mediaMetadata?.albumTitle?.toString() ?: "", playWhenReady && !ended, enginePosition(), engineDuration())
            // A play counts by the computer's rules (half of the song or four minutes really listened to): for Home's most
            // played songs, and the server is told of its own. Looked at while paused too, so a jump made then is not heard.
            if (playingId != null) {
                val began = Native.listen(playingId, play, currentTrack, playWhenReady && !ended)
                if (began >= 0) {
                    PlayStats.add(VizambaApp.app, playingId)
                    // It writes to the disk, so not on this thread.
                    serverId(playingEntry?.item?.mediaId)?.let { song -> kotlin.concurrent.thread { Native.countPlay(song, began) } }
                }
            }
            val now = entries.getOrNull(index)?.item?.mediaMetadata
            val shown = now?.let { Widgets.Now(it.title?.toString() ?: "", it.artist?.toString() ?: "", playWhenReady && !ended, coverIdIn(it.artworkUri?.toString())) }
            if (shown != widgetShown) {
                widgetShown = shown
                Widgets.setNow(VizambaApp.app, shown)
            }
            Widgets.tick(VizambaApp.app, playWhenReady && !ended)
            onTick?.invoke()
            handler.postDelayed(this, 500)
        }
    }

    /** The title line of the station on air that is shown now. */
    private var radioShown = ""

    /** The station on air tells what plays on it now: the title and artist follow it; else the station's name stands. */
    private fun showRadioTitle() {
        val entry = entries.getOrNull(index)?.takeIf { isRadio(it.item.mediaId) } ?: return
        val raw = Native.radioTitle()
        if (raw == radioShown) return
        radioShown = raw
        val station = entry.item.mediaMetadata.extras?.getString("station") ?: entry.item.mediaMetadata.title?.toString() ?: ""
        val now = radioNow(raw)
        val metadata = entry.item.mediaMetadata.buildUpon()
            .setTitle(now?.second ?: station)
            .setArtist(if (now == null) tr("Internet radio") else now.first ?: station)
            .setAlbumTitle(if (now == null) null else station)
            .build()
        entry.item = entry.item.buildUpon().setMediaMetadata(metadata).build()
    }

    init {
        handler.post(ticker)
    }

    /**
     * The queue of the last run, paused where it was. The engine is given nothing until Play or a seek, so a start
     * downloads and measures nothing.
     */
    fun restore(kept: Resume.Queue) {
        if (entries.isNotEmpty()) return
        val all = kept.items.map { Entry(it, ++counter) }
        original = all
        entries = kept.order.map { all[it] }
        shuffled = kept.shuffled
        index = kept.index
        held = kept.positionMs
        heldDuration = kept.durationMs
        if (playWhenReady) startCurrent(held)
        invalidateState()
    }

    /** Writes the queue and the place in it when they changed (`now`: whether or not). */
    fun keep(now: Boolean = false) {
        // Neither the DJ's songs nor the place in them are written over the listener's own queue.
        if (PartyFollow.ownStands()) return
        if (entries !== keptEntries) {
            if (entries.isEmpty()) {
                // Nothing yet at the start is not an emptied queue.
                if (keptEntries != null) Resume.forgetQueue(VizambaApp.app)
            } else {
                val at = java.util.IdentityHashMap<Entry, Int>()
                original.forEachIndexed { i, e -> at[e] = i }
                Resume.keepQueue(VizambaApp.app, original.map { it.item }, entries.mapNotNull { at[it] }, shuffled)
            }
            keptEntries = entries
            keptState = ""
        }
        if (entries.isEmpty()) return
        val position = if (ended) 0 else enginePosition()
        val state = "$index $playWhenReady"
        if (now || state != keptState || kotlin.math.abs(position - keptPosition) >= KEEP_EVERY_MS) {
            Resume.keepPlace(VizambaApp.app, index, position, engineDuration())
            keptState = state
            keptPosition = position
        }
    }

    private fun handle(event: String) {
        when {
            event == "finished" -> {
                if (SleepTimer.afterSong.value) SleepTimer.off()
                ended = true
                playWhenReady = false
            }
            event.startsWith("changed:") -> {
                val id = event.removePrefix("changed:").toLongOrNull() ?: return
                if (id == currentTrack) {
                    failures = 0
                    return
                }
                val taken = handed[id]
                val at = if (id == nextTrack && nextIndex >= 0) nextIndex else taken?.let { entries.indexOf(it) } ?: -1
                when {
                    at >= 0 -> {
                        failures = 0
                        index = at
                        currentTrack = id
                        play = id
                        handed.keys.removeAll { it <= id }
                        arm()
                    }
                    // The engine had already taken a song that has since left the queue: on to the one that should follow.
                    taken != null && nextIndex >= 0 -> {
                        index = nextIndex
                        startCurrent()
                    }
                    taken != null -> {
                        ended = true
                        playWhenReady = false
                        Native.setPaused(true)
                    }
                }
            }
            event.startsWith("cut:") -> {
                Log.w("Vizamba", event)
                val parts = event.split(':')
                val id = parts.getOrNull(1)?.toLongOrNull() ?: return
                val entry = if (id == currentTrack) entries.getOrNull(index) else handed[id]
                val title = entry?.item?.mediaMetadata?.title ?: tr("this song")
                Say.it(
                    if (parts.getOrNull(2) == "1") trf("“{0}” stopped early. Its copy was incomplete and will be downloaded again.", title)
                    else trf("“{0}” stopped early: its file is damaged or incomplete.", title),
                    NoticeKind.Problem,
                )
            }
            event.startsWith("failed:") -> {
                Log.w("Vizamba", event)
                val id = event.split(':').getOrNull(1)?.toLongOrNull() ?: return
                val failed = if (id == currentTrack) entries.getOrNull(index) else handed[id]
                Say.it(trf("Could not play “{0}”. Is it kept offline, and is the server reachable?", failed?.item?.mediaMetadata?.title ?: tr("this song")), NoticeKind.Problem)
                failures++
                if (id == nextTrack && nextIndex >= 0 && id != currentTrack) {
                    // The song to follow cannot be opened: the one after it takes its place.
                    if (failures < FAILURES_MOST) {
                        arm(nextIndex)
                    } else {
                        nextIndex = -1
                        nextTrack = 0
                        Native.queueNext("", 0)
                    }
                } else if (id == currentTrack && nextIndex < 0 && !ended) {
                    // A song that cannot be opened is skipped: the engine has already moved on to the one after it, if there was one.
                    ended = true
                    playWhenReady = false
                }
            }
        }
    }

    private val interruptions = Interruptions(VizambaApp.app, this)

    /** Music is wanted now (playing, or about to). */
    val wantsSound: Boolean get() = playWhenReady && !ended && entries.isNotEmpty()

    /** Paused for another sound or a call (not by the user). True: there was music to pause. */
    fun pauseForSound(): Boolean {
        if (!wantsSound) return false
        PartyFollow.heldByPhone(true)
        playWhenReady = false
        Native.setPaused(true)
        invalidateState()
        return true
    }

    fun resumeAfterSound() {
        if (playWhenReady || entries.isEmpty() || ended || unopened || held >= 0) return
        PartyFollow.heldByPhone(false)
        playWhenReady = true
        Native.setPaused(false)
        invalidateState()
    }

    /** Told after every tick: the notification's buttons follow what they show. */
    var onTick: (() -> Unit)? = null

    private var reopenAt = 0L
    private var reopenedAt = -REOPEN_SETTLE_MS
    private var reopenedPosition = 0L
    private var ticks = 0

    private fun librarySong(entry: Entry?) = libraryId(entry?.item?.mediaId) ?: ""

    /** The files of the phone that were handed over to be measured since the player was made. */
    private val handedOver = mutableSetOf<String>()

    /** A file of the phone is measured from a descriptor of its own, once; then the join is looked at again. */
    private fun measureFile(songId: String) {
        if (!isLocal(songId) || !handedOver.add(songId)) return
        kotlin.concurrent.thread {
            val uri = Library.localKey(songId) ?: return@thread
            runCatching {
                VizambaApp.app.contentResolver.openFileDescriptor(Uri.parse(uri), "r")?.use { Native.measureLocal(songId, "/proc/self/fd/${it.fd}") }
            }.onFailure { Log.w("Vizamba", "a file could not be opened to be measured: $it") }
            handler.post { join() }
        }
    }

    /** Hand the engine the loudness of the playing and the next song, and smart fade's join of the two. */
    private fun join() {
        if (currentTrack == 0L) return
        measureFile(librarySong(entries.getOrNull(index)))
        measureFile(librarySong(entries.getOrNull(nextIndex)))
        Native.join(currentTrack, librarySong(entries.getOrNull(index)), nextTrack, librarySong(entries.getOrNull(nextIndex)), PlaybackPrefs.smartMostMs(repeat == Player.REPEAT_MODE_ONE))
    }

    /**
     * Android closes the output when the sound moves (a call takes it to the earpiece, headphones go in or out), and the engine
     * gets a new one: the song goes on where it was, paused if it was paused or a call is on (headphones pulled out have
     * already paused it, see [PlaybackService]). Tried again until there is an output.
     */
    fun reopenNow() {
        reopenAt = 0
        losses.reset()
        reopenOutput()
    }

    private val losses = LossGuard()

    private fun outputWasLost() {
        val now = android.os.SystemClock.elapsedRealtime()
        // A chosen output that Android closes each time it is opened is given up.
        if (now >= reopenAt && Outputs.pick.value != null && losses.lost(now)) Outputs.dropPick()
        reopenOutput()
    }

    private fun reopenOutput() {
        val now = android.os.SystemClock.elapsedRealtime()
        if (now < reopenAt) return
        // Moving the sound to another output can close the new stream once more as Android settles the route: the song is then
        // still where the first move left it, not at the start of an engine that has not played yet.
        val position = if (now - reopenedAt < REOPEN_SETTLE_MS) reopenedPosition.coerceAtLeast(Native.position()) else Native.position()
        reopenedAt = now
        reopenedPosition = position
        var problem = Native.reopenOutput(Outputs.engineOutput())
        if (problem.isNotEmpty() && Outputs.pick.value != null) {
            // The output the user chose cannot be opened (it is as good as gone): the system's choice takes over.
            Log.w("Vizamba", "the chosen output could not be opened: $problem")
            Outputs.dropPick()
            problem = Native.reopenOutput("")
        }
        if (problem.isNotEmpty()) {
            Log.w("Vizamba", "the sound output could not be opened again: $problem")
            reopenAt = now + OUTPUT_RETRY_MS
            return
        }
        reopenAt = 0
        Log.i("Vizamba", "the sound output was opened again at $position ms")
        if (interruptions.inCall()) interruptions.call()
        PlaybackPrefs.applyEngine()
        // The new engine has no song. A finished queue stays finished (and a seek in it loads the song again).
        if (ended || unopened || held >= 0) currentTrack = 0 else {
            val goingOn = play
            startCurrent(position)
            play = goingOn
            // startCurrent forgets the last reopen (a new song is not about it); this one is not a new song, so it is remembered again.
            reopenedAt = now
        }
    }

    private fun songId(entry: Entry) = entry.item.mediaId.removePrefix("srv:")

    /** The files of songs on the phone are opened here and handed to the engine as `/proc/self/fd/<n>`; they are closed once the engine has moved on. */
    private val files = mutableMapOf<Long, android.os.ParcelFileDescriptor>()

    private fun localPath(songId: String, track: Long): String? {
        // The library knows which file the song is; none when it is gone from the folder.
        val uri = Library.localKey(songId) ?: return null
        val fd = runCatching { VizambaApp.app.contentResolver.openFileDescriptor(Uri.parse(uri), "r") }.getOrNull() ?: return null
        files.remove(track)?.close()
        files[track] = fd
        return "/proc/self/fd/${fd.fd}"
    }

    private fun closeOldFiles() {
        for (track in files.keys.filter { it != currentTrack && it != nextTrack }) files.remove(track)?.close()
    }

    /** Starts the song at `index` in the engine, from `positionMs`, and gives it the one after it. */
    private fun startCurrent(positionMs: Long = 0) {
        // A new song or a jump: a reopen that follows is not about the position the last one kept.
        reopenedAt = -REOPEN_SETTLE_MS
        val entry = entries.getOrNull(index) ?: return
        // Leaving a station lets its stream go.
        if (!isRadio(entry.item.mediaId)) Native.radioStop()
        ended = false
        unopened = false
        held = -1
        handed.clear()
        currentTrack = ++counter
        play = currentTrack
        if (entry.item.mediaId.startsWith("srv:")) {
            val problem = Native.playSong(songId(entry), currentTrack, positionMs, !playWhenReady)
            if (problem.isNotEmpty()) {
                Log.w("Vizamba", problem)
                couldNotOpen(entry, problem)
                return
            }
        } else if (isRadio(entry.item.mediaId)) {
            // A station: its stream is fetched into a live feed the engine plays like a file (nothing is cached, counted or sent anywhere).
            val url = entry.item.mediaMetadata.extras?.getString("streamUrl") ?: entry.item.localConfiguration?.uri?.toString().orEmpty()
            val path = Native.radioOpen(url)
            if (path.isEmpty()) {
                couldNotOpen(entry, tr("This station has no stream address."))
                return
            }
            radioShown = ""
            Native.play(path, currentTrack, 0, !playWhenReady)
        } else if (isLocal(entry.item.mediaId)) {
            val path = localPath(entry.item.mediaId, currentTrack)
            if (path == null) {
                couldNotOpen(entry, tr("Its files are no longer in your music folder."))
                return
            }
            Native.play(path, currentTrack, positionMs, !playWhenReady)
        } else {
            entry.item.localConfiguration?.uri?.path?.let { Native.play(it, currentTrack, positionMs, !playWhenReady) }
        }
        arm()
    }

    /** The engine still holds the song before: it is silenced and given nothing to follow, so none of it sounds or counts as this one. */
    private fun couldNotOpen(entry: Entry, problem: String) {
        Say.it(trf("Could not play “{0}”: {1}", entry.item.mediaMetadata.title ?: tr("this song"), problem), NoticeKind.Problem)
        unopened = true
        playWhenReady = false
        Native.setPaused(true)
        Native.queueNext("", 0)
        currentTrack = 0
        nextTrack = 0
        nextIndex = -1
        closeOldFiles()
    }

    /** Where the current song is and how long it is, in milliseconds: nothing of one that could not be opened. */
    private fun enginePosition(): Long = if (held >= 0) held else if (unopened) 0 else Native.position()
    private fun engineDuration(): Long = if (held >= 0) heldDuration else if (unopened) 0 else Native.duration()

    /** Tells the engine which song comes after `from` (per the repeat mode), so the join is gapless. */
    private fun arm(from: Int = index) {
        // A finished queue stays finished: a new song handed to the engine would start it again (Repeat, Shuffle).
        if (ended || unopened || held >= 0 || currentTrack == 0L) return
        val next = when {
            entries.isEmpty() || SleepTimer.afterSong.value -> -1
            repeat == Player.REPEAT_MODE_ONE -> from
            from + 1 < entries.size -> from + 1
            repeat == Player.REPEAT_MODE_ALL -> 0
            else -> -1
        }
        nextIndex = next
        if (next < 0) {
            nextTrack = 0
            Native.queueNext("", 0)
            return
        }
        val entry = entries[next]
        val id = entry.item.mediaId
        nextTrack = ++counter
        handed[nextTrack] = entry
        while (handed.size > HANDED_MOST) handed.remove(handed.keys.min())
        when {
            id.startsWith("srv:") -> Native.queueNext(songId(entry), nextTrack)
            isLocal(id) -> {
                val path = localPath(id, nextTrack)
                if (path != null) {
                    Native.queueNextPath(path, nextTrack)
                } else {
                    nextIndex = -1
                    nextTrack = 0
                    Native.queueNext("", 0)
                }
            }
            else -> {
                nextIndex = -1
                nextTrack = 0
                Native.queueNext("", 0)
            }
        }
        closeOldFiles()
        join()
        loadAhead()
    }

    /** The songs after the next one, as many as chosen for the connection in use. */
    private fun loadAhead() {
        val c = OfflinePrefs.now.value
        val many = if (Net.metered) c.nextMobile else c.nextWifi
        if (many < 2 || nextIndex < 0) return
        val ids = entries.drop(nextIndex + 1).take(many - 1).mapNotNull { serverId(it.item.mediaId) }
        if (ids.isNotEmpty()) kotlin.concurrent.thread { Native.loadAhead(ids.joinToString("\n"), c.playbackMb.toLong()) }
    }

    override fun getState(): State {
        val commands = Player.Commands.Builder().addAll(*TRANSPORT_COMMANDS).build()
        val builder = State.Builder().setAvailableCommands(commands).setRepeatMode(repeat).setShuffleModeEnabled(shuffled)
        if (entries.isEmpty()) return builder.setPlaybackState(Player.STATE_IDLE).build()
        val durationMs = engineDuration()
        val playlist = entries.mapIndexed { i, entry ->
            MediaItemData.Builder(entry.id)
                .setMediaItem(entry.item)
                .setIsSeekable(!isRadio(entry.item.mediaId))
                .setDurationUs(if (i == index && durationMs > 0) durationMs * 1000 else C.TIME_UNSET)
                .build()
        }
        return builder
            .setPlaylist(playlist)
            .setCurrentMediaItemIndex(index.coerceIn(0, entries.size - 1))
            .setPlayWhenReady(playWhenReady, Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
            .setPlaybackState(if (ended) Player.STATE_ENDED else Player.STATE_READY)
            .setContentPositionMs(if (ended || !playWhenReady) PositionSupplier.getConstant(if (ended) durationMs else enginePosition()) else PositionSupplier.getExtrapolating(enginePosition(), 1f))
            .build()
    }

    override fun handleSetMediaItems(mediaItems: MutableList<MediaItem>, startIndex: Int, startPositionMs: Long): ListenableFuture<*> {
        if (mediaItems.isEmpty()) return Futures.immediateVoidFuture()
        original = mediaItems.map { Entry(it, ++counter) }
        val start = startIndex.coerceIn(0, original.size - 1)
        index = start
        entries = original
        if (shuffled) shuffleKeeping(original[start])
        startCurrent(if (startPositionMs > 0) startPositionMs else 0)
        return Futures.immediateVoidFuture()
    }

    /** Puts the queue in a new random order with `keep` first (it is playing). */
    private fun shuffleKeeping(keep: Entry) {
        entries = listOf(keep) + original.filter { it !== keep }.shuffled()
        index = 0
    }

    override fun handleAddMediaItems(index: Int, mediaItems: MutableList<MediaItem>): ListenableFuture<*> {
        val added = mediaItems.map { Entry(it, ++counter) }
        val currentEntry = entries.getOrNull(this.index)
        val at = index.coerceIn(0, entries.size)
        val behind = if (at > 0) entries[at - 1] else null
        entries = entries.toMutableList().apply { addAll(at, added) }
        // The unshuffled order gets them behind the same song.
        val inOriginal = behind?.let { original.indexOf(it) + 1 } ?: 0
        original = original.toMutableList().apply { addAll(inOriginal.coerceIn(0, size), added) }
        this.index = entries.indexOf(currentEntry).coerceAtLeast(0)
        if (!ended) arm()
        return Futures.immediateVoidFuture()
    }

    override fun handleRemoveMediaItems(fromIndex: Int, toIndex: Int): ListenableFuture<*> {
        val removed = entries.subList(fromIndex.coerceIn(0, entries.size), toIndex.coerceIn(0, entries.size)).toSet()
        val playingRemoved = entries.getOrNull(index) in removed
        val after = entries.drop(index + 1).firstOrNull { it !in removed }
        val current = entries.getOrNull(index)
        entries = entries.filter { it !in removed }
        original = original.filter { it !in removed }
        when {
            entries.isEmpty() -> {
                index = 0
                held = -1
                playWhenReady = false
                Native.setPaused(true)
                Native.queueNext("", 0)
                // The engine still holds the removed song: it must not sound under whatever is added next.
                currentTrack = 0
                nextTrack = 0
                nextIndex = -1
                unopened = false
                ended = false
                closeOldFiles()
            }
            playingRemoved -> {
                index = after?.let { entries.indexOf(it) } ?: 0
                startCurrent()
            }
            else -> {
                index = entries.indexOf(current).coerceAtLeast(0)
                if (!ended) arm()
            }
        }
        return Futures.immediateVoidFuture()
    }

    override fun handleMoveMediaItems(fromIndex: Int, toIndex: Int, newIndex: Int): ListenableFuture<*> {
        val currentEntry = entries.getOrNull(index)
        val moved = entries.subList(fromIndex, toIndex).toList()
        val rest = entries.filterIndexed { i, _ -> i < fromIndex || i >= toIndex }
        entries = rest.toMutableList().apply { addAll(newIndex.coerceIn(0, rest.size), moved) }
        if (!shuffled) original = entries
        index = entries.indexOf(currentEntry).coerceAtLeast(0)
        if (!ended) arm()
        return Futures.immediateVoidFuture()
    }

    override fun handleSetShuffleModeEnabled(shuffleModeEnabled: Boolean): ListenableFuture<*> {
        if (shuffleModeEnabled == shuffled) return Futures.immediateVoidFuture()
        shuffled = shuffleModeEnabled
        val current = entries.getOrNull(index)
        if (current != null) {
            if (shuffled) {
                shuffleKeeping(current)
            } else {
                entries = original
                index = original.indexOf(current).coerceAtLeast(0)
            }
            arm()
        }
        return Futures.immediateVoidFuture()
    }

    override fun handleSetRepeatMode(repeatMode: Int): ListenableFuture<*> {
        repeat = repeatMode
        PlaybackPrefs.keepRepeat(VizambaApp.app, repeatMode)
        if (entries.isNotEmpty() && !ended) arm()
        return Futures.immediateVoidFuture()
    }

    override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> {
        if (!playWhenReady) interruptions.userPaused() else if (!interruptions.wanted()) {
            Say.it(tr("Vizamba can play once the call has ended."), NoticeKind.Info)
            return Futures.immediateVoidFuture()
        }
        if (playWhenReady && (ended || unopened) && entries.isNotEmpty()) {
            // A finished queue starts again; a song that could not be opened is tried again.
            if (ended) index = if (index + 1 < entries.size) index + 1 else 0
            this.playWhenReady = true
            startCurrent()
            return answered()
        }
        if (playWhenReady && held >= 0 && entries.isNotEmpty()) {
            this.playWhenReady = true
            startCurrent(held)
            return answered()
        }
        this.playWhenReady = playWhenReady
        if (playWhenReady && currentTrack == 0L && entries.isNotEmpty()) {
            startCurrent()
            return answered()
        }
        Native.setPaused(!playWhenReady)
        return Futures.immediateVoidFuture()
    }

    override fun handlePrepare(): ListenableFuture<*> = Futures.immediateVoidFuture()

    override fun handleSeek(mediaItemIndex: Int, positionMs: Long, seekCommand: Int): ListenableFuture<*> {
        // A station on the air cannot be sought.
        if (mediaItemIndex == index && isRadio(entries.getOrNull(index)?.item?.mediaId)) return answered()
        reopenedAt = -REOPEN_SETTLE_MS
        val position = if (positionMs == C.TIME_UNSET) 0 else positionMs
        if (mediaItemIndex != index && mediaItemIndex in entries.indices) {
            val skip = seekCommand == Player.COMMAND_SEEK_TO_NEXT || seekCommand == Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM || seekCommand == Player.COMMAND_SEEK_TO_PREVIOUS || seekCommand == Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM
            if (skip) {
                val auto = PlaybackPrefs.automatic.value
                if (repeat == Player.REPEAT_MODE_ONE && auto.skipRepeatOne == 1) {
                    repeat = Player.REPEAT_MODE_ALL
                    PlaybackPrefs.keepRepeat(VizambaApp.app, repeat)
                }
                if (!auto.skipKeepsPause && !playWhenReady && interruptions.wanted()) playWhenReady = true
            }
            index = mediaItemIndex
            startCurrent(position)
        } else if (currentTrack == 0L) {
            startCurrent(position)
        } else {
            Native.seek(position)
            if (ended) {
                ended = false
                arm()
            }
        }
        return answered()
    }

    /**
     * The answer to a Play press or a seek. After a song that could not be opened, nothing here may differ from before
     * the press, and a controller that already shows it playing would never be told otherwise: answering a moment
     * later makes the player report what was asked and then what is.
     */
    private fun answered(): ListenableFuture<*> {
        if (!unopened) return Futures.immediateVoidFuture()
        val later = SettableFuture.create<Unit>()
        handler.post { later.set(Unit) }
        return later
    }

    override fun handleStop(): ListenableFuture<*> {
        if (PlaybackPrefs.automatic.value.ignoreStop) return Futures.immediateVoidFuture()
        interruptions.userPaused()
        playWhenReady = false
        Native.setPaused(true)
        return Futures.immediateVoidFuture()
    }

    override fun handleRelease(): ListenableFuture<*> {
        interruptions.release()
        handler.removeCallbacks(ticker)
        return Futures.immediateVoidFuture()
    }
}
