package com.vizamba.app

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext

/** The most characters of an address the warning shows; a longer one loses its middle. */
const val ADDRESS_SHOWN = 200

/**
 * `url` as the link warning shows it: all of it up to `most` characters, else its beginning and its end with "…" between them.
 * It counts whole characters (code points), so no letter is cut in two.
 */
fun shortenAddress(url: String, most: Int = ADDRESS_SHOWN): String {
    val total = url.codePointCount(0, url.length)
    if (total <= most || most < 3) return url
    val keep = most - 1
    val head = keep - keep / 2
    val tail = keep / 2
    return url.substring(0, url.offsetByCodePoints(0, head)) + "…" + url.substring(url.offsetByCodePoints(0, total - tail))
}

/** Only plain web addresses leave Vizamba for the browser (vizamba:// links and the system's own screens are not pages). */
fun openableAddress(url: String): Boolean =
    (url.startsWith("https://") || url.startsWith("http://")) && url.none { it.isISOControl() || it.isWhitespace() || it in "\"<>`" }

object Links {
    val asking = mutableStateOf<String?>(null)

    /** A link was pressed: the warning shows the address and asks. */
    fun ask(url: String) { if (openableAddress(url)) asking.value = url }

    /** OPEN on the warning: the one place that hands an address to the browser. */
    fun openNow(context: Context, url: String) {
        asking.value = null
        if (openableAddress(url)) runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
    }
}

/** The warning before the browser opens: the whole address (selectable, wrapping), what is about to happen, OPEN and CANCEL. */
@Composable
fun LinkWarning(url: String) {
    val context = LocalContext.current
    val no = { Links.asking.value = null }
    androidx.compose.ui.window.Dialog(onDismissRequest = no) {
        Column(Modifier.fillMaxWidth().background(Se.Overlay, Se.Soft).border(Se.Size.Hairline, Se.Strong, Se.Soft).padding(Se.m)) {
            Text(tr("Open a link"), style = Se.Subtitle)
            Spacer(Modifier.height(Se.xs))
            SelectionContainer { Text(shortenAddress(url), style = Se.Body) }
            Spacer(Modifier.height(Se.xs))
            Text(tr("You are going to leave Vizamba and open this address in your browser."), style = Se.Body.copy(color = Se.Secondary))
            Spacer(Modifier.height(Se.m))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Se.xs, Alignment.End)) {
                QuietButton(tr("Cancel"), onClick = no)
                WordsButton(tr("Open"), primary = true) { Links.openNow(context, url) }
            }
        }
    }
}
