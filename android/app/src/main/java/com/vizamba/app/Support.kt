package com.vizamba.app

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext

private const val DAY = 86_400L
/** Nobody is asked in their first week. */
private const val FIRST_AFTER = 7 * DAY
private const val EVERY = 3 * DAY

/**
 * The kept times, made sense of at a start: the first one is set, and neither lies ahead of the clock (a clock that was
 * wrong once must not silence or repeat the question for ever). As the computer's `support::settle`.
 */
fun supportSettle(since: Long, asked: Long, now: Long): Pair<Long, Long> = (if (since == 0L) now else minOf(since, now)) to minOf(asked, now)

/** Whether the question is due. `since` is when the app first ran with the reminder, `asked` when it was last shown (0: never). */
fun supportDue(on: Boolean, since: Long, asked: Long, now: Long): Boolean =
    on && since != 0L && now - since >= FIRST_AFTER && (asked == 0L || now - asked >= EVERY)

object Support {
    /** Off until GitHub has approved the Sponsors page. While off there is no settings page and no question. */
    const val LIVE = false
    const val URL = "https://github.com/sponsors/ennuiLife"

    val on = mutableStateOf(true)
    /** Due at this start, and not shown yet (Home may not be open). */
    private val pending = mutableStateOf(false)
    val open = mutableStateOf(false)
    /** The start-up (the login and its library sync) is over: its own questions come first. */
    val settled = mutableStateOf(false)

    private fun prefs(context: Context) = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private fun now() = System.currentTimeMillis() / 1000

    /** Decided when the app opens: whether it asks this time. */
    fun start(context: Context) {
        val kept = prefs(context)
        on.value = kept.getBoolean("supportReminder", true)
        val now = now()
        val (since, asked) = supportSettle(kept.getLong("supportSince", 0), kept.getLong("supportAsked", 0), now)
        kept.edit().putLong("supportSince", since).putLong("supportAsked", asked).apply()
        pending.value = LIVE && supportDue(on.value, since, asked, now)
    }

    fun setOn(context: Context, value: Boolean) {
        on.value = value
        prefs(context).edit().putBoolean("supportReminder", value).apply()
    }

    /** The question comes the first time Home is clear in a run that is due; it counts as asked from then. */
    fun showIfFree(context: Context) {
        if (!pending.value) return
        pending.value = false
        open.value = true
        prefs(context).edit().putLong("supportAsked", now()).apply()
    }

    fun close(context: Context, quiet: Boolean, give: Boolean = false) {
        open.value = false
        if (quiet) setOn(context, false)
        // (The link warning asks before the browser opens.)
        if (give) Links.ask(URL)
    }
}

/** The request, as a sheet from the bottom edge. Swiping it away is "Not now". `clear`: Home, with nothing else asking. */
@Composable
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
fun SupportQuestion(clear: Boolean) {
    val context = LocalContext.current
    // Not before the start-up is over and Home has stayed clear a moment: the other questions are found a little after it,
    // and would take the place of a sheet already counted as shown.
    val settled = Support.settled.value
    androidx.compose.runtime.LaunchedEffect(clear, settled) {
        if (clear && settled) { kotlinx.coroutines.delay(Se.Motion.SupportWait); Support.showIfFree(context) }
    }
    if (!clear || !Support.open.value) return
    var quiet by remember { mutableStateOf(false) }
    androidx.compose.material3.ModalBottomSheet(onDismissRequest = { Support.close(context, false) }, containerColor = Se.Overlay, shape = sheetShape(), dragHandle = null) {
        SheetBars()
        Column(Modifier.fillMaxWidth().background(Se.Overlay).edge(Se.Strong, top = true).verticalScroll(rememberScrollState()).padding(Se.m), verticalArrangement = Arrangement.spacedBy(Se.s)) {
            Text(tr("Vizamba is free. If it is useful to you, you can support its development."), style = Se.Body)
            SwitchRow(tr("Don't ask again"), quiet) { quiet = it }
            Text(tr("Settings > Support Vizamba changes this."), style = Se.Caption)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalArrangement = Arrangement.spacedBy(Se.xs)) {
                WordsButton(tr("Support"), primary = true) { Support.close(context, quiet, give = true) }
                QuietButton(tr("Not now")) { Support.close(context, quiet) }
            }
        }
    }
}

/** The rows of Settings > Support Vizamba. */
@Composable
fun SupportRows() {
    val context = LocalContext.current
    Text(tr("Vizamba is free. If it is useful to you, you can support its development."), style = Se.Body, modifier = Modifier.apart())
    ActionRow(tr("Sponsor on GitHub"), tr("No perks and no promises: the app is the same either way."), tr("Sponsor") to { Links.ask(Support.URL) })
    SwitchRow(tr("Remind me now and then"), Support.on.value, tr("A small box on Home, at most every 3 days.")) { Support.setOn(context, it) }
}
