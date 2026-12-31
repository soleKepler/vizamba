package com.vizamba.app

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier

/** The place a place at `from` lands on when it has been dragged `moved` pixels along a bar whose places are `cell` pixels wide (or tall, on a rail). */
fun dropIndex(from: Int, moved: Float, cell: Float, count: Int): Int {
    if (count <= 0) return 0
    if (cell <= 0f) return from.coerceIn(0, count - 1)
    return (from + Math.round(moved / cell)).coerceIn(0, count - 1)
}

/** How many places (-1, 0 or 1) the place at `i` slides aside while the one at `from` is carried to `to`: the ones it passes close the gap. */
fun slideAside(i: Int, from: Int, to: Int): Int = when {
    i == from || from == to -> 0
    from < to && i in (from + 1)..to -> -1
    from > to && i in to until from -> 1
    else -> 0
}

/** `items` with the one at `from` taken out and put in at `to` (the rest keep their order). */
fun <T> reorder(items: List<T>, from: Int, to: Int): List<T> {
    if (from !in items.indices || to !in items.indices || from == to) return items
    return items.toMutableList().also { it.add(to, it.removeAt(from)) }
}

/** What a drag along the bar means for the places that are shown when some of the bar's places are not (the Party's, while the widget shortcut stands for it). */
fun reorderShown(items: List<BarItem>, shown: List<BarItem>, from: Int, to: Int): List<BarItem> {
    val a = items.indexOf(shown.getOrNull(from) ?: return items)
    val b = items.indexOf(shown.getOrNull(to) ?: return items)
    return reorder(items, a, b)
}

@Composable
fun BarMenu(expanded: Boolean, name: String, index: Int, count: Int, vertical: Boolean, onDismiss: () -> Unit, change: () -> Unit, move: (Int) -> Unit, remove: () -> Unit) {
    val last = count - 1
    SeMenu(expanded, onDismiss) {
        // The bar shows only the current place's name, so a held icon says its own here.
        Text(name, style = Se.Body.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Bold), modifier = Modifier.padding(horizontal = Se.s, vertical = Se.xs))
        BarMenuRow(if (vertical) Ph.CARET_UP else caretStart(), if (vertical) tr("Move up") else moveWords(end = false), index > 0) { onDismiss(); move(-1) }
        BarMenuRow(if (vertical) Ph.CARET_DOWN else caretEnd(), if (vertical) tr("Move down") else moveWords(end = true), index < last) { onDismiss(); move(1) }
        BarMenuRow(Ph.ARROWS_DOWN_UP, tr("Change page"), true) { onDismiss(); change() }
        Spacer(Modifier.padding(vertical = Se.xxs).fillMaxWidth().height(Se.Size.Hairline).background(Se.Line))
        BarMenuRow(Ph.X, tr("Remove from the bar"), true) { onDismiss(); remove() }
    }
}

@Composable
private fun BarMenuRow(glyph: Char, words: String, enabled: Boolean, onClick: () -> Unit) {
    DropdownMenuItem(
        text = { Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(glyph, if (enabled) Se.Secondary else Se.Disabled, Se.Size.IconM)
            Spacer(Modifier.width(Se.s))
            Text(words, style = Se.Body.copy(color = if (enabled) Se.Primary else Se.Disabled))
        } },
        enabled = enabled,
        onClick = onClick,
    )
}
