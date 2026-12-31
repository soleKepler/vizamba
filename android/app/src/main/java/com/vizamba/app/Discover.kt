package com.vizamba.app

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.media3.session.MediaController
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** How many songs a radio queues at most (the core's `RADIO_SIZE`). */
const val RADIO_SIZE = 50

/** The queue of a radio: the seed first, then what the server found, without repeats and without files of this phone. Null when nothing similar is left. */
fun radioQueue(seed: List<Song>, found: List<Song>): List<Song>? {
    val seen = seed.map { it.id }.toMutableSet()
    val similar = found.filter { !isLocal(it.id) && seen.add(it.id) }
    return if (similar.isEmpty()) null else (seed + similar).take(RADIO_SIZE)
}

object Discover {
    /** Whether a radio may start from `id`: a thing of the server's, and the DJ is not driving the player. */
    fun canRadio(id: String) = !isLocal(id) && !DjLock.on() && !ServerKind.jellyfin.value

    /** Starts a radio from a song ("song"), an album ("album") or an artist ("artist"); `seed` opens the queue. Off the main thread for the call. */
    suspend fun radio(controller: MediaController?, kind: String, id: String, name: String, seed: List<Song>) {
        if (controller == null || DjLock.refuse()) return
        Say.it(trf("Looking for songs like “{0}”…", name))
        val (found, problem) = withContext(Dispatchers.IO) { Library.similar(kind, id) }
        if (problem != null) return Say.it(trf("Could not start a radio: {0}", problem), NoticeKind.Problem)
        val queue = radioQueue(seed, found) ?: return Say.it(trf("Your server found no songs like “{0}”.", name))
        Say.current.value = null
        playQueue(controller, queue, 0)
    }

    /** Makes a share link for a song, album or playlist, copies it and offers UNDO, which takes the link back. */
    suspend fun share(id: String, name: String) {
        Say.it(tr("Making a link…"))
        val answer = withContext(Dispatchers.IO) { Library.shareCreate(id, name) }
        val url = answer.url
        if (url == null) {
            return when (answer.kind) {
                "unsupported" -> Say.it(tr("Your server does not offer share links. Switch sharing on in its settings."), NoticeKind.Problem)
                "denied" -> Say.it(tr("Your server does not let you make share links."), NoticeKind.Problem)
                else -> Say.it(trf("Could not make a link: {0}", answer.error ?: ""), NoticeKind.Problem)
            }
        }
        val clipboard = VizambaApp.app.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        clipboard.setPrimaryClip(ClipData.newPlainText(name, url))
        val shareId = answer.id
        Say.it(trf("Link to “{0}” copied: {1}", name, url), NoticeKind.Done, tr("Undo") to {
            Offline.undoScope.launch {
                val problem = withContext(Dispatchers.IO) { Library.shareDelete(shareId) }
                if (problem == null) Say.it(tr("The link no longer works."), NoticeKind.Done) else Say.it(trf("Could not take the link back: {0}", problem), NoticeKind.Problem)
            }
        })
    }
}
