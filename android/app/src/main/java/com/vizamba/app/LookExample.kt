package com.vizamba.app

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow

object LookDraft {
    /** What was in use when the first waiting choice was made, and what is wanted; null while nothing waits. */
    private val waiting = mutableStateOf<Pair<ColourChoices, ColourChoices>?>(null)

    val waits: Boolean get() = waiting.value != null

    /** The look as the page shows it: what is in use, with what waits laid over it. */
    fun shown(): ColourChoices {
        val now = Settings.colour()
        val (base, wanted) = waiting.value ?: return now
        return merge(now, base, wanted)
    }

    // Only what was changed here: something changed elsewhere meanwhile (the shortcut hidden from its menu) stays.
    private fun merge(now: ColourChoices, base: ColourChoices, wanted: ColourChoices) = ColourChoices(
        if (wanted.barGlow != base.barGlow) wanted.barGlow else now.barGlow,
        if (wanted.strength != base.strength) wanted.strength else now.strength,
        if (wanted.motion != base.motion) wanted.motion else now.motion,
        if (wanted.moving != base.moving) wanted.moving else now.moving,
        if (wanted.pages != base.pages) wanted.pages else now.pages,
        if (wanted.shortcut != base.shortcut) wanted.shortcut else now.shortcut,
        if (wanted.fromCover != base.fromCover) wanted.fromCover else now.fromCover,
        if (wanted.animations != base.animations) wanted.animations else now.animations,
    )

    fun want(next: ColourChoices) {
        val now = Settings.colour()
        waiting.value = if (next == now) null else now to next
    }

    fun apply(context: Context) {
        if (waits) Settings.setColour(context, shown())
        waiting.value = null
    }

    fun discard() {
        waiting.value = null
    }
}

object Leaving {
    val shown = mutableStateOf<SubPage?>(null)
    private var asked = 0L

    fun waits(): Boolean = when (shown.value) {
        SubPage.Colour -> LookDraft.waits
        SubPage.Themes -> Themes.waits
        else -> false
    }

    /** Goes (`go`) at once when nothing waits; else asks, and goes once the choices are applied or discarded. */
    fun attempt(context: Context, go: () -> Unit) {
        if (!waits()) return go()
        val theme = shown.value == SubPage.Themes
        val choice = Themes.shown()
        val why = if (theme && choice.style == ThemeStyle.Mine) unreadable(choice.own) else null
        fun answer(keep: Boolean) {
            if (theme) { if (keep) Themes.apply(context) else Themes.discard() }
            else { if (keep) LookDraft.apply(context) else LookDraft.discard() }
            Say.clear()
            if (!waits()) go()
        }
        val discard = tr("Discard") to { answer(false) }
        asked = if (why != null) Say.ask("${tr(why)} ${tr("Change it or discard it before leaving this page.")}", null, discard)
        else Say.ask(tr("Apply or discard your changes before leaving this page."), tr("Apply") to { answer(true) }, discard)
    }

    /** The question goes when the choices were settled on the page itself. */
    fun settled() {
        if (Say.current.value?.id == asked) Say.clear()
    }
}

/** The example: a page's glow with the widget shortcut over it, and a small player under it; then Apply and Discard. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun LookExample() {
    val context = LocalContext.current
    val look = LookDraft.shown()
    val accent = Accents.cover.value?.takeIf { look.fromCover } ?: Themes.now.accent
    Column(verticalArrangement = Arrangement.spacedBy(Se.xs)) {
        Column(Modifier.fillMaxWidth().border(Se.Size.Hairline, Se.Line)) {
            Box(Modifier.fillMaxWidth().height(Se.Size.Bar).accentGlow(on = look.pages)) {
                if (look.shortcut) {
                    Box(Modifier.align(Alignment.TopEnd).padding(Se.xs).size(Se.Target).background(Se.Overlay, Se.Soft).border(Se.Size.Hairline, Se.Strong, Se.Soft), contentAlignment = Alignment.Center) {
                        Icon(Ph.QUEUE, Se.Secondary)
                    }
                }
            }
            Row(Modifier.fillMaxWidth().height(Se.Size.Rail).background(Se.Track)) { Box(Modifier.fillMaxWidth(0.4f).fillMaxHeight().background(accent)) }
            Row(Modifier.fillMaxWidth().background(Se.Overlay).playerFill(true, look, strong = Se.Glow.MiniStrength).height(Se.Size.Row).padding(horizontal = Se.s), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.s)) {
                Cover(null, Se.Size.Avatar)
                val under = underBar(Se.Secondary, look, strong = Se.Glow.MiniStrength)
                val quiet = held(Se.Secondary, Se.Overlay, under, 4.5f)
                Column(Modifier.weight(1f)) {
                    Text(tr("Example song"), style = Se.Body.copy(color = held(Se.Primary, Se.Overlay, under, contrast(quiet, under))), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(tr("Example artist"), style = Se.Caption.copy(color = quiet), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Icon(Ph.PLAY, held(accent, Se.Overlay, underBar(accent, look, strong = Se.Glow.MiniStrength), 3f))
            }
        }
    }
}

/** Whether a try-then-apply page's choices wait. */
fun lookWaits(sub: SubPage) = when (sub) {
    SubPage.Colour -> LookDraft.waits
    SubPage.Themes -> Themes.waits
    else -> false
}

@Composable
fun LookFloat(sub: SubPage, modifier: Modifier) {
    if (!lookWaits(sub)) return
    val context = LocalContext.current
    val theme = sub == SubPage.Themes
    val choice = Themes.shown()
    val held = if (theme && choice.style == ThemeStyle.Mine) unreadable(choice.own) else null
    Column(
        modifier.padding(Se.l).widthIn(max = Se.Size.NoticeMax).background(Se.Overlay, Se.Soft).border(Se.Size.Hairline, Se.Strong, Se.Soft).padding(Se.s),
        horizontalAlignment = Alignment.End,
        verticalArrangement = Arrangement.spacedBy(Se.xs),
    ) {
        if (held != null) Text(tr(held), style = Se.Caption.copy(color = Se.Primary))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
            Text(tr("Not applied yet"), style = Se.Caption, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
            QuietButton(tr("Discard")) { if (theme) Themes.discard() else LookDraft.discard(); Leaving.settled() }
            WordsButton(tr("Apply"), primary = true, enabled = held == null) { if (theme) Themes.apply(context) else LookDraft.apply(context); Leaving.settled() }
        }
    }
}
