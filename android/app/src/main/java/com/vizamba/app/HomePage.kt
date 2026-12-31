package com.vizamba.app

import androidx.compose.ui.text.font.FontWeight
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.ui.layout.layout
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.media3.common.Player
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
private fun ElsewhereCard() {
    val scope = rememberCoroutineScope()
    // The devices are asked about while the card's place is on screen.
    LaunchedEffect(Unit) {
        while (true) {
            if (Devices.visible && Devices.ready()) withContext(Dispatchers.IO) { Devices.refresh() }
            delay(10_000)
        }
    }
    // What this phone is playing right now, if it plays.
    val controller = LocalPlayerController.current
    var playingHere by remember { mutableStateOf<String?>(null) }
    DisposableEffect(controller) {
        fun read(player: Player?) { playingHere = player?.takeIf { it.isPlaying }?.currentMediaItem?.mediaMetadata?.title?.toString() }
        val listener = object : Player.Listener {
            override fun onEvents(player: Player, events: Player.Events) = read(player)
        }
        controller?.addListener(listener)
        read(controller)
        onDispose { controller?.removeListener(listener) }
    }
    // A failed asking empties the list: the card keeps what it showed rather than blinking out.
    val failed = Devices.error.value.isNotEmpty()
    val answered = if (failed) null else shownElsewhere(Devices.list.value, playingHere)
    var held by remember { mutableStateOf<OtherDevice?>(null) }
    LaunchedEffect(answered, failed) { if (!failed) held = answered }
    if (!Devices.ready()) return
    val device = (if (failed) held else answered) ?: return
    val title = device.playsTitle ?: return
    val artist = device.playsArtist
    // The service says only the words: the song is looked for in the library, for its picture and to pass it on.
    val song by androidx.compose.runtime.produceState<Song?>(null, title, artist) {
        value = withContext(Dispatchers.IO) { Library.search(title).songs.firstOrNull { it.title == title && it.artist == artist && !isLocal(it.id) } }
    }
    var suggesting by remember { mutableStateOf(false) }
    val tick = tickHaptic()
    val where = trf(if (device.playing) "Playing on {0}" else "Paused on {0}", device.shownName)
    val move = { Devices.sheet.value = DeviceSheet(null) }
    Row(
        Modifier.fillMaxWidth().padding(start = Se.m, end = Se.m, bottom = Se.m).songCard().accentWash()
            .clickable(onClickLabel = tr("Switch device")) { move() }.padding(Se.s),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val found = song?.coverArt
        if (found != null) Cover(coverOf(found, COVER_PX), Se.Size.HomeHero)
        else Box(Modifier.size(Se.Size.HomeHero).clip(Se.Soft).background(Se.Field), contentAlignment = Alignment.Center) { Icon(if (device.computer) Ph.LAPTOP else Ph.DEVICE_MOBILE, Se.Secondary, Se.Size.IconL) }
        Column(Modifier.weight(1f).padding(start = Se.s)) {
            Text(where.upper(), style = Se.Label.copy(color = Se.Accent), maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(title, style = Se.Subtitle, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(artist, style = Se.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis)
            // Play here is the card's one primary; the rest are plain icons beside it.
            Row(Modifier.padding(top = Se.xs), horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalAlignment = Alignment.CenterVertically) {
                // A hidden phone can send, but nothing can be sent back to it.
                if (Settings.showDevices.value && device.movable) Box(Modifier.background(Se.Accent.copy(alpha = Se.Tint.Fill), Se.Soft)) {
                    IconButton(Ph.PLAY, tr("Play here"), inkOn(Themes.now, Se.Accent, Se.Tint.Fill), enabled = !DjLock.playPauseLocked(), why = DjLock.why()) {
                        if (!DjLock.refusePlayPause()) { tick(); scope.launch { Devices.playHere(device.id) } }
                    }
                }
                IconButton(Ph.DEVICES, tr("Switch device"), Se.Secondary) { move() }
                song?.takeIf { canPassOn(it.id) }?.let {
                    IconButton(Ph.SHARE_NETWORK, tr("Suggest to someone"), Se.Secondary) { suggesting = true }
                }
            }
        }
    }
    song?.let { if (suggesting) SuggestDialog(it.id, title, artist, scope) { suggesting = false } }
}

/**
 * The other device the card is about: one that plays, else one that is paused. A paused song this phone is playing itself
 * right now (just taken over, say) is left out: Play here would pull the older place over it.
 */
internal fun shownElsewhere(devices: List<OtherDevice>, playingHere: String?): OtherDevice? =
    devices.filter { !it.playsTitle.isNullOrEmpty() && (it.playing || it.playsTitle != playingHere) }.sortedByDescending { it.playing }.firstOrNull()

/** Home, as on the desktop: most played albums (in a glow), the shuffle cards, most played songs, playlists, recently added, artists. */
@Composable
fun HomeScreen(refresh: Int, open: (Page) -> Unit, play: Play) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val pageW = LocalPageW.current
    // Tiles grow with the page up to a limit, and on a low screen are no taller than a third of it.
    val screenH = androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp
    val tileW = (pageW * 0.38f).coerceIn(Se.Size.TileMin, tileMax(Se.Size.HomeTileMax)).coerceAtMost((screenH * 0.34f).dp).coerceAtLeast(Se.Size.TileMin)
    // What the server answered is kept, so coming back to Home shows it at once instead of something else first.
    val most by androidx.compose.runtime.produceState(HomeCache.most(refresh), refresh) {
        value = HomeCache.most(refresh) ?: withContext(Dispatchers.IO) {
            val server = Library.frequentAlbums(20)
            // The phone's own albums compete by what was played here.
            val f = if (Library.holdsLocal()) mostPlayed(server, Library.albums(0, 100_000), PlayStats.albumPlays(context), 20) else server
            Most(if (f.isNotEmpty()) true to f else false to HomeCache.albums(refresh).take(20))
        }.also { HomeCache.setMost(refresh, it) }
    }
    val newest by androidx.compose.runtime.produceState(HomeCache.newest(refresh) ?: emptyList(), refresh) {
        value = HomeCache.newest(refresh) ?: withContext(Dispatchers.IO) { Library.newestAlbums(20) }.also { HomeCache.setNewest(refresh, it) }
    }
    val playlists by produceList(refresh to Mixes.changed.intValue) { Library.playlists() }
    val artists by produceList(refresh) { Library.artists(0, 20) }
    val top by produceList(refresh) { PlayStats.topSongs(context, 10) }
    val favourites by produceList(refresh to Favourites.count()) { Favourites.songs().take(20) }
    val albums = most?.albums ?: emptyList()
    // Read here, outside the list's builder, so a change in Settings reaches Home at once.
    val classic = Settings.homeAlbums.value == HomeAlbums.Classic
    // Asked again with every refresh: a list read inside an item would keep its first answer while Home stays on screen.
    val songCount = androidx.compose.runtime.remember(refresh) { Library.counts()?.songs ?: 0 }
        val empty = albums.isEmpty() && playlists.isEmpty() && artists.isEmpty()
    // The gradient behind the top of Home takes the colour of the front album; without one (or with the cards) the accent,
    // which follows the song played.
    val frontRow = androidx.compose.foundation.pager.rememberPagerState { albums.size }
    val selected = coverColour(albums.getOrNull(frontRow.currentPage)?.coverArt?.takeIf { classic })
    val wash by androidx.compose.animation.animateColorAsState(selected ?: Se.Accent, seTween(Se.Motion.Accent), label = "home-wash")
    val list = androidx.compose.foundation.lazy.rememberLazyListState()
    HomeFrame(list, wash) {
        // Files without tags make songs but no album and no artist: then there is nothing to wait for.
        val none = songCount == 0
        // The top of Home is one item: the gradient goes by how far it has scrolled.
        item {
            ElsewhereCard()
            playlists.firstOrNull { isTodayMix(it.comment) }?.let { mix ->
                MixCard(coverOf(mix.coverArt, COVER_PX), mix.songs, { scope.launch { withContext(Dispatchers.IO) { Library.playlistSongs(mix.id) }.takeIf { it.isNotEmpty() }?.let { play(it, 0) } } }) { open(Page.PlaylistPage(mix.id)) }
            }
            if (empty && none) EmptyState(Ph.MUSIC_NOTES, tr("No music yet"), tr("Your library is empty. Connect a server in Settings, or play music files from Library > Local."), tr("Settings") to { open(Page.Settings) })

            // Most played albums: the front one with its name box, or (Settings > Colour and motion > Home albums) a row of cards.
            val mostTitle = tr(if (most?.frequent != false) "Most played albums" else "Albums")
            if (albums.isNotEmpty() || most == null) Column(Modifier.fillMaxWidth().padding(bottom = Se.m)) {
                SectionHeader(mostTitle) { if (albums.isNotEmpty()) ShowAllButton { open(Page.LibraryTab(1)) } }
                if (albums.isEmpty()) FrontSkeleton()
                else if (classic) FrontAlbums(albums, frontRow, { open(Page.AlbumPage(it)) }) { id -> scope.launch { withContext(Dispatchers.IO) { Library.album(id)?.second }?.takeIf { it.isNotEmpty() }?.let { play(it, 0) } } }
                else Carousel(tileW) { items(albums, key = { "m" + it.id }) { AlbumCard(it, tileW * 1.25f) { open(Page.AlbumPage(it.id)) } } }
            }
        }

        // Shuffle: start music without choosing an album or a song. All songs leads; the two others share the row under it.
        item {
            val songs = songCount
            val anyCovers = dealtCovers("all", "$refresh")
            val liked = favourites.mapNotNull { it.coverArt }.distinct().take(3)
            // Dealt again after each press that played something.
            var deals by androidx.compose.runtime.saveable.rememberSaveable { mutableIntStateOf(0) }
            val surprise = dealtCovers("dice", "$refresh:$deals")
            val shuffleAll: () -> Unit = { scope.launch { play(withContext(Dispatchers.IO) { Library.songs(0, 100_000).shuffled().take(200) }, 0) } }
            val shuffleLiked: () -> Unit = { scope.launch { play(withContext(Dispatchers.IO) { Favourites.songs().shuffled() }, 0) } }
            val dealOne: () -> Unit = { scope.launch { val songsOf = withContext(Dispatchers.IO) { Library.randomAlbums(1).firstOrNull()?.let { Library.album(it.id)?.second } }; if (!songsOf.isNullOrEmpty()) { play(songsOf, 0); if (!DjLock.on()) deals++ } } }
            val liking = Favourites.count()
            // No two cards look alike: another of a card's covers comes to the front, or its colour is turned.
            val fans = listOf(anyCovers.orEmpty(), liked, surprise.orEmpty())
            // A card whose covers are still being read shows nothing in their place, one that has none its icon.
            val read = listOf(anyCovers != null, favourites.isNotEmpty(), surprise != null)
            val tints = fans.map { fan -> List(3) { coverColour(fan.getOrNull(it)) }.take(fan.take(3).size) }
            val usable = listOf(songs > 0, liking > 0, songs > 0)
            val colours = cardColours(tints.mapIndexed { i, t -> t.takeIf { usable[i] } })
            val dealtTo = fans.mapIndexed { i, fan -> fronted(fan, colours[i].first) }
            val across = pageW - Se.m * 2
            val stacked = stacks()
            val half = if (stacked) across else (across - Se.s) / 2
            val lead = Fan.sideFor(across.value, Se.Size.FanLead.value).dp
            val small = Fan.sideFor(half.value - 2 * Se.xxs.value, Se.Size.FanSmall.value).dp
            val names = listOf(tr("Favourites"), tr("Surprise me"))
            val above = iconsAbove(names, half)
            val card: @Composable (Int, Char, String, String, String, () -> Unit, Modifier) -> Unit = { i, glyph, name, detail, action, go, m ->
                KindCard(glyph, name, detail, usable[i], i == 0, i > 0 && above, if (i == 0) lead else small, m, colours[i].second, dealtTo[i].size.takeIf { read[i] }, action, go) { k, side -> SharpCover(dealtTo[i][k], side) }
            }
            Column(Modifier.padding(bottom = Se.m)) {
                SectionHeader(tr("Shuffle"))
                Column(Modifier.padding(horizontal = Se.m), verticalArrangement = Arrangement.spacedBy(Se.s)) {
                    card(0, Ph.SHUFFLE, tr("All songs"), count(songs, "song"), tr("Shuffle"), shuffleAll, Modifier.fillMaxWidth())
                    val two: List<@Composable (Modifier) -> Unit> = listOf(
                        { m -> card(1, Ph.STAR, names[0], count(liking, "song"), tr("Shuffle"), shuffleLiked, m) },
                        { m -> card(2, Ph.DICE, names[1], tr("A random album"), tr("Play"), dealOne, m) },
                    )
                    if (stacked) two.forEach { it(Modifier.fillMaxWidth()) }
                    else Row(Modifier.height(androidx.compose.foundation.layout.IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(Se.s)) { two.forEach { it(Modifier.weight(1f).fillMaxHeight()) } }
                }
            }
        }

        // Most played songs, with how often each was played; the actions of the whole list sit in the header.
        if (top.isNotEmpty()) {
            item {
                SectionHeader(tr("Most played songs")) {
                    IconButton(Ph.PLAY, tr("Play these songs"), Se.Accent) { play(top.map { it.first }, 0) }
                    IconButton(Ph.SHUFFLE, tr("Shuffle these songs"), Se.Secondary) { play(top.map { it.first }.shuffled(), 0) }
                    // The phone's own files are on it already.
                    val theirs = top.map { it.first.id }.filterNot(::isLocal)
                    if (theirs.isNotEmpty()) IconButton(Ph.DOWNLOAD, tr("Keep these songs offline"), Se.Secondary) { scope.launch { keepSongs(theirs) } }
                }
            }
            itemsIndexed(top, key = { _, p -> "t" + p.first.id }) { i, (song, n) -> SongCard(song, if (pageW >= Bp.Compact) count(n, "play") else null) { play(top.map { it.first }, i) } }
            item { Spacer(Modifier.height(Se.m)) }
        }

        item { SectionHeader(tr("Playlists")) { ShowAllButton { open(Page.LibraryTab(3)) } } }
        item {
            Carousel(tileW) {
                item(key = "fav") { Tile(null, tr("Favourites"), count(Favourites.count(), "song"), null, tileW, Ph.STAR, ink = Se.Accent) { open(Page.Favourites) } }
                items(playlists, key = { "p" + it.id }) { p -> Tile(p.id, p.name, count(p.songs, "song"), coverOf(p.coverArt, COVER_PX), tileW, Ph.PLAYLIST, smart = p.smart) { open(Page.PlaylistPage(p.id)) } }
            }
        }
        val madeForYou = playlists.filter { it.madeForYou }
        if (madeForYou.isNotEmpty()) {
            item { Spacer(Modifier.height(Se.m)) }
            item { SectionHeader(tr("Made for you")) { ShowAllButton { open(Page.LibraryTab(3)) } } }
            item {
                Carousel(tileW) {
                    items(madeForYou, key = { "f" + it.id }) { p ->
                        val songs = count(p.songs, "song")
                        Tile(p.id, p.shortName ?: p.name, if (p.fromPlugin) "ListenBrainz · $songs" else songs, coverOf(p.coverArt, COVER_PX), tileW, Ph.PLAYLIST) { open(Page.PlaylistPage(p.id)) }
                    }
                }
            }
        }
        if (newest.isNotEmpty()) {
            item { Spacer(Modifier.height(Se.m)) }
            item { SectionHeader(tr("Recently added")) { ShowAllButton { open(Page.LibraryTab(1)) } } }
            // Two rows of small cards, one page of them scrolling sideways.
            item {
                Carousel(Se.Size.HomeWide) {
                    items(newest.chunked(2), key = { "n" + it.first().id }) { two ->
                        Column(verticalArrangement = Arrangement.spacedBy(Se.xs)) {
                            two.forEach { SmallCard(it.id, it.name, it.artist, coverOf(it.coverArt, COVER_PX), Modifier.width(Se.Size.HomeWide)) { open(Page.AlbumPage(it.id)) } }
                        }
                    }
                }
            }
        }
        if (artists.isNotEmpty()) {
            item { Spacer(Modifier.height(Se.m)) }
            item { SectionHeader(tr("Artists")) { ShowAllButton { open(Page.LibraryTab(0)) } } }
            item { Carousel(Se.Size.HomeWide) { items(artists, key = { "a" + it.id }) { WidePicture(it.id, it.name, count(it.albums, "album"), Modifier.size(Se.Size.HomeWide, Se.Size.HomeWideH)) { open(Page.ArtistPage(it.id)) } } } }
        }
    }
}

@Composable
private fun HomeFrame(list: androidx.compose.foundation.lazy.LazyListState, wash: androidx.compose.ui.graphics.Color, content: androidx.compose.foundation.lazy.LazyListScope.() -> Unit) = WashFrame(list, wash, 0, {
    if (!Selection.active) Row(Modifier.fillMaxWidth().height(Se.Size.HeaderH).padding(start = headerStart(Se.m), end = headerEnd(Se.xs)), verticalAlignment = Alignment.CenterVertically) {
        // The logo is drawn small, but what takes the finger is a full target.
        Box(Modifier.height(Se.Target).clickable(onClickLabel = tr("Home")) { ToTop.ask() }, contentAlignment = Alignment.Center) { Wordmark(Modifier.height(Se.Size.BarLogo)) }
    }
}, content)

/** The gradient behind a page's head, from behind the status bar down. `scrolled` is how far the page has gone under it, in pixels. */
@Composable
fun HeadWash(wash: androidx.compose.ui.graphics.Color, seed: Int, scrolled: () -> Int) {
    if (!Settings.gradients.value || !Themes.now.gradients) return
    val density = androidx.compose.ui.platform.LocalDensity.current
    val bar = WindowInsets.statusBars.getTop(density)
    val gone = with(density) { Se.Size.HomeGlow.roundToPx() }
    Box(
        Modifier.layout { m, c ->
            val p = m.measure(androidx.compose.ui.unit.Constraints.fixed(c.maxWidth, bar + Se.Size.HeaderH.roundToPx() + gone))
            layout(p.width, 0) { p.placeWithLayer(0, -bar - scrolled()) { alpha = 1f - scrolled().toFloat() / gone; compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.ModulateAlpha } }
        }.flowField(wash, Se.Base, flowLimit(Se.Base, Se.Secondary), seed, Se.FlowField.HomeFadeFrom),
    )
}

/**
 * A page whose head lies on a gradient that reaches up behind the status bar (Home, a profile). It scrolls away with the page, and
 * the head is then the page's own colour. `seed` is the page's own drift.
 */
@Composable
fun WashFrame(list: androidx.compose.foundation.lazy.LazyListState, wash: androidx.compose.ui.graphics.Color, seed: Int, header: @Composable () -> Unit, content: androidx.compose.foundation.lazy.LazyListScope.() -> Unit) {
    val gone = with(androidx.compose.ui.platform.LocalDensity.current) { Se.Size.HomeGlow.roundToPx() }
    val scrolled = { if (list.firstVisibleItemIndex > 0) gone else list.firstVisibleItemScrollOffset.coerceAtMost(gone) }
    val seen by remember(list) { androidx.compose.runtime.derivedStateOf { scrolled() < gone } }
    Box(Modifier.fillMaxSize()) {
        if (seen) HeadWash(wash, seed, scrolled)
        Column(Modifier.fillMaxSize()) {
            header()
            SeLazyColumn(Modifier.fillMaxSize(), list, androidx.compose.foundation.layout.PaddingValues(bottom = Se.Size.ListEnd), content)
        }
    }
}

/** Home's first box: the server's most played albums, or (when it has none) a shuffle of the library. */
private class Most(pair: Pair<Boolean, List<Album>>) { val frequent = pair.first; val albums = pair.second }

private object HomeCache {
    private var mostKey = -1
    private var mostValue: Most? = null
    private var newestKey = -1
    private var newestValue: List<Album>? = null
    fun most(refresh: Int): Most? = mostValue.takeIf { mostKey == refresh }
    fun setMost(refresh: Int, v: Most) { mostKey = refresh; mostValue = v }
    fun newest(refresh: Int): List<Album>? = newestValue.takeIf { newestKey == refresh }
    fun setNewest(refresh: Int, v: List<Album>) { newestKey = refresh; newestValue = v }

    private var key = -1
    private var list: List<Album> = emptyList()

    fun albums(refresh: Int): List<Album> {
        if (key != refresh || list.isEmpty()) {
            list = Library.albums(0, 60).shuffled()
            key = refresh
        }
        return list
    }
}
