package com.vizamba.app

import android.content.Context
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection

/** The order of the Library's shelves the user chose, worked out apart from the screen so that it can be tested. */
object TabOrder {
    /** The tabs as saved text ("0,2,1") read back: unknown and repeated ones are dropped, and nothing left means all of them in their own order. */
    fun parse(saved: String?, all: List<Int>): List<Int> {
        val kept = (saved ?: return all).split(',').mapNotNull { it.trim().toIntOrNull() }.filter { it in all }.distinct()
        return kept.ifEmpty { all }
    }

    fun write(visible: List<Int>): String = visible.joinToString(",")

    /** Takes `id` out of the strip; the last tab cannot go (the list comes back as it was). */
    fun hide(visible: List<Int>, id: Int): List<Int> = if (id in visible && visible.size > 1) visible - id else visible

    /** Brings `id` back at its own place among the tabs that are shown: before the first of them that comes after it in `all`. */
    fun show(visible: List<Int>, id: Int, all: List<Int>): List<Int> {
        if (id in visible || id !in all) return visible
        val before = visible.indexOfFirst { all.indexOf(it) > all.indexOf(id) }
        return visible.toMutableList().also { it.add(if (before < 0) it.size else before, id) }
    }

    /** `id` one place toward the start (`by` -1) or the end (1); at the end of the strip it stays. */
    fun move(visible: List<Int>, id: Int, by: Int): List<Int> {
        val from = visible.indexOf(id)
        val to = from + by
        if (from < 0 || to !in visible.indices) return visible
        return visible.toMutableList().also { java.util.Collections.swap(it, from, to) }
    }

    /** `id` dragged onto `onto`: it takes that tab's place and the ones between close up. Nothing for a hidden tab. */
    fun drag(visible: List<Int>, id: Int, onto: Int): List<Int> {
        val from = visible.indexOf(id)
        val to = visible.indexOf(onto)
        if (from < 0 || to < 0) return visible
        return visible.toMutableList().also { it.add(to, it.removeAt(from)) }
    }

    /** What Edit mode lists: the tabs shown in their order, then the hidden ones. */
    fun editing(visible: List<Int>, all: List<Int>): List<Int> = visible + all.filter { it !in visible }
}

/** One of the Library's shelves: a kind of thing it holds. */
data class LibraryTab(val id: Int, val glyph: Char, val name: String)

/** Which of the Library's shelves show and in which order; chosen in Edit mode and kept on the phone. */
object LibraryTabs {
    val all = listOf(
        LibraryTab(1, Ph.VINYL_RECORD, "Albums"),
        LibraryTab(0, Ph.MICROPHONE_STAGE, "Artists"),
        LibraryTab(2, Ph.MUSIC_NOTES, "Songs"),
        LibraryTab(3, Ph.PLAYLIST, "Playlists"),
        LibraryTab(4, Ph.FOLDER_OPEN, "Local"),
        LibraryTab(5, Ph.BROADCAST, "Radio"),
    )
    private val ids = all.map { it.id }
    val visible = mutableStateListOf<Int>().also { it.addAll(ids) }
    /** The shelf being changed in Edit mode (its id). */
    val picking = mutableStateOf<Int?>(null)

    fun of(id: Int): LibraryTab = all.first { it.id == id }

    fun load(context: Context) {
        val now = TabOrder.parse(context.getSharedPreferences("bar", Context.MODE_PRIVATE).getString("libraryTabs", null), ids)
        visible.clear(); visible.addAll(now)
    }

    private fun set(context: Context, next: List<Int>) {
        visible.clear(); visible.addAll(next)
        context.getSharedPreferences("bar", Context.MODE_PRIVATE).edit().putString("libraryTabs", TabOrder.write(next)).apply()
    }

    fun reset(context: Context) = set(context, ids)
    fun restore(context: Context, before: List<Int>) = set(context, before)
    fun hide(context: Context, id: Int): Boolean { val next = TabOrder.hide(visible.toList(), id); if (next.size == visible.size) return false; set(context, next); return true }
    fun show(context: Context, id: Int) = set(context, TabOrder.show(visible.toList(), id, ids))
    fun move(context: Context, id: Int, by: Int) = set(context, TabOrder.move(visible.toList(), id, by))
    fun drag(context: Context, id: Int, onto: Int) = set(context, TabOrder.drag(visible.toList(), id, onto))
    fun editing(): List<Int> = TabOrder.editing(visible.toList(), ids)
}

/**
 * The sheet that opens on a shelf of the Library in Edit mode: move it, hide it or show it again. The last one shown cannot be hidden.
 * Built like the bar's own (`BarPicker`).
 */
@Composable
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
fun LibraryTabPicker(id: Int, close: () -> Unit) {
    val context = LocalContext.current
    val tab = LibraryTabs.of(id)
    val shown = id in LibraryTabs.visible
    val at = LibraryTabs.visible.indexOf(id)
    androidx.compose.material3.ModalBottomSheet(onDismissRequest = close, containerColor = Se.Overlay, shape = sheetShape(), dragHandle = null) {
        SheetBars()
        Column(Modifier.fillMaxWidth().background(Se.Overlay).edge(Se.Strong, top = true).padding(vertical = Se.xs).verticalScroll(rememberScrollState())) {
            Row(Modifier.fillMaxWidth().padding(horizontal = Se.m, vertical = Se.xs), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.s)) {
                Icon(tab.glyph, if (shown) Se.Accent else Se.Muted, Se.Size.IconM)
                Text(trf("Shelf: {0}", tr(tab.name)), style = Se.Body.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Bold))
            }
            Spacer(Modifier.fillMaxWidth().height(Se.Size.Hairline).background(Se.Line))
            Row(Modifier.fillMaxWidth().padding(horizontal = Se.xs), horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalAlignment = Alignment.CenterVertically) {
                val canLeft = shown && at > 0
                val canRight = shown && at < LibraryTabs.visible.size - 1
                IconButton(caretStart(), moveWords(end = false), Se.Primary, enabled = canLeft) { LibraryTabs.move(context, id, -1) }
                IconButton(caretEnd(), moveWords(end = true), Se.Primary, enabled = canRight) { LibraryTabs.move(context, id, 1) }
                Spacer(Modifier.weight(1f))
                if (shown) QuietButton(tr("Hide this shelf")) { if (LibraryTabs.hide(context, id)) close() else Say.it(tr("The Library keeps at least one shelf.")) }
                else WordsButton(tr("Show this shelf"), primary = true) { LibraryTabs.show(context, id); close() }
            }
        }
    }
}
