package com.vizamba.app

import android.net.Uri
import androidx.compose.animation.core.VectorConverter
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.items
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
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInParent
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.zIndex
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

// ---- bottom bar and mini player ----

/** A press this soon after a hold was let go is the hold's own, not a tap. */
internal const val TAP_AFTER_HOLD_MS = 300L

/** How far the dock stands above the system's bar (`nav` high): `Se.xs`, and never less than `Se.m` from the screen's edge. */
internal fun dockLift(nav: androidx.compose.ui.unit.Dp): androidx.compose.ui.unit.Dp = androidx.compose.ui.unit.max(Se.xs, Se.m - nav)

fun openWidth(total: Float, named: Float, count: Int, least: Float, target: Float): Float? {
    val room = total - (count - 1) * target
    return if (named > room) null else maxOf(named, minOf(least, room))
}

/** How wide each place is while the ones with an `open` width are open by their `share` (0 to 1): together always `total`. */
fun placeWidths(total: Float, open: List<Float?>, share: List<Float>): List<Float> {
    val count = open.size
    // What an open place takes more than an icon beside it.
    val extra = open.mapIndexed { i, w -> if (w == null || count < 2) 0f else (w - (total - w) / (count - 1)) * share[i] }
    val rest = (total - extra.sum()) / count
    return extra.map { rest + it }
}

/** The five places of the app: a floating dock along the bottom on a phone, a rail down the left on a tablet. */
@Composable
fun BottomBar(page: Page, atRoot: Boolean, same: () -> Unit, rail: Boolean = false, low: Boolean = false, go: (Page) -> Unit) {
    val editing = BarLayout.editing.value
    val items = BarLayout.items.toList()
    val shown = if (editing) items else BarLayout.shown()
    val selected = BarLayout.selected(page)
    val screen = androidx.compose.ui.platform.LocalConfiguration.current
    var cut by remember(screen.fontScale, screen.screenWidthDp, shown, I18n.language) { mutableStateOf(false) }
    // In Edit mode a press on a place changes it instead of going there, and a last cell adds one.
    // Where each place was drawn, for the box behind the current one (the computer's sidebar marker): it slides when the place
    // changes and is put there at once when only the bar itself changed.
    val places = remember { androidx.compose.runtime.mutableStateMapOf<BarItem, androidx.compose.ui.geometry.Rect>() }
    val current = selected.takeIf { !editing && it in shown }
    var dragging by remember { mutableIntStateOf(-1) }
    // Along the bottom only the current place says its name, beside its icon; the others are icons (the user's B1).
    val density = androidx.compose.ui.platform.LocalDensity.current
    val measurer = androidx.compose.ui.text.rememberTextMeasurer()
    var wide by remember { mutableIntStateOf(0) }
    val nameStyle = Se.Body.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Bold)
    val opens = remember(shown, wide, density, nameStyle, I18n.language) {
        shown.map { item -> with(density) {
            openWidth(wide.toFloat(), ((Se.xxs + Se.s) * 2 + Se.Size.IconL + Se.xs).toPx() + measurer.measure(tr(item.label), nameStyle, maxLines = 1).size.width + 1f, shown.size, Se.Size.PlaceOpen.toPx(), Se.Target.toPx())
        } }
    }
    // How far each place is open; the box slides in the same time and curve.
    val shares = shown.map { item -> androidx.compose.runtime.key(item) {
        androidx.compose.animation.core.animateFloatAsState(if (item == current && dragging < 0) 1f else 0f, seTween(Se.Motion.Page), label = "place")
    } }
    val target = current?.let { here ->
        if (rail) places[here]
        else if (wide == 0) null
        else {
            val at = shown.indexOf(here)
            val w = placeWidths(wide.toFloat(), opens, shown.indices.map { if (it == at && dragging < 0) 1f else 0f })
            androidx.compose.ui.geometry.Rect(w.take(at).sum(), 0f, w.take(at + 1).sum(), with(density) { Se.Size.Dock.toPx() })
        }
    }
    val marker = remember { androidx.compose.animation.core.Animatable(androidx.compose.ui.geometry.Rect.Zero, androidx.compose.ui.geometry.Rect.VectorConverter) }
    var marked by remember { mutableStateOf<BarItem?>(null) }
    val on = motionOn()
    LaunchedEffect(current, target, on) {
        if (target == null) { if (current == null) marked = null }
        else {
            val slides = marked != null && marked != current
            marked = current
            if (slides) marker.animateTo(target, tweenFor(Se.Motion.Page, on)) else marker.snapTo(target)
        }
    }
    // Holding a place and dragging moves it (the queue's lifted look, the place it will take washed in the accent); holding it and
    // letting go opens its menu. A press that is a tap goes there (in Edit mode it changes the place).
    val context = LocalContext.current
    var moved by remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
    var menuFor by remember { mutableStateOf<BarItem?>(null) }
    var lastHold by remember { androidx.compose.runtime.mutableLongStateOf(0L) }
    val rtl = androidx.compose.ui.platform.LocalLayoutDirection.current == androidx.compose.ui.unit.LayoutDirection.Rtl
    val adds = editing && items.size < BarLayout.MAX
    // (While a place is carried along the bottom, all are of one width.)
    val cell = if (rail) places.values.firstOrNull()?.height ?: 0f else if (shown.isEmpty()) 0f else wide.toFloat() / (shown.size + if (adds) 1 else 0)
    // Which way "further along the bar" lies on the glass: toward the left in a right-to-left layout.
    val along = if (!rail && rtl) -1f else 1f
    val landing = if (dragging >= 0) dropIndex(dragging, moved * along, cell, shown.size) else -1
    val shownNow by androidx.compose.runtime.rememberUpdatedState(shown)
    val itemsNow by androidx.compose.runtime.rememberUpdatedState(items)
    val cellNow by androidx.compose.runtime.rememberUpdatedState(cell)
    val slop = androidx.compose.ui.platform.LocalViewConfiguration.current.touchSlop
    val measured: (BarItem) -> Modifier = { item -> Modifier.onGloballyPositioned {
        val at = it.boundsInParent()
        if (places[item] != at) places[item] = at
    } }
    val mark = Modifier.drawWithContent {
        val slot = if (dragging >= 0) shown.getOrNull(landing)?.let { places[it] } else null
        if (slot != null) {
            val inset = Se.xxs.toPx()
            val tall = minOf(slot.height, Se.Size.Bar.toPx())
            drawRoundRect(Se.Accent.copy(alpha = Se.Tint.Drop), androidx.compose.ui.geometry.Offset(slot.left + inset, slot.center.y - tall / 2 + inset), androidx.compose.ui.geometry.Size((slot.width - inset * 2).coerceAtLeast(0f), (tall - inset * 2).coerceAtLeast(0f)), androidx.compose.ui.geometry.CornerRadius(Themes.now.soft.toPx()))
        }
        drawContent()
    }
    // The dimmed name box behind the current place; it slides when the place changes. (A place on a tall rail is far taller than its icon and name: the box is no taller than the bar.)
    val accent = blended(Se.Accent)
    val inks = remember(accent, Themes.now) { placeInks(accent, Se.Overlay) }
    val box: @Composable () -> Unit = {
        if (marked != null && dragging < 0) Box(
            // (It takes the whole bar and puts the box inside: a smaller one would be put at the other end where a layout runs from the right.)
            Modifier.layout { m, room ->
                val at = marker.value
                val inset = Se.xxs.toPx()
                val tall = minOf(at.height, Se.Size.Bar.toPx())
                val w = (at.width - inset * 2).toInt().coerceAtLeast(0)
                val h = (tall - inset * 2).toInt().coerceAtLeast(0)
                val p = m.measure(androidx.compose.ui.unit.Constraints.fixed(w, h))
                layout(room.maxWidth, room.maxHeight) { p.place(((if (rtl && !rail) wide - at.right else at.left) + inset).toInt(), (at.center.y - h / 2f).toInt()) }
            }.nameBoxFill(inks, Se.Soft, dot = accent),
        )
    }
    val place: @Composable (Int, BarItem, Modifier) -> Unit = { i, item, m ->
        androidx.compose.runtime.key(item) {
            val lifted = i == dragging
            val aside = if (dragging >= 0) slideAside(i, dragging, landing) else 0
            // Asked for in every composition, not only during a drag: a composable call inside that `if` made the compiler rebuild the
            // cell below as the drag began, which ended the drag with its first move.
            val glide = seTween<Float>(Se.Motion.Page)
            val shift by androidx.compose.animation.core.animateFloatAsState(aside * cell * along, if (dragging >= 0) glide else androidx.compose.animation.core.snap(), label = "bar-aside")
            val hold = holdHaptic()
            val at = shown.indexOf(item)
            fun moveBy(by: Int) { if (at + by in shown.indices) BarLayout.apply(context, reorderShown(items, shown, at, at + by)) }
            fun take() { if (items.size > BarLayout.MIN) BarLayout.remove(context, items.indexOf(item)) else Say.it(trf("The bar keeps at least {0} places.", BarLayout.MIN)) }
            val actions = listOf(
                androidx.compose.ui.semantics.CustomAccessibilityAction(if (rail) tr("Move up") else moveWords(end = false)) { moveBy(-1); true },
                androidx.compose.ui.semantics.CustomAccessibilityAction(if (rail) tr("Move down") else moveWords(end = true)) { moveBy(1); true },
                androidx.compose.ui.semantics.CustomAccessibilityAction(tr("Change page")) { BarLayout.picking.value = items.indexOf(item); true },
                androidx.compose.ui.semantics.CustomAccessibilityAction(tr("Remove from the bar")) { take(); true },
            )
            Box(
                measured(item).then(m)
                    .zIndex(if (lifted) 1f else 0f)
                    .graphicsLayer { val d = if (lifted) moved else shift; if (rail) translationY = d else translationX = d }
                    .then(if (lifted) Modifier.background(Se.Lifted, Se.Soft).border(Se.Size.Rail, Se.Accent.copy(alpha = Se.Tint.Outline), Se.Soft) else Modifier)
                    .pointerInput(item) {
                        var travelled = 0f
                        detectDragGesturesAfterLongPress(
                            onDragStart = { hold(); lastHold = android.os.SystemClock.uptimeMillis(); travelled = 0f; moved = 0f; dragging = shownNow.indexOf(item) },
                            onDragEnd = {
                                val from = dragging
                                val to = dropIndex(from, moved * along, cellNow, shownNow.size)
                                if (travelled < slop) menuFor = item
                                else if (from >= 0 && to != from) BarLayout.apply(context, reorderShown(itemsNow, shownNow, from, to))
                                lastHold = android.os.SystemClock.uptimeMillis()
                                dragging = -1; moved = 0f
                            },
                            onDragCancel = { lastHold = android.os.SystemClock.uptimeMillis(); dragging = -1; moved = 0f },
                        ) { change, drag ->
                            change.consume()
                            val d = if (rail) drag.y else drag.x
                            moved += d
                            travelled += kotlin.math.abs(d)
                        }
                    }
                    .semantics { customActions = actions },
            ) {
                val here = item == selected && !editing
                NavItem(item.glyph, item.label, here, Modifier.fillMaxSize(), edit = editing, named = (rail || editing) && !cut, ink = if (here) inks.words else Se.Secondary, beside = if (rail || editing) null else nameStyle to { if (opens.getOrNull(i) == null) 0f else shares.getOrNull(i)?.value ?: 0f }, onCut = { cut = true }) {
                    // A press that ends a hold is not a tap. A finger that kept quite still ends the hold here, not above: the press takes
                    // its release before the hold hears of it.
                    if (dragging >= 0) menuFor = item
                    else if (android.os.SystemClock.uptimeMillis() - lastHold > TAP_AFTER_HOLD_MS) { if (editing) BarLayout.picking.value = items.indexOf(item) else if (item == selected && atRoot) same() else go(item.page()) }
                }
                BarMenu(menuFor == item, tr(item.label), at, shown.size, rail, onDismiss = { menuFor = null }, change = { BarLayout.picking.value = items.indexOf(item) }, move = { moveBy(it) }, remove = { take() })
            }
        }
    }
    val add: @Composable (Modifier) -> Unit = { m -> NavItem(Ph.PLUS, "Add", false, m, edit = true, named = !cut, onCut = { cut = true }) { BarLayout.picking.value = items.size } }
    if (rail) {
        // (A system bar at its side stands beside the rail, over the same ground: the places need all of its width.)
        Box(Modifier.fillMaxHeight().background(Se.Base).windowInsetsPadding(WindowInsets.navigationBars.only(androidx.compose.foundation.layout.WindowInsetsSides.Start)).width(if (low) Se.Size.Bar else Se.Size.NavRail).edge(right = true).windowInsetsPadding(WindowInsets.navigationBars.only(androidx.compose.foundation.layout.WindowInsetsSides.Bottom)).outOfCorners(Se.xs, right = false).padding(vertical = Se.xs).then(mark)) {
            box()
            Column(Modifier.fillMaxSize()) {
                shown.forEachIndexed { i, item -> place(i, item, Modifier.fillMaxWidth().weight(1f).heightIn(max = Se.Size.Bar)) }
                if (adds) add(Modifier.fillMaxWidth().weight(1f).heightIn(max = Se.Size.Bar))
            }
        }
    } else {
        // The lower part of the floating box (`FloatingDock`), which gives it its ground, frame and place.
        Box(Modifier.fillMaxWidth().height(Se.Size.Dock).onSizeChanged { wide = it.width }.then(mark)) {
            box()
            androidx.compose.ui.layout.Layout({
                shown.forEachIndexed { i, item -> place(i, item, Modifier) }
                if (adds) add(Modifier)
            }, Modifier.fillMaxSize()) { parts, room ->
                val none = if (adds) listOf(null) else emptyList()
                val ends = placeWidths(room.maxWidth.toFloat(), opens + none, shares.map { it.value } + none.map { 0f }).runningFold(0f) { a, w -> a + w }.map { Math.round(it) }
                val placed = parts.mapIndexed { i, m -> m.measure(androidx.compose.ui.unit.Constraints.fixed((ends[i + 1] - ends[i]).coerceAtLeast(0), room.maxHeight)) }
                layout(room.maxWidth, room.maxHeight) { placed.forEachIndexed { i, m -> m.placeRelative(ends[i], 0) } }
            }
        }
    }
}

/** One place: its icon with its name under it (`named`), or `beside` it, as far out as the place is open; else the icon alone. */
@Composable
private fun NavItem(
    glyph: Char, name: String, selected: Boolean, modifier: Modifier, edit: Boolean = false, named: Boolean = true, ink: Color = Se.Secondary,
    beside: Pair<androidx.compose.ui.text.TextStyle, () -> Float>? = null, onCut: () -> Unit = {}, onClick: () -> Unit,
) {
    // In Edit mode every place is framed in the accent, so it is clear which ones can be changed.
    val said = tr(name)
    val cell = modifier
        .then(if (edit) Modifier.padding(Se.xxs).border(Se.Size.Hairline, Se.Accent.copy(alpha = Se.Tint.Outline), Se.Soft) else Modifier)
        .clickable(role = if (edit) androidx.compose.ui.semantics.Role.Button else androidx.compose.ui.semantics.Role.Tab, onClick = onClick)
        .semantics { if (!edit) this.selected = selected; if (!named) contentDescription = said }
    val shown = blended(ink)
    val icon: @Composable () -> Unit = {
        Box {
            Icon(glyph, shown, Se.Size.IconL)
            // A dot on the Party tab while an invitation waits.
            if (!edit && ((glyph == Ph.USERS_THREE && Activity.invites.value.isNotEmpty()) || (glyph == Ph.USER && Updater.available.value != null))) Box(Modifier.size(Se.Size.Dot).align(Alignment.TopEnd).background(Se.Accent, androidx.compose.foundation.shape.CircleShape))
        }
    }
    if (beside != null) Row(cell, horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
        icon()
        // The name comes out from behind the icon as the place opens, and never takes more room than it has come out.
        Text(
            said, style = beside.first.copy(color = shown), maxLines = 1, softWrap = false,
            modifier = Modifier.clearAndSetSemantics {}.clipToBounds().layout { m, _ ->
                val p = m.measure(androidx.compose.ui.unit.Constraints())
                val gap = Se.xs.roundToPx()
                layout(((p.width + gap) * beside.second()).toInt(), p.height) { p.placeRelativeWithLayer(gap, 0) { alpha = beside.second() } }
            },
        )
    } else Column(cell, horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
        icon()
        if (named) Text(said, style = Se.Caption.copy(color = shown), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = Se.xxs), onTextLayout = { if (it.hasVisualOverflow) onCut() })
    }
}

/** What the mini player shows of the song. */
private class Playing(val title: String, val artist: String, val art: Uri?, val artistId: String?, val on: Boolean, val tile: Char = Ph.MUSIC_NOTES)

@Composable
private fun playingOf(controller: MediaController?): Playing {
    var now by remember { mutableStateOf(Playing("", "", null, null, false)) }
    DisposableEffect(controller) {
        fun read(p: Player) { now = Playing(p.mediaMetadata.title?.toString() ?: "", p.mediaMetadata.artist?.toString() ?: "", p.mediaMetadata.artworkUri, p.mediaMetadata.extras?.getString("artistId"), p.isPlaying, tileOf(p.currentMediaItem)) }
        val listener = object : Player.Listener {
            override fun onEvents(player: Player, events: Player.Events) = read(player)
        }
        controller?.addListener(listener)
        controller?.let(::read)
        onDispose { controller?.removeListener(listener) }
    }
    return now
}

@Composable
fun FloatingDock(controller: MediaController?, openParty: (() -> Unit)?, onOpen: () -> Unit, places: (@Composable () -> Unit)?) {
    val now = playingOf(controller)
    val party = openParty != null && (Activity.party.value?.members?.size ?: 0) > 1
    val song = now.title.isNotEmpty()
    if (!party && !song && places == null) return
    // It stands in from the sides like a card, off the system's bar and out of the screen's rounded corners.
    val density = androidx.compose.ui.platform.LocalDensity.current
    val stand = if (places != null) {
        val lift = dockLift(with(density) { WindowInsets.navigationBars.getBottom(density).toDp() })
        Modifier.windowInsetsPadding(WindowInsets.navigationBars).outOfCorners(lift, margin = Se.m).padding(start = Se.m, end = Se.m, top = Se.xxs, bottom = lift)
    } else Modifier.outOfCorners(rise = Se.xxs, margin = Se.m).padding(horizontal = Se.m, vertical = Se.xxs)
    Column(Modifier.fillMaxWidth().then(stand).clip(Se.Soft).background(Se.Overlay).border(Se.Size.Hairline, Se.Strong, Se.Soft)) {
        if (party) PartyStrip(openParty = openParty ?: {})
        if (song) MiniPlayer(controller, now, onOpen)
        if (places != null) {
            if (party || song) Box(Modifier.fillMaxWidth().height(Se.Size.Hairline).background(Se.Strong))
            places()
        }
    }
}

/** The song that plays, in its cover's colour, with how far it is along its foot. Pulled up it opens the player; pulled sideways, the next or the previous song. */
@Composable
private fun MiniPlayer(controller: MediaController?, now: Playing, onOpen: () -> Unit) {
    var progress by remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
    LaunchedEffect(controller) {
        while (true) {
            val c = controller
            progress = if (c != null && c.duration > 0) (c.currentPosition.toFloat() / c.duration).coerceIn(0f, 1f) else 0f
            delay(500)
        }
    }
    val reach = with(androidx.compose.ui.platform.LocalDensity.current) { Se.Size.SwipeReach.toPx() }
    val scope = rememberCoroutineScope()
    val shift = remember { androidx.compose.animation.core.Animatable(0f) }
    val tick = tickHaptic()
    val openPlayer by androidx.compose.runtime.rememberUpdatedState(onOpen)
    val settle: () -> Unit = { scope.launch { shift.animateTo(0f, tweenFor(Se.Motion.State, moves(), androidx.compose.animation.core.FastOutSlowInEasing)) } }
    val rtl = androidx.compose.ui.platform.LocalLayoutDirection.current == androidx.compose.ui.unit.LayoutDirection.Rtl
    Row(
        Modifier.fillMaxWidth().playerFill(now.on, strong = Se.Glow.MiniStrength)
            .drawWithContent {
                drawContent()
                val tall = Se.Size.Rail.toPx()
                val far = size.width * progress
                drawRect(Se.Accent, androidx.compose.ui.geometry.Offset(if (rtl) size.width - far else 0f, size.height - tall), androidx.compose.ui.geometry.Size(far, tall))
            }
            .heightIn(min = Se.Size.SongCard)
            .pointerInput(controller) {
                var x = 0f
                var y = 0f
                detectDragGestures(
                    onDragStart = { x = 0f; y = 0f },
                    onDragEnd = {
                        if (-y > reach / 2 && -y > kotlin.math.abs(x)) openPlayer()
                        else if (kotlin.math.abs(x) >= reach && kotlin.math.abs(x) > kotlin.math.abs(y) && !DjLock.refuse()) {
                            tick()
                            if (x < 0) controller?.seekToNext() else controller?.seekToPrevious()
                        }
                        settle()
                    },
                    onDragCancel = settle,
                ) { change, drag ->
                    change.consume()
                    x += drag.x
                    y += drag.y
                    scope.launch { shift.snapTo(if (kotlin.math.abs(x) > kotlin.math.abs(y)) x else 0f) }
                }
            }
            .clickable(onClickLabel = tr("Open the player"), onClick = onOpen)
            .graphicsLayer { translationX = shift.value },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.padding(start = Se.s - Se.Size.Rail)) {
            androidx.compose.animation.Crossfade(now.art, animationSpec = seTween(Se.Motion.Page), label = "mini-cover") { a -> Cover(a?.toString()?.let { CoverRef(it.substringAfter("id=").substringBefore('&'), 512, it) }, Se.Size.RowArt, now.tile) }
        }
        Column(Modifier.weight(1f).padding(horizontal = Se.s, vertical = Se.xxs).arriving(now.title to now.artist)) {
            val dj = Activity.followingDj()
            val line = if (dj != null) Se.Accent else Se.Secondary
            val under = underBar(line, strong = Se.Glow.MiniStrength)
            val quiet = held(line, Se.Overlay, under, 4.5f)
            Text(now.title, style = Se.Body.copy(color = held(Se.Primary, Se.Overlay, under, contrast(quiet, under)), fontWeight = androidx.compose.ui.text.font.FontWeight.Bold), maxLines = 1, overflow = TextOverflow.Ellipsis)
            val open = LocalOpen.current
            // The artist is a link only where there is room for a finger to hit it without hitting the bar (a wide screen).
            Link(dj?.let { trf("Following {0} (the DJ)", it) } ?: now.artist, Se.Caption.copy(color = quiet), if (dj == null) now.artistId?.let { id -> { open(Page.ArtistPage(id)) } } else null)
        }
        IconButton(if (now.on) Ph.PAUSE else Ph.PLAY, if (now.on) tr("Pause") else tr("Play"), held(Se.Accent, Se.Overlay, underBar(Se.Accent, strong = Se.Glow.MiniStrength), 3f), enabled = !DjLock.playPauseLocked() || PartyFollow.held.value, why = DjLock.why()) { if (PartyFollow.held.value || !DjLock.refusePlayPause()) controller?.let { tick(); if (it.isPlaying) it.pause() else it.play() } }
        IconButton(Ph.SKIP_FORWARD, tr("Next"), Se.Primary, enabled = !DjLock.on(), why = DjLock.why()) { if (!DjLock.refuse()) { tick(); controller?.seekToNext() } }
        Spacer(Modifier.width(Se.xxs))
    }
}
