package com.vizamba.app

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** The question waiting for an answer: how many artists and songs it is about. */
data class FillAsk(val web: Boolean, val artists: Int, val songs: Int)

data class FillStatus(val running: Boolean = false, val web: Boolean = false, val done: Int = 0, val total: Int = 0, val failed: String = "", val ended: Long = 0)

private data class FillNext(val next: String, val artists: Int, val songs: Int)

private const val ASK = 0
private const val ALWAYS = 1
private const val NEVER = 2

object Filling {
    val ask = mutableStateOf<FillAsk?>(null)
    val status = mutableStateOf(FillStatus())
    private val scope = CoroutineScope(Dispatchers.Main + SupervisorJob())
    private var watching: Job? = null
    private var resumed = false
    private var held = false

    fun waitForNextStart() {
        held = true
    }
    /** "Get now" was pressed: the internet is offered for all that is missing, also what was asked about before. */
    private var byHand = false

    private fun read(): FillStatus = runCatching {
        val o = JSONObject(Native.query("fillStatus", "", 0, 0))
        FillStatus(o.optBoolean("running"), o.optBoolean("web"), o.optInt("done"), o.optInt("total"), o.optString("failed"), o.optLong("ended"))
    }.getOrDefault(FillStatus())

    private suspend fun next(web: Boolean, hand: Boolean = false): FillNext = withContext(Dispatchers.IO) {
        val args = JSONObject().put("byHand", hand).put("web", web).put("policy", if (web) Settings.fillWeb.value else Settings.fillServer.value).put("lyrics", Settings.lyricsAhead.value).put("quietSongs", Settings.fillQuietSongs.value)
        runCatching { JSONObject(Native.query("fillNext", args.toString(), 0, 0)).let { FillNext(it.optString("next"), it.optInt("artists"), it.optInt("songs")) } }.getOrDefault(FillNext("nothing", 0, 0))
    }

    /** The library has just arrived: a run left over goes on, else what is empty is looked at. */
    fun afterSync(context: Context) {
        scope.launch {
            if (status.value.running || ask.value != null) return@launch
            // The question waits for the next start. What was set to Always still runs.
            if (held && Settings.fillServer.value != ALWAYS) return@launch
            if (!resumed && Settings.fillRunning.value != 0) {
                resumed = true
                // Approved or begun already: it goes on without asking again.
                // Only what that run was about: artists that were declined are not taken up by a run for lyrics.
                if (Settings.fillRunning.value == 2) resumeWeb(context) else start(context, false, if (Settings.fillParts.value and 1 != 0) "empty" else "none", Settings.lyricsAhead.value)
                return@launch
            }
            resumed = true
            val n = next(false)
            when (n.next) {
                "ask" -> ask.value = FillAsk(false, n.artists, n.songs)
                "run" -> start(context, false, if (Settings.fillServer.value == ALWAYS) "empty" else "none", Settings.lyricsAhead.value)
                else -> afterServer(context)
            }
        }
    }

    private suspend fun afterServer(context: Context) {
        val hand = byHand
        byHand = false
        val n = next(true, hand)
        if (hand && n.artists == 0 && n.songs == 0) Say.it(tr("Nothing is missing."), NoticeKind.Done)
        when (n.next) {
            "ask" -> ask.value = FillAsk(true, n.artists, n.songs)
            "run" -> start(context, true, if (hand) "lacking" else "empty", Settings.lyricsAhead.value)
        }
    }

    /** Starts the internet run again over what was agreed, with the lookups that are switched on now. */
    private fun resumeWeb(context: Context) {
        val parts = Settings.fillParts.value
        start(context, true, if (parts and 1 != 0) "empty" else "none", parts and 2 != 0 && Settings.lyricsAhead.value)
    }

    /** "Get now": the server for all that is missing something, then the internet is offered. */
    fun getNow(context: Context) {
        ask.value = null
        byHand = true
        scope.launch {
            val lacking = withContext(Dispatchers.IO) { Native.query("fillLacking", "", 0, 0).toIntOrNull() ?: 0 }
            if (lacking > 0 || Settings.lyricsAhead.value) start(context, false, "lacking", Settings.lyricsAhead.value) else afterServer(context)
        }
    }

    /** A lookup was switched off or on: a run to the internet goes on with what is on now, or ends. */
    fun sourcesChanged(context: Context) {
        if (status.value.running && status.value.web) resumeWeb(context)
    }

    /** "Save lyrics ahead" was switched: a run takes the songs up or lets them go; what it does about artists goes on. */
    fun lyricsChanged(context: Context, on: Boolean) {
        val parts = Settings.fillParts.value
        when {
            status.value.running && status.value.web -> { Settings.setFillParts(context, (parts and 1) or (if (on) 2 else 0)); resumeWeb(context) }
            status.value.running -> start(context, false, if (parts and 1 != 0) "empty" else "none", on)
            on -> start(context, false, "none", true)
        }
    }

    /** Starts a run; `which` artists: "empty" (not asked about lately), "lacking" (all that miss something) or "none". */
    fun start(context: Context, web: Boolean, which: String, lyrics: Boolean) {
        scope.launch {
            val languages = listOf(java.util.Locale.getDefault().language, "en").distinct().joinToString(",")
            val args = JSONObject().put("web", web).put("artists", which).put("lyrics", lyrics)
                .put("wikipedia", Settings.bioWikipedia.value).put("audiodb", Settings.pictureAudioDb.value).put("lrclib", Settings.lrclib.value).put("languages", languages)
            val before = withContext(Dispatchers.IO) { read().ended }
            watching?.cancel()
            val started = withContext(Dispatchers.IO) { Native.query("fillStart", args.toString(), 0, 0) == "true" }
            Settings.setFillRunning(context, if (!started) 0 else if (web) 2 else 1)
            Settings.setFillParts(context, (if (which != "none") 1 else 0) or (if (lyrics) 2 else 0))
            if (started) watch(context, before) else status.value = FillStatus()
        }
    }

    private fun watch(context: Context, before: Long) {
        watching?.cancel()
        watching = scope.launch {
            var now: FillStatus
            do {
                now = withContext(Dispatchers.IO) { read() }
                status.value = now
                if (now.running) delay(1000)
            } while (now.running)
            artistsChanged()
            if (now.ended <= before) return@launch
            if (now.failed.isNotEmpty()) {
                // Left noted as running: it goes on at the next start.
                Say.it(tr("Filling in stopped: the other side could not be reached. It goes on at the next start."), NoticeKind.Problem)
                return@launch
            }
            Settings.setFillRunning(context, 0)
            if (!now.web) afterServer(context) else Say.it(tr("Finished filling in what was missing."), NoticeKind.Done)
        }
    }

    fun stop(context: Context) {
        byHand = false
        watching?.cancel()
        scope.launch {
            withContext(Dispatchers.IO) { Native.query("fillStop", "", 0, 0) }
            status.value = FillStatus()
            Settings.setFillRunning(context, 0)
        }
    }

    /** Leaving the server: nothing goes on, nothing waits. */
    fun leave(context: Context) {
        ask.value = null
        resumed = false
        stop(context)
    }

    private suspend fun markAsked(web: Boolean) = withContext(Dispatchers.IO) { Native.query("fillAsked", "", if (web) 1 else 0, 0) }

    /** GET: `first` is "the server's lyrics too" or "Wikipedia and TheAudioDB", `lrclib` the second internet switch. */
    fun get(context: Context, question: FillAsk, first: Boolean, lrclib: Boolean, quiet: Boolean) {
        ask.value = null
        scope.launch {
            markAsked(question.web)
            if (!question.web) {
                if (quiet) Settings.setFillServer(context, ALWAYS)
                Settings.setLyricsAhead(context, first)
                start(context, false, "empty", first)
            } else {
                // A yes switches on the lookups it names; they can be switched off again in the same place.
                val artists = first && question.artists > 0
                val songs = lrclib && question.songs > 0
                if (artists) Settings.setLookups(context, wikipedia = true, audioDb = true)
                if (songs) Settings.setLrclib(context, true)
                if (quiet) Settings.setFillWeb(context, ALWAYS)
                Settings.setFillQuietSongs(context, question.songs)
                start(context, true, if (artists) "empty" else "none", songs)
            }
        }
    }

    fun notNow(context: Context, question: FillAsk, quiet: Boolean) {
        ask.value = null
        scope.launch {
            markAsked(question.web)
            if (!question.web) {
                if (quiet) Settings.setFillServer(context, NEVER)
                // Lyrics ahead that were already switched on go on.
                if (Settings.lyricsAhead.value) start(context, false, "none", true)
            } else {
                if (quiet) Settings.setFillWeb(context, NEVER)
                Settings.setFillQuietSongs(context, question.songs)
            }
        }
    }
}

/** The question, as a sheet from the bottom edge. Swiping it away is "not now". */
@Composable
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
fun FillQuestion() {
    val question = Filling.ask.value ?: return
    val context = LocalContext.current
    var first by remember(question) { mutableStateOf(if (question.web) question.artists > 0 else Settings.lyricsAhead.value) }
    var lrclib by remember(question) { mutableStateOf(question.songs > 0) }
    var quiet by remember(question) { mutableStateOf(false) }
    androidx.compose.material3.ModalBottomSheet(onDismissRequest = { Filling.notNow(context, question, false) }, containerColor = Se.Overlay, shape = sheetShape(), dragHandle = null) {
        SheetBars()
        Column(Modifier.fillMaxWidth().background(Se.Overlay).edge(Se.Strong, top = true).verticalScroll(rememberScrollState()).padding(Se.m), verticalArrangement = Arrangement.spacedBy(Se.s)) {
            if (!question.web) {
                Text(if (question.artists == 1) tr("1 artist has no biography saved here. Get it from your server?") else trf("{0} artists have no biography saved here. Get them from your server?", question.artists), style = Se.Body)
                SwitchRow(tr("Also save your server's lyrics for all songs"), first) { first = it }
            } else {
                Text(listOfNotNull(if (question.artists > 0) trf("Artists still empty: {0}.", question.artists) else null, if (question.songs > 0) trf("Songs without timed lyrics: {0}.", question.songs) else null).joinToString(" "), style = Se.Body)
                if (question.artists > 0) SwitchRow(tr("Ask Wikipedia and TheAudioDB"), first, tr("Sends artists' names and switches these lookups on.")) { first = it }
                if (question.songs > 0) SwitchRow(tr("Ask LRCLIB"), lrclib, tr("Sends titles and artists and switches this lookup on.")) { lrclib = it }
            }
            SwitchRow(tr("Don't ask again"), quiet) { quiet = it }
            Text(tr("Settings > Online > Information lookups changes this."), style = Se.Caption)
            val nothing = question.web && !(first && question.artists > 0) && !(lrclib && question.songs > 0)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalArrangement = Arrangement.spacedBy(Se.xs)) {
                WordsButton(tr("Get"), primary = true, enabled = !nothing) { Filling.get(context, question, first, lrclib, quiet) }
                QuietButton(tr("Not now")) { Filling.notNow(context, question, quiet) }
            }
        }
    }
}

/** The filling's rows on Information lookups. */
@Composable
fun FillRows() {
    val context = LocalContext.current
    val policies = listOf("0" to tr("Ask"), "1" to tr("Always"), "2" to tr("Never"))
    val run = Filling.status.value
    GroupLabel(tr("Filling in"))
    PickRow(tr("Fill artists from your server"), policies[Settings.fillServer.value].second, policies) { Settings.setFillServer(context, it.toInt()) }
    PickRow(tr("Then from the internet"), policies[Settings.fillWeb.value].second, policies) { Settings.setFillWeb(context, it.toInt()) }
    SwitchRow(tr("Save lyrics for all songs ahead"), Settings.lyricsAhead.value, tr("Your server's lyrics are saved on this phone, so they show at once. LRCLIB is asked as chosen above.")) {
        Settings.setLyricsAhead(context, it)
        Filling.lyricsChanged(context, it)
    }
    if (run.running) {
        ActionRow(tr("Filling now"), trf("{0} of {1}", run.done, run.total), tr("Stop") to { Filling.stop(context) })
    } else {
        val empty by produceState<Int?>(null, ArtistsChanged.intValue) { value = withContext(Dispatchers.IO) { Native.query("fillLacking", "", 0, 0).toIntOrNull() } }
        ActionRow(tr("Empty artists"), trf("Artists missing a biography or a picture: {0}", empty ?: "…"), tr("Get now") to { Filling.getNow(context) })
    }
}
