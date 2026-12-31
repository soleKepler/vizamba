package com.vizamba.app

import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.widget.Toast
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.MoreExecutors
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlin.coroutines.resume

/** A button of a widget was pressed: the widgets send it here, and it is done in the background (the app does not open). */
class WidgetActionReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val what = intent.getStringExtra("do") ?: return
        val pending = goAsync()
        CoroutineScope(Dispatchers.Default).launch {
            try { WidgetActions.run(context.applicationContext, what) } finally { pending.finish() }
        }
    }

    companion object { const val ACTION = "com.vizamba.app.WIDGET" }
}

object WidgetActions {
    suspend fun run(context: Context, what: String) {
        Settings.load(context)
        when (what) {
            "prev" -> withController(context) { whenBack(context, it); it.seekToPrevious() }
            "next" -> withController(context) { whenBack(context, it); it.seekToNext() }
            "playpause" -> withController(context) { whenBack(context, it); if (it.isPlaying) it.pause() else it.play() }
            "dice" -> start(context, tr("Nothing to play yet. Connect a server in the app.")) { (Library.randomAlbums(1).firstOrNull() ?: Library.albums(0, 100_000).randomOrNull())?.let { a -> Library.album(a.id)?.second } ?: emptyList() }
            "shuffle" -> start(context, tr("Nothing to play yet. Connect a server in the app.")) { Library.songs(0, 100_000).shuffled().take(200) }
            "liked" -> start(context, tr("Songs you star appear here.")) { Favourites.reload(); Favourites.songs() }
            "eqToggle" -> { Settings.eqOn.value = !Settings.eqOn.value; Settings.applyEqualizer(context) }
            "eqPrev", "eqNext" -> {
                val list = Widgets.presets()
                if (list.isNotEmpty()) {
                    val at = list.indexOfFirst { it.first == Settings.eqPreset.value }
                    val next = list[Math.floorMod(at + if (what == "eqNext") 1 else -1, list.size)]
                    Settings.eqPreset.value = next.first
                    next.second.forEachIndexed { i, g -> if (i < Settings.eqGains.size) Settings.eqGains[i] = g }
                    Settings.eqOn.value = true
                    Settings.applyEqualizer(context)
                }
            }
            "partyRefresh" -> if (ensureSession(context)) {
                withContext(Dispatchers.IO) {
                    if (Settings.activityAddress.value.isNotBlank() && !Activity.connected.value) Activity.connect(Settings.activityAddress.value)
                    if (Activity.connected.value) { Activity.reload(); Activity.reloadParty() }
                }
                Widgets.update(context, Widgets.Kind.Party)
            }
        }
    }

    /** The library is a session of the Rust side, opened with the login the app saved (the app may not be running). */
    @Synchronized
    fun ensureSession(context: Context): Boolean {
        if (Native.query("counts", "", 0, 0) != "null") return true
        Native.initTls(context.applicationContext)
        // Without a login the phone's own music is the library.
        val credentials = Credentials(context)
        val login = credentials.load() ?: return LocalMusic.openWithoutServer(context, forgetServer = !credentials.locked).isEmpty()
        OfflinePrefs.tellFolder(context)
        if (Native.connect(login.url, login.user, login.password, login.kind, context.filesDir.absolutePath, false, Settings.localInclude.intValue == 1).isNotEmpty()) return false
        LocalMusic.opened(context)
        Favourites.reload()
        // A cover asked for before there was a session had no address.
        CoverRounds.again()
        return true
    }

    private suspend fun start(context: Context, nothing: String, songs: () -> List<Song>) {
        val list = withContext(Dispatchers.IO) { val ok = ensureSession(context); android.util.Log.i("Vizamba", "widget: session $ok"); if (ok) songs() else emptyList() }
        android.util.Log.i("Vizamba", "widget: ${list.size} songs")
        if (list.isEmpty()) { toast(context, nothing); return }
        withController(context) { playQueue(it, list, 0) }
    }

    private suspend fun toast(context: Context, words: String) = withContext(Dispatchers.Main) { Toast.makeText(context, words, Toast.LENGTH_SHORT).show() }

    /** A service that has just started is still reading the kept queue: the press waits for it. */
    private suspend fun whenBack(context: Context, controller: MediaController) {
        if (!Resume.has(context)) return
        var looks = 0
        while (controller.mediaItemCount == 0 && looks++ < 30) delay(100)
    }

    /** Connects to the playback service (which starts it), does `block`, and lets go a moment later so the command has been sent. */
    private suspend fun withController(context: Context, block: suspend (MediaController) -> Unit) = withContext(Dispatchers.Main) {
        val future = MediaController.Builder(context, SessionToken(context, ComponentName(context, PlaybackService::class.java))).buildAsync()
        val controller = suspendCancellableCoroutine<MediaController?> { cont -> future.addListener({ cont.resume(runCatching { future.get() }.getOrNull()) }, MoreExecutors.directExecutor()) }
        if (controller != null) {
            block(controller)
            delay(600)
            MediaController.releaseFuture(future)
        }
    }
}
