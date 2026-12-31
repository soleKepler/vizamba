package com.vizamba.app

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** Another own theme is not taken up, made or deleted while this one's colours wait for Apply; says so, and gives the name. */
private fun heldFor(): String? = Themes.ownEditsWait()?.also { Say.it(trf("Apply or discard the changes to “{0}” first.", it)) }

/** Words in a theme that is not the one in use: its body or title font and the colour given. */
private fun words(p: Pal, size: Int, colour: Color, bold: Boolean = false, title: Boolean = false) =
    TextStyle(fontFamily = if (title) p.title.family else p.body.family, fontSize = size.sp, color = colour, fontWeight = if (bold || title) FontWeight.Bold else FontWeight.Normal)

/** The preview: a bit of Vizamba in the theme being tried (fonts, colours, corners, borders, buttons, a switch, a notice, the player bar), then Apply and Discard. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun StudioPreview() {
    val context = LocalContext.current
    val choice = Themes.shown()
    val p = choice.pal()
    val accent = Accents.shown(p)
    val shape = RoundedCornerShape(p.soft)
    val held = if (choice.style == ThemeStyle.Mine) unreadable(choice.own) else null
    Column(verticalArrangement = Arrangement.spacedBy(Se.xs)) {
        Column(Modifier.fillMaxWidth().clip(Se.Soft).background(p.base).border(Se.Size.Hairline, p.line, Se.Soft)) {
            Column(Modifier.fillMaxWidth().padding(Se.s), verticalArrangement = Arrangement.spacedBy(Se.s)) {
                Text(tr("Home"), style = words(p, 22, p.primary, title = true), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text("${p.title.title} · ${p.body.title}", style = words(p, 11, p.muted), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Row(Modifier.fillMaxWidth().background(accent.copy(alpha = Se.Tint.Current), shape).padding(Se.xs), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.s)) {
                    Box(Modifier.size(Se.Size.Avatar).background(p.field, shape), contentAlignment = Alignment.Center) { Icon(Ph.MUSIC_NOTES, p.secondary) }
                    Column(Modifier.weight(1f)) {
                        Text(tr("Example song"), style = words(p, 14, accent), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(tr("Example artist"), style = words(p, 11, p.secondary), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    Icon(Ph.STAR, accent, Se.Size.ButtonIcon)
                }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalArrangement = Arrangement.spacedBy(Se.xs)) {
                    PreviewButton(p, tr("Primary"), buttonLook(primary = true, on = false, enabled = true, theme = p, accent = accent))
                    PreviewButton(p, tr("Secondary"), buttonLook(primary = false, on = false, enabled = true, theme = p, accent = accent))
                    PreviewButton(p, tr("Quiet"), ButtonLook(Color.Transparent, Color.Transparent, p.secondary))
                    Box(Modifier.align(Alignment.CenterVertically).size(Se.Size.Switch * 2, Se.Size.Switch).background(accent.copy(alpha = Se.Tint.Fill), shape), contentAlignment = Alignment.CenterEnd) {
                        Box(Modifier.size(Se.Size.Switch).background(accent, shape))
                    }
                }
                Column(Modifier.fillMaxWidth().background(p.overlay, shape).border(p.frame, p.strong, shape)) {
                    Row(Modifier.padding(Se.s), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
                        Icon(Ph.INFO, p.secondary, Se.Size.ButtonIcon)
                        Text(tr("A notice on a floating surface"), style = words(p, 11, p.primary), maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                    Box(Modifier.fillMaxWidth(0.66f).height(Se.Size.Rail).background(accent))
                }
            }
            // The player bar as the theme draws it: its colours moving, or a quiet wash without gradients.
            Row(Modifier.fillMaxWidth().background(p.overlay).playerFill(true, theme = p, strong = Se.Glow.MiniStrength).height(Se.Size.Row).padding(horizontal = Se.s), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.s)) {
                val skip = held(p.secondary, p.overlay, underBar(p.secondary, theme = p, strong = Se.Glow.MiniStrength), 3f)
                Text(tr("Example song"), style = words(p, 11, held(p.primary, p.overlay, underBar(p.primary, theme = p, strong = Se.Glow.MiniStrength), 4.5f), bold = true), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                Icon(Ph.SKIP_BACK, skip, Se.Size.ButtonIcon)
                Icon(Ph.PLAY, held(accent, p.overlay, underBar(accent, theme = p, strong = Se.Glow.MiniStrength), 3f))
                Icon(Ph.SKIP_FORWARD, skip, Se.Size.ButtonIcon)
            }
        }
    }
}

/** A words button of the theme being tried, as it would draw one. */
@Composable
private fun PreviewButton(p: Pal, label: String, look: ButtonLook) {
    Box(Modifier.heightIn(min = Se.Size.Switch * 2).buttonFace(look.fill, look.edge, p).padding(horizontal = Se.s, vertical = Se.xxs), contentAlignment = Alignment.Center) {
        val weight = if (p.body == Face.Inter) FontWeight.Medium else FontWeight.Bold
        Text(label.upper(), style = words(p, 11, look.ink).copy(fontWeight = weight), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun Swatch(colour: Color, side: androidx.compose.ui.unit.Dp = Se.Size.Switch) = Box(Modifier.size(side).background(colour, Se.Soft).border(Se.Size.Hairline, Se.Strong, Se.Soft))

/** One theme in the gallery: a band in its colours with "Aa" in its title font, its name, its fonts and corners. */
@Composable
fun ThemeCard(p: Pal, own: OwnTheme, name: String, detail: String, chosen: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val shape = Se.Soft
    Column(
        modifier.clip(shape).background(Se.Raised).border(if (chosen) Se.Size.Rail else Se.Size.Hairline, if (chosen) Se.Accent else Se.Line, shape).clickable(onClick = onClick).padding(Se.s),
        verticalArrangement = Arrangement.spacedBy(Se.xs),
    ) {
        Row(
            Modifier.fillMaxWidth().height(Se.Size.ThemeBand).background(p.base, RoundedCornerShape(p.soft)).border(if (own.heavy) Se.Size.Rail else 0.dp, if (own.heavy) p.accent else Color.Transparent, RoundedCornerShape(p.soft)).padding(horizontal = Se.s),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("Aa", style = words(p, 22, p.primary, title = true), modifier = Modifier.weight(1f))
            Row(horizontalArrangement = Arrangement.spacedBy(Se.xxs)) { listOf(p.primary, p.accent, p.raised).forEach { Box(Modifier.size(Se.Size.ThemeDot).background(it).border(Se.Size.Hairline, p.strong)) } }
        }
        // As high as the check, so the chosen card is no taller than its neighbours.
        Row(Modifier.heightIn(min = Se.Size.ButtonIcon), verticalAlignment = Alignment.CenterVertically) {
            Text(name, style = Se.Body.copy(fontWeight = FontWeight.Bold), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            if (chosen) Icon(Ph.CHECK, Se.Accent, Se.Size.ButtonIcon)
        }
        Text(detail, style = Se.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** What the gallery shows: every theme, or those with one trait (as on the computer). */
private enum class ThemeFilter(val title: String) {
    All("All"), Rounded("Rounded"), Soft("Soft corners"), Sharp("Sharp"), Serif("Serif titles"), Thick("Thick borders"), Yours("Yours");

    fun takes(own: OwnTheme, yours: Boolean) = when (this) {
        All -> true
        Rounded -> own.corners == Corners.Round
        Soft -> own.corners == Corners.Soft
        Sharp -> own.corners == Corners.Sharp
        Serif -> own.title == Face.Fraunces
        Thick -> own.heavy
        Yours -> yours
    }
}

private val themeFilter = mutableStateOf(ThemeFilter.All)

/** The cards: the built-in themes, the own ones, and New theme; two in a row, one on a narrow screen. */
@Composable
private fun Gallery() {
    val context = LocalContext.current
    val choice = Themes.shown()
    val owns by Themes.owns
    val index by Themes.ownIndex
    val filter by themeFilter
    val cards = mutableListOf<@Composable (Modifier) -> Unit>()
    BuiltInThemes.forEach { style ->
        val own = builtIn(style, choice.light)
        if (!filter.takes(own, false)) return@forEach
        cards += { m -> ThemeCard(paletteOf(style, choice.light, own), own, tr(style.title), "${own.title.title} · ${tr(own.corners.title)}", choice.style == style, m) { Themes.want(choice.copy(style = style)) } }
    }
    owns.forEachIndexed { i, t ->
        // The one being edited shows the draft.
        val own = if (choice.style == ThemeStyle.Mine && i == index) choice.own else t.own
        if (!filter.takes(own, true)) return@forEachIndexed
        val name = t.name.trim().ifEmpty { trf("Theme {0}", i + 1) }
        cards += { m -> ThemeCard(derive(own), own, name, "${own.title.title} · ${tr(own.corners.title)}", choice.style == ThemeStyle.Mine && i == index, m) { if (i == index || heldFor() == null) { Themes.ownIndex.value = i; Themes.want(choice.copy(style = ThemeStyle.Mine, own = t.own)) } } }
    }
    val shown = cards.size
    // A new theme is offered where it would show: with every theme, or with the user's own.
    if (filter == ThemeFilter.All || filter == ThemeFilter.Yours) cards += { m ->
        Column(
            m.heightIn(min = Se.Size.ThemeBand + Se.xxl + Se.l).clip(Se.Soft).border(Se.Size.Hairline, Se.Strong, Se.Soft).clickable {
                if (heldFor() != null) return@clickable
                // A new theme starts as a copy of the one shown.
                val start = if (choice.style == ThemeStyle.Mine) choice.own else builtIn(choice.style, choice.light)
                Themes.owns.value = owns + NamedOwn(trf("Theme {0}", owns.size + 1), start)
                Themes.ownIndex.value = Themes.owns.value.size - 1
                Themes.saveOwns(context)
                Themes.want(choice.copy(style = ThemeStyle.Mine, own = start))
                Say.it(trf("Added “{0}”. Press APPLY to use it.", Themes.owns.value.last().name))
            },
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
        ) {
            Icon(Ph.PLUS, Se.Secondary)
            Spacer(Modifier.height(Se.xs))
            Text(tr("New theme"), style = Se.Body.copy(color = Se.Secondary))
        }
    }
    // The small buttons keep `Se.xs` of touch room at their sides: the row is moved by it so the first one starts on the cards' edge.
    Row(Modifier.fillMaxWidth().offset(x = -Se.xs).horizontalScroll(rememberScrollState()), verticalAlignment = Alignment.CenterVertically) {
        ThemeFilter.values().forEach { f -> WordsButton(tr(f.title), on = f == filter, small = true) { themeFilter.value = f } }
    }
    if (shown == 0) EmptyState(Ph.PALETTE, tr("No theme has that yet."), tr("Choose another filter, or show them all."), tr("Show all") to { themeFilter.value = ThemeFilter.All }, compact = true)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val per = themeCardsPerRow(maxWidth)
        Column(verticalArrangement = Arrangement.spacedBy(Se.s)) {
            cards.chunked(per).forEach { line ->
                Row(horizontalArrangement = Arrangement.spacedBy(Se.s), verticalAlignment = Alignment.CenterVertically) {
                    line.forEach { it(Modifier.weight(1f)) }
                    repeat(per - line.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

/** Theme cards in one row of the gallery. */
fun themeCardsPerRow(width: androidx.compose.ui.unit.Dp): Int = if (width < Se.Size.CardsNarrow) 1 else if (width < Bp.Compact) 2 else 3

private fun hsvOf(v: Int) = FloatArray(3).also { android.graphics.Color.colorToHSV(0xFF000000.toInt() or v, it) }

/** The colour picker: the shade square (saturation across, value down) and the hue strip under it, dragged or tapped. */
@Composable
private fun Picker(value: Int, onChange: (Int) -> Unit) {
    // It keeps its own hue, so a grey does not throw the hue back to red.
    var hsv by remember { mutableStateOf(hsvOf(value)) }
    if ((android.graphics.Color.HSVToColor(hsv) and 0xFFFFFF) != value) hsv = hsvOf(value).also { if (it[1] == 0f || it[2] == 0f) it[0] = hsv[0] }
    // The touch handlers below are set up once, so they must ask for the change to make each time: the first one would
    // write over colours picked since, or into another theme.
    val change by rememberUpdatedState(onChange)
    fun send(next: FloatArray) { hsv = next; change(android.graphics.Color.HSVToColor(next) and 0xFFFFFF) }
    Column(verticalArrangement = Arrangement.spacedBy(Se.s)) {
        val square = Modifier.fillMaxWidth().height(Se.Size.PickerSquare).clip(Se.Soft).border(Se.Size.Hairline, Se.Strong, Se.Soft)
        fun at(o: Offset, w: Float, h: Float) = floatArrayOf(hsv[0], (o.x / w).coerceIn(0f, 1f), 1f - (o.y / h).coerceIn(0f, 1f))
        Canvas(square.pointerInput(Unit) { detectTapGestures { send(at(it, size.width.toFloat(), size.height.toFloat())) } }.pointerInput(Unit) { detectDragGestures { c, _ -> send(at(c.position, size.width.toFloat(), size.height.toFloat())) } }) {
            val pure = Color(android.graphics.Color.HSVToColor(floatArrayOf(hsv[0], 1f, 1f)))
            drawRect(Brush.horizontalGradient(listOf(Color.White, pure)))
            drawRect(Brush.verticalGradient(listOf(Color.Transparent, Color.Black)))
            val mark = if (hsv[2] > 0.6f && hsv[1] < 0.5f) Color.Black else Color.White
            drawCircle(mark, radius = Se.Size.PickerMark.toPx(), center = Offset(hsv[1] * size.width, (1f - hsv[2]) * size.height), style = Stroke(Se.Size.Rail.toPx()))
        }
        val hues = (0..6).map { Color(android.graphics.Color.HSVToColor(floatArrayOf(it * 60f % 360f, 1f, 1f))) }
        fun hue(x: Float, w: Float) = floatArrayOf((x / w).coerceIn(0f, 1f) * 359f, hsv[1], hsv[2])
        // The strip is thin to look at and a full touch target to use.
        Box(Modifier.fillMaxWidth().height(Se.Target).pointerInput(Unit) { detectTapGestures { send(hue(it.x, size.width.toFloat())) } }.pointerInput(Unit) { detectDragGestures { c, _ -> send(hue(c.position.x, size.width.toFloat())) } }, contentAlignment = Alignment.Center) {
            Canvas(Modifier.fillMaxWidth().height(Se.Size.PickerHue).clip(Se.Soft)) {
                drawRect(Brush.horizontalGradient(hues))
                val x = hsv[0] / 359f * size.width
                drawRect(Color.White, Offset(x - Se.Size.Rail.toPx(), 0f), Size(Se.Size.Rail.toPx() * 2, size.height), style = Stroke(Se.Size.Rail.toPx()))
            }
        }
    }
}

/** The contrast of a colour on the background, with a check when it is enough for what it is for. */
@Composable
private fun ContrastBadge(ratio: Float, least: Float) {
    val ok = ratio >= least
    val colour = if (ok) Se.Secondary else Se.Accent
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xxs)) {
        Icon(if (ok) Ph.CHECK else Ph.WARNING, colour, Se.Size.ButtonIcon / 2 + Se.xxs)
        Text("%.1f : 1".format(java.util.Locale.ROOT, ratio), style = Se.Caption.copy(color = colour))
    }
}

/** One picked colour: a swatch that opens the picker, its name and contrast, its code. */
@Composable
private fun OwnColour(title: String, value: Int, contrastWith: Pair<Float, Float>?, open: Boolean, onOpen: () -> Unit, onChange: (Int) -> Unit) {
    var typed by remember { mutableStateOf<String?>(null) }
    Column(verticalArrangement = Arrangement.spacedBy(Se.xs)) {
        Row(horizontalArrangement = Arrangement.spacedBy(Se.s)) {
            Box(Modifier.size(Se.Target).clip(Se.Soft).border(if (open) Se.Size.Rail else Se.Size.Hairline, if (open) Se.Accent else Se.Strong, Se.Soft).clickable(onClickLabel = tr(if (open) "Close the picker" else "Pick a colour"), onClick = onOpen), contentAlignment = Alignment.Center) {
                Swatch(rgb(value), Se.Target - Se.s)
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Se.xs)) {
                Row(Modifier.heightIn(min = Se.Target), verticalAlignment = Alignment.CenterVertically) {
                    Text(title, style = Se.Body, modifier = Modifier.weight(1f))
                    if (contrastWith != null) ContrastBadge(contrastWith.first, contrastWith.second)
                }
                Box(Modifier.width(Se.Size.HexField).height(Se.Target).background(Se.Field, Se.Soft).border(Se.Size.Hairline, Se.Line, Se.Soft).padding(horizontal = Se.s), contentAlignment = Alignment.CenterStart) {
                    BasicTextField(
                        value = typed ?: colourCode(value),
                        onValueChange = { w ->
                            if (w.length <= 7 && w.all { it == '#' || it.digitToIntOrNull(16) != null }) {
                                val read = parseColourCode(w)
                                typed = if (read == null) w else null
                                if (read != null) onChange(read)
                            }
                        },
                        singleLine = true,
                        textStyle = Se.Body,
                        cursorBrush = SolidColor(Se.Accent),
                    )
                }
            }
        }
        if (open) Picker(value) { typed = null; onChange(it) }
    }
}

@Composable
private fun ColoursTab(own: OwnTheme, set: (OwnTheme) -> Unit) {
    val p = derive(own)
    var open by rememberSaveable { mutableStateOf(-1) }
    fun toggle(i: Int) { open = if (open == i) -1 else i }
    OwnColour(tr("Background"), own.bg, null, open == 0, { toggle(0) }) { set(own.copy(bg = it)) }
    OwnColour(tr("Text"), own.text, contrast(p.primary, p.base) to 4.5f, open == 1, { toggle(1) }) { set(own.copy(text = it)) }
    OwnColour(tr("Accent"), own.accent, contrast(p.accent, p.base) to 2.5f, open == 2, { toggle(2) }) { set(own.copy(accent = it)) }
    SectionLabel(tr("Worked out from them"), Modifier.padding(top = Se.s))
    listOf(Triple("Panels", p.raised, null), Triple("Floating surfaces", p.overlay, null), Triple("Supporting text", p.secondary, contrast(p.secondary, p.base) to 3f), Triple("Faint text", p.muted, null), Triple("Borders", p.strong, null)).forEach { (name, colour, ratio) ->
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.s)) {
            Box(Modifier.width(Se.Target), contentAlignment = Alignment.CenterStart) { Swatch(colour) }
            Text(tr(name), style = Se.Body.copy(color = Se.Secondary), modifier = Modifier.weight(1f))
            if (ratio != null) ContrastBadge(ratio.first, ratio.second)
        }
    }
}

@Composable
private fun TypeTab(own: OwnTheme, set: (OwnTheme) -> Unit) {
    @Composable fun sample(face: androidx.compose.ui.text.font.FontFamily, size: Int, words: String, bold: Boolean) =
        Box(Modifier.fillMaxWidth().border(Se.Size.Hairline, Se.Line).padding(horizontal = Se.m, vertical = Se.s)) {
            Text(words, style = TextStyle(fontFamily = face, fontSize = size.sp, color = Se.Primary, fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    PickRow(tr("Title font"), own.title.title, Face.values().map { it.name to it.title }) { n -> set(own.copy(title = Face.valueOf(n))) }
    Text(tr("Page names and the names of albums, artists and playlists."), style = Se.Caption)
    sample(own.title.family, 22, tr("Midnight Radio"), true)
    PickRow(tr("Body font"), own.body.title, Face.values().filter { it.forBody }.map { it.name to it.title }) { n -> set(own.copy(body = Face.valueOf(n))) }
    Text(tr("Everything else: lists, buttons, settings."), style = Se.Caption)
    sample(own.body.family, 14, "The quick brown fox · İstanbul ığüşöç · Ñandú, ¿qué?", false)
    Text(tr("Fonts: Inter, Fraunces, Baloo 2, Space Grotesk and IBM Plex Sans, all free (SIL Open Font License)."), style = Se.Caption.copy(color = Se.Secondary))
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ShapeTab(own: OwnTheme, set: (OwnTheme) -> Unit) {
    val p = derive(own)
    SectionLabel(tr("Corners"))
    FlowRow(horizontalArrangement = Arrangement.spacedBy(Se.s), verticalArrangement = Arrangement.spacedBy(Se.s)) {
        Corners.values().forEach { c ->
            val on = own.corners == c
            Column(
                Modifier.width(Se.Size.CornerTile).clip(Se.Soft).background(Se.Raised).border(if (on) Se.Size.Rail else Se.Size.Hairline, if (on) Se.Accent else Se.Line, Se.Soft).clickable { set(own.copy(corners = c)) }.padding(Se.s),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(Se.xs),
            ) {
                Box(Modifier.size(Se.Size.CornerShapeW, Se.Size.CornerShapeH).background(p.accent.copy(alpha = Se.Tint.Fill), RoundedCornerShape(c.radius)).border(if (own.heavy) Se.Size.Rail else Se.Size.Hairline, p.accent, RoundedCornerShape(c.radius)))
                Text(tr(c.title), style = Se.Caption.copy(color = if (on) Se.Accent else Se.Secondary, fontWeight = FontWeight.Bold))
            }
        }
    }
    SwitchRow(tr("Thick borders"), own.heavy, tr("Frames and outlines twice as thick, as Brutalist has them.")) { set(own.copy(heavy = it)) }
}

@Composable
private fun EffectsTab(own: OwnTheme, set: (OwnTheme) -> Unit) {
    SwitchRow(tr("Gradients"), own.gradients, tr("The glow behind page headers and the colours drifting over the player bar. Off: flat surfaces and a quiet wash on the bar.")) { set(own.copy(gradients = it)) }
    Text(tr("How strongly they glow and whether they move is in Appearance > Colour and motion."), style = Se.Caption)
}

/** The editor of an own theme: its name and Delete, the tabs, the chosen tab. */
@Composable
private fun StudioEditor(choice: ThemeChoice) {
    val context = LocalContext.current
    val owns by Themes.owns
    val index by Themes.ownIndex
    var tab by rememberSaveable { mutableStateOf(0) }
    val own = choice.own
    fun set(next: OwnTheme) = Themes.want(choice.copy(own = next))
    SectionLabel(tr("Your theme"), Modifier.padding(top = Se.s))
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
        Box(Modifier.weight(1f).height(Se.Target).background(Se.Field, Se.Soft).border(Se.Size.Hairline, Se.Line, Se.Soft).padding(horizontal = Se.s), contentAlignment = Alignment.CenterStart) {
            BasicTextField(
                value = owns.getOrNull(index)?.name ?: "",
                onValueChange = { w -> Themes.owns.value = owns.mapIndexed { i, t -> if (i == index) t.copy(name = w.take(40)) else t }; Themes.saveOwns(context) },
                singleLine = true,
                textStyle = Se.Body,
                cursorBrush = SolidColor(Se.Accent),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        if (owns.size > 1) IconButton(Ph.TRASH, tr("Delete this theme")) {
            if (heldFor() != null) return@IconButton
            val gone = owns[index]
            val at = index
            val wasUsed = Themes.chosen.value.style == ThemeStyle.Mine && Themes.ownApplied.value == at
            Themes.owns.value = owns.filterIndexed { i, _ -> i != at }
            if (Themes.ownApplied.value > at) Themes.ownApplied.value -= 1
            val next = (at - 1).coerceAtLeast(0)
            Themes.ownIndex.value = next
            Themes.want(choice.copy(own = Themes.owns.value[next].own))
            // The theme in use is gone: its neighbour is used at once.
            if (wasUsed) { Themes.ownApplied.value = next; Themes.apply(context) }
            Themes.saveOwns(context)
            Say.it(trf("Deleted the theme “{0}”.", gone.name), NoticeKind.Done, tr("Undo") to {
                if (heldFor() == null) {
                    Themes.owns.value = Themes.owns.value.toMutableList().also { it.add(at.coerceAtMost(it.size), gone) }
                    if (Themes.ownApplied.value >= at) Themes.ownApplied.value += 1
                    Themes.ownIndex.value = at.coerceAtMost(Themes.owns.value.size - 1)
                    Themes.saveOwns(context)
                    Themes.want(Themes.shown().copy(style = ThemeStyle.Mine, own = gone.own))
                }
            })
        }
    }
    TabStrip(listOf(Ph.PALETTE to tr("Colours"), Ph.TEXT_AA to tr("Type"), Ph.SQUARE to tr("Shape"), Ph.SPARKLE to tr("Effects")), tab) { tab = it }
    Column(verticalArrangement = Arrangement.spacedBy(Se.m)) {
        when (tab) {
            0 -> ColoursTab(own, ::set)
            1 -> TypeTab(own, ::set)
            2 -> ShapeTab(own, ::set)
            else -> EffectsTab(own, ::set)
        }
    }
}

@Composable
fun ThemeRows() {
    val choice = Themes.shown()
    val mine = choice.style == ThemeStyle.Mine
    StudioPreview()
    SectionLabel(tr("Themes"))
    Gallery()
    val bright = if (mine) derive(choice.own).light else choice.light
    ChoiceRow(tr("Brightness"), null, if (bright) 1 else 0, listOf(tr("Dark"), tr("Light")), enabled = !mine, why = tr("Your own theme is as bright as the background you pick.")) { Themes.want(choice.copy(light = it == 1)) }
    if (mine) StudioEditor(choice) else Text(tr("Built-in themes keep their own fonts and colours. To change them, press New theme: it starts as a copy of the one shown."), style = Se.Caption)
    Text(tr("With Accent from the cover on (Appearance > Colour and motion), the accent follows the song; off, it is the theme's."), style = Se.Caption)
}
