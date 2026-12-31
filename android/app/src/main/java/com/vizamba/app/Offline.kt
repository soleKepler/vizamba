package com.vizamba.app

import androidx.compose.runtime.mutableStateOf
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray

data class Kept(val id: String, val name: String, val songs: Int, val ready: Int, val busy: Int = 0, val cover: String? = null)

/** The kind and id behind a kept record's id (`album:<id>`); null for one a rule made (`auto:...`), which the rules make again. */
fun keptParts(record: String): Pair<String, String>? = record.takeIf { !it.startsWith("auto:") && ':' in it }?.let { it.substringBefore(':') to it.substringAfter(':') }

/** What is kept for offline listening, and which songs are already on the phone. */
object Offline {
    val kept = mutableStateOf<List<Kept>>(emptyList())
    val readyIds = mutableStateOf<Set<String>>(emptySet())
    val cacheBytes = mutableStateOf(0L)

    fun reload() {
        kept.value = runCatching {
            JSONArray(Native.query("offline", "", 0, 0)).let { a -> List(a.length()) { a.getJSONObject(it).let { o -> Kept(o.getString("id"), o.optString("name"), o.optInt("songs"), o.optInt("ready"), o.optInt("busy"), if (o.isNull("cover")) null else o.optString("cover")) } } }
        }.getOrDefault(emptyList())
        readyIds.value = runCatching { JSONArray(Native.query("offlineIds", "", 0, 0)).let { a -> List(a.length()) { a.getString(it) }.toSet() } }.getOrDefault(emptySet())
        cacheBytes.value = runCatching { Native.query("cacheSize", "", 0, 0).toLong() }.getOrDefault(0L)
    }

    /** Kept, not finished, and nothing is being fetched because the connection is mobile data (Wi-Fi only is on). */
    fun waitingForWifi(k: Kept) = k.ready < k.songs && k.busy == 0 && !Net.mayDownload()

    /** Is something still arriving (so the numbers are worth asking for again soon)? */
    fun busy() = kept.value.any { it.ready < it.songs }

    fun isKept(recordId: String) = kept.value.any { it.id == recordId }

    /** Work that an Undo starts: it must outlive the page that showed the notice. */
    val undoScope = CoroutineScope(Dispatchers.Main + SupervisorJob())

    /** What Undo does after letting go: keep it again (never lets go, whatever the state is by then). */
    fun keepAgain(kind: String, id: String) {
        undoScope.launch { if (!isKept("$kind:$id")) toggle(kind, id) }
    }

    suspend fun toggle(kind: String, id: String): String {
        val record = "$kind:$id"
        val problem = withContext(Dispatchers.IO) { if (isKept(record)) Native.releaseOffline(record) else Native.keepOffline(kind, id) }
        withContext(Dispatchers.IO) { reload() }
        return problem
    }
}
