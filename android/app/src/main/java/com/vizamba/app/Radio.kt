package com.vizamba.app

import android.net.Uri
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

data class Station(val id: String, val name: String, val streamUrl: String)

/** What the server's answer for the stations holds: the stations, or why there are none (the problem in words). */
data class Stations(val list: List<Station> = emptyList(), val problem: String? = null)

/** The id a station travels under in the player. */
fun radioMediaId(stationId: String) = "radio:$stationId"

/** Is this item of the player a station? */
fun isRadio(mediaId: String?): Boolean = mediaId?.startsWith("radio:") == true

/** Where a stream comes from, for the line under a station's name: its host, without scheme, login or path. */
fun stationHost(address: String): String = address.substringAfter("://").substringBefore('/').substringBefore('?').substringBefore('#').substringAfterLast('@')

/** What the stream's title line says, split into artist and title ("Artist" and "Title" on two lines, or the title alone); null when it sends none. */
fun radioNow(raw: String): Pair<String?, String>? {
    if (raw.isBlank()) return null
    val parts = raw.split('\n', limit = 2)
    return if (parts.size == 2) parts[0].trim() to parts[1].trim() else null to raw.trim()
}

/** A station a server lists twice is one row: two rows with one key end the app. */
fun eachOnce(stations: List<Station>): List<Station> = stations.distinctBy { it.id }

/** The stations of the server's answer (a JSON array, or an object with the error), without one that has no address. */
fun parseStations(answer: String): Stations = runCatching {
    when (val value = org.json.JSONTokener(answer).nextValue()) {
        is JSONArray -> Stations(eachOnce(List(value.length()) { value.getJSONObject(it) }.mapNotNull { o ->
            val url = o.optString("streamUrl")
            if (url.startsWith("http://") || url.startsWith("https://")) Station(o.getString("id"), o.optString("name"), url) else null
        }))
        is JSONObject -> Stations(problem = value.optString("error").ifEmpty { tr("no answer") })
        else -> Stations(problem = tr("no answer"))
    }
}.getOrDefault(Stations(problem = tr("no answer")))

object Radio {
    /** The station on air now (its id), or empty. */
    val onAir = mutableStateOf("")
    /** Rises when the list is to be asked for again. */
    val reload = mutableIntStateOf(0)

    fun stations(): Stations = parseStations(Native.query("radioStations", "", 0, 0))

    fun mediaItem(station: Station): MediaItem = MediaItem.Builder()
        .setMediaId(radioMediaId(station.id))
        .setUri(Uri.parse(station.streamUrl))
        .setMediaMetadata(MediaMetadata.Builder().setTitle(station.name).setArtist(tr("Internet radio")).setIsPlayable(true).setExtras(android.os.Bundle().apply { putString("streamUrl", station.streamUrl); putString("station", station.name) }).build())
        .build()
}

/** The Library's Radio tab: the server's stations, one row each; a press plays it. */
@Composable
fun RadioScreen() {
    val controller = LocalPlayerController.current
    val scope = rememberCoroutineScope()
    val answer by produceState<Stations?>(null, Radio.reload.intValue) { value = null; value = withContext(Dispatchers.IO) { Radio.stations() } }
    val found = answer
    when {
        Library.counts()?.hasServer == false -> EmptyState(Ph.BROADCAST, tr("Radio needs a server"), tr("Your radio stations are kept on your music server."))
        found == null -> Text(tr("Looking for your stations…"), style = Se.Caption, modifier = Modifier.padding(Se.m))
        found.problem != null -> EmptyState(Ph.BROADCAST, tr("Could not read the stations"), trf("Your server did not give the stations: {0}", found.problem), tr("Try again") to { Radio.reload.intValue++ })
        found.list.isEmpty() -> EmptyState(Ph.BROADCAST, tr("No radio stations"), tr("Add stations on your server (in Navidrome, under Radios), then reload this page."), tr("Reload") to { Radio.reload.intValue++ })
        else -> Column(Modifier.fillMaxSize()) {
            SectionHeader(count(found.list.size, "station")) { IconButton(Ph.ARROWS_CLOCKWISE, tr("Reload the stations"), Se.Secondary) { Radio.reload.intValue++ } }
            SeLazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = Se.Size.ListEnd)) {
                items(found.list, key = { it.id }) { s ->
                    val live = Radio.onAir.value == s.id
                    val label = trf("Play “{0}”", s.name)
                    SmallCard(null, s.name, if (live) tr("On air") else stationHost(s.streamUrl), null, Modifier.fillMaxWidth().padding(start = Se.m, end = Se.m, bottom = Se.xs), Ph.BROADCAST, on = live, says = label) {
                        if (controller != null && !DjLock.refuse()) scope.launch {
                            controller.setMediaItems(listOf(Radio.mediaItem(s)), 0, 0)
                            controller.prepare()
                            controller.play()
                        }
                    }
                }
            }
        }
    }
}
