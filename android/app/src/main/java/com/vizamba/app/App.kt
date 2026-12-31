package com.vizamba.app

import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.draw.drawBehind
import androidx.compose.foundation.layout.widthIn
import android.content.ComponentName
import android.content.Context
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.MoreExecutors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** Where the user is: a root tab or a page opened from one. */
sealed interface Page {
    data object Home : Page
    /** The shelves, and the page of one kind (`LibraryTabs`). */
    data object Library : Page
    data class LibraryTab(val tab: Int) : Page
    data object Search : Page
    data object Profile : Page
    data object Settings : Page
    data object Equalizer : Page
    data object Favourites : Page
    data object Party : Page
    data class UserPage(val user: String) : Page
    /** Followers or following of a profile ("": your own). */
    data class People(val user: String, val followers: Boolean) : Page
    data class AlbumPage(val id: String) : Page
    data class ArtistPage(val id: String) : Page
    data class PlaylistPage(val id: String) : Page
}

private enum class Stage { Starting, Setup, Syncing, Ready }

@Composable
fun App() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val credentials = remember { Credentials(context) }
    var stage by remember { mutableStateOf(Stage.Starting) }
    var error by remember { mutableStateOf("") }
    var controller by remember { mutableStateOf<MediaController?>(null) }
    var refresh by remember { mutableStateOf(0) }
    var connecting by remember { mutableStateOf(false) }
    // One change of session at a time: a disconnect still saying goodbye must not close a login made right after it.
    val sessions = remember { kotlinx.coroutines.sync.Mutex() }
    // Goes up with every disconnect: a connection that was still being made then must not bring the login back.
    val left = remember { java.util.concurrent.atomic.AtomicInteger() }

    remember {
        Native.initTls(context.applicationContext)
        ServerKind.set(Credentials(context).load()?.kind ?: "")
        Settings.load(context)
        Support.start(context)
        LocalMusic.load(context)
        Net.start(context)
        true
    }

    DisposableEffect(Unit) {
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val future = MediaController.Builder(context, token).buildAsync()
        future.addListener({ controller = runCatching { future.get() }.getOrNull() }, MoreExecutors.directExecutor())
        onDispose { MediaController.releaseFuture(future) }
    }

    suspend fun connect(login: Login, syncAfter: Boolean, verify: Boolean = true): Boolean {
        error = ""
        val turn = left.get()
        val failure = sessions.withLock {
            // It may have waited here for a disconnect to end: no session is opened for the login that was left.
            if (left.get() != turn) return@withLock ""
            withContext(Dispatchers.IO) {
                OfflinePrefs.tellFolder(context)
                // Not beside the player service's own opening, which would replace this session once it is in use.
                synchronized(WidgetActions) {
                    fun open(verify: Boolean) = Native.connect(login.url, login.user, login.password, login.kind, context.filesDir.absolutePath, verify, Settings.localInclude.intValue == 1)
                    val problem = open(verify)
                    // The library left by a login that cannot be opened waits only for that login; another one never sees it.
                    if (problem.isEmpty() && credentials.locked && Settings.libraryOf(context) != loginKey(login.user, login.url)) {
                        LocalMusic.openWithoutServer(context, forgetServer = true).ifEmpty { open(false) }
                    } else problem
                }.also { if (it.isEmpty()) { LocalMusic.opened(context); CoverRounds.again() } }
            }
        }
        if (left.get() != turn) return false
        if (failure.isNotEmpty()) {
            // A server that did not take the login comes back as what Test would find; anything else is a reason in words.
            val words = runCatching { org.json.JSONObject(failure) }.getOrNull()?.let { ReachTest.failed(login.url, it) } ?: tr(failure)
            error = words
            // Only the first screens show `error`; a sync asked for from a page says it here.
            if (stage == Stage.Ready) Say.it(words, NoticeKind.Problem)
            return false
        }
        // What said it could not be reached is old once it has been; a Test that got through stays.
        if (ReachTest.report.value?.second?.optString("code") != "reached") ReachTest.report.value = null
        // What the session found out about the server is kept with the login, so the next start needs no network to know it.
        val found = withContext(Dispatchers.IO) { Native.serverKind() }.ifEmpty { login.kind }
        if (left.get() != turn) return false
        ServerKind.set(found)
        credentials.save(login.copy(kind = found))
        Settings.setLibraryOf(context, loginKey(login.user, login.url))
        Settings.setWelcomed(context)
        // A server that answers ends "I'll add a server later".
        if (Settings.serverLater.value) Settings.setServerLater(context, false)
        val counts = withContext(Dispatchers.IO) { Library.counts() }
        if (left.get() != turn) return false
        val first = counts == null || counts.serverSongs == 0
        // A new session knows nothing of the Activity service: it is joined again, also when only a sync was asked for.
        suspend fun joinActivity() {
            Activity.me.value = login.user
            Mixes.login = loginKey(login.user, login.url)
            if (Settings.activityAddress.value.isNotBlank()) {
                val problem = Activity.connect(Settings.activityAddress.value)
                if (problem.isNotEmpty()) Activity.error.value = tr(problem)
            }
        }
        if (syncAfter && !first && stage == Stage.Ready) {
            joinActivity()
            if (left.get() != turn) return false
            // A sync asked for from Profile runs in the background: the page and the player stay where they are.
            Say.it(tr("Reading your library…"))
            val problem = withContext(Dispatchers.IO) { Native.sync() }
            if (left.get() != turn) return false
            if (problem.isEmpty()) { refresh++; Say.it(tr("Library updated."), NoticeKind.Done) } else Say.it(syncProblem(problem, login.url), NoticeKind.Problem)
            return true
        }
        if (syncAfter || first) {
            stage = Stage.Syncing
            val problem = withContext(Dispatchers.IO) { Native.sync() }
            if (left.get() != turn) return false
            if (problem.isNotEmpty()) {
                error = syncProblem(problem, login.url)
                stage = Stage.Setup
                return false
            }
        }
        joinActivity()
        if (left.get() != turn) return false
        withContext(Dispatchers.IO) {
            Favourites.reload()
            Native.cache("limit", Settings.cacheMb.value * 1024L * 1024L)
            Native.cache("resume", 0)
            Offline.reload()
        }
        if (left.get() != turn) return false
        refresh++
        stage = Stage.Ready
        return true
    }

    /** The library without a server, when none is open (or, forgetting one, in its place). */
    suspend fun openLocal(forgetServer: Boolean) {
        val problem = sessions.withLock { withContext(Dispatchers.IO) { LocalMusic.openWithoutServer(context, forgetServer) } }
        if (problem.isNotEmpty()) error = problem
    }

    LaunchedEffect(Unit) {
        // (A keystore that was only busy gets a second chance.)
        val saved = credentials.load() ?: if (credentials.locked) { delay(300); credentials.load() } else null
        if (saved == null) {
            // Without a login the phone's own music is the library; a copy of a server's, left from before, goes. It stays while
            // there is a login that cannot be opened: signing in again finds everything as it was.
            openLocal(forgetServer = !credentials.locked)
            // "I'll add a server later" opens the app on Local music without one.
            if (Settings.serverLater.value) { refresh++; stage = Stage.Ready } else stage = Stage.Setup
        } else if (!connect(saved, false, verify = false)) {
            stage = Stage.Setup
        } else {
            // The library on the phone is shown at once; it is refreshed quietly where Settings > Music sources say it is due.
            if (LibrarySync.due(atStart = true)) {
                val problem = withContext(Dispatchers.IO) { Native.sync() }
                if (problem.isEmpty()) refresh++
            }
            Upkeep.applyRules()
            Upkeep.dropUnplayed()
        }
        Support.settled.value = true
    }

    // The library is fetched again as often as chosen, while the app is open.
    LaunchedEffect(stage) {
        while (stage == Stage.Ready) {
            delay(60_000)
            if (LibrarySync.due(atStart = false) && withContext(Dispatchers.IO) { Native.sync() }.isEmpty()) { refresh++; Upkeep.applyRules() }
        }
    }

    LaunchedEffect(stage) {
        // Once a day, look for a newer version quietly; the Profile page offers it.
        if (stage == Stage.Ready) {
            val prefs = context.getSharedPreferences("updates", android.content.Context.MODE_PRIVATE)
            if (System.currentTimeMillis() - prefs.getLong("checked", 0L) > 24 * 3600 * 1000L) {
                if (Updater.check(context)) prefs.edit().putLong("checked", System.currentTimeMillis()).apply()
            }
        }
    }
    // A login that arrives as a link while a server is already connected is not taken over the one in use.
    // Without a server the connect screen takes it and fills its fields.
    LaunchedEffect(stage, Launch2.login.value) {
        if (stage != Stage.Ready || Launch2.login.value == null) return@LaunchedEffect
        if (credentials.load() != null) { Say.it(tr("A server is already connected. Disconnect in Settings first to sign in with a code.")); Launch2.login.value = null }
        else stage = Stage.Setup
    }
    LaunchedEffect(Settings.wifiOnly.value) { Net.apply() }
    LaunchedEffect(stage, Settings.lyricsSearch.value) { if (stage == Stage.Ready) withContext(Dispatchers.IO) { Library.gatherLyrics(Settings.lyricsSearch.value) } }
    LaunchedEffect(stage, refresh, Settings.wifiOnly.value, Net.metered) { if (stage == Stage.Ready) prefetchCovers(context) }
    // After a sync: ask about empty artists, fill them, or leave them, as chosen.
    LaunchedEffect(stage, refresh) { if (stage == Stage.Ready && !Settings.serverLater.value) Filling.afterSync(context) }
    // Today's playlist: looked at while the app is open, and run when the day, the login, the library or the connection changed.
    LaunchedEffect(stage, refresh, Activity.connected.value) {
        while (stage == Stage.Ready) {
            Mixes.step(context, refresh)
            delay(5000)
        }
    }
    LaunchedEffect(stage) {
        // What is being downloaded for offline listening: ask how far it is while something is arriving.
        while (stage == Stage.Ready) {
            withContext(Dispatchers.IO) { Offline.reload() }
            delay(if (Offline.busy()) 1000 else 15000)
        }
    }

    // The app without a server: it opens on Local music.
    fun later() {
        Settings.setServerLater(context, true)
        Settings.setWelcomed(context)
        scope.launch {
            // A saved login that could not be used leaves no library open.
            if (withContext(Dispatchers.IO) { Library.counts() } == null) openLocal(forgetServer = false)
            refresh++
            stage = Stage.Ready
        }
    }
    // A folder chosen on the first screen is the way in without a server: it opens on Local music while the folder is read,
    // and goes Home once there is something in it.
    fun ownFiles(uri: Uri) {
        LocalMusic.choose(context, uri)
        Launch.page.value = "local"
        later()
        scope.launch {
            LocalMusic.scan(context)
            if (!LocalMusic.unreadable.value) Launch.page.value = "home"
        }
    }
    // The library took a new list of files.
    LaunchedEffect(LocalMusic.version.intValue) {
        if (LocalMusic.version.intValue > 0) { withContext(Dispatchers.IO) { Favourites.reload() }; refresh++ }
    }
    fun signIn(login: Login) {
        scope.launch {
            connecting = true
            ReachTest.report.value = null
            // Read before it is cleared: someone who played only their own files keeps them in the library without a question.
            val without = Settings.serverLater.value
            val mine = withContext(Dispatchers.IO) { Library.counts()?.localSongs ?: 0 }
            val answer = answerAtConnect(Settings.localInclude.intValue, without, mine)
            if (answer != Settings.localInclude.intValue) Settings.setLocalInclude(context, answer == 1)
            Settings.setServerLater(context, false)
            if (credentials.load() == null) Filling.waitForNextStart()
            connect(login, true)
            connecting = false
        }
    }

    // The screens before the program have no bar of their own to hold the system's bar and the cutout off.
    val bare = stage == Stage.Setup || stage == Stage.Syncing
    Box(Modifier.fillMaxSize().background(Se.Base).windowInsetsPadding(WindowInsets.statusBars.union(WindowInsets.displayCutout).only(androidx.compose.foundation.layout.WindowInsetsSides.Top)).then(if (bare) Modifier.windowInsetsPadding(WindowInsets.navigationBars.union(WindowInsets.displayCutout).only(androidx.compose.foundation.layout.WindowInsetsSides.Horizontal + androidx.compose.foundation.layout.WindowInsetsSides.Bottom)) else Modifier)) {
        when (stage) {
            Stage.Starting -> Unit
            Stage.Setup -> SetupScreen(credentials.load(), error, connecting, onFolder = ::ownFiles, onLater = ::later, onConnect = ::signIn)
            Stage.Syncing -> SyncScreen()
            Stage.Ready -> Main(controller, refresh, onSync = { scope.launch { credentials.load()?.let { connect(it, true) } } }, onReload = { refresh++ }, onDisconnect = { keepSongs ->
                // With no login this is "Connect a server": nothing is torn down, a song of the phone goes on playing.
                if (credentials.load() == null) {
                    Settings.setServerLater(context, false)
                    stage = Stage.Setup
                    return@Main
                }
                left.incrementAndGet()
                Filling.leave(context)
                Mixes.forget()
                // The party ends here first: it neither plays on nor brings the old server's queue back.
                PartyFollow.forget()
                // Playing from the server stops with the login. A follower's party turns that down unless it is sent as its own.
                controller?.let {
                    it.sendCustomCommand(DjLock.Begin, android.os.Bundle.EMPTY)
                    it.stop()
                    it.clearMediaItems()
                    it.sendCustomCommand(DjLock.End, android.os.Bundle.EMPTY)
                }
                Resume.forget(context)
                // The rules go with the files, or the next sync would fetch them again.
                if (!keepSongs) Upkeep.setRules(context, Rules())
                scope.launch {
                    sessions.withLock {
                        withContext(Dispatchers.IO) {
                            if (!keepSongs) { Native.upkeep("removeAll", "{}"); Offline.reload() }
                            // The phone leaves the list of devices while it can still say so, then the server's copy goes.
                            if (Devices.known.value) Devices.leave()
                            // Suggestions, people and the party belonged to that login.
                            Activity.reset()
                            LocalMusic.openWithoutServer(context, forgetServer = true)
                        }
                    }
                    refresh++
                }
                credentials.clear()
                ServerKind.set("")
                // Nothing plays any more, so the first screen has the app's own colour again.
                Accents.cover.value = null
                Settings.setServerLater(context, false)
                stage = Stage.Setup
            })
        }
    }
}

/** What is typed into the login; it is kept while the screen is left for the scanner or turned. */
class LoginDraft(url: String, user: String, kind: String = "") {
    var url by mutableStateOf(url)
    var user by mutableStateOf(user)
    var password by mutableStateOf("")
    var kind by mutableStateOf(kind)
    /** The code or link the fields were filled from. In memory only: it holds a password. */
    var code: ScannedLogin? = null
}

/** The Activity service a code or link may set: only when exactly its server, user and password are being connected. A web
 *  page can open such a link, and the service named in it is later given the login, so it is not kept on opening. */
fun linkedActivity(code: ScannedLogin?, url: String, user: String, password: String): String? =
    code?.takeIf { url.trim() == it.server && user.trim() == it.user.trim() && password == it.password }?.activity

/** The password to sign in with: what was typed, else the kept one, but only for the very login it was kept for (as on the
 *  computer): an address or a user that was changed needs its password typed, or another server would be given this one. */
fun passwordFor(typed: String, url: String, user: String, saved: Login?): String {
    fun plain(address: String) = address.trim().trimEnd('/')
    return if (typed.isEmpty() && saved != null && plain(url) == plain(saved.url) && user.trim() == saved.user.trim()) saved.password else typed
}

@Composable
fun rememberLoginDraft(saved: Login?): LoginDraft = androidx.compose.runtime.saveable.rememberSaveable(
    saver = androidx.compose.runtime.saveable.listSaver<LoginDraft, String>(save = { listOf(it.url, it.user, it.kind) }, restore = { LoginDraft(it[0], it[1], it.getOrElse(2) { "" }) }),
) { LoginDraft(saved?.url ?: "", saved?.user ?: "", saved?.kind ?: "") }

/** A code that was scanned fills the login in, and the Activity service's address too when it holds one. */
fun takeScanned(draft: LoginDraft, s: ScannedLogin) {
    draft.url = s.server; draft.user = s.user; draft.password = s.password
    draft.code = s
}

@Composable
fun Field(label: String, value: String, keyboard: KeyboardType, secret: Boolean = false, placeholder: String = "", leading: Char? = null, onClear: (() -> Unit)? = null, focus: androidx.compose.ui.focus.FocusRequester? = null, asTyped: Boolean = false, next: Boolean = false, onGo: (() -> Unit)? = null, onChange: (String) -> Unit) {
    var focused by remember { mutableStateOf(false) }
    Column {
        if (label.isNotEmpty()) { Text(label, style = Se.Caption); Spacer(Modifier.height(Se.xxs)) }
        BasicTextField(
            value = value,
            onValueChange = onChange,
            singleLine = true,
            textStyle = Se.Body,
            cursorBrush = SolidColor(Se.Accent),
            // An address or a user name is kept as typed: no capital put at its start, no word put right.
            keyboardOptions = KeyboardOptions(
                keyboardType = keyboard,
                capitalization = if (asTyped) androidx.compose.ui.text.input.KeyboardCapitalization.None else androidx.compose.ui.text.input.KeyboardCapitalization.Unspecified,
                autoCorrectEnabled = if (asTyped) false else null,
                imeAction = if (next) androidx.compose.ui.text.input.ImeAction.Next else if (onGo != null) androidx.compose.ui.text.input.ImeAction.Go else androidx.compose.ui.text.input.ImeAction.Unspecified,
            ),
            keyboardActions = androidx.compose.foundation.text.KeyboardActions(onGo = { onGo?.invoke() }),
            visualTransformation = if (secret) PasswordVisualTransformation() else androidx.compose.ui.text.input.VisualTransformation.None,
            modifier = Modifier.fillMaxWidth().height(Se.Target).background(Se.Field, Se.Soft).border(Se.Size.Hairline, if (focused) Se.Accent else Color.Transparent, Se.Soft).then(if (focus != null) Modifier.focusRequester(focus) else Modifier).onFocusChanged { focused = it.isFocused },
            decorationBox = { inner ->
                Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
                    if (leading != null) Icon(leading, Se.Secondary, Se.Size.IconM, Modifier.padding(start = Se.s)) else Spacer(Modifier.width(Se.s))
                    Box(Modifier.weight(1f).padding(horizontal = Se.xs), contentAlignment = Alignment.CenterStart) {
                        if (value.isEmpty() && placeholder.isNotEmpty()) Text(placeholder, style = Se.Body.copy(color = Se.Secondary), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        inner()
                    }
                    if (onClear != null && value.isNotEmpty()) IconButton(Ph.X, tr("Clear the search"), Se.Secondary, onClick = onClear)
                }
            },
        )
    }
}

@Composable
private fun SyncScreen() {
    var line by remember { mutableStateOf("") }
    LaunchedEffect(Unit) {
        while (true) {
            val s = withContext(Dispatchers.IO) { Native.syncStatus() }
            if (s.isNotEmpty()) line = s
            delay(300)
        }
    }
    Column(Modifier.fillMaxSize().padding(Se.l), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
        Wordmark(Modifier.height(Se.Size.SetupLogo))
        Spacer(Modifier.height(Se.xl))
        Text(tr("Reading your library"), style = Se.Title.copy(textAlign = androidx.compose.ui.text.style.TextAlign.Center))
        Spacer(Modifier.height(Se.m))
        Box(Modifier.width(Se.Size.Detail).height(Se.Size.Rail).shimmer())
        Spacer(Modifier.height(Se.m))
        Text(line.ifEmpty { tr("Connecting…") }, style = Se.Body.copy(color = Se.Secondary, textAlign = androidx.compose.ui.text.style.TextAlign.Center))
    }
}

@Composable
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
private fun Main(controller: MediaController?, refresh: Int, onSync: () -> Unit, onReload: () -> Unit, onDisconnect: (Boolean) -> Unit) {
    val here = androidx.compose.ui.platform.LocalContext.current
    // The page the last run was left on, if there is one.
    var stack by remember { mutableStateOf<List<Page>>(withLibrary(Resume.pages(here).ifEmpty { listOf(if (startsOnLocal(Settings.serverLater.value, LocalMusic.folder.value != null)) Page.LibraryTab(4) else Page.Home) }, BarLayout.kinds())) }
    val page = stack.last()
    // Every way to another page, so that one with choices waiting for Apply can hold it.
    fun go(next: List<Page>) = Leaving.attempt(here) { stack = next }
    // Back goes up a page; from another place than Home it goes to Home first, and only then leaves the app.
    // A page opened from the bar stands alone: its back arrow leads Home, never to nothing.
    val back = { stack = stack.dropLast(1).ifEmpty { listOf(Page.Home) } }
    BackHandler(enabled = stack.size > 1 || page != Page.Home) { go(if (stack.size > 1) stack.dropLast(1) else listOf(Page.Home)) }
    LaunchedEffect(Launch.page.value) {
        when (Launch.page.value) {
            "party" -> go(listOf(Page.Party))
            "home" -> go(listOf(Page.Home))
            "local" -> go(withLibrary(listOf(Page.LibraryTab(4)), BarLayout.kinds()))
            "equalizer" -> go(listOf(Page.Profile, Page.Equalizer))
        }
        Launch.page.value = null
    }
    BackHandler(enabled = BarLayout.editing.value) { BarLayout.editing.value = false }
    // Selection mode ends with Back (this handler is the last one, so it comes first) and when the page changes.
    BackHandler(enabled = Selection.active) { Selection.clear() }
    LaunchedEffect(page) { Selection.clear() }
    // The same page twice in a row is not opened again: asking for the page that is open goes back to its top.
    val open: (Page) -> Unit = { if (it == stack.last()) ToTop.ask() else go(stack + it) }
    val alreadyHere: () -> Unit = { if (page == Page.Search) SearchFocus.tick.intValue++; ToTop.ask() }
    val play: Play = { songs, from -> controller?.let { playQueue(it, songs, from) } }
    var playerOpen by remember { mutableStateOf(Resume.playerWasOpen(here)) }
    LaunchedEffect(stack, playerOpen) { Resume.keepPages(here, stack, playerOpen) }
    // A queue that is emptied takes the full player with it: nothing is left to show on it.
    androidx.compose.runtime.DisposableEffect(controller) {
        val listener = object : Player.Listener {
            override fun onTimelineChanged(timeline: androidx.media3.common.Timeline, reason: Int) { if (timeline.isEmpty) playerOpen = false }
        }
        controller?.addListener(listener)
        onDispose { controller?.removeListener(listener) }
    }
    var refreshing by remember { mutableStateOf(false) }
    val pullState = androidx.compose.material3.pulltorefresh.rememberPullToRefreshState()
    var menuSong by remember { mutableStateOf<Song?>(null) }
    // The playlist of this phone the menu was opened on, and the song waiting to be put on one.
    var menuList by remember { mutableStateOf<String?>(null) }
    var addingSong by remember { mutableStateOf<Song?>(null) }
    val scope = rememberCoroutineScope()
    val saveable = androidx.compose.runtime.saveable.rememberSaveableStateHolder()
    // The first run of a newer version says so.
    LaunchedEffect(Unit) {
        val version = Updater.currentVersion(VizambaApp.app)
        if (Settings.updatedTo(VizambaApp.app, version)) {
            Say.it(trf("Vizamba was updated to version {0}.", version))
        }
    }
    AccentFromPlayer(controller)
    PartyInvites.leaveFirst?.let { i -> ConfirmDialog(trf("Leave the party you are in to join {0}'s?", i.from), "The invitation waits on the Party page.", "Leave and join", { PartyInvites.leaveFirst = null }, cancel = "Stay") { PartyInvites.leaveAndJoin() } }
    PartySync(controller)
    DeviceSync()
    // What the Activity service has to tell: a reaction to what you play, an invitation to a party.
    LaunchedEffect(Activity.connected.value) {
        while (Activity.connected.value) {
            withContext(Dispatchers.IO) { Activity.checkReactions() }
            delay(15_000)
        }
    }
    // Invitations expire after two minutes: they are looked for on every page, with a dot on the Party tab and a notice.
    LaunchedEffect(Activity.connected.value) {
        var known = emptySet<Long>()
        while (Activity.connected.value) {
            withContext(Dispatchers.IO) { Activity.reloadParty() }
            val now = Activity.invites.value
            PartyInvites.changed(now)
            now.firstOrNull { it.partyId !in known }?.let { PartyInvites.arrived(it) }
            known = now.map { it.partyId }.toSet()
            delay(6_000)
        }
    }
    // News from the Activity service (a reaction) shows as a notice; if several came at once the newest is the one shown.
    LaunchedEffect(Activity.news.size) { Activity.news.lastOrNull()?.let { Say.it(it); Activity.news.clear() } }

    // The LOCAL label shows only beside a server's library.
    val hasServer by androidx.compose.runtime.produceState(false, refresh, LocalMusic.version.intValue) { value = withContext(Dispatchers.IO) { Library.counts()?.hasServer == true } }
    androidx.compose.runtime.CompositionLocalProvider(LocalSongMenu provides { menuList = null; menuSong = it }, LocalListMenu provides { song, list -> menuList = list; menuSong = song }, LocalPlayerController provides controller, LocalOpen provides { p -> playerOpen = false; open(p) }, LocalOpenPlayer provides { playerOpen = true }, LocalAddToPlaylist provides { addingSong = it }, LocalHasServer provides hasServer) {
    // A tablet or a phone on its side has the places down the left; a wide window has the player beside the page.
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.displayCutout.only(androidx.compose.foundation.layout.WindowInsetsSides.Horizontal)).then(if (Tv.on.value) Modifier.padding(horizontal = Se.Size.TvSafeH, vertical = Se.Size.TvSafeV) else Modifier)) {
    // A television is never "low": its window is landscape, and a short one still has the rail and the player beside the page.
    val low = !Tv.on.value && maxHeight < Bp.LowH
    val tv = Tv.on.value
    val (rail, wide) = placesFor(maxWidth.value, maxHeight.value, Bp.LowH.value, Bp.Rail.value, Bp.Panel.value, Bp.Wide.value, tv)
    val panelW = if (tv) tvPanelWidthDp(maxWidth.value, Se.Size.PanelLow.value, Se.Size.TvPanel.value).dp else if (low) Se.Size.PanelLow else Se.Size.Panel
    // Where the player stands beside the page there is nothing to open, but for the low panel of a phone on its side.
    val covers = playerOpen && (!wide || low)
    // Under a player that fills the screen a screen reader finds nothing: only what can be seen is read.
    // Nor is it drawn once the player stands still over it: a phone would draw every picture twice.
    val rising = remember { androidx.compose.animation.core.MutableTransitionState(covers) }
    rising.targetState = covers
    val buried = { rising.isIdle && rising.currentState }
    androidx.compose.runtime.CompositionLocalProvider(LocalCovered provides buried) {
    Column(Modifier.fillMaxSize().drawWithContent { if (!buried()) drawContent() }.then(if (covers) Modifier.clearAndSetSemantics {} else Modifier)) {
    // On Home the selection bar takes the strip's own place. Elsewhere there is no strip, so it slides in and out.
    val onHome = page == Page.Home
    val slides = motionOn()
    androidx.compose.animation.AnimatedVisibility(
        Selection.active,
        enter = if (onHome) androidx.compose.animation.EnterTransition.None else androidx.compose.animation.expandVertically(tweenFor(Se.Motion.Page, slides), expandFrom = Alignment.Top) + androidx.compose.animation.fadeIn(tweenFor(Se.Motion.Page, slides), Se.Motion.PopupFrom),
        exit = if (onHome) androidx.compose.animation.ExitTransition.None else androidx.compose.animation.shrinkVertically(tweenFor(Se.Motion.Leave, slides, SeIn), shrinkTowards = Alignment.Top) + androidx.compose.animation.fadeOut(tweenFor(Se.Motion.Leave, slides, SeIn)),
    ) { SelectionTopBar() }
    if (!Selection.active) EditLine()
    Row(Modifier.weight(1f).fillMaxWidth()) {
    if (rail) BottomBar(page, stack.size == 1, alreadyHere, rail = true, low = low) { root -> go(listOf(root)) }
    // Beside a rail there is no bar under the page: the column itself stops above the system's bar, and keeps off one at the side.
    val sides = androidx.compose.foundation.layout.WindowInsetsSides.Bottom.let { if (wide) it else it + androidx.compose.foundation.layout.WindowInsetsSides.End }
    Column(Modifier.weight(1f).fillMaxHeight().then(if (rail) Modifier.windowInsetsPadding(WindowInsets.navigationBars.only(sides)) else Modifier)) {
        Box(Modifier.weight(1f)) {
            androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize()) {
            androidx.compose.runtime.CompositionLocalProvider(LocalPageW provides maxWidth) {
            val swiped = !rail && stack.size == 1 && !Selection.active && !BarLayout.editing.value
            fun beside(right: Boolean) = if (swiped) placeBeside(BarLayout.shown(), BarLayout.selected(page), right) else null
            PageSwipe(beside(true), beside(false), { go(listOf(it.page())) }) {
            PullToRefreshBox(refreshing, { scope.launch { refreshing = true; refreshPage(page, onReload); refreshing = false } }, Modifier.fillMaxSize(), state = pullState, indicator = { androidx.compose.material3.pulltorefresh.PullToRefreshDefaults.Indicator(pullState, refreshing, Modifier.align(Alignment.TopCenter), containerColor = Se.Overlay, color = Se.Accent) }) {
            val pageKey = "${stack.size}:$page"
            Box(Modifier.fillMaxSize().arriving(pageKey, page = true)) {
            saveable.SaveableStateProvider(key = pageKey) {
            when (page) {
                Page.Home -> HomeScreen(refresh, open, play)
                Page.Library -> LibraryScreen(refresh, open)
                is Page.LibraryTab -> KindScreen(refresh, page.tab, back.takeIf { stack.size > 1 }, open, play)
                Page.Search -> SearchScreen(refresh, open, play)
                Page.Profile -> ProfileScreen(refresh, open, play)
                Page.Settings -> SettingsScreen(onSync, onDisconnect, { open(Page.Equalizer) }, { open(Page.LibraryTab(4)) }, { open(Page.Library) }, back)
                Page.Equalizer -> EqualizerScreen(back)
                Page.Favourites -> FavouritesScreen(play, { open(Page.LibraryTab(2)) }, back)
                Page.Party -> PartyScreen({ open(Page.UserPage(it)) }, openSettings = { open(Page.Settings) }, open = open, playSong = { id -> scope.launch { val song = withContext(Dispatchers.IO) { Library.song(id) }; if (song != null) play(listOf(song), 0) } })
                is Page.UserPage -> UserProfileScreen(page.user, refresh, { id -> scope.launch { val song = withContext(Dispatchers.IO) { Library.song(id) }; if (song != null) play(listOf(song), 0) } }, open, back)
                is Page.People -> PeopleScreen(page.user, page.followers, refresh, open, back)
                is Page.AlbumPage -> AlbumScreen(page.id, play, open, back)
                is Page.ArtistPage -> ArtistScreen(page.id, play, open, back)
                is Page.PlaylistPage -> PlaylistScreen(page.id, play, open, back)
            }
            }
            }
            }
            }
            }
            }
            // The widget shortcut floats over the page, on every page.
            // (It is dragged, and a remote cannot drag: a television has none.)
            if (!Tv.on.value) WidgetShortcut(controller, { open(Page.UserPage(it)) }, open) { id -> scope.launch { val song = withContext(Dispatchers.IO) { Library.song(id) }; if (song != null) play(listOf(song), 0) } }
            // Notices and the update box sit at the bottom of the page, just above the player and the bar.
            NoticeHost(Modifier.align(Alignment.BottomCenter))
        }
        val keyboard = androidx.compose.foundation.layout.WindowInsets.ime.getBottom(androidx.compose.ui.platform.LocalDensity.current) > 0
        if (Selection.active) SelectionActionBar(controller, scope)
        // In a party the strip on the box's top edge says so and leads to the Party, which says it itself.
        if (!keyboard && !wide) FloatingDock(controller, if (page == Page.Party) null else { -> go(listOf(Page.Party)) }, { playerOpen = true }, if (rail) null else { -> BottomBar(page, stack.size == 1, alreadyHere) { root -> go(listOf(root)) } })
    }
    // (A system bar at the side stands beside the panel, not in it: the row of five buttons needs all of its width.)
    if (wide) Box(Modifier.windowInsetsPadding(WindowInsets.navigationBars.only(androidx.compose.foundation.layout.WindowInsetsSides.End)).width(panelW).fillMaxHeight().edge(left = true).padding(start = Se.Size.Hairline)) { FullPlayer(controller, embedded = true, onOpen = if (low) { -> playerOpen = true } else null) {} }
    }
    }
    }
    // Which of the page and the player is in front decides where an invitation's notice is drawn.
    androidx.compose.runtime.SideEffect { PartyInvites.covered = covers }
    // The player comes up over everything and goes back down where it came from.
    androidx.compose.animation.AnimatedVisibility(
        visibleState = rising,
        enter = androidx.compose.animation.slideInVertically(seTween(Se.Motion.Slide, androidx.compose.animation.core.FastOutSlowInEasing)) { it },
        exit = androidx.compose.animation.slideOutVertically(seTween(Se.Motion.Slide, androidx.compose.animation.core.FastOutSlowInEasing)) { it },
    ) { FullPlayer(controller) { playerOpen = false } }
    }
    BarLayout.picking.value?.let { i -> BarPicker(i) { BarLayout.picking.value = null } }
    LibraryTabs.picking.value?.let { id -> LibraryTabPicker(id) { LibraryTabs.picking.value = null } }
    suggestingSong.value?.let { song -> SuggestDialog(song.id, song.title, song.artist, scope) { suggestingSong.value = null } }
    menuSong?.let { song -> SongMenu(song, controller, { p -> playerOpen = false; open(p) }, { Say.it(it) }, scope, menuList, { addingSong = song }) { menuSong = null } }
    addingSong?.let { song -> PlaylistSheet(song, scope) { addingSong = null } }
    ItemHost(controller, { p -> playerOpen = false; open(p) }, scope)
    Devices.sheet.value?.let { DevicesSheet(controller, it, scope) }
    if (Outputs.sheet.value) OutputSheet()
    // One question at a time.
    // Support asks last, and only on a Home with nothing else open.
    if (includeDue(refresh)) IncludeQuestion(scope) else if (Filling.ask.value != null) FillQuestion() else if (Mixes.ask.value) MixQuestion() else SupportQuestion(
        page == Page.Home && !playerOpen && !Tv.on.value && !Selection.active && !BarLayout.editing.value && Activity.party.value == null &&
            Links.asking.value == null && menuSong == null && addingSong == null && Devices.sheet.value == null && !Outputs.sheet.value,
    )
    }
}

/** The Library's Local shelf (`LibraryTabs`). */
private const val LOCAL_TAB = 4

/** Keeps each of these songs that is not kept yet, and says what came of it. */
suspend fun keepSongs(ids: List<String>) {
    var added = 0
    var problem = ""
    for (id in ids.filterNot { Offline.isKept("song:$it") }) {
        val said = Offline.toggle("song", id)
        if (said.isEmpty()) added++ else problem = said
    }
    when {
        problem.isNotEmpty() -> Say.it(tr(problem), NoticeKind.Problem)
        added == 0 -> Say.it(tr("These songs are already kept offline."))
        !Net.mayDownload() -> Say.it(tr("Waiting for Wi-Fi"))
        else -> Say.it(trf("Keeping {0} offline.", count(added, "song")), NoticeKind.Done)
    }
}

/** What a pull on `page` asks again, then the page is drawn from the new answers (`onReload`). */
private suspend fun refreshPage(page: Page, onReload: () -> Unit) {
    when (page) {
        // Local lists this phone's own folder: pulling it reads the folder again.
        Page.LibraryTab(LOCAL_TAB) -> LocalMusic.scan(VizambaApp.app)
        // The library lives on this phone as a copy: pulling its page reads it from the server again.
        Page.Library, is Page.LibraryTab -> {
            Say.it(tr("Reading your library…"))
            val problem = withContext(Dispatchers.IO) { Native.sync() }
            if (problem.isEmpty()) { Say.it(tr("Library updated."), NoticeKind.Done) } else Say.it(syncProblem(problem, Credentials(VizambaApp.app).load()?.url.orEmpty()), NoticeKind.Problem)
        }
        // Your profile, the party and who is listening come from the Activity service when it is connected.
        Page.Profile, Page.Party, is Page.UserPage, is Page.People -> withContext(Dispatchers.IO) {
            Favourites.reload(); Offline.reload()
            if (Activity.connected.value) { Activity.reload(); Activity.reloadParty(); Activity.reloadChat() }
        }
        else -> withContext(Dispatchers.IO) { Favourites.reload(); Offline.reload() }
    }
    onReload()
    delay(300)
}

/** In Edit mode, which is started from Settings > Edit mode, a line at the top of any page says what to do, with RESET and DONE. */
@Composable
private fun EditLine() {
    val context = LocalContext.current
    val editing = BarLayout.editing.value
    val on = motionOn()
    androidx.compose.animation.AnimatedVisibility(
        editing,
        enter = androidx.compose.animation.expandVertically(tweenFor(Se.Motion.Page, on), expandFrom = Alignment.Top) + androidx.compose.animation.fadeIn(tweenFor(Se.Motion.Page, on), Se.Motion.PopupFrom),
        exit = androidx.compose.animation.shrinkVertically(tweenFor(Se.Motion.Leave, on, SeIn), shrinkTowards = Alignment.Top) + androidx.compose.animation.fadeOut(tweenFor(Se.Motion.Leave, on, SeIn)),
    ) {
        Row(Modifier.fillMaxWidth().background(Se.Accent.copy(alpha = Se.Tint.Current)).padding(start = Se.m, end = Se.xs), verticalAlignment = Alignment.CenterVertically) {
            Text(tr("Edit mode: tap a place in the bar, or a shelf of the Library, to change it; + adds a place. Hold a place or a shelf to move it."), style = Se.Caption.copy(color = Se.Primary), modifier = Modifier.weight(1f).padding(vertical = Se.xs))
            QuietButton(tr("Reset"), live = editing) {
                val before = BarLayout.items.toList()
                val tabs = LibraryTabs.visible.toList()
                BarLayout.reset(context)
                LibraryTabs.reset(context)
                Say.it(tr("The bar and the Library's shelves are back to their default."), NoticeKind.Done, tr("Undo") to { BarLayout.restore(context, before); LibraryTabs.restore(context, tabs) })
            }
            WordsButton(tr("Done"), primary = true, small = true, live = editing) { BarLayout.editing.value = false }
        }
    }
}

@Composable
fun NoticeHost(modifier: Modifier) {
    val notice = Say.current.value?.takeIf { drawsNotice(inPlayer = false, PartyInvites.covered) }
    val update = Updater.available.value?.takeIf { !Updater.hidden.value }
    Column(modifier.padding(start = Se.m, end = Se.m, bottom = Se.m).widthIn(max = Se.Size.NoticeMax), verticalArrangement = Arrangement.spacedBy(Se.xs), horizontalAlignment = Alignment.CenterHorizontally) {
        Passing(notice) { n, live -> NoticeCard(n, live) }
        Passing(update) { release, live -> UpdateBox(release, live) }
    }
}

/**
 * The page's notices lie behind a player that covers it, so the player draws them: one that asks something (an invitation) at the
 * top of the cover, news low (`asks` says which of the two places this is).
 */
fun playerNotice(asks: Boolean): Notice? = Say.current.value?.takeIf { drawsNotice(inPlayer = true, PartyInvites.covered) && (it.other != null) == asks }

@Composable
fun PlayerNotice(asks: Boolean, modifier: Modifier = Modifier) {
    val notice = playerNotice(asks)
    Box(modifier.padding(start = Se.m, end = Se.m, top = Se.xs).widthIn(max = Se.Size.NoticeMax)) { Passing(notice) { n, live -> NoticeCard(n, live) } }
}

@Composable
private fun NoticeCard(n: Notice, live: Boolean) {
    val left = n.left
    // A card on its way out no longer counts: the one that took its place does.
    val counting by androidx.compose.runtime.rememberUpdatedState(live)
    val interaction = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val held by androidx.compose.runtime.rememberUpdatedState(pressed)
    LaunchedEffect(n.id) {
        var last = androidx.compose.runtime.withFrameNanos { it }
        while (!n.stays && left.floatValue > 0f) {
            val now = androidx.compose.runtime.withFrameNanos { it }
            if (!held && counting) left.floatValue = (left.floatValue - (now - last) / 1_000_000f / n.lasts).coerceAtLeast(0f)
            last = now
        }
        if (!n.stays && Say.current.value?.id == n.id) Say.clear()
    }
    // A notice that takes another's place arrives like the first one did.
    Column(Modifier.fillMaxWidth().arriving(n.id, Se.Motion.Enter).background(Se.Overlay, Se.Soft).border(Se.Size.Hairline, Se.Strong, Se.Soft).clip(Se.Soft).then(if (live) Modifier.clickable(interactionSource = interaction, indication = null) { Say.clear() } else Modifier).semantics { liveRegion = androidx.compose.ui.semantics.LiveRegionMode.Polite }) {
        Row(Modifier.padding(horizontal = Se.m, vertical = Se.s), verticalAlignment = Alignment.CenterVertically) {
            Icon(when (n.kind) { NoticeKind.Problem -> Ph.WARNING; NoticeKind.Done -> Ph.CHECK; else -> Ph.INFO }, if (n.kind == NoticeKind.Problem) Se.Accent else Se.Secondary, Se.Size.IconS)
            Text(n.words, style = Se.Body, modifier = Modifier.weight(1f).padding(horizontal = Se.s))
            if (n.other == null) n.action?.let { (label, run) -> WordsButton(label, small = true, primary = true, live = live) { Say.clear(); run() } }
        }
        // Two buttons stand under the words, in their column.
        n.other?.let { (label, run) ->
            Row(Modifier.padding(start = Se.m + Se.Size.IconS + Se.s, end = Se.m, bottom = Se.xs), horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
                n.action?.let { (first, go) -> WordsButton(first, small = true, primary = true, live = live) { Say.clear(); go() } }
                QuietButton(label, live = live) { Say.clear(); run() }
            }
        }
        // The bottom edge is the cooldown (the rest of the edge stays `border.strong`), along its straight part only.
        // `left` changes every frame, so it is read while drawing: the card is not composed or laid out again for it.
        val accent = Se.Accent
        val rest = Se.Strong
        val rtl = androidx.compose.ui.platform.LocalLayoutDirection.current == androidx.compose.ui.unit.LayoutDirection.Rtl
        Box(
            Modifier.fillMaxWidth().padding(horizontal = Themes.now.soft).height(Se.Size.Rail).drawBehind {
                val (start, width) = cooldownSpan(size.width, left.floatValue, rtl)
                drawRect(rest)
                drawRect(accent, androidx.compose.ui.geometry.Offset(start, 0f), androidx.compose.ui.geometry.Size(width, size.height))
            },
        )
    }
}

/** Where the accent part of a notice's cooldown starts, and how wide it is, on a line `line` pixels long with `left` (0 to 1) to go. */
fun cooldownSpan(line: Float, left: Float, rtl: Boolean): Pair<Float, Float> {
    val width = line * left.coerceIn(0f, 1f)
    return (if (rtl) line - width else 0f) to width
}

@Composable
private fun UpdateBox(release: Release, live: Boolean) {
    val stage = Updater.stage.value
    Column(Modifier.fillMaxWidth().background(Se.Overlay, Se.Soft).border(Se.Size.Hairline, Se.Strong, Se.Soft).padding(Se.m)) {
        Text(trf(if (stage == UpdateStage.Ready) "Vizamba {0} is ready to install." else "Vizamba {0} is available.", release.version), style = Se.Body)
        if (Updater.status.value.isNotEmpty() && stage != UpdateStage.Downloading) Text(Updater.status.value, style = Se.Caption, modifier = Modifier.padding(top = Se.xxs))
        if (stage == UpdateStage.Downloading) DownloadMeter(Updater.progress.value, Modifier.padding(top = Se.xs))
        Row(Modifier.fillMaxWidth().padding(top = Se.xs), horizontalArrangement = Arrangement.spacedBy(Se.xs, Alignment.End), verticalAlignment = Alignment.CenterVertically) {
            QuietButton(tr("Later"), live = live) { Updater.hidden.value = true }
            UpdateButtonView(live = live)
        }
    }
}

/** Opens a page from anywhere (a name that is a link); from the full player it closes the player first. */
val LocalOpen = androidx.compose.runtime.compositionLocalOf<(Page) -> Unit> { {} }
val LocalOpenPlayer = androidx.compose.runtime.compositionLocalOf<() -> Unit> { {} }
val LocalAddToPlaylist = androidx.compose.runtime.compositionLocalOf<(Song) -> Unit> { {} }

/** Pressing the Search place again (a double tap) puts the keyboard in the search field. */
object SearchFocus { val tick = androidx.compose.runtime.mutableIntStateOf(0) }

typealias Play = (List<Song>, Int) -> Unit

/** Makes `songs` the queue, starting at `from`, and plays. */
fun playQueue(controller: MediaController, songs: List<Song>, from: Int, positionMs: Long = 0) {
    if (songs.isEmpty() || DjLock.refuse()) return
    controller.setMediaItems(songs.map(::mediaItemOf), from.coerceIn(0, songs.size - 1), positionMs)
    controller.prepare()
    controller.play()
}

fun mediaItemOf(song: Song): MediaItem {
    val art = if (song.coverArt != null) Uri.parse(Library.cover(song.coverArt, 512)) else null
    return MediaItem.Builder()
        .setMediaId(mediaIdOf(song.id))
        .setMediaMetadata(MediaMetadata.Builder().setTitle(song.title).setArtist(song.artist).setAlbumTitle(song.album).setArtworkUri(art).setExtras(android.os.Bundle().apply { putString("artistId", song.artistId); putString("albumId", song.albumId) }).build())
        .build()
}

@Composable
private fun PartySync(controller: MediaController?) {
    LaunchedEffect(controller, Activity.connected.value) {
        if (controller != null && Activity.connected.value) PartyFollow.run(controller) else PartyFollow.active = false
    }
    LaunchedEffect(controller, Activity.connected.value) {
        while (Activity.connected.value) {
            delay(3000)
            val party = Activity.party.value
            if (party == null || Activity.isMe(party.leader)) PartyFollow.held.value = false
            if (party == null || Activity.isMe(party.leader) || controller == null || !DjLock.heardLately()) {
                // No longer following: the member's repeat comes back.
                val back = DjLock.repeatBefore
                if (back != null && controller != null) { DjLock.repeatBefore = null; controller.repeatMode = back }
                continue
            }
            // After the music was moved to another device, the DJ is followed again only once it is played here.
            if (Devices.handedOver) { if (controller.playWhenReady) Devices.handedOver = false else continue }
            fun drive(steps: () -> Unit) {
                // A phone that paused by itself stays so until Play (or until it takes the music up again).
                if (PartyFollow.gone || PartyFollow.held.value || Activity.party.value?.leader != party.leader) return
                controller.sendCustomCommand(DjLock.Begin, android.os.Bundle.EMPTY)
                steps()
                controller.sendCustomCommand(DjLock.End, android.os.Bundle.EMPTY)
            }
            withContext(Dispatchers.IO) { Activity.reload() }
            // The party may have been left, or have another DJ, while the service was asked.
            if (Activity.party.value?.leader != party.leader) continue
            val dj = Activity.listeners.firstOrNull { it.user == party.leader } ?: continue
            if (dj.songId.isEmpty()) continue
            val expected = dj.positionMs + if (dj.playing) (System.currentTimeMillis() - dj.updatedAtMs).coerceAtLeast(0) else 0L
            // A song of the DJ's never loops here: what comes next is theirs to say.
            if (controller.repeatMode != Player.REPEAT_MODE_OFF) {
                if (DjLock.repeatBefore == null) DjLock.repeatBefore = controller.repeatMode
                controller.sendCustomCommand(DjLock.Begin, android.os.Bundle.EMPTY)
                controller.repeatMode = Player.REPEAT_MODE_OFF
                controller.sendCustomCommand(DjLock.End, android.os.Bundle.EMPTY)
            }
            // The party's shared state is followed by PartyFollow; the rest is for an older service or a DJ on an older Vizamba.
            if (PartyFollow.active) continue
            val current = controller.currentMediaItem?.mediaId?.removePrefix("srv:")
            if (current != dj.songId) {
                // A song not in this phone's copy of the library still plays by its id.
                val song = withContext(Dispatchers.IO) { Library.song(dj.songId) } ?: Song(dj.songId, dj.title, dj.artist, "", null, null, (dj.durationMs / 1000).toInt())
                drive {
                    controller.setMediaItems(listOf(mediaItemOf(song)), 0, expected.coerceAtLeast(0))
                    controller.prepare()
                    if (dj.playing) controller.play() else controller.pause()
                }
            } else {
                drive {
                    if (dj.playing && !controller.isPlaying) controller.play()
                    if (!dj.playing && controller.isPlaying) controller.pause()
                    if (dj.playing && kotlin.math.abs(controller.currentPosition - expected) > 3000) controller.seekTo(expected.coerceAtLeast(0))
                }
            }
        }
    }
}

/** The accent follows the playing song's cover whatever layout is shown. */
@Composable
private fun AccentFromPlayer(controller: MediaController?) {
    val context = LocalContext.current
    var art by remember { mutableStateOf<Uri?>(null) }
    var loaded by remember { mutableStateOf(false) }
    DisposableEffect(controller) {
        val listener = object : Player.Listener {
            override fun onMediaMetadataChanged(mediaMetadata: MediaMetadata) { art = mediaMetadata.artworkUri }
            override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) { loaded = mediaItem != null; CurrentSong.id.value = libraryId(mediaItem?.mediaId) ?: ""; Radio.onAir.value = mediaItem?.mediaId?.takeIf(::isRadio)?.removePrefix("radio:") ?: "" }
            override fun onIsPlayingChanged(isPlaying: Boolean) { CurrentSong.playing.value = isPlaying }
        }
        CurrentSong.id.value = libraryId(controller?.currentMediaItem?.mediaId) ?: ""
        Radio.onAir.value = controller?.currentMediaItem?.mediaId?.takeIf(::isRadio)?.removePrefix("radio:") ?: ""
        CurrentSong.playing.value = controller?.isPlaying == true
        art = controller?.mediaMetadata?.artworkUri
        loaded = controller?.currentMediaItem != null
        controller?.addListener(listener)
        onDispose { controller?.removeListener(listener) }
    }
    AccentFollows(context, art?.toString()?.let { CoverRef(it.substringAfter("id=").substringBefore('&'), 512, it) }, without = art == null && loaded)
}

/** The song that plays now, so a row can mark it. */
object CurrentSong { val id = mutableStateOf(""); val playing = mutableStateOf(false) }

@Composable
fun ConfirmDialog(title: String, words: String, yes: String, no: () -> Unit, cancel: String = "Cancel", icon: Char? = null, extra: (@Composable () -> Unit)? = null, confirm: () -> Unit) {
    androidx.compose.ui.window.Dialog(onDismissRequest = no) {
        Column(Modifier.fillMaxWidth().background(Se.Overlay, Se.Soft).border(Se.Size.Hairline, Se.Strong, Se.Soft).padding(Se.m)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.s)) {
                icon?.let { Icon(it) }
                Text(title, style = Se.Subtitle)
            }
            Spacer(Modifier.height(Se.xs))
            Text(tr(words), style = Se.Body.copy(color = Se.Secondary))
            // A choice that goes with the answer (a switch).
            extra?.let {
                Spacer(Modifier.height(Se.s))
                OutsideBoxes(it)
            }
            Spacer(Modifier.height(if (extra != null) Se.s else Se.m))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Se.xs, Alignment.End)) {
                QuietButton(tr(cancel), onClick = no)
                WordsButton(tr(yes), primary = true, onClick = confirm)
            }
        }
    }
}
