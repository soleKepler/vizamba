package com.vizamba.app

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

enum class Group(val title: () -> String) { Music({ tr("Music") }), Look({ tr("Look") }), App({ tr("App") }) }

enum class Category(val group: Group, val icon: Char, val title: () -> String, val line: () -> String) {
    Playback(Group.Music, Ph.SLIDERS_HORIZONTAL, { tr("Playback") }, { tr("Sound and what happens by itself") }),
    Server(Group.Music, Ph.PLUGS_CONNECTED, { tr("Server") }, { tr("Connection, sign-in codes and your devices") }),
    MusicSources(Group.Music, Ph.DATABASE, { tr("Music sources") }, { tr("Library sync, offline files and music on this phone") }),
    Offline(Group.Music, Ph.DOWNLOAD_SIMPLE, { tr("Kept offline") }, { tr("Room for songs and how they are downloaded") }),
    Library(Group.Music, Ph.BOOKS, { tr("Library") }, { tr("Searching in lyrics") }),
    Appearance(Group.Look, Ph.PALETTE, { tr("Appearance") }, { tr("Language, themes, colour and motion") }),
    Screen(Group.Look, Ph.SUN, { tr("Screen") }, { tr("The display and haptic feedback") }),
    Edit(Group.Look, Ph.PENCIL_SIMPLE, { tr("Edit mode") }, { tr("The bar at the bottom and the Library's shelves") }),
    Online(Group.App, Ph.GLOBE, { tr("Online") }, { tr("Activity and lookups on the internet") }),
    Updates(Group.App, Ph.ARROWS_CLOCKWISE, { tr("Updates") }, { tr("New versions of Vizamba") }),
    Advanced(Group.App, Ph.WRENCH, { tr("Advanced") }, { tr("Logs, clean-up and starting over") }),
    Changelog(Group.App, Ph.NEWSPAPER, { tr("Changelog") }, { tr("What is new in this version") }),
    Support(Group.App, Ph.HEART, { tr("Support Vizamba") }, { tr("Sponsor its development") }),
}

/** The pages inside a category. */
enum class SubPage(val category: Category, val icon: Char, val title: () -> String, val line: () -> String) {
    Transitions(Category.Playback, Ph.INTERSECT, { tr("Transitions") }, { tr("Pauses, fades and overlaps between songs") }),
    Outputs(Category.Playback, Ph.SPEAKER_HIFI, { tr("Outputs") }, { tr("Own settings for headphones, speakers and other outputs") }),
    SoundQuality(Category.Playback, Ph.WAVEFORM, { tr("Sound quality") }, { tr("Loudness levelling and streaming quality") }),
    AutoActions(Category.Playback, Ph.MAGIC_WAND, { tr("Automatic actions") }, { tr("What Vizamba does by itself") }),
    OtherSounds(Category.Playback, Ph.BELL_RINGING, { tr("Other sounds and calls") }, { tr("Videos, notifications and phone calls") }),
    Headset(Category.Playback, Ph.HEADSET, { tr("Headset buttons") }, { tr("What presses of the headset's button do") }),
    AndroidAuto(Category.Playback, Ph.CAR_PROFILE, { tr("Android Auto") }, { tr("What the car shows and does") }),
    Connection(Category.Server, Ph.LINK, { tr("Connection") }, { tr("Your server and login") }),
    SignCode(Category.Server, Ph.QR_CODE, { tr("Sign in with a code") }, { tr("Pass a login between your computer and phone") }),
    Devices(Category.Server, Ph.DEVICES, { tr("Your devices") }, { tr("Move music between your own devices") }),
    LibrarySync(Category.MusicSources, Ph.CLOUD_CHECK, { tr("Library sync") }, { tr("Fetching your library from the server") }),
    OfflineFiles(Category.MusicSources, Ph.FILES, { tr("Offline files") }, { tr("What is kept to play without the server") }),
    LocalMusic(Category.MusicSources, Ph.FOLDER_OPEN, { tr("Local music") }, { tr("Music files on this phone") }),
    Language(Category.Appearance, Ph.TRANSLATE, { tr("Language") }, { tr("The language of every word") }),
    Themes(Category.Appearance, Ph.SWATCHES, { tr("Themes") }, { tr("Colours, fonts and your own themes") }),
    Colour(Category.Appearance, Ph.SPARKLE, { tr("Colour and motion") }, { tr("Glows, the player bar and the widget shortcut") }),
    Activity(Category.Online, Ph.PULSE, { tr("Activity") }, { tr("What others see, and the Activity service") }),
    Lookups(Category.Online, Ph.CLOUD_ARROW_DOWN, { tr("Information lookups") }, { tr("Biographies, pictures and lyrics") }),
    Storage(Category.Offline, Ph.HARD_DRIVES, { tr("Storage") }, { tr("The room songs may take on this phone") }),
    Diagnostics(Category.Advanced, Ph.BUG, { tr("Diagnostics") }, { tr("Logs for finding problems") }),
    Network(Category.Advanced, Ph.WIFI_HIGH, { tr("Network") }, { tr("What counts as mobile data") }),
    Cleanup(Category.Advanced, Ph.BROOM, { tr("Clean-up") }, { tr("Free the room taken by pictures and files") }),
    Reset(Category.Advanced, Ph.ARROW_COUNTER_CLOCKWISE, { tr("Reset") }, { tr("Start over with the defaults") }),
    Downloads(Category.Offline, Ph.ARROW_LINE_DOWN, { tr("Downloads") }, { tr("Quality of kept songs and when they download") }),
    Ahead(Category.Offline, Ph.HOURGLASS_SIMPLE, { tr("Loading ahead") }, { tr("What is fetched before it is needed") }),
    Images(Category.Offline, Ph.IMAGES, { tr("Images") }, { tr("Covers on this phone") }),
}

@Composable
fun SettingsScreen(onSync: () -> Unit, onDisconnect: (Boolean) -> Unit, openEqualizer: () -> Unit, openLocal: () -> Unit, editTabs: () -> Unit, back: () -> Unit) {
    val context = LocalContext.current
    // Where in the settings we are: the list ("" ), a category, or a page inside one.
    var category by rememberSaveable { mutableStateOf("") }
    var page by rememberSaveable { mutableStateOf("") }
    // The output whose page is open ("": the list).
    var output by rememberSaveable { mutableStateOf("") }
    // The page behind a Show all of Offline files: "kept" or "playlists" ("": none).
    var more by rememberSaveable { mutableStateOf("") }
    // What is typed in the search above the categories.
    var query by rememberSaveable { mutableStateOf("") }
    // The first list is found where it was left when a category closes.
    val first = androidx.compose.foundation.rememberScrollState()
    val cat = Category.values().firstOrNull { it.name == category }
    val sub = SubPage.values().firstOrNull { it.name == page }
    val up: () -> Unit = { Leaving.attempt(context) { if (more.isNotEmpty()) more = "" else if (output.isNotEmpty()) output = "" else if (page.isNotEmpty()) page = "" else category = "" } }
    // The page on screen, for the ways out that must wait while its choices do.
    androidx.compose.runtime.DisposableEffect(sub, output, more) {
        Leaving.shown.value = sub.takeIf { output.isEmpty() && more.isEmpty() }
        onDispose { Leaving.shown.value = null }
    }
    val waiting = Leaving.waits()
    androidx.compose.runtime.LaunchedEffect(waiting) { if (!waiting) Leaving.settled() }
    // In Edit mode Back leaves it first (this page's own handler would otherwise come before the frame's).
    BackHandler(enabled = !BarLayout.editing.value && (category.isNotEmpty() || query.isNotEmpty())) { if (category.isNotEmpty()) up() else query = "" }
    Box(Modifier.fillMaxSize().arriving("$category|$page|$output|$more", page = true)) {
    when {
        more == "kept" -> SettingsPage(tr("Kept offline"), up) { OfflineRows(Int.MAX_VALUE, null) }
        more == "playlists" -> SettingsPage(tr("Keep chosen playlists"), up) { AllKeptPlaylists() }
        output.isNotEmpty() -> SettingsPage(tr("Outputs"), up, restore = { restoreDefaults({ val own = com.vizamba.app.Outputs.all.value[output]?.own; { com.vizamba.app.Outputs.set(context, output, own) } }) { com.vizamba.app.Outputs.set(context, output, null) } }) { OutputRows(output) }
        sub != null -> SubContent(sub, up, onSync, onDisconnect, openEqualizer, openLocal, { more = it }) { output = it }
        cat == Category.Library -> SettingsPage(cat.title(), up) { LibraryRows() }
        cat == Category.Screen -> ScreenPage(up)
        cat == Category.Edit -> EditPage(up, editTabs)
        cat == Category.Updates -> SettingsPage(cat.title(), up) { UpdateRows() }
        cat == Category.Changelog -> ChangelogPage(up)
        cat == Category.Support -> SettingsPage(cat.title(), up) { SupportRows() }
        cat != null -> SettingsPage(cat.title(), up) { SubPage.values().filter { it.category == cat }.forEach { s -> LinkRow(s.icon, s.title(), s.line()) { page = s.name } } }
        else -> SettingsPage(tr("Settings"), back, scroll = first) {
            Column(Modifier.apart()) { SettingsSearchField(query) { query = it } }
            if (query.isNotBlank()) {
                Column(Modifier.apart()) { SettingsResults(query, { query = "" }) { c, s -> category = c.name; page = s?.name ?: ""; query = "" } }
                return@SettingsPage
            }
            BatteryNotice()
            settingsCategories().groupBy { it.group }.forEach { (group, inside) ->
                GroupLabel(group.title())
                inside.forEach { c -> LinkRow(c.icon, c.title(), categoryValue(c) ?: c.line(), lead = true) { category = c.name } }
            }
        }
    }
    }
}

/** What a category is set to now, for its card; null where no single value says it (then the card says what it holds). */
@Composable
private fun categoryValue(c: Category): String? {
    val context = LocalContext.current
    return when (c) {
        Category.Server -> remember { Credentials(context).load()?.url }
        Category.MusicSources -> remember { com.vizamba.app.Library.counts()?.songs }?.let { count(it, "song") }
        Category.Appearance -> tr(com.vizamba.app.Themes.shown().style.title) + " · " + when (I18n.language) { "tr" -> "Türkçe"; "es" -> "Español"; else -> "English" }
        Category.Offline -> trf("Songs on this phone: {0} MB", "%.0f".format(Offline.cacheBytes.value / 1_048_576.0))
        Category.Updates -> trf("Vizamba {0}", Updater.currentVersion(context))
        else -> null
    }
}

@Composable
private fun SubContent(sub: SubPage, back: () -> Unit, onSync: () -> Unit, onDisconnect: (Boolean) -> Unit, openEqualizer: () -> Unit, openLocal: () -> Unit, openMore: (String) -> Unit, openOutput: (String) -> Unit) {
    val context = LocalContext.current
    val restore: (() -> Unit)? = when (sub) {
        SubPage.Devices -> ({
            restoreDefaults({ val shown = Settings.showDevices.value; val name = Settings.deviceName.value; { Settings.setDevices(context, shown, name) } }) { Settings.setDevices(context, true, "") }
        })
        SubPage.Storage -> ({ restoreDefaults({ val now = OfflinePrefs.now.value; val mb = Settings.cacheMb.value; { OfflinePrefs.set(context, now); Settings.setCacheMb(context, mb) } }) { OfflinePrefs.set(context, OfflinePrefs.now.value.copy(playbackMb = 512)); Settings.setCacheMb(context, 10240) } })
        SubPage.Downloads -> ({
            restoreDefaults({ val now = OfflinePrefs.now.value; val q = PlaybackPrefs.quality.value; val wifi = Settings.wifiOnly.value; { OfflinePrefs.set(context, now); PlaybackPrefs.setQuality(context, q); Settings.setWifiOnly(context, wifi) } }) {
                OfflinePrefs.set(context, OfflinePrefs.now.value.copy(atOnce = 2, mainOnly = true)); PlaybackPrefs.setQuality(context, PlaybackPrefs.quality.value.copy(kept = 0, keptCustom = false)); Settings.setWifiOnly(context, true)
            }
        })
        SubPage.Lookups -> ({
            restoreDefaults({
                val server = Settings.bioServer.value; val wikipedia = Settings.bioWikipedia.value; val pictures = Settings.pictureAudioDb.value; val lrclib = Settings.lrclib.value
                val fill = Settings.fillServer.value; val web = Settings.fillWeb.value; val ahead = Settings.lyricsAhead.value
                { Settings.setLookups(context, server, wikipedia, pictures); Settings.setLrclib(context, lrclib); Settings.setFillServer(context, fill); Settings.setFillWeb(context, web); Settings.setLyricsAhead(context, ahead) }
            }) {
                Settings.setLookups(context, server = true, wikipedia = false, audioDb = false); Settings.setLrclib(context, false)
                Settings.setFillServer(context, 0); Settings.setFillWeb(context, 0); Settings.setLyricsAhead(context, false)
            }
        })
        SubPage.Ahead -> ({ restoreDefaults({ val now = OfflinePrefs.now.value; { OfflinePrefs.set(context, now) } }) { OfflinePrefs.set(context, OfflinePrefs.now.value.copy(nextWifi = 1, nextMobile = 1, firstOfList = false)) } })
        SubPage.Images -> ({ restoreDefaults({ val now = OfflinePrefs.now.value; { OfflinePrefs.set(context, now) } }) { OfflinePrefs.set(context, OfflinePrefs.now.value.copy(keepCovers = true, coversWifi = true, originalCover = true)) } })
        // The defaults are filled in and, like any other choice on this page, wait for Apply.
        SubPage.Colour -> ({ Settings.setHomeAlbums(context, HomeAlbums.Classic); Settings.setUnderCover(context, UnderCover.Lyrics); Settings.setAnimatedCovers(context, false); LookDraft.want(ColourChoices()) })
        SubPage.Themes -> ({ com.vizamba.app.Themes.want(ThemeChoice()) })
        SubPage.Transitions -> ({ restoreDefaults({ val now = PlaybackPrefs.joins.value; { PlaybackPrefs.setJoins(context, now) } }) { PlaybackPrefs.setJoins(context, Joins()) } })
        SubPage.SoundQuality -> ({
            restoreDefaults({ val now = PlaybackPrefs.quality.value; { PlaybackPrefs.setQuality(context, now) } }) { val d = Quality(); PlaybackPrefs.setQuality(context, d.copy(kept = PlaybackPrefs.quality.value.kept, keptCustom = PlaybackPrefs.quality.value.keptCustom)) }
        })
        SubPage.AutoActions -> ({ restoreDefaults({ val now = PlaybackPrefs.automatic.value; { PlaybackPrefs.setAutomatic(context, now) } }) { PlaybackPrefs.setAutomatic(context, Automatic()) } })
        SubPage.AndroidAuto -> ({ restoreDefaults({ val now = Car.now.value; { Car.set(context, now) } }) { Car.set(context, CarChoices()) } })
        SubPage.Headset -> ({ restoreDefaults({ val now = PlaybackPrefs.presses.value; { PlaybackPrefs.setPresses(context, now) } }) { PlaybackPrefs.setPresses(context, Presses()) } })
        SubPage.OtherSounds -> ({
            restoreDefaults({ val now = Settings.sounds(); { Settings.setSounds(context, now) } }) { Settings.setSounds(context, SoundChoices()) }
        })
        else -> null
    }
    Box(Modifier.fillMaxSize()) {
    SettingsPage(sub.title(), back, restore = restore, boxed = sub != SubPage.Themes) {
        when (sub) {
            SubPage.Transitions -> TransitionRows()
            SubPage.Outputs -> OutputList(openOutput)
            SubPage.AutoActions -> AutomaticRows()
            SubPage.Headset -> HeadsetRows()
            SubPage.AndroidAuto -> CarRows()
            SubPage.OtherSounds -> OtherSoundRows()
            SubPage.SoundQuality -> SoundQualityRows(openEqualizer)
            SubPage.Connection -> ConnectionRows(onDisconnect)
            SubPage.SignCode -> SignCodeRows()
            SubPage.Devices -> DeviceRows()
            SubPage.LibrarySync -> SyncRows(onSync)
            SubPage.OfflineFiles -> { OfflineFileRows { openMore("playlists") }; OfflineRows(KEPT_SHOWN) { openMore("kept") } }
            SubPage.Diagnostics -> DiagnosticsRows()
            SubPage.Network -> NetworkRows()
            SubPage.Cleanup -> CleanupRows()
            SubPage.Reset -> ResetRows()
            SubPage.LocalMusic -> LocalMusicRows(openLocal)
            SubPage.Language -> PickRow(tr("Language"), languageChoices().first { it.first == I18n.choice(context) }.second, languageChoices()) { I18n.choose(context, it) }
            SubPage.Colour -> ColourRows()
            SubPage.Themes -> ThemeRows()
            SubPage.Activity -> ActivityRows()
            SubPage.Lookups -> {
                SwitchRow(tr("Biography from your server"), Settings.bioServer.value, tr("Asks your own server about an artist when you open them.")) { Settings.setLookups(context, server = it) }
                SwitchRow(tr("Biography from Wikipedia"), Settings.bioWikipedia.value, tr("When you ask: sends the artist's name to MusicBrainz, Wikidata and Wikipedia.")) { Settings.setLookups(context, wikipedia = it) }
                SwitchRow(tr("Artist pictures from TheAudioDB"), Settings.pictureAudioDb.value, tr("When you ask: sends the artist's name to TheAudioDB if there is no picture.")) { Settings.setLookups(context, audioDb = it) }
                SwitchRow(tr("Lyrics from LRCLIB"), Settings.lrclib.value, tr("When the server has none, or none with times. Sends the title and artist to lrclib.net.")) { Settings.setLrclib(context, it) }
                FillRows()
            }
            SubPage.Storage -> StorageRows()
            SubPage.Downloads -> DownloadRows()
            SubPage.Ahead -> AheadRows()
            SubPage.Images -> ImageRows()
        }
        // Room under the last row while Apply and Discard float over the page's bottom.
        if (lookWaits(sub)) Spacer(Modifier.apart().height(Se.Size.ApplyFloatRoom))
    }
    LookFloat(sub, Modifier.align(Alignment.BottomEnd))
    }
}

@Composable
private fun LocalMusicRows(openLocal: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    ActionRow(tr("Local music"), tr("Choose a folder of music files on this phone and play them without a server."), tr("Open Local music") to openLocal)
    val server = androidx.compose.runtime.remember(LocalMusic.version.intValue) { Library.counts()?.hasServer == true }
    SwitchRow(
        tr("Include local music in your library"), !server || Settings.localInclude.intValue == 1,
        tr(if (server) "Its songs show beside the server's in Home, Library and search." else "Without a server your local music is your library."), enabled = server,
    ) { scope.launch { LocalMusic.setInclude(context, it) } }
    SwitchRow(
        tr("Show the Local label"), Settings.localLabel.value,
        tr(if (server) "Marks what is only on this phone." else "The label shows only beside a server's library."), enabled = server,
    ) { Settings.setLocalLabel(context, it) }
}

@Composable
private fun OtherSoundRows() {
    val context = LocalContext.current
    val now = Settings.sounds()
    fun set(next: SoundChoices) = Settings.setSounds(context, next)
    ChoiceRow(tr("When another app plays"), tr("A video or another player starts."), now.otherApps, listOf(tr("Pause"), tr("Play quieter"), tr("Keep playing"))) { set(now.copy(otherApps = it)) }
    SwitchRow(tr("Resume afterwards"), now.resumeAfterOther, tr("The music goes on when the other sound ends."), enabled = now.otherApps == Interruptions.OtherApp.Pause) { set(now.copy(resumeAfterOther = it)) }
    ChoiceRow(tr("At a notification"), tr("A short sound from another app."), now.atNotification, listOf(tr("Play quieter"), tr("Pause"), tr("Ignore"))) { set(now.copy(atNotification = it)) }
    val quieter = now.atNotification == Interruptions.AtNotification.Quieter || now.otherApps == Interruptions.OtherApp.Quieter
    NumberRow(tr("Quieter level"), tr("How loud the music stays when it plays quieter."), now.quietLevel, Se.Interrupt.QuietLeast..Se.Interrupt.QuietMost, Se.Interrupt.QuietStep, "%", default = SoundChoices().quietLevel, enabled = quieter, why = tr("Choose Play quieter above to set it.")) { set(now.copy(quietLevel = it)) }
    SwitchRow(tr("Resume after a call"), now.resumeAfterCall, tr("A phone call always pauses the music.")) { set(now.copy(resumeAfterCall = it)) }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ConnectionRows(onDisconnect: (keepSongs: Boolean) -> Unit) {
    val context = LocalContext.current
    val login = remember { Credentials(context).load() }
    if (login == null) {
        Text(tr("No server is connected. Music files on this phone play without one."), style = Se.Body.copy(color = Se.Secondary))
        WordsButton(tr("Connect a server"), primary = true) { onDisconnect(true) }
        return
    }
    var confirm by remember { mutableStateOf(false) }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    Column(verticalArrangement = Arrangement.spacedBy(Se.xs)) {
        ActionRow(login.url, trf("Signed in as {0}", login.user), tr("Disconnect") to { confirm = true }, testWords(ReachTest.testing.value) to { if (!ReachTest.testing.value) scope.launch { ReachTest.run(login.url, login.user, login.password) } })
        ReachLine(login.url)
        ReachResult(login.url)
    }
    if (confirm) {
        val mine = androidx.compose.runtime.remember { (Library.counts()?.localSongs ?: 0) > 0 }
        // The second sentence is translated apart, and only said when there is such music.
        val words = tr("Playing stops and the login is forgotten.") + if (mine) " " + tr("Your local music stays.") else ""
        // On each time the question is asked: nothing is deleted unless it is switched off here.
        var keep by remember { mutableStateOf(true) }
        ConfirmDialog(
            tr("Disconnect from this server?"), words, "Disconnect", { confirm = false },
            extra = { SwitchRow(tr("Keep songs kept offline"), keep, tr("They stay on this phone for when you connect again. Off: they are deleted.")) { keep = it } },
        ) { confirm = false; onDisconnect(keep) }
    }
}

/** Signing a computer in from this phone: scan the code the computer shows, then confirm what is sent. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SignCodeRows() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val login = remember { Credentials(context).load() }
    var scanning by remember { mutableStateOf(false) }
    var pairLink by remember { mutableStateOf<String?>(null) }
    var withActivity by remember { mutableStateOf(true) }
    val activityAddress = Settings.activityAddress.value
    if (login == null) {
        Text(tr("Connect to a server first."), style = Se.Body.copy(color = Se.Secondary))
        return
    }
    Column(verticalArrangement = Arrangement.spacedBy(Se.xs)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.s)) {
            Icon(Ph.LAPTOP, size = Se.Size.ButtonIcon)
            Text(tr("Scan the code a computer shows: your phone sends it this login, so nothing is typed there."), style = Se.Body.copy(color = Se.Secondary), modifier = Modifier.weight(1f))
        }
        // The button starts in the words' column, past the icon and its gap.
        WordsButton(tr("Sign in a computer"), enabled = activityAddress.isNotBlank(), icon = Ph.QR_CODE, modifier = Modifier.padding(start = Se.Size.ButtonIcon + Se.s)) { scanning = true }
        // The login goes through the Activity service, so there has to be one.
        if (activityAddress.isBlank()) Text(tr("Set the activity service's address in Settings first."), style = Se.Caption, modifier = Modifier.padding(start = Se.Size.ButtonIcon + Se.s))
    }
    if (scanning) {
        androidx.compose.ui.window.Dialog(onDismissRequest = { scanning = false }, properties = androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
            Box(Modifier.background(Se.Base)) {
                QrScanner(
                    onFound = { Say.it(tr("That code is a login for this phone. Scan the one a computer shows when it asks to sign in.")); scanning = false },
                    onClose = { scanning = false },
                    onPair = { text ->
                        scanning = false
                        scope.launch {
                            val answer = withContext(Dispatchers.IO) { Native.activity("pairCheck", org.json.JSONObject().put("link", text).toString()) }
                            if (answer.startsWith("ERR:")) { Say.it(tr(answer.removePrefix("ERR:")), NoticeKind.Problem); return@launch }
                            val service = org.json.JSONObject(answer).getString("service")
                            // The login is only left with the Activity service this phone uses, never one a code names on its own.
                            if (service.trimEnd('/') != activityAddress.trimEnd('/')) Say.it(trf("That code uses another Activity service ({0}); this phone uses {1}.", service, activityAddress), NoticeKind.Problem) else pairLink = text
                        }
                    },
                )
            }
        }
    }
    pairLink?.let { link ->
        ConfirmDialog(
            tr("Sign in a computer"), trf("The computer will be signed in to {0} as {1}. It gets your password, through the Activity service, sealed so that only that computer can read it.", login.url, login.user),
            "Send", { pairLink = null }, icon = Ph.LAPTOP,
            extra = { SwitchRow(tr("Include the Activity service"), withActivity, trf("Sends {0} too, so parties and who is listening work on the computer at once.", activityAddress)) { withActivity = it } },
        ) {
            pairLink = null
            scope.launch {
                val args = org.json.JSONObject().put("link", link).put("server", login.url).put("user", login.user).put("password", login.password).put("activity", if (withActivity) activityAddress else "")
                val answer = withContext(Dispatchers.IO) { Native.activity("pairSend", args.toString()) }
                if (answer.startsWith("ERR:")) Say.it(tr(answer.removePrefix("ERR:")), NoticeKind.Problem) else Say.it(tr("Sent. Press Connect on the computer."), NoticeKind.Done)
            }
        }
    }
}

@Composable
fun DeviceRows() {
    val context = LocalContext.current
    val note = when {
        !Activity.connected.value -> tr("Needs the Activity service: set its address under Online > Activity.")
        Devices.old.value -> tr("The Activity service needs version 0.4.0 or newer for this.")
        else -> tr("Move the music between your computer and your phone. Sends this device’s name and the song it plays to your Activity service, also with Online activity off; only your account sees it.")
    }
    val usable = Activity.connected.value && !Devices.old.value
    SwitchRow(tr("Show this device to my other devices"), Settings.showDevices.value, note, enabled = usable) { Settings.setDevices(context, it, Settings.deviceName.value) }
    if (usable && Settings.showDevices.value) {
        Field(tr("Name of this device"), Settings.deviceName.value, KeyboardType.Text, placeholder = tr("Phone")) { Settings.setDevices(context, true, it.take(40)) }
    }
}

@Composable
private fun SyncRows(onSync: () -> Unit) {
    val context = LocalContext.current
    val login = remember { Credentials(context).load() }
    if (login == null) {
        Text(tr("Connect to a server first."), style = Se.Body.copy(color = Se.Secondary))
        return
    }
    val counts by androidx.compose.runtime.produceState<Counts?>(null) { value = withContext(Dispatchers.IO) { Library.counts() } }
    val last = counts?.lastSync ?: 0L
    val status = counts?.let { c -> "${count(c.songs, "song")} · ${count(c.albums, "album")}" + if (last > 0) " · " + trf("last synced {0}", android.text.format.DateUtils.getRelativeTimeSpanString(last * 1000)) else "" } ?: ""
    ActionRow(tr("Library"), status, tr("Sync library") to onSync)
    ChoiceRow(tr("Sync automatically"), tr("How often Vizamba fetches new songs, albums and artists from your server."), LibrarySync.choice.value, LibrarySync.words()) { LibrarySync.set(context, it) }
}

@Composable
private fun OfflineRows(limit: Int, showAll: (() -> Unit)?) {
    val scope = rememberCoroutineScope()
    val kept = Offline.kept.value
    if (kept.isEmpty()) Column(Modifier.apart()) { EmptyState(Ph.DOWNLOAD_SIMPLE, tr("Nothing kept offline yet"), tr("Keep an album, a playlist or a song offline from its page or its menu."), compact = true) }
    run {
        kept.take(limit).forEach { k ->
            Row(Modifier.fillMaxWidth().rowRoom().heightIn(min = Se.Target), verticalAlignment = Alignment.CenterVertically) {
                Cover(k.cover?.let { CoverRef(it, COVER_PX) }, Se.Size.RowArt, if (k.id.endsWith("favourites")) Ph.STAR else Ph.MUSIC_NOTES)
                Spacer(Modifier.width(Se.s))
                Column(Modifier.weight(1f)) {
                    Text(k.name, style = Se.Body, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(if (Offline.waitingForWifi(k)) trf("{0} of {1} · waiting for Wi-Fi", k.ready, count(k.songs, "song")) else if (k.ready < k.songs) trf("{0} of {1}", k.ready, count(k.songs, "song")) else count(k.songs, "song"), style = Se.Caption.copy(color = if (k.ready < k.songs) Se.Accent else Se.Secondary))
                    if (k.ready < k.songs) Box(Modifier.fillMaxWidth().height(Se.Size.Rail).background(Se.Track)) { Box(Modifier.fillMaxWidth(k.ready.toFloat() / k.songs.coerceAtLeast(1)).height(Se.Size.Rail).background(Se.Accent)) }
                }
                IconButton(Ph.CLOUD_SLASH, tr("Let go"), Se.Secondary) {
                    scope.launch {
                        val problem = withContext(Dispatchers.IO) { Native.releaseOffline(k.id).also { Offline.reload() } }
                        if (problem.isNotEmpty()) Say.it(problem, NoticeKind.Problem)
                        else Say.it(tr("The offline copy was removed."), NoticeKind.Done, tr("Undo") to { keptParts(k.id)?.let { (kind, id) -> Offline.keepAgain(kind, id) } ?: Upkeep.applyRules() })
                    }
                }
            }
        }
    }
    if (showAll != null && kept.size > limit) Column(Modifier.apart()) { ShowAll(kept.size, showAll) }
}

@Composable
private fun ColourRows() {
    val context = LocalContext.current
    val now = LookDraft.shown()
    fun set(next: ColourChoices) = LookDraft.want(next)
    Column(Modifier.apart()) { LookExample() }
    // In groups, a parent always above what hangs on it.
    LookGroup(tr("Player bar")) {
        SwitchRow(tr("Player bar glow"), now.barGlow, tr("Colour behind the mini player.")) { set(now.copy(barGlow = it)) }
        NumberRow(tr("Glow strength"), tr("How strong the player bar's colour is."), now.strength, Se.Glow.StrengthLeast..Se.Glow.StrengthMost, Se.Glow.StrengthStep, "%", default = ColourChoices().strength, enabled = now.barGlow, why = tr("Switch Player bar glow on to set it.")) { set(now.copy(strength = it)) }
        SwitchRow(tr("Moving colour"), now.moving, tr("The player bar's colour moves while music plays.")) { set(now.copy(moving = it)) }
        ChoiceRow(tr("Player bar animation"), tr("How the colour behind the player bar moves."), now.motion, BarMotions.map { tr(it) }, enabled = now.barGlow && now.moving, why = if (!now.barGlow) tr("Switch Player bar glow on to choose one.") else tr("Switch Moving colour on to choose one.")) { set(now.copy(motion = it)) }
    }
    LookGroup(tr("Motion")) {
        SwitchRow(tr("Animations"), now.animations, tr("Things move to their new place instead of jumping.")) { set(now.copy(animations = it)) }
        // Not part of the draft: it applies at once.
        SwitchRow(tr("Animated covers"), Settings.animatedCovers.value, tr("The large cover of the player and of an album moves when its file is animated (a GIF or WebP). Lists and small covers always stay still.")) { Settings.setAnimatedCovers(context, it) }
    }
    LookGroup(tr("Colour")) {
        SwitchRow(tr("Page glows"), now.pages, tr("The accent glow behind Home's albums and page headers. Switch it off to save battery and keep scrolling smooth.")) { set(now.copy(pages = it)) }
        SwitchRow(tr("Accent from the cover"), now.fromCover, tr("The accent colour follows the cover of the song that is playing.")) { set(now.copy(fromCover = it)) }
    }
    LookGroup(tr("Pages")) {
        // Not part of the draft either: it applies at once, like the language.
        ChoiceRow(tr("Home albums"), tr("How the most played albums look on Home."), Settings.homeAlbums.value.ordinal, listOf(tr("Cards"), tr("Classic"))) { Settings.setHomeAlbums(context, HomeAlbums.values()[it]) }
        ChoiceRow(tr("Under the cover"), tr("What the player shows below the song’s name, on phones with room for it."), Settings.underCover.value.ordinal, listOf(tr("Lyrics"), tr("Next song"))) { Settings.setUnderCover(context, UnderCover.values()[it]) }
        SwitchRow(tr("Widget shortcut"), now.shortcut, tr("A button over the page that opens the queue, lyrics, visualizer, equalizer or party.")) { set(now.copy(shortcut = it)) }
    }
}

@Composable
private fun LookGroup(name: String, rows: @Composable () -> Unit) {
    GroupLabel(name)
    rows()
}

@Composable
private fun ActivityRows() {
    if (ServerKind.jellyfin.value) {
        SwitchRow(tr("Activity service"), false, tr("Your Jellyfin server does not work with the Activity service: it needs a Navidrome or another Subsonic server."), enabled = false) { }
        MixesRow()
        return
    }
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var address by remember { mutableStateOf(Settings.activityAddress.value) }
    var checking by remember { mutableStateOf("") }
    var ok by remember { mutableStateOf(false) }
    // The address, its APPLY and what happened are one unit: the button sits right beside the box it applies.
    Column(verticalArrangement = Arrangement.spacedBy(Se.xs)) {
        Text(tr("Parties and who is listening. The address of a Vizamba Activity service next to your server."), style = Se.Caption)
        Row(horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalAlignment = Alignment.Bottom) {
            Box(Modifier.weight(1f)) { Field("", address, KeyboardType.Uri, placeholder = tr("Address")) { address = it } }
            WordsButton(tr("Apply"), primary = true) {
                Settings.setActivity(context, address.trim(), Settings.onlineActivity.value)
                checking = tr("Checking…"); ok = false
                scope.launch {
                    val error = Activity.connect(address.trim())
                    Mixes.forget()
                    ok = error.isEmpty() && address.isNotBlank()
                    checking = tr(error).ifEmpty { if (address.isBlank()) tr("Switched off.") else tr("Connected.") }
                }
            }
        }
        if (checking.isNotEmpty()) Text(checking, style = Se.Caption.copy(color = if (ok) Se.Accent else Se.Secondary))
    }
    val refused = Settings.onlineActivity.value && Activity.unshared.value
    SwitchRow(tr("Online activity"), Settings.onlineActivity.value, if (Settings.activityAddress.value.isBlank()) tr("Set the service's address first.") else if (refused) tr("Others do not see you: your Activity service has this switched off, from another device. Switch it off and on here to share again.") else tr("Tell the service what you play, so others can see it."), enabled = Settings.activityAddress.value.isNotBlank()) { Settings.setActivity(context, Settings.activityAddress.value, it) }
    MixesRow()
    if (Activity.blocked.value.isNotEmpty()) {
        Column {
            Text(tr("Blocked people"), style = Se.Body)
            Activity.blocked.value.sorted().forEach { who ->
                Row(Modifier.fillMaxWidth().heightIn(min = Se.Target), verticalAlignment = Alignment.CenterVertically) {
                    Text(who, style = Se.Body, modifier = Modifier.weight(1f))
                    WordsButton(tr("Unblock")) { scope.launch { Activity.simple("block", org.json.JSONObject().put("user", who).put("on", false)); withContext(Dispatchers.IO) { Activity.reload() } } }
                }
            }
        }
    }
}

@Composable
private fun LibraryRows() {
    val context = LocalContext.current
    SwitchRow(tr("Search in lyrics"), Settings.lyricsSearch.value, tr("Asks your server for the lyrics of your songs, a few at a time in the background, and keeps them on the phone so a line of a song finds it. Lyrics wait for Wi-Fi when downloads do.")) { Settings.setLyricsSearch(context, it) }
}

@Composable
private fun ScreenPage(back: () -> Unit) {
    val context = LocalContext.current
    SettingsPage(tr("Screen"), back) {
        SwitchRow(tr("Keep the screen on in the player"), Settings.keepScreenOn.value, tr("The screen stays lit while the full player is open.")) { Settings.setKeepScreenOn(context, it) }
        SwitchRow(tr("Haptic feedback"), Settings.haptics.value, tr("A short tap under your finger when you play, skip, like a song or hold one.")) { Settings.setHaptics(context, it) }
    }
}

/** The categories this device has: Edit mode asks for a press-and-hold, which a television's remote cannot give. */
fun settingsCategories(): List<Category> = Category.values().filter {
    // Support needs a live Sponsors page; a television has no browser to open it in, and no bar to edit.
    if (it == Category.Support) com.vizamba.app.Support.LIVE && !Tv.on.value else it != Category.Edit || !Tv.on.value
}

@Composable
private fun EditPage(back: () -> Unit, editTabs: () -> Unit) {
    SettingsPage(tr("Edit mode"), back) {
        ActionRow(tr("Bottom bar places"), tr("Choose which pages the bar at the bottom leads to."), tr("Edit the bar") to { BarLayout.editing.value = true })
        ActionRow(tr("Library shelves"), tr("Choose which shelves the Library shows, and their order."), tr("Edit the shelves") to { BarLayout.editing.value = true; editTabs() })
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun UpdateRows() {
    val context = LocalContext.current
    Column(verticalArrangement = Arrangement.spacedBy(Se.xs)) {
        Text(trf("Vizamba {0}", Updater.currentVersion(context)), style = Se.Body)
        if (Updater.status.value.isNotEmpty()) Text(Updater.status.value, style = Se.Caption)
        UpdateButtonView()
        if (Updater.stage.value == UpdateStage.Downloading) DownloadMeter(Updater.progress.value, Modifier.padding(top = Se.xs))
    }
}
