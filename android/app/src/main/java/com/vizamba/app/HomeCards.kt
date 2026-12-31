package com.vizamba.app

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The colours already read from covers, so that coming back to Home shows them at once. */
private val coverColours = HashMap<String, Color>()

/** The colour of a cover, as the accent reads it; null while there is none. */
@Composable
fun coverColour(id: String?): Color? {
    val context = LocalContext.current
    val colour by produceState(coverColours[id], id) {
        // The last colour stays while the next one is read.
        value = if (id == null) null else coverColours[id] ?: value
        if (id != null && id !in coverColours) dominant(context, CoverRef(id, COVER_PX))?.also { coverColours[id] = it; value = it }
    }
    return colour
}

/** Three covers of the library for a card, the same ones for as long as `key` is; null while they are read for the first time. */
@Composable
fun dealtCovers(card: String, key: String): List<String>? {
    // What the card showed last stands there while new covers are read.
    val covers by produceState(dealt.of(card, key) ?: dealt.last(card).ifEmpty { null }, key) {
        value = dealt.of(card, key) ?: withContext(Dispatchers.IO) { Library.randomAlbums(12).mapNotNull { it.coverArt }.distinct().take(3) }
            .also { dealt.put(card, key, it) }
    }
    return covers
}

/** The covers last dealt to each card, and for which key: one entry a card, however often it is dealt again. */
internal class Dealt {
    private val cards = HashMap<String, Pair<String, List<String>>>()
    val size get() = cards.size

    /** The covers dealt for `key`; null when the card has to be dealt. */
    fun of(card: String, key: String): List<String>? = cards[card]?.takeIf { it.first == key }?.second

    fun last(card: String): List<String> = cards[card]?.second.orEmpty()

    /** Nothing read is not remembered, so it is asked for again. */
    fun put(card: String, key: String, covers: List<String>) {
        if (covers.isNotEmpty()) cards[card] = key to covers
    }
}

private val dealt = Dealt()

/** The colour a cover card rises into: that of its first cover, unless the card cannot be used or gradients are off. */
@Composable
fun cardWash(cover: String?, enabled: Boolean): Color? = coverColour(cover?.takeIf { enabled })?.takeIf { Settings.gradients.value && Themes.now.gradients }

fun Modifier.coverCard(enabled: Boolean, wash: Color?): Modifier = this.clip(Se.Soft).background(Se.Raised)
    .then(if (wash != null) Modifier.background(Brush.verticalGradient(listOf(wash.copy(alpha = 0f), wash.copy(alpha = Se.Tint.Card)))) else Modifier)
    .border(Se.Size.Hairline, if (enabled) Se.Strong else Se.Line, Se.Soft)

@Composable
fun CoverFan(count: Int, side: Dp, spread: () -> Float, modifier: Modifier = Modifier, cover: @Composable (Int, Dp) -> Unit) {
    val seats = Fan.seats(count)
    // Turned covers with round corners are costly to cut out, so a scrolling page moves the fan as one kept picture.
    Box(modifier.size(Fan.width(side.value).dp, Fan.shown(side.value).dp).graphicsLayer { compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.Offscreen }, contentAlignment = Alignment.TopCenter) {
        for (i in Fan.drawn(count)) Box(
            Modifier.wrapContentSize(Alignment.TopCenter, unbounded = true).size(side)
                .graphicsLayer {
                    val at = Fan.place(side.value, seats[i], spread())
                    translationX = at.x * density
                    translationY = at.top * density
                    rotationZ = at.tilt
                }
                .border(Se.Size.Hairline, Se.Strong, coverShape(side)),
        ) { cover(i, side) }
    }
}

/**
 * What a finger, a key or TalkBack does on the card of a kind of music: a tap does what the card says; while a finger is on it `spread`
 * goes to 1 (the covers slide apart, `motion.enter`, back with `motion.leave`; at once with Animations off), and one held to look at
 * them is not a tap. A page that scrolls takes the gesture away and nothing happens. Only a card that starts music (`action`) ticks.
 */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
private fun Modifier.kindPress(enabled: Boolean, said: String, action: String?, spread: androidx.compose.animation.core.Animatable<Float, androidx.compose.animation.core.AnimationVector1D>, go: () -> Unit): Modifier {
    val source = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    val touched by source.collectIsPressedAsState()
    val tick = tickHaptic()
    LaunchedEffect(touched) { spread.animateTo(if (touched) 1f else 0f, tweenFor(if (touched) Se.Motion.Enter else Se.Motion.Leave, moves())) }
    // Said as one button: its name and its line. (The hold is only for looking, so a screen reader is not told of it.)
    return this.clearAndSetSemantics {
        contentDescription = said
        role = Role.Button
        if (enabled) onClick(label = action) { go(); true } else disabled()
    }.combinedClickable(source, androidx.compose.foundation.LocalIndication.current, enabled = enabled, onLongClick = {}) { if (action != null) tick(); go() }
}

/** What lies under the words of a card with a colour: the strongest its flowing gradient gets. */
fun washGround(wash: Color): Color = androidx.compose.ui.graphics.lerp(Se.Raised, wash, Se.Tint.Card)

/** `colour` as it is read on a card washed with the accent. */
fun heldOnWash(colour: Color): Color = washGround(Se.Accent).let { held(colour, Se.Base, it, 4.5f) }

/** A card with its colour flowing in it, never brighter than the fill its words are matched to; plain with Gradients off. */
@Composable
fun Modifier.washCard(wash: Color, seed: Int): Modifier =
    if (!Settings.gradients.value || !Themes.now.gradients) coverCard(true, null)
    else clip(Se.Soft).background(Se.Raised).flowField(wash, Se.Raised, washGround(wash).luminance(), seed, speed = Se.FlowField.CardSpeed).border(Se.Size.Hairline, Se.Strong, Se.Soft)

/** Whether the icon goes above the name on cards `width` wide: where one of the names does not fit beside its icon, on all of them. */
@Composable
fun iconsAbove(names: List<String>, width: Dp): Boolean {
    val measurer = androidx.compose.ui.text.rememberTextMeasurer()
    val density = androidx.compose.ui.platform.LocalDensity.current
    val style = Se.Subtitle.copy(fontWeight = FontWeight.Bold)
    return remember(names, width, density, style) { with(density) { names.any { measurer.measure(it, style).size.width > (width - Se.s * 2 - Se.l - Se.s).toPx() } } }
}

private val Still = object : androidx.compose.ui.hapticfeedback.HapticFeedback { override fun performHapticFeedback(hapticFeedbackType: androidx.compose.ui.hapticfeedback.HapticFeedbackType) = Unit }

@Composable
fun KindCard(glyph: Char, title: String, detail: String, enabled: Boolean, lead: Boolean, iconAbove: Boolean, side: Dp, modifier: Modifier, colour: Color?, count: Int?, action: String?, onClick: () -> Unit, press: Modifier? = null, empty: Char = glyph, cover: @Composable (Int, Dp) -> Unit) {
    val spread = remember { androidx.compose.animation.core.Animatable(0f) }
    val wash = colour.takeIf { enabled && Settings.gradients.value && Themes.now.gradients }
    val line = if (enabled) Se.Strong else Se.Line
    val name = (if (lead) Se.Title else Se.Subtitle).copy(color = if (enabled) Se.Primary else Se.Disabled, fontWeight = FontWeight.Bold)
    // (Holding a card only shows its covers, so it does not buzz.)
    androidx.compose.runtime.CompositionLocalProvider(androidx.compose.ui.platform.LocalHapticFeedback provides Still) {
        // (The press comes before the clip: the ring of a keyboard's focus stands outside the card.)
        Column(modifier.then(press ?: Modifier.kindPress(enabled, "$title, $detail", action, spread, onClick)).clip(Se.Soft).background(Se.Base).border(Se.Size.Hairline, line, Se.Soft)) {
            Box(
                Modifier.fillMaxWidth().height(if (lead) Se.Size.KindLead else Se.Size.Kind).clipToBounds().background(Se.Raised)
                    .then(if (wash != null) Modifier.background(Brush.verticalGradient(listOf(Se.Raised, washGround(wash)))) else Modifier),
            ) {
                if (count == 0 || !enabled) Icon(empty, if (enabled) Se.Muted else Se.Disabled, Se.xl, Modifier.align(Alignment.Center))
                else if (count != null) CoverFan(count.coerceAtMost(3), side, { spread.value }, Modifier.align(Alignment.BottomCenter), cover)
            }
            Box(Modifier.fillMaxWidth().height(Se.Size.Hairline).background(line))
            val sign: @Composable () -> Unit = { Icon(glyph, if (enabled) Se.Accent else Se.Disabled, Se.l) }
            val words: @Composable () -> Unit = {
                Column {
                    Text(title, style = name, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Text(detail, style = Se.Caption.copy(color = if (enabled) Se.Secondary else Se.Disabled), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            val foot = Modifier.fillMaxWidth().heightIn(min = Se.Size.KindFoot).padding(horizontal = Se.s, vertical = Se.xs)
            if (iconAbove) Column(foot, verticalArrangement = Arrangement.spacedBy(Se.xxs)) { sign(); words() }
            else Row(foot, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.s)) { sign(); words() }
        }
    }
}

@Composable
fun AlbumCard(album: Album, width: Dp, onClick: () -> Unit) {
    val wash = cardWash(album.coverArt, true)
    Column(Modifier.width(width).coverCard(true, wash).clickable(onClick = onClick).padding(Se.s)) {
        Box {
            Cover(album.coverArt?.let { CoverRef(it, COVER_PX) }, width - Se.s * 2)
            if (labelled(album.id)) LocalTag(Modifier.align(Alignment.TopEnd).padding(Se.xs), onClick)
        }
        Text(album.name, style = Se.Body.copy(fontWeight = FontWeight.Bold), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = Se.xs))
        // (A line's room is kept when the album has no artist, so the cards in a row stay as high as each other.)
        Text(album.artist.ifEmpty { " " }, style = Se.Caption.copy(color = if (wash != null) Se.Primary else Se.Secondary), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}
