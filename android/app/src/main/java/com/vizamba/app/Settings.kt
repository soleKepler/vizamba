package com.vizamba.app

import android.content.Context
import androidx.compose.runtime.mutableStateOf

/** The app's few choices, kept on the phone. */
object Settings {
    private const val FILE = "settings"
    val lrclib = mutableStateOf(false)
    /** Who may be asked about an artist: only the user's own server at first. */
    val bioServer = mutableStateOf(true)
    val bioWikipedia = mutableStateOf(false)
    val pictureAudioDb = mutableStateOf(false)
    /** Filling artists after a sync from the server, then from the internet (0 ask, 1 always, 2 never). */
    val fillServer = mutableStateOf(0)
    val fillWeb = mutableStateOf(0)
    val lyricsAhead = mutableStateOf(false)
    /** The step that was running (0 none, 1 server, 2 internet), and the songs without timed lyrics when last offered. */
    val fillRunning = mutableStateOf(0)
    val fillQuietSongs = mutableStateOf(0)
    /** What the running step is about (1 artists, 2 songs). */
    val fillParts = mutableStateOf(0)
    /** The most the song cache may hold, in megabytes (what is kept offline is never removed). */
    val cacheMb = mutableStateOf(2048)

    /** The equalizer: switched on, the preset it came from, and the gain in dB of its ten bands. */
    val eqOn = mutableStateOf(false)
    val eqPreset = mutableStateOf("Flat")
    val eqGains = androidx.compose.runtime.mutableStateListOf(0f, 0f, 0f, 0f, 0f, 0f, 0f, 0f, 0f, 0f)
    val visualizerKind = mutableStateOf(0)

    /** The Activity service's address ("" = none), and the switch that says what is played is shared with it. */
    val activityAddress = mutableStateOf("")
    /** The logins ([loginKey]) that answered the question about mixes. */
    val mixesAsked = mutableStateOf<Set<String>>(emptySet())

    /** "I'll add a server later": the app opens on Local music with no server. */
    val serverLater = mutableStateOf(false)
    /** Whether the phone's own music is listed beside a server's: -1 not asked yet, 0 kept apart, 1 included. */
    val localInclude = androidx.compose.runtime.mutableIntStateOf(-1)
    /** Whether what is only on this phone is marked LOCAL beside a server's library. */
    val localLabel = mutableStateOf(true)
    /** A server has connected once (or "later" was chosen). Some defaults differ between a phone that has been used and a new one. */
    val welcomed = mutableStateOf(true)
    /** Downloads for offline listening and the cover fetch wait for Wi-Fi. */
    val wifiOnly = mutableStateOf(true)
    val dockVisible = mutableStateOf(true)
    val dockItem = mutableStateOf(0)
    val dockCorner = mutableStateOf(1)
    val dockSize = mutableStateOf(1)
    val dockBg = mutableStateOf(0)
    val onlineActivity = mutableStateOf(true)
    val showDevices = mutableStateOf(true)
    val deviceId = mutableStateOf("")
    val deviceName = mutableStateOf("")
    /** The accent glow behind Home's albums and page headers; off saves battery on a slow phone. */
    val gradients = mutableStateOf(true)
    val haptics = mutableStateOf(true)
    /** How the player bar's colour moves: a place in `BarMotions`. */
    val barMotion = mutableStateOf(0)
    /** The player bar's colour: whether it is there, how strong (percent), and whether it moves. */
    val barGlow = mutableStateOf(true)
    val glowStrength = mutableStateOf(100)
    val movingColour = mutableStateOf(true)
    /** Things move to their new place instead of jumping (`Motion.kt`). */
    val animations = mutableStateOf(true)
    /** How Home's most played albums look: a row of cards (the default) or the classic box. Applies at once, outside the colour draft. */
    val homeAlbums = mutableStateOf(HomeAlbums.Classic)
    val underCover = mutableStateOf(UnderCover.Lyrics)
    val animatedCovers = mutableStateOf(false)
    /** Android's animator duration scale, 0 with "remove animations"; read at the start and each time the app comes back. */
    val systemScale = androidx.compose.runtime.mutableFloatStateOf(1f)
    fun readSystemScale(context: Context) {
        systemScale.floatValue = android.provider.Settings.Global.getFloat(context.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
    }
    /** Other sound (`Interruptions`): what another app's media and a notification do, how quiet "quieter" is, and what goes on afterwards. */
    val otherApps = mutableStateOf(0)
    val resumeAfterOther = mutableStateOf(true)
    val atNotification = mutableStateOf(0)
    val quietLevel = mutableStateOf(30)
    val resumeAfterCall = mutableStateOf(true)
    /** The screen stays lit while the full player is open. */
    val keepScreenOn = mutableStateOf(false)
    /** The phone gathers the lyrics of the library in the background so that lyrics can be searched. */
    val lyricsSearch = mutableStateOf(true)

    fun load(context: Context) {
        val prefs = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
        accentFromCover.value = prefs.getBoolean("accentFromCover", true)
        Themes.load(context)
        lrclib.value = prefs.getBoolean("lrclib", false)
        bioServer.value = prefs.getBoolean("bioServer", true)
        bioWikipedia.value = prefs.getBoolean("bioWikipedia", false)
        pictureAudioDb.value = prefs.getBoolean("pictureAudioDb", false)
        fillServer.value = prefs.getInt("fillServer", 0).coerceIn(0, 2)
        fillWeb.value = prefs.getInt("fillWeb", 0).coerceIn(0, 2)
        lyricsAhead.value = prefs.getBoolean("lyricsAhead", false)
        fillRunning.value = prefs.getInt("fillRunning", 0)
        fillQuietSongs.value = prefs.getInt("fillQuietSongs", 0)
        fillParts.value = prefs.getInt("fillParts", 0)
        cacheMb.value = prefs.getInt("cacheMb", 2048)
        eqOn.value = prefs.getBoolean("eqOn", false)
        eqPreset.value = prefs.getString("eqPreset", "Flat") ?: "Flat"
        prefs.getString("eqGains", null)?.split(",")?.mapNotNull { it.toFloatOrNull() }?.takeIf { it.size == 10 }?.forEachIndexed { i, g -> eqGains[i] = g }
        visualizerKind.value = prefs.getInt("visualizer", 0)
        activityAddress.value = prefs.getString("activityAddress", "") ?: ""
        showDevices.value = prefs.getBoolean("showDevices", true)
        mixesAsked.value = prefs.getStringSet("mixesAskedFor", null)?.toSet() ?: emptySet()
        // Before, one answer was kept for the phone: it counts for the login in use then.
        if (mixesAsked.value.isEmpty() && prefs.getBoolean("mixesAsked", false)) runCatching { Credentials(context).load() }.getOrNull()?.let { setMixesAsked(context, loginKey(it.user, it.url)) }
        deviceName.value = prefs.getString("deviceName", "") ?: ""
        deviceId.value = prefs.getString("deviceId", null) ?: java.util.UUID.randomUUID().toString().replace("-", "").take(24).also { prefs.edit().putString("deviceId", it).apply() }
        serverLater.value = prefs.getBoolean("serverLater", false)
        localInclude.intValue = prefs.getInt("localInclude", -1)
        localLabel.value = prefs.getBoolean("localLabel", true)
        // A phone that already has a login (before this existed) has seen the first screen.
        welcomed.value = if (prefs.contains("welcomed")) prefs.getBoolean("welcomed", true) else (Credentials(context).load() != null || serverLater.value)
        wifiOnly.value = prefs.getBoolean("wifiOnly", true)
        dockVisible.value = prefs.getBoolean("dockVisible", true)
        dockItem.value = prefs.getInt("dockItem", 0)
        dockCorner.value = prefs.getInt("dockCorner", 1)
        dockSize.value = prefs.getInt("dockSize", 1)
        dockBg.value = prefs.getInt("dockBg", 0)
        onlineActivity.value = prefs.getBoolean("onlineActivity", true)
        gradients.value = prefs.getBoolean("gradients", true)
        haptics.value = prefs.getBoolean("haptics", true)
        barMotion.value = prefs.getInt("barMotion", 0).coerceIn(0, BarMotions.size - 1)
        // Before the player bar had its own switch, Gradients switched it too: it starts as that was.
        barGlow.value = prefs.getBoolean("barGlow", gradients.value)
        glowStrength.value = prefs.getInt("glowStrength", 100).coerceIn(Se.Glow.StrengthLeast, Se.Glow.StrengthMost)
        movingColour.value = prefs.getBoolean("movingColour", true)
        animations.value = prefs.getBoolean("animations", true)
        homeAlbums.value = homeAlbumsOf(prefs.getString("homeAlbums", null))
        underCover.value = underCoverOf(prefs.getString("underCover", null))
        animatedCovers.value = prefs.getBoolean("animatedCovers", false)
        readSystemScale(context)
        keepScreenOn.value = prefs.getBoolean("keepScreenOn", false)
        otherApps.value = prefs.getInt("otherApps", 0).coerceIn(0, 2)
        resumeAfterOther.value = prefs.getBoolean("resumeAfterOther", true)
        atNotification.value = prefs.getInt("atNotification", 0).coerceIn(0, 2)
        quietLevel.value = prefs.getInt("quietLevel", 30).coerceIn(Se.Interrupt.QuietLeast, Se.Interrupt.QuietMost)
        resumeAfterCall.value = prefs.getBoolean("resumeAfterCall", true)
        PlaybackPrefs.load(context, welcomed.value)
        Outputs.load(context)
        OfflinePrefs.load(context)
        Car.load(context)
        Upkeep.load(context)
        LibrarySync.load(context)
        lyricsSearch.value = prefs.getBoolean("lyricsSearch", true)
        Recents.load(context)
        BarLayout.load(context)
        LibraryTabs.load(context)
    }

    private fun keep(context: Context, change: android.content.SharedPreferences.Editor.() -> Unit) = context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().apply(change).apply()
    fun setFillServer(context: Context, n: Int) { fillServer.value = n; keep(context) { putInt("fillServer", n) } }
    fun setFillWeb(context: Context, n: Int) { fillWeb.value = n; keep(context) { putInt("fillWeb", n) } }
    fun setMixesAsked(context: Context, login: String) { mixesAsked.value += login; keep(context) { putStringSet("mixesAskedFor", mixesAsked.value) } }
    fun setLyricsAhead(context: Context, on: Boolean) { lyricsAhead.value = on; keep(context) { putBoolean("lyricsAhead", on) } }
    fun setFillRunning(context: Context, n: Int) { fillRunning.value = n; keep(context) { putInt("fillRunning", n) } }
    fun setFillQuietSongs(context: Context, n: Int) { fillQuietSongs.value = n; keep(context) { putInt("fillQuietSongs", n) } }
    fun setFillParts(context: Context, n: Int) { fillParts.value = n; keep(context) { putInt("fillParts", n) } }

    fun setLookups(context: Context, server: Boolean = bioServer.value, wikipedia: Boolean = bioWikipedia.value, audioDb: Boolean = pictureAudioDb.value) {
        bioServer.value = server
        bioWikipedia.value = wikipedia
        pictureAudioDb.value = audioDb
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putBoolean("bioServer", server).putBoolean("bioWikipedia", wikipedia).putBoolean("pictureAudioDb", audioDb).apply()
        Filling.sourcesChanged(context)
    }

    fun setLrclib(context: Context, on: Boolean) {
        lrclib.value = on
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putBoolean("lrclib", on).apply()
        Filling.sourcesChanged(context)
    }

    fun setCacheMb(context: Context, mb: Int) {
        cacheMb.value = mb
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putInt("cacheMb", mb).apply()
        Native.cache("limit", mb * 1024L * 1024L)
    }

    /** Saves the equalizer and gives it to the engine. */
    fun applyEqualizer(context: Context) {
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit()
            .putBoolean("eqOn", eqOn.value).putString("eqPreset", eqPreset.value).putString("eqGains", eqGains.joinToString(",")).apply()
        // The output in use may have bands of its own.
        runCatching { Outputs.inForce().let { Native.setEqualizer(it.eqOn, it.eqGains.toFloatArray()) } }
        Widgets.update(context, Widgets.Kind.Eq)
    }

    fun setVisualizerKind(context: Context, kind: Int) {
        visualizerKind.value = kind
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putInt("visualizer", kind).apply()
    }

    fun setDevices(context: Context, shown: Boolean, name: String) {
        showDevices.value = shown
        deviceName.value = name
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putBoolean("showDevices", shown).putString("deviceName", name).apply()
    }

    fun setActivity(context: Context, address: String, on: Boolean) {
        val switched = on != onlineActivity.value
        activityAddress.value = address
        onlineActivity.value = on
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putString("activityAddress", address).putBoolean("onlineActivity", on).apply()
        if (switched) Activity.shareSwitched(on)
    }

    fun saveDock(context: Context) {
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit()
            .putBoolean("dockVisible", dockVisible.value).putInt("dockItem", dockItem.value).putInt("dockCorner", dockCorner.value)
            .putInt("dockSize", dockSize.value).putInt("dockBg", dockBg.value).apply()
    }

    fun setServerLater(context: Context, on: Boolean) {
        serverLater.value = on
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putBoolean("serverLater", on).apply()
    }

    fun setLocalLabel(context: Context, on: Boolean) {
        localLabel.value = on
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putBoolean("localLabel", on).apply()
    }

    fun setLocalInclude(context: Context, on: Boolean) {
        localInclude.intValue = if (on) 1 else 0
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putInt("localInclude", localInclude.intValue).apply()
    }

    fun setHaptics(context: Context, on: Boolean) {
        haptics.value = on
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putBoolean("haptics", on).apply()
    }

    /** The version that ran last, when this one is newer than it: said once. An install that never noted one says nothing. */
    fun updatedTo(context: Context, version: String): Boolean {
        val prefs = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
        val ran = prefs.getString("ranVersion", "").orEmpty()
        if (ran == version) return false
        prefs.edit().putString("ranVersion", version).apply()
        return ran.isNotEmpty()
    }

    fun setGradients(context: Context, on: Boolean) {
        gradients.value = on
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putBoolean("gradients", on).apply()
    }

    fun setUnderCover(context: Context, what: UnderCover) {
        underCover.value = what
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putString("underCover", what.stored).apply()
    }

    fun setHomeAlbums(context: Context, look: HomeAlbums) {
        homeAlbums.value = look
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putString("homeAlbums", look.stored).apply()
    }

    fun setAnimatedCovers(context: Context, on: Boolean) {
        animatedCovers.value = on
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putBoolean("animatedCovers", on).apply()
    }

    /** The accent follows the cover of the playing song; off, it is the theme's. */
    val accentFromCover = mutableStateOf(true)

    fun colour() = ColourChoices(barGlow.value, glowStrength.value, barMotion.value, movingColour.value, gradients.value, dockVisible.value, accentFromCover.value, animations.value)

    fun setColour(context: Context, c: ColourChoices) {
        barGlow.value = c.barGlow
        glowStrength.value = c.strength.coerceIn(Se.Glow.StrengthLeast, Se.Glow.StrengthMost)
        barMotion.value = c.motion.coerceIn(0, BarMotions.size - 1)
        movingColour.value = c.moving
        gradients.value = c.pages
        dockVisible.value = c.shortcut
        accentFromCover.value = c.fromCover
        animations.value = c.animations
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit()
            .putBoolean("barGlow", c.barGlow).putInt("glowStrength", glowStrength.value).putInt("barMotion", barMotion.value)
            .putBoolean("movingColour", c.moving).putBoolean("gradients", c.pages).putBoolean("accentFromCover", c.fromCover).putBoolean("animations", c.animations).apply()
        saveDock(context)
    }

    fun sounds() = SoundChoices(otherApps.value, resumeAfterOther.value, atNotification.value, quietLevel.value, resumeAfterCall.value)

    fun setSounds(context: Context, c: SoundChoices) {
        otherApps.value = c.otherApps
        resumeAfterOther.value = c.resumeAfterOther
        atNotification.value = c.atNotification
        quietLevel.value = c.quietLevel.coerceIn(Se.Interrupt.QuietLeast, Se.Interrupt.QuietMost)
        resumeAfterCall.value = c.resumeAfterCall
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putInt("otherApps", c.otherApps).putBoolean("resumeAfterOther", c.resumeAfterOther)
            .putInt("atNotification", c.atNotification).putInt("quietLevel", quietLevel.value).putBoolean("resumeAfterCall", c.resumeAfterCall).apply()
    }

    fun setKeepScreenOn(context: Context, on: Boolean) {
        keepScreenOn.value = on
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putBoolean("keepScreenOn", on).apply()
    }

    fun setWifiOnly(context: Context, on: Boolean) {
        wifiOnly.value = on
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putBoolean("wifiOnly", on).apply()
    }

    /** Whose library is on the phone (user and server, never the password), for when the stored login cannot be opened. */
    fun libraryOf(context: Context): String? = context.getSharedPreferences(FILE, Context.MODE_PRIVATE).getString("libraryOf", null)
    fun setLibraryOf(context: Context, login: String) = keep(context) { putString("libraryOf", login) }

    fun setWelcomed(context: Context) {
        welcomed.value = true
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putBoolean("welcomed", true).apply()
    }

    fun setLyricsSearch(context: Context, on: Boolean) {
        lyricsSearch.value = on
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putBoolean("lyricsSearch", on).apply()
    }
}

enum class HomeAlbums(val stored: String) { Cards("cards"), Classic("classic") }

/** What was stored: Classic only when that was chosen, so a phone from before the choice, one that stored "fanned" (the earlier name of Cards) or an unknown name gets Cards. */
fun homeAlbumsOf(stored: String?): HomeAlbums = HomeAlbums.values().firstOrNull { it.stored.equals(stored, ignoreCase = true) } ?: if (stored.equals("fanned", ignoreCase = true)) HomeAlbums.Cards else HomeAlbums.Classic

/** The choices of Appearance > Colour and motion, with their defaults. */
data class ColourChoices(val barGlow: Boolean = true, val strength: Int = 100, val motion: Int = 0, val moving: Boolean = true, val pages: Boolean = true, val shortcut: Boolean = true, val fromCover: Boolean = true, val animations: Boolean = true)

/** The choices of Playback > Other sounds and calls, with their defaults. */
data class SoundChoices(val otherApps: Int = 0, val resumeAfterOther: Boolean = true, val atNotification: Int = 0, val quietLevel: Int = 30, val resumeAfterCall: Boolean = true)
