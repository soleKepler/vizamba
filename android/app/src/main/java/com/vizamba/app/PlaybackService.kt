package com.vizamba.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.database.ContentObserver
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.view.KeyEvent
import android.media.AudioManager
import android.util.Log
import androidx.core.content.ContextCompat
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.MediaItem
import android.os.Bundle
import androidx.media3.common.Player
import androidx.media3.session.CommandButton
import androidx.media3.session.MediaSession
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionError
import androidx.media3.session.SessionResult
import com.google.common.collect.ImmutableList
import kotlinx.coroutines.launch
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import androidx.media3.session.LibraryResult
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaLibraryService.LibraryParams
import kotlinx.coroutines.Dispatchers

/** Owns the engine and the media session: music keeps playing with the screen off, and the notification controls it. */
@UnstableApi
/** How long a press is a long one. */
private const val LONG_PRESS_MS = 600L

/** What a Play/Pause key press is. */
enum class Press { NotAHeadset, One, Long, Wait }

/** The notification's own button has no time ([eventTime] 0): it is left to the media library, which plays or pauses. */
fun headsetPress(eventTime: Long, repeats: Int, heldMs: Long, alreadyLong: Boolean): Press = when {
    eventTime == 0L -> Press.NotAHeadset
    repeats == 0 -> Press.One
    !alreadyLong && heldMs >= LONG_PRESS_MS -> Press.Long
    else -> Press.Wait
}

/** Whether a headset's press is turned down while the music follows a party's DJ: a listener may still pause their own. */
fun headsetRefuses(action: Int, following: Boolean, sharedState: Boolean): Boolean = following && when (action) {
    HeadsetAction.PlayPause -> !sharedState
    HeadsetAction.Next, HeadsetAction.Previous, HeadsetAction.Repeat, HeadsetAction.Shuffle -> true
    else -> false
}

sealed interface ExtraAction {
    data class Favourite(val on: Boolean) : ExtraAction
    data class Repeat(val mode: Int) : ExtraAction
}

/** Whether an app may connect to the player. The queue and the library carry cover addresses with the server login in them,
 *  and the service is open to every app on the phone, so only this app, the system (and what the user has given
 *  notification access, which Android reports as trusted) and the car are let in. Media keys do not need a connection. */
fun mayConnect(controllerPackage: String, ownPackage: String, trusted: Boolean, car: Boolean): Boolean =
    controllerPackage == ownPackage || trusted || car

fun extraActions(songId: String?, favourite: Boolean, repeatMode: Int): List<ExtraAction> =
    listOfNotNull(songId?.let { ExtraAction.Favourite(favourite) }, ExtraAction.Repeat(repeatMode))

class PlaybackService : MediaLibraryService() {
    private companion object {
        val FAVOURITE = SessionCommand("com.vizamba.favourite", Bundle.EMPTY)
        val REPEAT = SessionCommand("com.vizamba.repeat", Bundle.EMPTY)
        const val CAR_PACKAGE = "com.google.android.projection.gearhead"
        val WIRED = setOf(AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_USB_HEADSET)
        val BLUETOOTH = setOf(AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, AudioDeviceInfo.TYPE_BLE_HEADSET, AudioDeviceInfo.TYPE_BLE_SPEAKER)
        /** How soon the next press must follow to count with the one before. */
        const val PRESS_GAP_MS = 650L
    }

    private var session: MediaLibrarySession? = null
    private var player: RustPlayer? = null
    private val scope = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.SupervisorJob() + kotlinx.coroutines.Dispatchers.Main)

    /**
     * A pause the service makes by itself is not a controller's: a party listener's party is told, or the DJ's state would
     * start the music again (over the phone's speaker, say).
     */
    private fun pauseAlone() {
        PartyFollow.heldByPhone(true)
        player?.pause()
    }

    /** And its own return: a listener rejoins where the DJ is. */
    private fun playAlone(p: Player) {
        PartyFollow.heldByPhone(false)
        p.play()
    }

    /** Headphones pulled out, or a Bluetooth speaker gone: the music pauses instead of going on over the phone's speaker. */
    private val unplugged = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            // With an output chosen in Vizamba the sound does not go where the system sends it, so what leaves the system does not move it.
            if (intent.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY && Outputs.pick.value == null && PlaybackPrefs.automatic.value.pauseOnLoss) pauseAlone()
        }
    }

    private val handler = android.os.Handler(android.os.Looper.getMainLooper())

    /** Headphones or a Bluetooth device arrived: the music starts where the settings say so. */
    private val arrivals = object : AudioDeviceCallback() {
        // The first call lists what is there already.
        var first = true

        override fun onAudioDevicesRemoved(removed: Array<out AudioDeviceInfo>) {
            Outputs.look(this@PlaybackService)
            // The output the user chose went away: back to the system's, pausing as "Pause when the output goes away" says.
            if (Outputs.takePickLost()) {
                if (PlaybackPrefs.automatic.value.pauseOnLoss) pauseAlone()
                player?.reopenNow()
            }
        }

        override fun onAudioDevicesAdded(added: Array<out AudioDeviceInfo>) {
            Outputs.look(this@PlaybackService)
            if (first) {
                first = false
                return
            }
            val wants = PlaybackPrefs.automatic.value
            val wired = added.any { it.isSink && it.type in WIRED }
            val wireless = added.any { it.isSink && it.type in BLUETOOTH }
            val playing = player?.isPlaying == true
            // A device that arrives takes the sound over (Android moves it there): a change of output, not an unplugged one.
            if (playing && (wired || wireless) && wants.pauseOnChange && Outputs.pick.value == null) pauseAlone()
            else if (!playing && (wired && wants.playOnPlug || wireless && wants.playOnBluetooth)) player?.let { if (it.mediaItemCount > 0) playAlone(it) }
        }
    }

    /** "Volume autoplay": turned all the way down pauses, turned up again plays. */
    private var pausedByVolume = false
    private val volume = object : ContentObserver(handler) {
        override fun onChange(selfChange: Boolean) {
            val p = player ?: return
            if (!PlaybackPrefs.automatic.value.volumeAutoplay) return
            val level = getSystemService(AudioManager::class.java).getStreamVolume(AudioManager.STREAM_MUSIC)
            if (level == 0 && p.playWhenReady) {
                pauseAlone()
                pausedByVolume = true
            } else if (level > 0 && pausedByVolume) {
                pausedByVolume = false
                playAlone(p)
            }
        }
    }

    /** The presses of a headset's button so far, and what runs once no more follow. */
    private var pressed = 0
    private var held = false
    private val settle = Runnable {
        val chosen = PlaybackPrefs.presses.value
        val action = when (pressed) { 1 -> chosen.one; 2 -> chosen.two; else -> chosen.three }
        pressed = 0
        act(action)
    }

    private fun act(action: Int) {
        val p = player ?: return
        // A party member's headset may still mark favourites, nothing that drives the player.
        if (headsetRefuses(action, DjLock.on(), PartyFollow.active || PartyFollow.held.value && !p.playWhenReady)) {
            DjLock.refuse()
            return
        }
        when (action) {
            HeadsetAction.PlayPause -> {
                // The service's own pause is not a controller's: tell the party, or the DJ's state would start it again.
                if (!DjLock.driving && DjLock.on() && PartyFollow.active) PartyFollow.userToggled(p.playWhenReady)
                if (!p.playWhenReady) PartyFollow.rejoin()
                if (p.playWhenReady) p.pause() else p.play()
            }
            HeadsetAction.Next -> p.seekToNext()
            HeadsetAction.Previous -> p.seekToPrevious()
            HeadsetAction.Favourite -> playing(p)?.let { id -> scope.launch { Favourites.toggle(id); showButtons(p) } }
            HeadsetAction.Repeat -> p.repeatMode = nextRepeat(p.repeatMode)
            HeadsetAction.Shuffle -> p.shuffleModeEnabled = !p.shuffleModeEnabled
        }
    }

    /** A headset's single button: its presses are counted. (Most Bluetooth headsets count by themselves and send "next".) */
    private fun headsetButton(intent: Intent): Boolean {
        @Suppress("DEPRECATION")
        val event = intent.getParcelableExtra<KeyEvent>(Intent.EXTRA_KEY_EVENT) ?: return false
        if (event.keyCode != KeyEvent.KEYCODE_HEADSETHOOK && event.keyCode != KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE) return false
        // Only presses arrive here, never releases. A press is counted at once; the wait that ends a run of presses is longer
        // than it takes to know the button is being held.
        if (event.action != KeyEvent.ACTION_DOWN) return true
        if (event.repeatCount == 0) held = false
        // Android marks the repeat it counts as a long press itself; that is as good as our own measure.
        val heldMs = if (event.isLongPress) LONG_PRESS_MS else event.eventTime - event.downTime
        when (headsetPress(event.eventTime, event.repeatCount, heldMs, held)) {
            Press.NotAHeadset -> return false
            Press.One -> {
                pressed = (pressed + 1).coerceAtMost(3)
                handler.removeCallbacks(settle)
                handler.postDelayed(settle, PRESS_GAP_MS)
            }
            Press.Long -> {
                held = true
                handler.removeCallbacks(settle)
                pressed = 0
                act(PlaybackPrefs.presses.value.long)
            }
            Press.Wait -> {}
        }
        return true
    }

    private fun nextRepeat(mode: Int) = when (mode) {
        Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
        Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
        else -> Player.REPEAT_MODE_OFF
    }

    override fun onCreate() {
        super.onCreate()
        // The service can be the first thing of the app to run (the notification, a widget, the car): https needs this.
        Native.initTls(applicationContext)
        val error = Native.start(applicationContext)
        if (error.isNotEmpty()) Log.e("Vizamba", "the engine did not start: $error")
        Settings.load(applicationContext)
        // Without the app's screen too, downloads wait on mobile data (a favourite from the notification keeps a song).
        Net.start(applicationContext)
        Settings.applyEqualizer(applicationContext)
        PlaybackPrefs.applyEngine()
        // The notification's small icon is the logo's E.
        setMediaNotificationProvider(androidx.media3.session.DefaultMediaNotificationProvider.Builder(this).build().also { it.setSmallIcon(R.drawable.ic_notification) })
        val rust = RustPlayer(mainLooper)
        player = rust
        Outputs.reopenHook = { rust.reopenNow() }
        ContextCompat.registerReceiver(this, unplugged, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY), ContextCompat.RECEIVER_NOT_EXPORTED)
        // The user's other devices can reach this phone for as long as the player lives.
        Devices.run(applicationContext, rust, scope)
        // A tap on the notification or the system's player opens the app.
        val openApp = android.app.PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), android.app.PendingIntent.FLAG_IMMUTABLE or android.app.PendingIntent.FLAG_UPDATE_CURRENT)
        session = MediaLibrarySession.Builder(this, rust, object : MediaLibrarySession.Callback {
            // The notification, the lock screen and the quick settings get the favourite and repeat buttons.
            override fun onConnect(session: MediaSession, controller: MediaSession.ControllerInfo): MediaSession.ConnectionResult {
                val car = session.isAutoCompanionController(controller) || session.isAutomotiveController(controller)
                if (!mayConnect(controller.packageName, packageName, controller.isTrusted, car)) return MediaSession.ConnectionResult.reject()
                if (controller.packageName == CAR_PACKAGE && Car.now.value.playOnConnect) handler.post { if (rust.mediaItemCount > 0) rust.play() }
                return MediaSession.ConnectionResult.AcceptedResultBuilder(session)
                    .setAvailableSessionCommands(MediaSession.ConnectionResult.DEFAULT_SESSION_AND_LIBRARY_COMMANDS.buildUpon().add(FAVOURITE).add(REPEAT).apply { if (controller.packageName == packageName) { add(DjLock.Begin); add(DjLock.End) } }.build())
                    .setCustomLayout(buttons(rust))
                    .build()
            }

            // A party member's player is the DJ's to drive, from here too.
            override fun onPlayerCommandRequest(session: MediaSession, controller: MediaSession.ControllerInfo, playerCommand: Int): Int {
                // A listener's own Play or Pause: pause here, or rejoin where the DJ is.
                if (playerCommand == Player.COMMAND_PLAY_PAUSE && !DjLock.driving && DjLock.on()) {
                    // Any Play ends a pause the phone made by itself, or it would hold the follow if the shared state went later.
                    val rejoined = !session.player.playWhenReady && PartyFollow.rejoin()
                    if (PartyFollow.active) PartyFollow.userToggled(session.player.isPlaying)
                    // Without the shared state only one thing is theirs: that Play.
                    else if (rejoined) return SessionResult.RESULT_SUCCESS
                }
                if (!DjLock.turnsDown(playerCommand)) return SessionResult.RESULT_SUCCESS
                DjLock.refuse()
                return SessionError.ERROR_PERMISSION_DENIED
            }

            // The system's player outlives the app: its Play brings back what was there.
            override fun onPlaybackResumption(mediaSession: MediaSession, controller: MediaSession.ControllerInfo): ListenableFuture<MediaSession.MediaItemsWithStartPosition> = work {
                val kept = Resume.load(applicationContext) ?: throw UnsupportedOperationException("nothing to go on with")
                MediaSession.MediaItemsWithStartPosition(kept.order.map { kept.items[it] }, kept.index, kept.positionMs)
            }

            // The library in the car (Android Auto).
            override fun onGetLibraryRoot(session: MediaLibrarySession, browser: MediaSession.ControllerInfo, params: LibraryParams?): ListenableFuture<LibraryResult<MediaItem>> =
                Futures.immediateFuture(LibraryResult.ofItem(Car.root(), params))

            override fun onGetChildren(session: MediaLibrarySession, browser: MediaSession.ControllerInfo, parentId: String, page: Int, pageSize: Int, params: LibraryParams?): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> =
                work { LibraryResult.ofItemList(Car.children(parentId).drop(page * pageSize).take(pageSize), params) }

            override fun onSearch(session: MediaLibrarySession, browser: MediaSession.ControllerInfo, query: String, params: LibraryParams?): ListenableFuture<LibraryResult<Void>> =
                work { if (Car.now.value.voice) session.notifySearchResultChanged(browser, query, Car.found(query).size, params); LibraryResult.ofVoid() }

            override fun onGetSearchResult(session: MediaLibrarySession, browser: MediaSession.ControllerInfo, query: String, page: Int, pageSize: Int, params: LibraryParams?): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> =
                work { LibraryResult.ofItemList(Car.found(query).drop(page * pageSize).take(pageSize), params) }

            override fun onSetMediaItems(mediaSession: MediaSession, controller: MediaSession.ControllerInfo, mediaItems: MutableList<MediaItem>, startIndex: Int, startPositionMs: Long): ListenableFuture<MediaSession.MediaItemsWithStartPosition> {
                val one = mediaItems.singleOrNull()
                if (one == null || (!one.mediaId.startsWith("car:") && one.requestMetadata.searchQuery == null)) return Futures.immediateFuture(MediaSession.MediaItemsWithStartPosition(mediaItems, startIndex, startPositionMs))
                return work { Car.queue(one)?.let { (queue, at) -> MediaSession.MediaItemsWithStartPosition(queue, at, 0) } ?: MediaSession.MediaItemsWithStartPosition(emptyList(), 0, 0) }
            }

            override fun onMediaButtonEvent(session: MediaSession, controllerInfo: MediaSession.ControllerInfo, intent: Intent): Boolean = headsetButton(intent)

            override fun onCustomCommand(session: MediaSession, controller: MediaSession.ControllerInfo, customCommand: SessionCommand, args: Bundle): ListenableFuture<SessionResult> {
                when (customCommand.customAction) {
                    FAVOURITE.customAction -> playing(rust)?.let { id -> scope.launch { Favourites.toggle(id).takeIf { it.isNotEmpty() }?.let { Say.it(it, NoticeKind.Problem) }; showButtons(rust) } }
                    REPEAT.customAction -> if (!DjLock.refuse()) rust.repeatMode = nextRepeat(rust.repeatMode)
                    DjLock.Begin.customAction -> DjLock.driving = true
                    DjLock.End.customAction -> DjLock.driving = false
                }
                showButtons(rust)
                return Futures.immediateFuture(SessionResult(SessionResult.RESULT_SUCCESS))
            }

            // Items from the app carry an id ("srv:<song>") and no address: the engine knows what to do with them, so they are taken as they are.
            override fun onAddMediaItems(mediaSession: MediaSession, controller: MediaSession.ControllerInfo, mediaItems: MutableList<MediaItem>): ListenableFuture<MutableList<MediaItem>> =
                Futures.immediateFuture(mediaItems)
        }).setSessionActivity(openApp).build()
        // A player Android started again has nobody connecting to it: without this the notification of the last one stays,
        // with buttons that reach nothing.
        addSession(session!!)
        rust.onTick = { showButtons(rust) }
        // The queue of the last run, paused where it was, for the app, the notification and the car.
        if (Resume.has(applicationContext)) scope.launch(Dispatchers.Main) {
            val kept = kotlinx.coroutines.withContext(Dispatchers.IO) { if (WidgetActions.ensureSession(applicationContext)) Resume.load(applicationContext) else null }
            if (kept != null) rust.restore(kept)
        }
        getSystemService(AudioManager::class.java).registerAudioDeviceCallback(arrivals, handler)
        contentResolver.registerContentObserver(android.provider.Settings.System.CONTENT_URI, true, volume)
    }

    /** The song of the library that plays, the server's or a file of the phone. */
    private fun playing(player: Player) = libraryId(player.currentMediaItem?.mediaId)

    private var buttonsShown = ""

    /** Favourite (a filled star while it is one) and repeat (off, all, one: each its own glyph). */
    private fun buttons(player: Player): ImmutableList<CommandButton> {
        val list = ImmutableList.builder<CommandButton>()
        for (action in extraActions(playing(player), playing(player)?.let { Favourites.has(it) } == true, player.repeatMode)) when (action) {
            is ExtraAction.Favourite ->
                list.add(CommandButton.Builder(if (action.on) CommandButton.ICON_STAR_FILLED else CommandButton.ICON_STAR_UNFILLED).setDisplayName(if (action.on) tr("Remove from favourites") else tr("Favourite")).setSessionCommand(FAVOURITE).build())
            is ExtraAction.Repeat -> {
                val (icon, words) = when (action.mode) {
                    Player.REPEAT_MODE_ALL -> CommandButton.ICON_REPEAT_ALL to tr("Repeat: all")
                    Player.REPEAT_MODE_ONE -> CommandButton.ICON_REPEAT_ONE to tr("Repeat: one song")
                    else -> CommandButton.ICON_REPEAT_OFF to tr("Repeat: off")
                }
                list.add(CommandButton.Builder(icon).setDisplayName(words).setSessionCommand(REPEAT).build())
            }
        }
        return list.build()
    }

    private fun showButtons(player: Player) {
        val id = playing(player)
        val now = "$id ${id != null && Favourites.has(id)} ${player.repeatMode} ${I18n.language}"
        if (now == buttonsShown) return
        buttonsShown = now
        session?.setCustomLayout(buttons(player))
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaLibrarySession? = session

    /** Library reads happen off the main thread, once the saved login is connected (the car may be what started the app). */
    private fun <T> work(read: () -> T): ListenableFuture<T> {
        val result = com.google.common.util.concurrent.SettableFuture.create<T>()
        scope.launch(Dispatchers.IO) {
            runCatching { WidgetActions.ensureSession(applicationContext) }
            runCatching { read() }.onSuccess { result.set(it) }.onFailure { result.setException(it) }
        }
        return result
    }

    private var inForeground = false

    /**
     * Android ends a paused player's service after a few minutes in the background, and its buttons with it. Once in the
     * foreground it stays there while there is a queue. (Not forced on a player that never was: Android refuses to move a
     * service it started itself into the foreground.)
     */
    override fun onUpdateNotification(session: MediaSession, startInForegroundRequired: Boolean) {
        inForeground = startInForegroundRequired || (inForeground && session.player.mediaItemCount > 0)
        super.onUpdateNotification(session, inForeground)
    }

    override fun onTaskRemoved(rootIntent: android.content.Intent?) {
        if (PlaybackPrefs.automatic.value.pauseOnSwipe) pauseAlone()
        (player as? RustPlayer)?.keep(true)
        // Playing music stays; a paused player has nothing to keep the service for.
        if (player?.playWhenReady != true) stopSelf()
    }

    override fun onDestroy() {
        Outputs.reopenHook = null
        unregisterReceiver(unplugged)
        getSystemService(AudioManager::class.java).unregisterAudioDeviceCallback(arrivals)
        contentResolver.unregisterContentObserver(volume)
        handler.removeCallbacks(settle)
        scope.coroutineContext[kotlinx.coroutines.Job]?.cancel()
        session?.release()
        (player as? RustPlayer)?.keep(true)
        player?.release()
        Native.release()
        session = null
        super.onDestroy()
        // No notification is left behind with nothing to answer its buttons.
        androidx.core.app.NotificationManagerCompat.from(this).cancel(androidx.media3.session.DefaultMediaNotificationProvider.DEFAULT_NOTIFICATION_ID)
    }
}
