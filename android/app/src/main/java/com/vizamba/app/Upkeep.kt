package com.vizamba.app

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.clickable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.FileProvider
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** What is kept by rule, and the other choices of Offline files and Advanced, with their defaults (the desktop's). */
data class Rules(val favourites: Boolean = false, val playlists: Set<String> = emptySet(), val newest: Int = 0, val mostMb: Int = 10240)

object Upkeep {
    val rules = mutableStateOf(Rules())
    val unplayedMonths = mutableStateOf(0)
    val detailedLog = mutableStateOf(false)
    /** Downloads in the background are held ("Pause all"). */
    val paused = mutableStateOf(false)

    private fun prefs(context: Context) = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    fun load(context: Context) {
        val p = prefs(context)
        rules.value = Rules(p.getBoolean("autoFavourites", false), p.getStringSet("autoPlaylists", emptySet()).orEmpty().toSet(), p.getInt("autoNewest", 0), p.getInt("autoMostMb", 10240))
        unplayedMonths.value = p.getInt("unplayedMonths", 0)
        detailedLog.value = p.getBoolean("detailedLog", false)
        paused.value = p.getBoolean("downloadsPaused", false)
        if (detailedLog.value) runCatching { Native.upkeep("detailed", "1") }
    }

    fun setRules(context: Context, r: Rules) {
        rules.value = r
        prefs(context).edit().putBoolean("autoFavourites", r.favourites).putStringSet("autoPlaylists", r.playlists).putInt("autoNewest", r.newest).putInt("autoMostMb", r.mostMb).apply()
        applyRules()
    }

    fun setPaused(context: Context, on: Boolean) {
        paused.value = on
        prefs(context).edit().putBoolean("downloadsPaused", on).apply()
        Net.apply()
    }

    /** Make what is kept by rule what the rules say now (after a change, a sync, a new favourite). */
    fun applyRules() {
        val r = rules.value
        kotlin.concurrent.thread {
            val args = JSONObject().put("favourites", r.favourites).put("favouritesName", tr("Favourites")).put("playlists", JSONArray(r.playlists.toList())).put("newest", r.newest).put("mostMb", r.mostMb)
            Native.upkeep("rules", args.toString())
            Offline.reload()
        }
    }

    fun setUnplayed(context: Context, months: Int) {
        unplayedMonths.value = months
        prefs(context).edit().putInt("unplayedMonths", months).apply()
        dropUnplayed()
    }

    fun dropUnplayed() {
        val months = unplayedMonths.value
        if (months > 0) kotlin.concurrent.thread { Native.upkeep("unplayed", JSONObject().put("months", months).toString()) }
    }

    fun setDetailed(context: Context, on: Boolean) {
        detailedLog.value = on
        prefs(context).edit().putBoolean("detailedLog", on).apply()
        Native.upkeep("detailed", if (on) "1" else "0")
    }

    /** Vizamba's own log lines, without passwords, tokens or addresses, handed to the share sheet. Nothing is sent by itself. */
    fun shareLog(context: Context) {
        kotlin.concurrent.thread {
            val raw = runCatching { Runtime.getRuntime().exec(arrayOf("logcat", "-d", "-v", "time", "--pid=${android.os.Process.myPid()}")).inputStream.bufferedReader().readText() }.getOrDefault("")
            // Nothing here may end the app: the disk can be full, and a phone may have nothing to share with.
            runCatching {
                val head = "Vizamba ${Updater.currentVersion(context)} on Android ${android.os.Build.VERSION.RELEASE}, ${android.os.Build.MODEL}\n"
                val file = File(context.cacheDir, "logs/vizamba-log.txt").apply { parentFile?.mkdirs() }
                file.writeText(head + Native.upkeep("redact", raw).trim('"'))
                val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", file)
                val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                context.startActivity(Intent.createChooser(send, tr("Share a log")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }.onFailure { android.util.Log.w("Vizamba", "the log was not shared: $it") }
        }
    }
}

/** How often the library is fetched (the desktop's choices): by hand, at every start, or every so many hours. */
object LibrarySync {
    val choice = mutableStateOf(1)
    private val hours = listOf(0, 0, 1, 2, 6, 12, 24)

    fun words() = listOf(tr("Only when I press it"), tr("At every start"), tr("Every hour"), tr("Every 2 hours"), tr("Every 6 hours"), tr("Every 12 hours"), tr("Every day"))

    fun load(context: Context) {
        val p = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
        // A phone that already has the app refreshed a day-old library at start: it keeps that.
        if (!p.contains("librarySync")) p.edit().putInt("librarySync", if (Settings.welcomed.value) 6 else 1).apply()
        choice.value = p.getInt("librarySync", 1).coerceIn(0, hours.lastIndex)
    }

    fun set(context: Context, to: Int) {
        choice.value = to
        context.getSharedPreferences("settings", Context.MODE_PRIVATE).edit().putInt("librarySync", to).apply()
    }

    suspend fun due(atStart: Boolean): Boolean {
        val c = choice.value
        if (c == 0) return false
        if (c == 1) return atStart
        val last = withContext(Dispatchers.IO) { Library.counts()?.lastSync } ?: 0L
        return System.currentTimeMillis() / 1000 - last > hours[c] * 3600L
    }
}

private fun size(bytes: Long) = if (bytes >= 1_073_741_824) "%.1f GB".format(bytes / 1_073_741_824.0) else "%.0f MB".format(bytes / 1_048_576.0)

/** What the files take and how the downloads stand, asked again every few seconds while a page shows it. */
@Composable
private fun sizes(): JSONObject {
    var now by remember { mutableStateOf(JSONObject()) }
    LaunchedEffect(Unit) {
        while (true) {
            now = withContext(Dispatchers.IO) { runCatching { JSONObject(Native.upkeep("sizes", "{}")) }.getOrDefault(JSONObject()) }
            delay(3000)
        }
    }
    return now
}

/** How many kept items, and playlists to keep, the Offline files page lists before Show all. */
const val KEPT_SHOWN = 5

/** Show all under a shortened list, with how many there are. */
@Composable
fun ShowAll(total: Int, open: () -> Unit) {
    WordsButton("${tr("Show all")} ($total)", onClick = open)
}

/** The playlists that can be kept by rule, each with its cover and a switch; the first `limit` of them. */
@Composable
private fun KeptPlaylistRows(playlists: JSONArray, limit: Int) {
    val context = LocalContext.current
    val r = Upkeep.rules.value
    run {
        for (i in 0 until minOf(playlists.length(), limit)) {
            val p = playlists.getJSONObject(i)
            val id = p.getString("id")
            val on = id in r.playlists
            val set = { value: Boolean -> Upkeep.setRules(context, r.copy(playlists = if (value) r.playlists + id else r.playlists - id)) }
            Row(Modifier.fillMaxWidth().toggleable(value = on, role = androidx.compose.ui.semantics.Role.Switch) { set(it) }.rowRoom().heightIn(min = Se.Target), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.s)) {
                Cover(if (p.isNull("cover")) null else CoverRef(p.optString("cover"), COVER_PX), Se.Size.RowArt, Ph.PLAYLIST)
                Text(p.optString("name"), style = Se.Body, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                SeSwitch(on, true, interactive = false, onChange = set)
            }
        }
    }
}

/** The page behind Show all: every playlist that can be kept. */
@Composable
fun AllKeptPlaylists() {
    val playlists = sizes().optJSONArray("playlists") ?: return
    KeptPlaylistRows(playlists, Int.MAX_VALUE)
}

@Composable
fun OfflineFileRows(allPlaylists: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val s = sizes()
    val r = Upkeep.rules.value
    var confirm by remember { mutableStateOf(false) }
    GroupLabel(tr("Download queue"))
    ActionRow(
        trf("{0} downloading, {1} failed", s.optInt("downloading"), s.optInt("failed")), "",
        (if (Upkeep.paused.value) tr("Go on") else tr("Pause all")) to { Upkeep.setPaused(context, !Upkeep.paused.value); if (!Upkeep.paused.value) kotlin.concurrent.thread { Native.cache("resume", 0) } },
        tr("Retry failed") to { scope.launch(Dispatchers.IO) { Native.upkeep("retry", "{}") } },
    )
    GroupLabel(tr("Kept by rule"))
    SwitchRow(tr("Keep favourites offline"), r.favourites, tr("New favourites are downloaded.")) { Upkeep.setRules(context, r.copy(favourites = it)) }
    val newest = listOf(0, 5, 10, 25)
    ChoiceRow(tr("Keep newest albums"), tr("The albums added to your server last."), newest.indexOf(r.newest).coerceAtLeast(0), newest.map { if (it == 0) tr("Off") else "$it" }) { Upkeep.setRules(context, r.copy(newest = newest[it])) }
    val rooms = listOf(1024, 2048, 5120, 10240, 20480, 51200, 0)
    ChoiceRow(tr("Most space for automatic files"), null, rooms.indexOf(r.mostMb).coerceAtLeast(0), rooms.map { if (it == 0) tr("No limit") else "${it / 1024} GB" }) { Upkeep.setRules(context, r.copy(mostMb = rooms[it])) }
    val playlists = s.optJSONArray("playlists")
    if (playlists != null && playlists.length() > 0) {
        GroupLabel(tr("Keep chosen playlists"))
        KeptPlaylistRows(playlists, KEPT_SHOWN)
        if (playlists.length() > KEPT_SHOWN) Column(Modifier.apart()) { ShowAll(playlists.length(), allPlaylists) }
    }
    GroupLabel(tr("Clean-up"))
    val months = listOf(0, 1, 3, 6, 12)
    ChoiceRow(tr("Remove files not played for"), tr("Only recently played songs; what you keep offline stays."), months.indexOf(Upkeep.unplayedMonths.value).coerceAtLeast(0), months.map { if (it == 0) tr("Never") else trf("{0} months", it) }) { Upkeep.setUnplayed(context, months[it]) }
    ActionRow(tr("Unused files"), trf("Files nothing refers to: {0}", size(s.optLong("unused"))), tr("Remove") to { scope.launch { val freed = withContext(Dispatchers.IO) { Native.upkeep("removeUnused", "{}") }; Say.it(trf("{0} freed.", size(freed.toLongOrNull() ?: 0)), NoticeKind.Done) } })
    ActionRow(tr("All offline files"), trf("{0} that cannot be brought back without downloading again.", size(s.optLong("kept") + s.optLong("automatic"))), tr("Remove all") to { confirm = true })
    if (confirm) ConfirmDialog(tr("Remove every offline file?"), trf("{0} are removed. This cannot be undone.", size(s.optLong("kept") + s.optLong("automatic"))) + " " + tr("The rules for keeping songs are switched off too."), tr("Remove all"), { confirm = false }) {
        confirm = false
        Upkeep.setRules(context, Rules())
        scope.launch { val freed = withContext(Dispatchers.IO) { Native.upkeep("removeAll", "{}").also { Offline.reload() } }; Say.it(trf("{0} freed.", size(freed.toLongOrNull() ?: 0)), NoticeKind.Done) }
    }
    GroupLabel(tr("Space used"))
    Text(trf("Kept by you {0} · by rules {1} · recently played {2}", size(s.optLong("kept")), size(s.optLong("automatic")), size(s.optLong("recent"))), style = Se.Caption)
    GroupLabel(tr("Kept offline"))
}

@Composable
fun DiagnosticsRows() {
    val context = LocalContext.current
    SwitchRow(tr("Detailed logging"), Upkeep.detailedLog.value, tr("Writes much more to the log, to find a problem.")) { Upkeep.setDetailed(context, it) }
    ActionRow(tr("Share a log"), tr("Makes a file without passwords, tokens or addresses and opens the share sheet. Nothing is sent by itself."), tr("Share") to { Upkeep.shareLog(context) })
}

@Composable
fun NetworkRows() {
    val context = LocalContext.current
    SwitchRow(tr("A VPN counts as mobile data"), OfflinePrefs.vpnIsMobile.value, tr("Wi-Fi rules treat a connection through a VPN as mobile data.")) { OfflinePrefs.setVpnIsMobile(context, it) }
}

@Composable
fun CleanupRows() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val s = sizes()
    var covers by remember { mutableStateOf(0L) }
    LaunchedEffect(s) { covers = (coil.Coil.imageLoader(context).diskCache?.size ?: 0) + (LargeCovers.loader(context).diskCache?.size ?: 0) }
    ActionRow(tr("Image cache"), size(covers), tr("Clear") to { OfflinePrefs.clearCovers(context); Say.it(trf("{0} freed.", size(covers)), NoticeKind.Done); covers = 0 })
    ActionRow(tr("Unused files"), size(s.optLong("unused")), tr("Clear") to { scope.launch { val freed = withContext(Dispatchers.IO) { Native.upkeep("removeUnused", "{}") }; Say.it(trf("{0} freed.", size(freed.toLongOrNull() ?: 0)), NoticeKind.Done) } })
}

/** Another theme at once, as Apply would: the Themes page is not open, so nothing of it waits. */
private fun useTheme(context: Context, to: ThemeChoice) {
    Themes.discard()
    Themes.want(to)
    Themes.apply(context)
}

/**
 * Every setting back to its default, as on the computer: the login, kept files, playlists, own themes, the Activity address
 * and the bar's and tabs' places stay. With an Undo that puts everything back.
 */
private fun resetAll(context: Context) {
    restoreDefaults({
        val colour = Settings.colour(); val sounds = Settings.sounds(); val joins = PlaybackPrefs.joins.value; val quality = PlaybackPrefs.quality.value
        val automatic = PlaybackPrefs.automatic.value; val presses = PlaybackPrefs.presses.value; val offline = OfflinePrefs.now.value; val car = Car.now.value
        val rules = Upkeep.rules.value; val unplayed = Upkeep.unplayedMonths.value; val detailed = Upkeep.detailedLog.value; val vpn = OfflinePrefs.vpnIsMobile.value
        val wifi = Settings.wifiOnly.value; val lrclib = Settings.lrclib.value; val lyrics = Settings.lyricsSearch.value; val screen = Settings.keepScreenOn.value
        val mb = Settings.cacheMb.value; val outputs = Outputs.all.value.mapValues { it.value.own }
        val theme = Themes.chosen.value; val language = I18n.choice(context)
        val eqOn = Settings.eqOn.value; val eqPreset = Settings.eqPreset.value; val eqGains = Settings.eqGains.toList()
        val bio = Settings.bioServer.value; val wikipedia = Settings.bioWikipedia.value; val pictures = Settings.pictureAudioDb.value
        val fillServer = Settings.fillServer.value; val fillWeb = Settings.fillWeb.value; val ahead = Settings.lyricsAhead.value
        val haptics = Settings.haptics.value
        val label = Settings.localLabel.value; val albums = Settings.homeAlbums.value; val under = Settings.underCover.value; val animated = Settings.animatedCovers.value
        val visualizer = Settings.visualizerKind.value; val sync = LibrarySync.choice.value
        val dock = listOf(Settings.dockItem.value, Settings.dockCorner.value, Settings.dockSize.value, Settings.dockBg.value)
        val back = {
            Settings.setColour(context, colour); Settings.setSounds(context, sounds); PlaybackPrefs.setJoins(context, joins); PlaybackPrefs.setQuality(context, quality)
            PlaybackPrefs.setAutomatic(context, automatic); PlaybackPrefs.setPresses(context, presses); OfflinePrefs.set(context, offline); Car.set(context, car)
            Upkeep.setRules(context, rules); Upkeep.setUnplayed(context, unplayed); Upkeep.setDetailed(context, detailed); OfflinePrefs.setVpnIsMobile(context, vpn)
            Settings.setWifiOnly(context, wifi); Settings.setLrclib(context, lrclib); Settings.setLyricsSearch(context, lyrics); Settings.setKeepScreenOn(context, screen)
            Settings.setCacheMb(context, mb); outputs.forEach { (id, own) -> Outputs.set(context, id, own) }
            useTheme(context, theme); I18n.choose(context, language)
            Settings.eqOn.value = eqOn; Settings.eqPreset.value = eqPreset; eqGains.forEachIndexed { i, g -> Settings.eqGains[i] = g }; Settings.applyEqualizer(context)
            Settings.setLookups(context, bio, wikipedia, pictures); Settings.setFillServer(context, fillServer); Settings.setFillWeb(context, fillWeb); Settings.setLyricsAhead(context, ahead)
            Settings.setHaptics(context, haptics)
            Settings.setLocalLabel(context, label); Settings.setHomeAlbums(context, albums); Settings.setUnderCover(context, under); Settings.setAnimatedCovers(context, animated)
            Settings.setVisualizerKind(context, visualizer); LibrarySync.set(context, sync)
            Settings.dockItem.value = dock[0]; Settings.dockCorner.value = dock[1]; Settings.dockSize.value = dock[2]; Settings.dockBg.value = dock[3]; Settings.saveDock(context)
        }
        back
    }) {
        Settings.setColour(context, ColourChoices()); Settings.setSounds(context, SoundChoices()); PlaybackPrefs.setJoins(context, Joins()); PlaybackPrefs.setQuality(context, Quality())
        PlaybackPrefs.setAutomatic(context, Automatic()); PlaybackPrefs.setPresses(context, Presses()); OfflinePrefs.set(context, OfflineChoices()); Car.set(context, CarChoices())
        Upkeep.setRules(context, Rules()); Upkeep.setUnplayed(context, 0); Upkeep.setDetailed(context, false); OfflinePrefs.setVpnIsMobile(context, false)
        Settings.setWifiOnly(context, true); Settings.setLrclib(context, false); Settings.setLyricsSearch(context, true); Settings.setKeepScreenOn(context, false)
        Settings.setCacheMb(context, 10240); Outputs.all.value.keys.toList().forEach { Outputs.set(context, it, null) }
        useTheme(context, ThemeChoice(own = Themes.chosen.value.own)); I18n.choose(context, "")
        Settings.eqOn.value = false; Settings.eqPreset.value = "Flat"; for (i in Settings.eqGains.indices) Settings.eqGains[i] = 0f; Settings.applyEqualizer(context)
        Settings.setLookups(context, server = true, wikipedia = false, audioDb = false); Settings.setFillServer(context, 0); Settings.setFillWeb(context, 0); Settings.setLyricsAhead(context, false)
        Settings.setHaptics(context, true)
        Settings.setLocalLabel(context, true); Settings.setHomeAlbums(context, HomeAlbums.Classic); Settings.setUnderCover(context, UnderCover.Lyrics); Settings.setAnimatedCovers(context, false)
        Settings.setVisualizerKind(context, 0); LibrarySync.set(context, 1)
        Settings.dockItem.value = 0; Settings.dockCorner.value = 1; Settings.dockSize.value = 1; Settings.dockBg.value = 0; Settings.saveDock(context)
    }
}

@Composable
fun ResetRows() {
    val context = LocalContext.current
    var confirm by remember { mutableStateOf(false) }
    ActionRow(tr("Reset all settings"), tr("Settings go back to their defaults. Your login, kept files, playlists, own themes, Activity address, music folder and bar layout stay."), tr("Reset") to { confirm = true })
    if (confirm) ConfirmDialog(tr("Reset all settings?"), tr("Settings go back to their defaults. Your login, kept files, playlists, own themes, Activity address, music folder and bar layout stay."), tr("Reset"), { confirm = false }) { confirm = false; resetAll(context) }
}
