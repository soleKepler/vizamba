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
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The answer once a server connects: music that was the library until now stays in it without a question. */
fun answerAtConnect(answer: Int, usedWithoutServer: Boolean, localSongs: Int): Int = if (answer == -1 && usedWithoutServer && localSongs > 0) 1 else answer

/** Is the question due? There is a server, music on the phone and no answer. */
fun mustAskInclude(hasServer: Boolean, answer: Int, localSongs: Int): Boolean = hasServer && answer == -1 && localSongs > 0

/** Are the phone's music files kept out of the library? Only beside a server, while the answer is not "include". */
fun keptApart(hasServer: Boolean, answer: Int): Boolean = hasServer && answer != 1

/** Without a server and without a folder there is nothing to show but the place that asks for one. */
fun startsOnLocal(serverLater: Boolean, hasFolder: Boolean): Boolean = serverLater && !hasFolder

object IncludeAsk {
    /** Swiped away: quiet until the next start. */
    val dismissed = mutableStateOf(false)
}

/** Is the question to be shown now? Looked at again after a scan and a connect (`refresh` and the scans move). */
@Composable
fun includeDue(refresh: Int): Boolean {
    val counts by produceState<Counts?>(null, refresh, LocalMusic.version.intValue) { value = withContext(Dispatchers.IO) { Library.counts() } }
    val c = counts ?: return false
    return !IncludeAsk.dismissed.value && mustAskInclude(c.hasServer, Settings.localInclude.intValue, c.localSongs)
}

/**
 * The question, as a sheet from the bottom edge, in the filling's shape. The answer is applied in the caller's `scope`: the
 * sheet leaves the moment the answer is stored, and a scope of its own would be cancelled before the lists were told.
 */
@Composable
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
fun IncludeQuestion(scope: CoroutineScope) {
    val context = LocalContext.current
    fun answer(on: Boolean) { scope.launch { LocalMusic.setInclude(context, on) } }
    androidx.compose.material3.ModalBottomSheet(onDismissRequest = { IncludeAsk.dismissed.value = true }, containerColor = Se.Overlay, shape = sheetShape(), dragHandle = null) {
        SheetBars()
        Column(Modifier.fillMaxWidth().background(Se.Overlay).edge(Se.Strong, top = true).verticalScroll(rememberScrollState()).padding(Se.m), verticalArrangement = Arrangement.spacedBy(Se.s)) {
            Text(tr("Include these songs in your library?"), style = Se.Body)
            Text(tr("Settings > Music sources > Local music can change this. Swiping this away asks again later."), style = Se.Caption)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalArrangement = Arrangement.spacedBy(Se.xs)) {
                WordsButton(tr("Include"), primary = true) { answer(true) }
                QuietButton(tr("Keep separate")) { answer(false) }
            }
        }
    }
}
