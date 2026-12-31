package com.vizamba.app

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings as AndroidSettings
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File

data class Release(val version: String, val notes: String, val raw: JSONObject)

object Updater {
    val available = mutableStateOf<Release?>(null)
    val status = mutableStateOf("")
    val stage = mutableStateOf(UpdateStage.Idle)
    val progress = mutableStateOf(DownloadProgress())
    /** The checked file, once it is on the phone. */
    private var file: File? = null
    /** LATER was pressed on the update box: it stays away until the app starts again. */
    val hidden = mutableStateOf(false)

    fun currentVersion(context: Context): String = context.packageManager.getPackageInfo(context.packageName, 0).versionName ?: "0"

    private fun dir(context: Context) = File(context.cacheDir, "updates").absolutePath

    suspend fun check(context: Context): Boolean {
        // Checked and set before anything suspends, so a second press finds the stage taken.
        if (!canCheck(stage.value)) return false
        stage.value = UpdateStage.Checking
        status.value = tr("Looking for a newer version…")
        return withContext(Dispatchers.IO) {
            val answer = Native.update("check", JSONObject().put("current", currentVersion(context)).put("dir", dir(context)).toString())
            when {
                answer.startsWith("ERR:") -> { status.value = tr(answer.removePrefix("ERR:")); stage.value = UpdateStage.Failed; false }
                answer == "null" -> { available.value = null; status.value = tr("Vizamba is up to date."); stage.value = UpdateStage.UpToDate; true }
                else -> {
                    val o = JSONObject(answer)
                    available.value = Release(o.getString("version"), o.optString("notes"), o)
                    status.value = trf("Version {0} is out.", o.getString("version"))
                    stage.value = UpdateStage.Available
                    true
                }
            }
        }
    }

    /** Fetches the file and checks it, with the bytes and the rate on [progress]. It is then ready for [install]. */
    suspend fun download(context: Context): Unit = kotlinx.coroutines.coroutineScope {
        val release = available.value
        if (!canDownload(stage.value) || release == null) return@coroutineScope
        stage.value = UpdateStage.Downloading
        progress.value = DownloadProgress()
        status.value = trf("Downloading version {0}…", release.version)
        val watcher = launch(Dispatchers.IO) {
            while (stage.value == UpdateStage.Downloading) {
                runCatching { JSONObject(Native.update("progress", "{}")) }.getOrNull()?.let { progress.value = DownloadProgress(it.optLong("done"), it.optLong("total"), it.optDouble("rate")) }
                delay(500)
            }
        }
        val answer = withContext(Dispatchers.IO) { Native.update("download", JSONObject().put("release", release.raw).put("current", currentVersion(context)).put("dir", dir(context)).toString()) }
        if (answer.startsWith("ERR:")) {
            status.value = trf("The update could not be downloaded: {0}", tr(answer.removePrefix("ERR:")))
            // The version is still on offer, so DOWNLOAD UPDATE is the retry.
            stage.value = UpdateStage.Available
            watcher.cancel()
            return@coroutineScope
        }
        file = File(JSONObject("{\"p\":$answer}").getString("p"))
        stage.value = UpdateStage.Ready
        status.value = trf("Version {0} is downloaded and checked.", release.version)
        watcher.cancel()
    }

    /** Opens Android's installer for the checked file (the user allows installs from Vizamba once). */
    fun install(context: Context) {
        val ready = file?.takeIf { stage.value == UpdateStage.Ready } ?: return
        // Android may have cleared the cache since: the version is still on offer, so it can be fetched again.
        if (!ready.exists()) { stage.value = UpdateStage.Available; status.value = available.value?.let { trf("Version {0} is out.", it.version) } ?: ""; return }
        if (!context.packageManager.canRequestPackageInstalls()) {
            status.value = tr("Allow installs from Vizamba, then press Install again.")
            // (Some systems have no such page.)
            runCatching { context.startActivity(Intent(AndroidSettings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
        } else {
            val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", ready)
            runCatching { context.startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)) }
                .onSuccess { status.value = tr("Installing…") }
        }
    }
}

/** The button for the stage (disabled and saying what is going on while the work runs), and what it does. Shared by Settings and the box. */
@Composable
fun UpdateButtonView(modifier: Modifier = Modifier, live: Boolean = true) {
    val context = androidx.compose.ui.platform.LocalContext.current
    // A download outlives the page that started it.
    val scope = Offline.undoScope
    val button = buttonFor(Updater.stage.value)
    val words = when (button) {
        UpdateButton.Check -> tr("Check for updates")
        UpdateButton.CheckAgain -> tr("Check again")
        UpdateButton.Checking -> tr("Checking…")
        UpdateButton.Download -> tr("Download update")
        UpdateButton.Downloading -> tr("Downloading…")
        UpdateButton.Install -> tr("Install")
        UpdateButton.TryAgain -> tr("Try again")
    }
    WordsButton(words, primary = button.primary, enabled = button.enabled, modifier = modifier, live = live) {
        when (button) {
            UpdateButton.Check, UpdateButton.CheckAgain, UpdateButton.TryAgain -> scope.launch { Updater.check(context) }
            UpdateButton.Download -> scope.launch { Updater.download(context) }
            UpdateButton.Install -> Updater.install(context)
            UpdateButton.Checking, UpdateButton.Downloading -> Unit
        }
    }
}

/** How far the download is: a bar (the accent on the track) and under it the percent, the bytes and the rate. */
@Composable
fun DownloadMeter(p: DownloadProgress, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth()) {
        Row(Modifier.fillMaxWidth().height(Se.Size.DownloadBar).clip(Se.Soft).background(Se.Track)) {
            if (p.fraction > 0f) Box(Modifier.weight(p.fraction).fillMaxHeight().background(Se.Accent))
            if (p.fraction < 1f) Box(Modifier.weight(1f - p.fraction).fillMaxHeight())
        }
        val facts = meterText(p) { a, b -> trf("{0} of {1}", a, b) }
        Text(if (facts.isEmpty()) "${p.percent}%" else "${p.percent}% · $facts", style = Se.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = Se.xs))
    }
}
