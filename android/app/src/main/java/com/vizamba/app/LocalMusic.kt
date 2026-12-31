package com.vizamba.app

import android.content.Context
import android.content.Intent
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.provider.DocumentsContract
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.security.MessageDigest

/**
 * The music files on the phone: a folder the user picked in the system file picker (so no storage permission is needed). A scan
 * reads it and hands what it found to the library, where the songs sit with everything else; a rescan is a button.
 */
object LocalMusic {
    val scanning = mutableStateOf(false)
    val folder = mutableStateOf<String?>(null)
    /** The chosen folder could not be read when it was last tried; the songs of before stay. */
    val unreadable = mutableStateOf(false)
    /** Goes up whenever the library has taken a new list of files. */
    val version = mutableIntStateOf(0)
    private const val PREFS = "local"
    private val background = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val turn = Mutex()

    fun load(context: Context) {
        folder.value = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("tree", null)
    }

    fun choose(context: Context, tree: Uri) {
        context.contentResolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString("tree", tree.toString()).apply()
        folder.value = tree.toString()
        unreadable.value = false
    }

    /** Lists the phone's own music beside a server's, or keeps it apart. */
    suspend fun setInclude(context: Context, on: Boolean) {
        Settings.setLocalInclude(context, on)
        val problem = withContext(Dispatchers.IO) { org.json.JSONTokener(Native.query("include", "", if (on) 1 else 0, 0)).nextValue() as? String ?: "" }
        if (problem.isEmpty()) version.intValue++ else Say.it(problem, NoticeKind.Problem)
    }

    /** Opens the library without a server. Empty string = it worked, else the reason. Call off the main thread. */
    fun openWithoutServer(context: Context, forgetServer: Boolean): String {
        val problem = Native.openLocal(context.filesDir.absolutePath, forgetServer, Settings.localInclude.intValue == 1)
        if (problem.isEmpty()) {
            opened(context)
            Favourites.reload()
        }
        return problem
    }

    /**
     * A session is open. The list an earlier version kept goes to the library, and the file goes only once the library has
     * taken it; the folder is then read again, for the tags that list did not have. Call off the main thread.
     */
    fun opened(context: Context) {
        load(context)
        val old = File(context.filesDir, "local-songs.json")
        if (old.exists()) {
            val rows = runCatching {
                JSONArray(old.readText()).let { a ->
                    List(a.length()) { a.getJSONObject(it).let { o -> fromOldRow(o.getString("uri"), o.optString("title"), o.optString("artist"), o.optString("album"), o.optInt("seconds"), if (o.isNull("cover")) null else o.optString("cover")) } }
                }
            }.getOrNull()
            if (rows != null && send(rows)) {
                old.delete()
                background.launch { scan(context.applicationContext) }
            }
            return
        }
        val tree = folder.value?.let(Uri::parse) ?: return
        unreadable.value = list(context, tree, runCatching { DocumentsContract.getTreeDocumentId(tree) }.getOrDefault("")) == null
    }

    /** Every audio file below the picked folder, with its tags, handed to the library. A folder that cannot be read changes nothing. */
    suspend fun scan(context: Context) = turn.withLock {
        withContext(Dispatchers.IO) {
            val tree = folder.value?.let(Uri::parse) ?: return@withContext
            scanning.value = true
            try {
                val found = runCatching { audioFiles(DocumentsContract.getTreeDocumentId(tree)) { list(context, tree, it) } }.getOrNull()
                unreadable.value = found == null
                if (found == null) return@withContext
                val covers = File(context.filesDir, "localcovers").apply { mkdirs() }
                send(found.map { read(context, tree, it, covers) })
            } finally {
                scanning.value = false
            }
        }
    }

    /** Hands a list to the library; false when there is no session to take it. */
    private fun send(rows: List<ScannedRow>): Boolean {
        val list = JSONArray(rows.map {
            JSONObject().put("key", it.key).put("title", it.title).put("artist", it.artist).put("album", it.album).put("albumArtist", it.albumArtist)
                .put("genre", it.genre).put("cover", it.cover).put("track", it.track).put("disc", it.disc).put("year", it.year).put("secs", it.secs).put("modified", it.modified)
        })
        val taken = Native.query("localScan", list.toString(), 0, 0).toIntOrNull() != null
        if (taken) version.intValue++
        return taken
    }

    /** What is in a folder; null when it cannot be read. */
    private fun list(context: Context, tree: Uri, parent: String): List<Doc>? = runCatching {
        val columns = arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_MIME_TYPE, DocumentsContract.Document.COLUMN_LAST_MODIFIED)
        context.contentResolver.query(DocumentsContract.buildChildDocumentsUriUsingTree(tree, parent), columns, null, null, null)?.use { c ->
            buildList {
                while (c.moveToNext()) {
                    val name = c.getString(1) ?: continue
                    add(Doc(c.getString(0), name, c.getString(2), if (c.isNull(3)) 0 else c.getLong(3) / 1000))
                }
            }
        }
    }.getOrNull()

    /** A file with its tags. One whose tags cannot be read is kept under its file name, as on the computer. */
    private fun read(context: Context, tree: Uri, doc: Doc, covers: File): ScannedRow {
        val uri = DocumentsContract.buildDocumentUriUsingTree(tree, doc.id)
        val bare = ScannedRow(uri.toString(), doc.name.substringBeforeLast('.'), modified = doc.modified)
        val r = MediaMetadataRetriever()
        return try {
            r.setDataSource(context, uri)
            fun tag(key: Int) = r.extractMetadata(key)?.takeIf { it.isNotBlank() }
            // The picture built into the file, kept once for each different picture.
            val cover = r.embeddedPicture?.let { bytes ->
                val file = File(covers, MessageDigest.getInstance("MD5").digest(bytes).joinToString("") { "%02x".format(it) } + ".jpg")
                if (!file.exists()) {
                    // Through a file beside it: a scan that is ended half way must not leave a cut-off picture for good.
                    val part = File(covers, file.name + ".part")
                    part.writeBytes(bytes)
                    part.renameTo(file)
                }
                localCoverId(file.absolutePath)
            }
            bare.copy(
                title = tag(MediaMetadataRetriever.METADATA_KEY_TITLE) ?: bare.title,
                artist = tag(MediaMetadataRetriever.METADATA_KEY_ARTIST),
                album = tag(MediaMetadataRetriever.METADATA_KEY_ALBUM),
                albumArtist = tag(MediaMetadataRetriever.METADATA_KEY_ALBUMARTIST),
                genre = tag(MediaMetadataRetriever.METADATA_KEY_GENRE),
                cover = cover,
                track = trackNumber(tag(MediaMetadataRetriever.METADATA_KEY_CD_TRACK_NUMBER)),
                disc = trackNumber(tag(MediaMetadataRetriever.METADATA_KEY_DISC_NUMBER)),
                year = yearNumber(tag(MediaMetadataRetriever.METADATA_KEY_YEAR)),
                secs = ((tag(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0L) / 1000).toInt(),
            )
        } catch (_: Exception) {
            bare
        } finally {
            runCatching { r.release() }
        }
    }
}
