package com.vizamba.app

import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The cover of a queue item, as the app asks for it (the item carries the cover's address; its id is in it). */
fun coverOfItem(item: MediaItem?, px: Int): CoverRef? {
    val uri: Uri = item?.mediaMetadata?.artworkUri ?: return null
    // A picture from a file on the phone has no server id: its path stands in.
    val id = uri.getQueryParameter("id") ?: uri.takeIf { it.scheme == "file" }?.path ?: return null
    return CoverRef(id, px, uri.toString())
}

/** What the player knows of the song that plays. `mode` is what it shows: 0 the cover, 1 the lyrics, 2 the queue, 3 the visualizer. */
class PlayerNow {
    var item by mutableStateOf<MediaItem?>(null)
    var next by mutableStateOf<MediaItem?>(null)
    var playing by mutableStateOf(false)
    var repeat by mutableIntStateOf(Player.REPEAT_MODE_OFF)
    var shuffle by mutableStateOf(false)
    var position by mutableLongStateOf(0L)
    var duration by mutableLongStateOf(0L)
    var current by mutableIntStateOf(0)
    var version by mutableIntStateOf(0)
    /** Whole seconds left of the pause before the next song; null while none runs. */
    var waiting by mutableStateOf<Int?>(null)
    var mode by mutableIntStateOf(0)
    val live get() = isRadio(item?.mediaId)

    fun read(player: Player) {
        item = player.currentMediaItem
        next = player.nextMediaItemIndex.takeIf { it >= 0 && it < player.mediaItemCount && player.repeatMode != Player.REPEAT_MODE_ONE }?.let(player::getMediaItemAt)
        playing = player.isPlaying
        repeat = player.repeatMode
        shuffle = player.shuffleModeEnabled
        current = player.currentMediaItemIndex
    }
}

@Composable
private fun playerNow(controller: MediaController?): PlayerNow {
    val now = remember { PlayerNow() }
    DisposableEffect(controller) {
        val listener = object : Player.Listener {
            override fun onEvents(player: Player, events: Player.Events) { now.read(player); now.version++ }
        }
        controller?.addListener(listener)
        controller?.let(now::read)
        onDispose { controller?.removeListener(listener) }
    }
    LaunchedEffect(controller) {
        while (true) {
            controller?.let {
                now.position = it.currentPosition
                now.duration = it.duration.takeIf { d -> d > 0 } ?: 0L
                now.waiting = pauseSeconds(Native.waiting())
            }
            delay(300)
        }
    }
    return now
}

@Composable
private fun artistLine(at: PlayerNow, controller: MediaController?): String {
    val left = at.waiting ?: return at.item?.mediaMetadata?.artist?.toString() ?: ""
    val held = controller?.playWhenReady == false
    val again = at.repeat == Player.REPEAT_MODE_ONE || at.next?.mediaId == at.item?.mediaId
    return trf(if (again) (if (held) "Paused · repeats in {0}" else "Repeats in {0}") else if (held) "Paused · next song in {0}" else "Next song in {0}", if (left >= 60) "%d:%02d".format(left / 60, left % 60) else "$left s")
}

/** Close, what is shown (in a party: the party, a way to its page), the sleep timer and the devices. */
@Composable
private fun PlayerHead(at: PlayerNow, low: Boolean, canMove: Boolean, onClose: (() -> Unit)?) {
    val open = LocalOpen.current
    val party = partyWords()
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        // The name needs about 90 dp beside the icons: with less, the icons (the chosen one in the accent) say it.
        val room = headRoom(maxWidth.value, icons = if (canMove) 2 else 1, closes = onClose != null, party = party != null, picks = at.mode == 3)
        Row(Modifier.fillMaxWidth().heightIn(min = if (low) Se.Target else Se.Size.ActionBar).padding(horizontal = Se.xs), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
            if (onClose != null) IconButton(Ph.CARET_DOWN, tr("Close the player"), Se.Primary, onClick = onClose)
            val side = Modifier.weight(1f)
            if (party != null) Row(side.heightIn(min = Se.Target).clip(Se.Soft).clickable(onClickLabel = tr("Open the Party")) { open(Page.Party) }.then(if (room.words) Modifier else Modifier.semantics { contentDescription = party }).padding(horizontal = Se.xs), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
                Icon(Ph.USERS_THREE, Se.Accent, Se.Size.IconM)
                if (room.words) Text(party, style = Se.Caption.copy(color = Se.Accent, fontWeight = FontWeight.Bold), maxLines = 1, overflow = TextOverflow.Ellipsis)
            } else if (room.words) Text(listOf(tr("NOW PLAYING"), tr("LYRICS"), tr("QUEUE"), tr("VISUALIZER"))[at.mode], style = Se.Label, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = side.padding(start = Se.xs))
            else Spacer(Modifier.weight(1f))
            if (at.mode == 3) VisualizerPick(room.pick.dp, Modifier.arriving(Unit, first = true))
            var sleepMenu by remember { mutableStateOf(false) }
            Box {
                IconButton(Ph.MOON, tr("Sleep timer"), if (SleepTimer.active()) Se.Accent else Se.Secondary, on = SleepTimer.active()) { sleepMenu = true }
                SeMenu(expanded = sleepMenu, onDismiss = { sleepMenu = false }) {
                    // What a running timer has left, on the items' own left edge.
                    if (SleepTimer.active()) Text(
                        if (SleepTimer.afterSong.value) tr("Playback stops when this song ends.") else trf("Playback stops in {0}.", trf("{0} min", minutesLeft(SleepTimer.endsAt.longValue, android.os.SystemClock.elapsedRealtime()))),
                        style = Se.Caption, modifier = Modifier.padding(horizontal = Se.s, vertical = Se.xs),
                    )
                    for ((label, minutes) in listOf("15 minutes" to 15, "30 minutes" to 30, "45 minutes" to 45, "1 hour" to 60)) {
                        androidx.compose.material3.DropdownMenuItem(text = { Text(tr(label), style = Se.Body) }, onClick = { SleepTimer.setMinutes(minutes); Say.it(trf("Playback stops in {0}.", tr(label))); sleepMenu = false })
                    }
                    androidx.compose.material3.DropdownMenuItem(text = { Text(tr("End of this song"), style = Se.Body) }, onClick = { SleepTimer.setAfterSong(); Say.it(tr("Playback stops when this song ends.")); sleepMenu = false })
                    if (SleepTimer.active()) androidx.compose.material3.DropdownMenuItem(text = { Text(tr("Turn off"), style = Se.Body.copy(color = Se.Accent)) }, onClick = { SleepTimer.off(); sleepMenu = false })
                }
            }
            if (canMove) IconButton(Ph.DEVICES, tr("Play on another device")) { Devices.sheet.value = DeviceSheet(null) }
        }
    }
}

/** `picture` is the cover in the small card and nothing in the box that hangs from the large one. */
@Composable
private fun PlayerBox(at: PlayerNow, controller: MediaController?, songId: String, picture: Boolean, low: Boolean, shape: androidx.compose.ui.graphics.Shape, open: (() -> Unit)?) {
    val go = LocalOpen.current
    val scope = rememberCoroutineScope()
    val tick = tickHaptic()
    val meta = at.item?.mediaMetadata
    // A whole box that opens the player leaves the names plain: a tap means one thing.
    val album = meta?.extras?.getString("albumId")?.takeIf { open == null }
    val artist = meta?.extras?.getString("artistId")?.takeIf { open == null && at.waiting == null }
    val press = if (open != null) Modifier.clickable(onClickLabel = tr("Open the player"), onClick = open) else Modifier
    val colour = if (Settings.accentFromCover.value) Accents.cover.value ?: Se.Accent else Se.Accent
    val box: @Composable (Modifier) -> Unit = { m ->
        NameBox(
            if (at.item == null) tr("Nothing playing") else meta?.title?.toString() ?: "", artistLine(at, controller), colour, m.then(press), style = if (low) Se.Subtitle else Se.Title, live = at.playing,
            nameGo = album?.let { id -> { go(Page.AlbumPage(id)) } }, lineGo = artist?.let { id -> { go(Page.ArtistPage(id)) } },
        ) {
            if (songId.isNotEmpty()) {
                val fav = Favourites.has(songId)
                IconButton(Ph.STAR, if (fav) tr("Remove from favourites") else tr("Add to favourites"), on = fav) {
                    tick()
                    scope.launch { Say.it(Favourites.toggle(songId), NoticeKind.Problem) }
                }
            }
        }
    }
    if (picture) PictureAndBox(if (low) Se.Size.NameBox else Se.Size.SmallCard, Modifier.clip(shape), { Box(press) { Cover(coverOfItem(at.item, 512), Dp.Unspecified, tileOf(at.item), fill = true, shape = RectangleShape) } }) { box(Modifier) }
    else box(Modifier.fillMaxWidth().clip(shape))
}

/** Carries a ground on up behind the system's status bar, where a page's own colour would otherwise stay in sight. */
@Composable
private fun Modifier.underStatusBar(ground: androidx.compose.ui.graphics.Color): Modifier {
    val bar = WindowInsets.statusBars.getTop(LocalDensity.current).toFloat()
    return drawBehind { drawRect(ground, androidx.compose.ui.geometry.Offset(0f, -bar), androidx.compose.ui.geometry.Size(size.width, bar)) }
}

/** What stands for a missing cover: a station keeps the sign it has in its list. */
internal fun tileOf(item: MediaItem?): Char = if (isRadio(item?.mediaId)) Ph.BROADCAST else Ph.MUSIC_NOTES

/** The cover as large as its place, cut evenly where that is not square. */
@Composable
private fun PlayerCover(item: MediaItem?, shape: androidx.compose.ui.graphics.Shape) {
    Box(Modifier.fillMaxSize()) {
        androidx.compose.animation.Crossfade(coverOfItem(item, 512), Modifier.fillMaxSize(), seTween(Se.Motion.Page), label = "cover") {
            Cover(it, Dp.Unspecified, tileOf(item), fill = true, shape = shape)
            SharpCover(serverCoverId(it?.id), Modifier.fillMaxSize().clip(shape), playerCoverPx(OfflinePrefs.now.value.originalCover))
        }
        // A moving cover lies over the still one (off at first: Settings > Appearance > Colour and motion).
        AnimatedCoverOverlay(serverCoverId(coverOfItem(item, 512)?.id), shape)
    }
}

/**
 * Puts the parts of an upright player where they belong (`playerRoom`): each keeps the height it needs, and what is left is the
 * cover's. With `content` instead of a cover, or with no room for one, the small card stands under the header. Where even that is
 * too much (a low screen with large text) the two times leave.
 */
@Composable
private fun PlayerStage(
    head: @Composable () -> Unit, cover: @Composable () -> Unit, box: @Composable (picture: Boolean) -> Unit, content: (@Composable () -> Unit)?, card: Boolean, least: Dp,
    under: @Composable (Dp) -> Unit, foot: @Composable (bare: Boolean) -> Unit, low: @Composable (Modifier) -> Unit, high: @Composable (Modifier) -> Unit,
) {
    SubcomposeLayout(Modifier.fillMaxSize()) { room ->
        val across = Constraints(minWidth = room.maxWidth, maxWidth = room.maxWidth)
        fun one(slot: String, c: Constraints, part: @Composable () -> Unit) = subcompose(slot) { Box(propagateMinConstraints = true) { part() } }.first().measure(c)
        val top = one("head", across, head)
        val whole = one("foot", across) { foot(false) }
        val plate = if (content == null) one("box", across) { box(false) } else null
        val fits = playerRoom(room.maxWidth.toFloat(), room.maxHeight.toFloat(), (top.height + whole.height + (plate?.height ?: 0)).toFloat(), least.toPx())
        val small = content != null || fits.small
        val named = if (!small) plate!! else if (card) one("card", across) { box(true) } else null
        val bottom = if (small && top.height + whole.height + (named?.height ?: 0) > room.maxHeight) one("bare", across) { foot(true) } else whole
        val art = if (small) null else one("cover", Constraints.fixed(room.maxWidth, fits.cover.toInt()), cover)
        val above = top.height + (art?.height ?: 0) + (named?.height ?: 0)
        val end = room.maxHeight - bottom.height
        val left = (end - above).coerceAtLeast(0)
        val between = if (content != null) one("content", Constraints.fixed(room.maxWidth, left), content) else one("under", Constraints.fixed(room.maxWidth, left)) { under(left.toDp()) }
        // A notice takes the place under the box where there is one, else it lies over the foot of the cover or of the content.
        val news = subcompose("news") { low(Modifier) }.map { it.measure(across.copy(minHeight = 0, maxHeight = room.maxHeight)) }
        val ask = subcompose("ask") { high(Modifier) }.map { it.measure(across.copy(minHeight = 0, maxHeight = room.maxHeight)) }
        layout(room.maxWidth, room.maxHeight) {
            top.placeRelative(0, 0)
            art?.placeRelative(0, top.height)
            named?.placeRelative(0, top.height + (art?.height ?: 0))
            between.placeRelative(0, above)
            bottom.placeRelative(0, end)
            val floor = if (content != null || left >= Se.Size.UnderCover.roundToPx()) end else above - (named?.height ?: 0)
            news.forEach { it.placeRelative(0, (floor - it.height - Se.xs.roundToPx()).coerceAtLeast(0)) }
            ask.forEach { it.placeRelative(0, top.height) }
        }
    }
}

/**
 * `embedded` is the player as a panel beside the page: no close button and no Back; `onOpen` is there where that panel is low (a
 * phone on its side), and a tap on its name box or cover opens the whole player.
 */
@Composable
fun FullPlayer(controller: MediaController?, embedded: Boolean = false, onOpen: (() -> Unit)? = null, onClose: () -> Unit) {
    if (!embedded) BackHandler(onBack = onClose)
    val scope = rememberCoroutineScope()
    val at = playerNow(controller)
    val playFocus = remember { FocusRequester() }
    LaunchedEffect(Unit) { if (Tv.on.value && embedded) runCatching { playFocus.requestFocus() } }
    val songId = libraryId(at.item?.mediaId) ?: ""
    // A file of this phone cannot move to another device.
    val canMove = Devices.ready() && !isLocal(songId)
    val songMenu = LocalSongMenu.current
    val menu = if (songId.isEmpty()) null else { -> scope.launch { withContext(Dispatchers.IO) { Library.song(songId) }?.let(songMenu) }; Unit }
    val show: (Int) -> Unit = { kind -> at.mode = if (at.mode == kind) 0 else kind }
    var pulled by remember { mutableFloatStateOf(0f) }
    val shutAt = with(LocalDensity.current) { (Se.Size.SwipeReach + Se.xl).toPx() }
    val close by rememberUpdatedState(onClose)
    val pull = if (embedded) Modifier else Modifier.pointerInput(Unit) {
        detectVerticalDragGestures(
            // Past the reach it slides on down from where the finger left it; short of it, it goes back.
            onDragEnd = { if (pulled > shutAt) close() else pulled = 0f },
            onDragCancel = { pulled = 0f },
        ) { change, drag -> change.consume(); pulled = (pulled + drag).coerceAtLeast(0f) }
    }
    BoxWithConstraints(
        // The panel's colour runs under the system's bar; what can be pressed stops above it. (Beside a page the frame keeps the side's bar off.)
        Modifier.fillMaxSize().graphicsLayer { translationY = pulled }.background(Se.Base).then(if (embedded) Modifier else Modifier.underStatusBar(Se.Base)).pointerInput(Unit) { detectTapGestures { } }
            .then(if (embedded) Modifier else Modifier.windowInsetsPadding(WindowInsets.navigationBars.only(WindowInsetsSides.Horizontal))),
    ) {
        val low = !Tv.on.value && maxHeight < Bp.LowH
        val sideways = low && maxWidth >= Bp.TwoColumn
        // From 600 dp a player that fills the screen has the queue in a second column.
        val beside = !embedded && !low && maxWidth >= Bp.Rail
        if (beside && at.mode == 2) at.mode = 0
        val words = songLyrics(songId, wanted = at.mode == 1 || (!low && Settings.underCover.value == UnderCover.Lyrics))

        val head: @Composable () -> Unit = { Box(pull) { PlayerHead(at, low, canMove, if (embedded) null else onClose) } }
        val foot: @Composable (Boolean) -> Unit = { bare ->
            Column {
                // On a low, narrow player what is shown takes the small card's room, and the queue the line's too (it marks the song itself).
                if (!(low && !sideways && at.mode == 2)) PlayerProgress(at, controller, low, bare)
                PlayerPanel(at, controller, low, queue = !beside, playFocus, menu, show)
            }
        }
        // Lyrics and the queue scroll up and down, so only the cover and the visualizer can be pulled.
        val content: (@Composable (foot: Boolean) -> Unit)? = if (at.mode == 0) null else { inset ->
            Box(Modifier.fillMaxSize().then(if (inset) Modifier.navigationBarsPadding() else Modifier).padding(horizontal = Se.m).padding(top = if (at.mode == 3) Se.s else 0.dp).arriving(at.mode).then(if (at.mode == 3) pull else Modifier)) {
                when (at.mode) {
                    1 -> LyricsView(words.lyrics, words.loaded, controller, songId)
                    2 -> QueueList(controller, at.current, at.version)
                    else -> VisualizerView()
                }
            }
        }
        val news: @Composable (Modifier) -> Unit = { m -> if (!embedded) PlayerNotice(asks = false, m) }
        val asks: @Composable (Modifier) -> Unit = { m -> if (!embedded) PlayerNotice(asks = true, m) }
        val stage: @Composable () -> Unit = {
            val shape = fullCardShape()
            PlayerStage(
                head, cover = { Box(pull) { PlayerCover(at.item, shape) } },
                box = { picture -> Box(pull) { PlayerBox(at, controller, songId, picture, low, if (picture) shape else RectangleShape, onOpen.takeIf { low }) } },
                content = content?.let { c -> { c(false) } }, card = !(low && at.mode != 0), least = if (Tv.on.value) Se.Size.TileMin else Se.Size.CoverLeast,
                under = { room -> if (!low && !at.live && room >= Se.Size.UnderCover && (embedded || playerNotice(asks = false) == null)) UnderCoverPlace(Settings.underCover.value, room, words.lyrics, at.next, controller, { show(1) }, { show(2) }) },
                foot = foot, low = news, high = asks,
            )
        }
        if (sideways) Row(Modifier.fillMaxSize()) {
            Box(Modifier.weight(1f).fillMaxHeight()) {
                if (content != null) content(true) else Box(pull) {
                    PlayerCover(at.item, RectangleShape)
                    // Its end fades into the ground, toward the controls beside it.
                    val fade = listOf(Se.Base.copy(alpha = 0f), Se.Base).let { if (LocalLayoutDirection.current == LayoutDirection.Rtl) it.reversed() else it }
                    Box(Modifier.align(Alignment.CenterEnd).fillMaxWidth(Se.Tint.BackdropSideFade).fillMaxHeight().background(Brush.horizontalGradient(fade)))
                }
                news(Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = Se.xs))
                asks(Modifier.align(Alignment.TopCenter))
            }
            Box(Modifier.weight(1f).fillMaxHeight()) {
                // The same parts at the side, with nothing between the box and the line.
                PlayerStage(
                    head, cover = {}, box = { Box(Modifier.padding(horizontal = Se.m)) { PlayerBox(at, controller, songId, picture = at.mode != 0, low = true, coverShape(Se.Size.CoverLarge), null) } },
                    content = {}, card = true, least = Se.Size.CoverLeast, under = {}, foot = foot, low = {}, high = {},
                )
            }
        } else if (beside) Row(Modifier.fillMaxSize()) {
            Box(Modifier.weight(1f).fillMaxHeight()) { stage() }
            Box(Modifier.weight(1f).fillMaxHeight().edge(left = true).navigationBarsPadding().padding(horizontal = Se.m, vertical = Se.xs)) { QueueList(controller, at.current, at.version) }
        } else stage()
    }
}
