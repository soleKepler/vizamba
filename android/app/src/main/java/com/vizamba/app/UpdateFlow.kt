package com.vizamba.app

import kotlin.math.exp

/** Where the update check and download stand (Settings > Updates and the update box; the computer's `UpdateState`). */
enum class UpdateStage { Idle, Checking, UpToDate, Available, Downloading, Ready, Failed }

/** The one button the Updates row shows for a stage. Disabled ones say what is going on, so a button cannot be pressed twice. */
enum class UpdateButton(val enabled: Boolean, val primary: Boolean) {
    Check(true, false), CheckAgain(true, false), Checking(false, false),
    Download(true, true), Downloading(false, false),
    Install(true, true), TryAgain(true, false),
}

fun buttonFor(stage: UpdateStage): UpdateButton = when (stage) {
    UpdateStage.Idle -> UpdateButton.Check
    UpdateStage.Checking -> UpdateButton.Checking
    UpdateStage.UpToDate -> UpdateButton.CheckAgain
    UpdateStage.Available -> UpdateButton.Download
    UpdateStage.Downloading -> UpdateButton.Downloading
    UpdateStage.Ready -> UpdateButton.Install
    UpdateStage.Failed -> UpdateButton.TryAgain
}

/** A check may start (never while one runs or a download runs or waits to be installed). */
fun canCheck(stage: UpdateStage) = stage != UpdateStage.Checking && stage != UpdateStage.Downloading && stage != UpdateStage.Ready

/** A download may start: only from a version that is offered. */
fun canDownload(stage: UpdateStage) = stage == UpdateStage.Available

/** How far a download is: the bytes so far, the bytes announced (0 while unknown) and the smoothed rate in bytes a second. */
data class DownloadProgress(val done: Long = 0, val total: Long = 0, val rate: Double = 0.0) {
    val fraction: Float get() = if (total <= 0) 0f else (done.toDouble() / total).coerceIn(0.0, 1.0).toFloat()
    val percent: Int get() = (fraction * 100).toInt()
}

/**
 * A transfer rate that is smoothed, so the number on the screen does not jump with every reading: each reading moves the average
 * towards the rate since the last one by `1 - e^(-dt / TAU)`. A pure function of the readings (milliseconds and bytes); the same
 * as the computer's `RateMeter`.
 */
class RateMeter {
    private var lastAt = -1L
    private var lastBytes = 0L
    var rate = 0.0
        private set

    /** A reading: `bytes` have arrived in all by `atMs`. Gives the smoothed rate in bytes a second (0 before the second reading). */
    fun sample(atMs: Long, bytes: Long): Double {
        if (lastAt < 0) { lastAt = atMs; lastBytes = bytes; return 0.0 }
        if (atMs < lastAt + MIN_STEP_MS) return rate
        val seconds = (atMs - lastAt) / 1000.0
        val now = maxOf(0L, bytes - lastBytes) / seconds
        rate = if (rate == 0.0) now else rate + (now - rate) * (1 - exp(-seconds / TAU))
        lastAt = atMs; lastBytes = bytes
        return rate
    }

    companion object {
        const val TAU = 2.0
        const val MIN_STEP_MS = 200L
    }
}

/** "12.3 MB" (1024 steps, like the computer's `human_size`). */
fun bytesText(bytes: Long): String {
    if (bytes < 1024) return "$bytes B"
    var v = bytes.toDouble()
    val units = listOf("KB", "MB", "GB")
    var u = -1
    while (v >= 1024 && u + 1 < units.size) { v /= 1024; u++ }
    return String.format(java.util.Locale.ROOT, "%.1f %s", v, units[u])
}

/** "12.3 MB of 29.0 MB · 2.4 MB/s": what has arrived, of how much, and how fast; parts not known yet are left out. */
fun meterText(p: DownloadProgress, of: (String, String) -> String): String {
    val parts = ArrayList<String>()
    if (p.total > 0) parts += of(bytesText(p.done), bytesText(p.total)) else if (p.done > 0) parts += bytesText(p.done)
    if (p.rate >= 1.0) parts += bytesText(p.rate.toLong()) + "/s"
    return parts.joinToString(" · ")
}
