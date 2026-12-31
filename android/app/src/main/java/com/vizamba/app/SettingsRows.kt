package com.vizamba.app

import androidx.compose.ui.draw.clip
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow

/**
 * A settings page: its head, then its rows in a column of up to 520 dp, centred. The rows stand in boxes (`Boxed`); a page with a
 * layout of its own (`boxed` = false) lays them out by itself.
 */
@Composable
fun SettingsPage(title: String, back: () -> Unit, restore: (() -> Unit)? = null, boxed: Boolean = true, scroll: androidx.compose.foundation.ScrollState = rememberScrollState(), action: (@Composable () -> Unit)? = null, content: @Composable () -> Unit) {
    ScrollsToTop(scroll)
    Column(Modifier.fillMaxSize()) {
        Header(title, back) { if (action != null) action() else if (restore != null) IconButton(Ph.ARROW_COUNTER_CLOCKWISE, tr("Restore defaults"), Se.Secondary, onClick = restore) }
        Column(Modifier.fillMaxSize().scrollbar(scroll).verticalScroll(scroll)) {
            val room = Modifier.widthIn(max = Se.Size.Content).fillMaxWidth().align(Alignment.CenterHorizontally).padding(start = Se.m, end = Se.m, top = Se.xs)
            if (boxed) Boxed(room, content = content) else Column(room, verticalArrangement = Arrangement.spacedBy(Se.m)) { content() }
            Spacer(Modifier.height(Se.Size.Bar + Se.xl))
        }
    }
}

/** The name over a box of settings: further from the box above it than from its own. */
@Composable
fun GroupLabel(words: String) = SectionLabel(words, Modifier.overBox().padding(top = Se.xs))

/** A list of ways in (categories, search results, outputs): one box. */
@Composable
fun LinkList(content: @Composable () -> Unit) = Boxed(Modifier.apart(), content = content)

/** A way into a category or a page: its icon, name and one line, and a caret. `lead`: one of the first list's, which stands out more. */
@Composable
fun LinkRow(icon: Char, title: String, line: String, lead: Boolean = false, open: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = open).rowRoom().heightIn(min = Se.Target), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.m)) {
        Icon(icon, if (lead) Se.Accent else Se.Secondary)
        Column(Modifier.weight(1f)) {
            Text(title, style = if (lead) Se.Body.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Bold) else Se.Body)
            if (line.isNotEmpty()) Text(line, style = Se.Caption, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        Icon(caretEnd(), Se.Muted, Se.Size.ButtonIcon)
    }
}

/** A setting with its button under its words: something to do. `still`: what the button says is so already; it looks on and takes no touch. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ActionRow(title: String, detail: String, vararg buttons: Pair<String, () -> Unit>, still: Boolean = false) {
    Column(verticalArrangement = Arrangement.spacedBy(Se.xs)) {
        Column {
            Text(title, style = Se.Body)
            if (detail.isNotEmpty()) Text(detail, style = Se.Caption)
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalArrangement = Arrangement.spacedBy(Se.xs)) {
            buttons.forEach { (words, run) -> WordsButton(words, on = still, live = !still, onClick = run) }
        }
    }
}

/** A choice from a list, with the line that says what it is. `why` shows instead of the line while it is faded. */
@Composable
fun ChoiceRow(title: String, detail: String?, current: Int, options: List<String>, enabled: Boolean = true, why: String? = null, onPick: (Int) -> Unit) {
    PickRow(title, options.getOrElse(current) { options.first() }, options.mapIndexed { i, name -> i.toString() to name }, enabled = enabled, detail = if (!enabled && why != null) why else detail) { onPick(it.toInt()) }
}

/**
 * A number: a slider and a field kept in step; what is typed is clamped into the range. Once it differs from `default`, a
 * button beside the title puts it back.
 */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
fun NumberRow(title: String, detail: String?, value: Int, range: IntRange, step: Int, unit: String, default: Int, enabled: Boolean = true, why: String? = null, onChange: (Int) -> Unit) {
    var typed by remember { mutableStateOf<String?>(null) }
    fun take() {
        typed?.toIntOrNull()?.let { onChange(it.coerceIn(range.first, range.last)) }
        typed = null
    }
    Column(verticalArrangement = Arrangement.spacedBy(Se.xs)) {
        // The room for the button stays whether or not it shows, so nothing moves.
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(title, style = Se.Body.copy(color = if (enabled) Se.Primary else Se.Disabled))
                val line = if (!enabled && why != null) why else detail
                if (line != null) Text(line, style = Se.Caption)
            }
            Box(Modifier.size(Se.Target), contentAlignment = Alignment.Center) {
                if (enabled && value != default) IconButton(Ph.ARROW_COUNTER_CLOCKWISE, tr("Reset to default"), Se.Secondary) { typed = null; onChange(default) }
            }
        }
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.s)) {
            Slider(
                value = value.toFloat(),
                onValueChange = { typed = null; onChange((((it - range.first) / step).let { n -> kotlin.math.round(n).toInt() } * step + range.first).coerceIn(range.first, range.last)) },
                valueRange = range.first.toFloat()..range.last.toFloat(),
                enabled = enabled,
                // The look of the equalizer's bands and the progress line: a thin rail and a small knob, not the system's thick pill.
                thumb = { Box(Modifier.size(Se.Size.EqualizerKnob * 2).background(if (enabled) Se.Accent else Se.Disabled, CircleShape)) },
                track = { at ->
                    val span = at.valueRange.endInclusive - at.valueRange.start
                    Box(Modifier.fillMaxWidth().height(Se.Size.SeekBar).background(if (enabled) Se.Track else Se.Line)) {
                        Box(Modifier.fillMaxWidth(if (span > 0f) ((at.value - at.valueRange.start) / span).coerceIn(0f, 1f) else 0f).height(Se.Size.SeekBar).background(if (enabled) Se.Accent else Se.Disabled))
                    }
                },
                modifier = Modifier.weight(1f).heightIn(min = Se.Target),
            )
            Box(Modifier.width(Se.Size.NumberField).height(Se.Target).background(Se.Field, Se.Soft).border(Se.Size.Hairline, Se.Line, Se.Soft), contentAlignment = Alignment.Center) {
                BasicTextField(
                    value = typed ?: value.toString(),
                    onValueChange = { w -> if (w.length <= 6 && w.withIndex().all { (i, c) -> c.isDigit() || i == 0 && c == '-' && range.first < 0 }) typed = w },
                    enabled = enabled,
                    singleLine = true,
                    textStyle = Se.Body.copy(color = if (enabled) Se.Primary else Se.Disabled, textAlign = androidx.compose.ui.text.style.TextAlign.Center),
                    cursorBrush = SolidColor(Se.Accent),
                    keyboardOptions = KeyboardOptions(keyboardType = if (range.first < 0) KeyboardType.Text else KeyboardType.Number, imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { take() }),
                    modifier = Modifier.fillMaxWidth().onFocusChanged { if (!it.isFocused) take() },
                )
            }
            Text(unit, style = Se.Body.copy(color = Se.Secondary), modifier = Modifier.widthIn(min = Se.l))
        }
    }
}

/** Put a group of settings back to its defaults, with a notice that can undo it. `snapshot` returns what puts today's values back. */
fun restoreDefaults(snapshot: () -> (() -> Unit), reset: () -> Unit) {
    val undo = snapshot()
    reset()
    Say.it(tr("Defaults restored."), NoticeKind.Done, tr("Undo") to undo)
}
