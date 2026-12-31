package com.vizamba.app

import androidx.compose.ui.Modifier
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext

/* The pages under Settings > Playback, with the desktop's names and defaults where a setting is on both. */

private fun onOff(seconds: Int) = if (seconds == 0) tr("Off") else "$seconds s"

@Composable
fun TransitionRows() {
    val context = LocalContext.current
    val j = PlaybackPrefs.joins.value
    fun set(next: Joins) = PlaybackPrefs.setJoins(context, next)
    val paused = j.pause > 0
    val acrossPause = tr("Songs cannot overlap across a pause. Set the pause to 0 to use it.")
    NumberRow(tr("Pause between songs"), tr("Silence after a song ends by itself, before the next one starts; 0 is off."), j.pause, Ranges.Pause, 1, "s", default = Joins().pause) { set(j.copy(pause = it)) }
    val fades = listOf(0, 3, 6)
    ChoiceRow(tr("Fade out and in"), tr("A song fades out at its end and the next one fades in. Choosing it turns overlap and Smart fade off."), fades.indexOf(j.fade).coerceAtLeast(0), fades.map(::onOff)) { set(j.copy(fade = fades[it], overlap = if (fades[it] > 0) 0 else j.overlap, smart = j.smart && fades[it] == 0)) }
    val overlaps = listOf(0, 4, 8)
    ChoiceRow(tr("Overlap"), tr("The end of a song plays over the start of the next. Choosing it turns fading off."), overlaps.indexOf(j.overlap).coerceAtLeast(0), overlaps.map(::onOff), enabled = !paused, why = acrossPause) { set(j.copy(overlap = overlaps[it], fade = if (overlaps[it] > 0) 0 else j.fade)) }
    SwitchRow(tr("Smart fade"), j.smart, if (paused) acrossPause else tr("Picks each overlap from how loudly one song ends and the next begins. Until a song has been measured, Overlap applies; albums that run on are left alone."), enabled = !paused) { set(j.copy(smart = it, fade = if (it) 0 else j.fade)) }
    NumberRow(tr("Longest smart fade"), null, j.smartMost, Ranges.SmartMost, 1, "s", default = Joins().smartMost, enabled = j.smart && !paused, why = tr("Switch Smart fade on to set it.")) { set(j.copy(smartMost = it)) }
}

private fun qualityWords() = listOf(tr("Original (no limit)")) + Ranges.Rates.map { "$it kbit/s" } + tr("Custom")

private fun place(kbps: Int, custom: Boolean) = when {
    custom -> Ranges.Rates.size + 1
    kbps == 0 -> 0
    kbps in Ranges.Rates -> Ranges.Rates.indexOf(kbps) + 1
    else -> Ranges.Rates.size + 1
}

/** A quality from a list, with a number under it when "Custom" is chosen. */
@Composable
fun QualityChoice(title: String, detail: String?, kbps: Int, custom: Boolean, set: (Int, Boolean) -> Unit) {
    ChoiceRow(title, detail, place(kbps, custom), qualityWords()) {
        when {
            it == 0 -> set(0, false)
            it <= Ranges.Rates.size -> set(Ranges.Rates[it - 1], false)
            else -> set(if (kbps == 0) Ranges.Rates.first() else kbps, true)
        }
    }
    if (custom) NumberRow(tr("Custom bit rate"), null, kbps, Ranges.Bitrate, 8, "kbit/s", default = Ranges.Rates.first()) { set(it, true) }
}

@Composable
fun SoundQualityRows(openEqualizer: () -> Unit) {
    val context = LocalContext.current
    val q = PlaybackPrefs.quality.value
    fun set(next: Quality) = PlaybackPrefs.setQuality(context, next)
    ChoiceRow(tr("Loudness levelling"), tr("ReplayGain: evens out the loudness between songs, by track or by album."), q.levelling, listOf(tr("By track"), tr("By album"), tr("Off"))) { set(q.copy(levelling = it)) }
    NumberRow(tr("Levelling preamp"), tr("Makes levelled songs louder or quieter."), q.preamp, Ranges.Preamp, 1, "dB", default = Quality().preamp) { set(q.copy(preamp = it)) }
    QualityChoice(tr("Streaming quality on Wi-Fi"), tr("The highest bit rate asked of the server. Original sends your files as they are."), q.wifi, q.wifiCustom) { k, c -> set(q.copy(wifi = k, wifiCustom = c)) }
    QualityChoice(tr("Streaming quality on mobile data"), null, q.mobile, q.mobileCustom) { k, c -> set(q.copy(mobile = k, mobileCustom = c)) }
    ChoiceRow(tr("Converted format"), tr("The format the server converts to when a limit applies."), if (q.mp3) 1 else 0, listOf("Opus", "MP3")) { set(q.copy(mp3 = it == 1)) }
    ActionRow(tr("Equalizer"), tr("Ten bands and presets."), (if (Settings.eqOn.value) trf("Equalizer · {0}", tr(Settings.eqPreset.value)) else tr("Equalizer")) to openEqualizer)
}

@Composable
fun AutomaticRows() {
    val context = LocalContext.current
    val a = PlaybackPrefs.automatic.value
    fun set(next: Automatic) = PlaybackPrefs.setAutomatic(context, next)
    BatteryNotice()
    SwitchRow(tr("Play when headphones are plugged in"), a.playOnPlug, tr("Goes on with the queue. Works while Vizamba is still running in the background.")) { set(a.copy(playOnPlug = it)) }
    SwitchRow(tr("Play when a Bluetooth device connects"), a.playOnBluetooth, tr("Goes on with the queue. Works while Vizamba is still running in the background.")) { set(a.copy(playOnBluetooth = it)) }
    SwitchRow(tr("Pause when the output goes away"), a.pauseOnLoss, tr("Headphones pulled out, or a Bluetooth device gone, pauses the music.")) { set(a.copy(pauseOnLoss = it)) }
    ChoiceRow(tr("When the output device changes"), tr("The sound moves to another output: headphones plugged in, or a Bluetooth device taking over."), if (a.pauseOnChange) 1 else 0, listOf(tr("Keep playing"), tr("Pause"))) { set(a.copy(pauseOnChange = it == 1)) }
    SwitchRow(tr("Pause when the app is swiped away"), a.pauseOnSwipe, tr("Removing Vizamba from the recent apps stops the music.")) { set(a.copy(pauseOnSwipe = it)) }
    SwitchRow(tr("Skipping keeps the pause"), a.skipKeepsPause, tr("Next and Previous while paused stay paused.")) { set(a.copy(skipKeepsPause = it)) }
    ChoiceRow(tr("Skipping with Repeat One"), tr("What Next or Previous does to Repeat One."), a.skipRepeatOne, listOf(tr("Keep Repeat One"), tr("Repeat all"))) { set(a.copy(skipRepeatOne = it)) }
    ChoiceRow(tr("Repeat One after closing"), tr("Whether it is still on the next time Vizamba starts."), a.closeRepeatOne, listOf(tr("Remember it"), tr("Turn it off"))) { set(a.copy(closeRepeatOne = it)) }
    SwitchRow(tr("Ignore remote stop"), a.ignoreStop, tr("A \"stop\" from a headset, a car or another program does nothing; pause still pauses.")) { set(a.copy(ignoreStop = it)) }
    SwitchRow(tr("Volume autoplay"), a.volumeAutoplay, tr("Turning the volume all the way down pauses; turning it up again plays.")) { set(a.copy(volumeAutoplay = it)) }
}

@Composable
fun HeadsetRows() {
    val context = LocalContext.current
    val p = PlaybackPrefs.presses.value
    fun set(next: Presses) = PlaybackPrefs.setPresses(context, next)
    val actions = listOf(tr("Play / pause"), tr("Next"), tr("Previous"), tr("Favourite"), tr("Repeat"), tr("Shuffle"), tr("Nothing"))
    Text(modifier = Modifier.apart(), text = tr("These are the presses of a headset with one button. Most Bluetooth headsets count presses themselves and send \"next\" or \"previous\", and on many phones a long press belongs to the assistant."), style = Se.Caption)
    ChoiceRow(tr("One press"), null, p.one, actions) { set(p.copy(one = it)) }
    ChoiceRow(tr("Two presses"), null, p.two, actions) { set(p.copy(two = it)) }
    ChoiceRow(tr("Three presses"), null, p.three, actions) { set(p.copy(three = it)) }
    ChoiceRow(tr("Long press"), null, p.long, actions) { set(p.copy(long = it)) }
}
