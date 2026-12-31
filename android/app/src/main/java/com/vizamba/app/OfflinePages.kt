package com.vizamba.app

import androidx.compose.ui.Modifier
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.background
import android.content.Context
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The choices of the Kept offline pages that came with them, with their defaults. */
data class OfflineChoices(
    val playbackMb: Int = 512,
    val atOnce: Int = 2,
    val mainOnly: Boolean = true,
    val nextWifi: Int = 1,
    val nextMobile: Int = 1,
    val firstOfList: Boolean = false,
    val keepCovers: Boolean = true,
    val coversWifi: Boolean = true,
    /** The full player shows the original picture; every other cover keeps its own smaller size. */
    val originalCover: Boolean = true,
)

object OfflinePrefs {
    val now = mutableStateOf(OfflineChoices())
    /** 0: the phone's own storage, 1: the memory card. */
    val place = mutableStateOf(0)
    /** A VPN connection counts as mobile data (Advanced > Network). */
    val vpnIsMobile = mutableStateOf(false)

    private fun prefs(context: Context) = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    fun load(context: Context) {
        val p = prefs(context)
        // A new install keeps more recently played songs; a phone that has the app keeps what it had.
        if (!p.contains("cacheMb")) p.edit().putInt("cacheMb", if (Settings.welcomed.value) 2048 else NEW_CACHE_MB).apply()
        Settings.cacheMb.value = p.getInt("cacheMb", 2048)
        now.value = OfflineChoices(
            p.getInt("playbackMb", 512), p.getInt("atOnce", 2).coerceIn(1, 6), p.getBoolean("mainOnly", true),
            p.getInt("nextWifi", 1).coerceIn(1, 5), p.getInt("nextMobile", 1).coerceIn(1, 5), p.getBoolean("firstOfList", false),
            p.getBoolean("keepCovers", true), p.getBoolean("coversWifi", true), p.getBoolean("originalCover", true),
        )
        // The engine is told at every start, not only when a choice is changed.
        runCatching {
            Native.cache("atOnce", now.value.atOnce.toLong())
            Native.cache("limit", Settings.cacheMb.value * 1024L * 1024L)
        }
        // "Full-size covers" (gone 2026-12-30) kept large pictures under the lists' names: they are fetched again, small.
        if (p.getBoolean("fullCovers", false)) { p.edit().remove("fullCovers").apply(); clearCovers(context) }
        place.value = p.getInt("songPlace", 0)
        vpnIsMobile.value = p.getBoolean("vpnIsMobile", false)
    }

    fun set(context: Context, c: OfflineChoices) {
        now.value = c
        prefs(context).edit().putInt("playbackMb", c.playbackMb).putInt("atOnce", c.atOnce).putBoolean("mainOnly", c.mainOnly).putInt("nextWifi", c.nextWifi)
            .putInt("nextMobile", c.nextMobile).putBoolean("firstOfList", c.firstOfList).putBoolean("keepCovers", c.keepCovers).putBoolean("coversWifi", c.coversWifi).putBoolean("originalCover", c.originalCover).apply()
        runCatching { Native.cache("atOnce", c.atOnce.toLong()) }
        Net.changed()
    }

    fun setVpnIsMobile(context: Context, on: Boolean) {
        vpnIsMobile.value = on
        prefs(context).edit().putBoolean("vpnIsMobile", on).apply()
        Net.changed()
    }

    /** The folder for a place; the phone's own storage when there is no card. */
    fun folder(context: Context, place: Int): File = context.getExternalFilesDirs(null).getOrNull(1)?.takeIf { place == 1 }?.resolve("songs") ?: context.filesDir.resolve("cache")

    fun hasCard(context: Context) = context.getExternalFilesDirs(null).getOrNull(1) != null

    /** Told before connecting, so songs are looked for where they were put. */
    fun tellFolder(context: Context) {
        prefs(context).getInt("songPlace", 0).let { Native.setSongDir(folder(context, it).absolutePath, 0) }
    }

    fun move(context: Context, to: Int, onlyKept: Boolean): String {
        val problem = Native.setSongDir(folder(context, to).absolutePath, if (onlyKept) 2 else 1)
        if (problem.isEmpty()) {
            place.value = to
            prefs(context).edit().putInt("songPlace", to).apply()
        }
        return problem
    }

    fun clearCovers(context: Context) {
        coil.Coil.imageLoader(context).let { it.diskCache?.clear(); it.memoryCache?.clear() }
        LargeCovers.loader(context).diskCache?.clear()
    }

    private const val NEW_CACHE_MB = 10_240
}

/** "First song of a list you open": fetched before play is pressed. */
@Composable
fun FetchFirst(song: Song?) {
    androidx.compose.runtime.LaunchedEffect(song?.id) {
        if (song != null && OfflinePrefs.now.value.firstOfList) withContext(Dispatchers.IO) { Native.loadAhead(song.id, OfflinePrefs.now.value.playbackMb.toLong()) }
    }
}

private val CacheRooms = listOf(512, 1024, 2048, 5120, 10240, 20480, 51200)
private val PlaybackRooms = listOf(256, 512, 1024, 2048)
private fun room(mb: Int) = if (mb >= 1024) "${mb / 1024} GB" else "$mb MB"
private fun nearest(list: List<Int>, value: Int) = list.indexOfFirst { it >= value }.let { if (it < 0) list.lastIndex else it }

@Composable
fun StorageRows() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val c = OfflinePrefs.now.value
    var moveTo by remember { mutableStateOf<Int?>(null) }
    val places = listOf(tr("Phone storage"), tr("Memory card"))
    ChoiceRow(tr("Where songs are kept"), null, OfflinePrefs.place.value, places, enabled = OfflinePrefs.hasCard(context), why = tr("This phone has no memory card.")) { if (it != OfflinePrefs.place.value) moveTo = it }
    moveTo?.let { to ->
        fun go(onlyKept: Boolean) {
            moveTo = null
            Say.it(tr("Moving the songs…"))
            scope.launch(Dispatchers.IO) {
                val problem = OfflinePrefs.move(context, to, onlyKept)
                Offline.reload()
                if (problem.isEmpty()) Say.it(tr("The songs are in their new place."), NoticeKind.Done) else Say.it(problem, NoticeKind.Problem)
            }
        }
        ActionRow(trf("Keep songs in {0}?", places[to]), tr("Move everything that is downloaded, or only the songs you keep offline (the rest is fetched again when wanted)."), tr("Move everything") to { go(false) }, tr("Only kept songs") to { go(true) }, tr("Cancel") to { moveTo = null })
    }
    StorageBar()
    val mb = Settings.cacheMb.value
    ChoiceRow(tr("Space for recently played"), tr("Finished songs you may play again; the ones played longest ago go first. Songs kept offline are never removed."), nearest(CacheRooms, mb), CacheRooms.map(::room)) { Settings.setCacheMb(context, CacheRooms[it]) }
    ChoiceRow(tr("Space for playback"), tr("The playing song and those loaded ahead: nothing more is loaded ahead once it is full."), nearest(PlaybackRooms, c.playbackMb), PlaybackRooms.map(::room)) { OfflinePrefs.set(context, c.copy(playbackMb = PlaybackRooms[it])) }
    ActionRow(tr("Recently played songs"), trf("Songs on this phone: {0} MB", "%.0f".format(Offline.cacheBytes.value / 1_048_576.0)), tr("Clear") to { scope.launch(Dispatchers.IO) { Native.cache("clear", 0); Offline.reload(); Say.it(tr("Songs that are not kept were removed.")) } })
}

/** How full the storage that holds the songs is: Vizamba's songs, everything else, and what is free. */
@Composable
private fun StorageBar() {
    val context = LocalContext.current
    val place = OfflinePrefs.place.value
    val ours = Offline.cacheBytes.value
    val (total, free) = remember(place, ours) { OfflinePrefs.folder(context, place).let { it.totalSpace to it.usableSpace } }
    if (total <= 0L) return
    val mine = (ours.toFloat() / total).coerceIn(0f, 1f)
    val other = ((total - free - ours).toFloat() / total).coerceIn(0f, 1f - mine)
    Column(verticalArrangement = Arrangement.spacedBy(Se.xs)) {
        Row(Modifier.fillMaxWidth().height(Se.xs).clip(Se.Soft).background(Se.Track)) {
            // However little it is, Vizamba's share is at least a sliver that can be seen.
            if (ours > 0L) Box(Modifier.weight(maxOf(mine, 0.01f)).fillMaxHeight().background(Se.Accent))
            if (other > 0f) Box(Modifier.weight(other).fillMaxHeight().background(Se.Strong))
            if (1f - mine - other > 0.001f) Spacer(Modifier.weight(1f - mine - other))
        }
        Text(trf("Vizamba's songs: {0} MB · free: {1} GB", "%.0f".format(ours / 1_048_576.0), "%.1f".format(free / 1_073_741_824.0)), style = Se.Caption)
    }
}

@Composable
fun DownloadRows() {
    val context = LocalContext.current
    val c = OfflinePrefs.now.value
    val q = PlaybackPrefs.quality.value
    QualityChoice(tr("Quality of saved files"), tr("For songs kept offline, apart from the streaming quality. Changing it fetches them again."), q.kept, q.keptCustom) { k, custom -> PlaybackPrefs.setQuality(context, q.copy(kept = k, keptCustom = custom)) }
    NumberRow(tr("Downloads at once"), null, c.atOnce, 1..6, 1, "", default = OfflineChoices().atOnce) { OfflinePrefs.set(context, c.copy(atOnce = it)) }
    SwitchRow(tr("Downloads on Wi-Fi only"), Settings.wifiOnly.value, tr("Kept songs and covers wait for Wi-Fi instead of using mobile data.")) { Settings.setWifiOnly(context, it) }
    SwitchRow(tr("Only the main connection counts"), c.mainOnly, tr("Wi-Fi counts only while it is the connection in use.")) { OfflinePrefs.set(context, c.copy(mainOnly = it)) }
}

@Composable
fun AheadRows() {
    val context = LocalContext.current
    val c = OfflinePrefs.now.value
    NumberRow(tr("Next songs on Wi-Fi"), tr("How many of the coming songs are fetched while one plays."), c.nextWifi, 1..5, 1, "", default = OfflineChoices().nextWifi) { OfflinePrefs.set(context, c.copy(nextWifi = it)) }
    NumberRow(tr("Next songs on mobile data"), null, c.nextMobile, 1..5, 1, "", default = OfflineChoices().nextMobile) { OfflinePrefs.set(context, c.copy(nextMobile = it)) }
    SwitchRow(tr("First song of a list you open"), c.firstOfList, tr("Fetched as soon as you open an album or playlist, so it starts at once.")) { OfflinePrefs.set(context, c.copy(firstOfList = it)) }
}

@Composable
fun ImageRows() {
    val context = LocalContext.current
    val c = OfflinePrefs.now.value
    SwitchRow(tr("Keep covers on this phone"), c.keepCovers, tr("Off: covers are fetched again after Vizamba has been closed.")) { OfflinePrefs.set(context, c.copy(keepCovers = it)); if (!it) OfflinePrefs.clearCovers(context) }
    SwitchRow(tr("Medium covers on mobile data"), c.coversWifi, tr("On mobile data covers come in medium size and are not fetched ahead.")) { OfflinePrefs.set(context, c.copy(coversWifi = it)) }
    SwitchRow(tr("Original cover in the player"), c.originalCover, tr("The large cover of the song is the picture as your server keeps it. Lists use small ones, so they stay fast.")) { OfflinePrefs.set(context, c.copy(originalCover = it)) }
}
