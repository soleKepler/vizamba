package com.vizamba.app

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONArray

private const val MAX_DB = 12f
private val labels = listOf("31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k")

private fun presets(): List<Pair<String, List<Float>>> = runCatching {
    JSONArray(Native.query("eqPresets", "", 0, 0)).let { a -> List(a.length()) { i -> a.getJSONObject(i).let { o -> o.getString("name") to o.getJSONArray("gains").let { g -> List(g.length()) { g.getDouble(it).toFloat() } } } } }
}.getOrDefault(emptyList())

@Composable
fun EqualizerScreen(back: () -> Unit) {
    val scroll = rememberScrollState()
    ScrollsToTop(scroll)
    Column(Modifier.fillMaxSize().verticalScroll(scroll)) {
        Header(tr("Equalizer"), back)
        EqualizerBody()
    }
}

/** The equalizer without a header (the page's body, and what the widget shortcut shows). */
@Composable
fun EqualizerBody() {
    val context = LocalContext.current
    val list = remember { presets() }
    Column(Modifier.fillMaxWidth()) {
        // The switch and the reset of the whole equalizer share one row; the presets sit under it, then the sliders.
        Row(Modifier.fillMaxWidth().padding(horizontal = Se.m), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
            Text(tr("Equalizer"), style = Se.Body, modifier = Modifier.weight(1f))
            WordsButton(tr("Reset"), small = true) {
                for (i in 0 until 10) Settings.eqGains[i] = 0f
                Settings.eqPreset.value = "Flat"
                Settings.applyEqualizer(context)
            }
            SeSwitch(Settings.eqOn.value, label = tr("Equalizer")) { Settings.eqOn.value = it; Settings.applyEqualizer(context) }
        }
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Se.m, vertical = Se.xs), horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
            list.forEach { (name, gains) ->
                val on = Settings.eqPreset.value == name
                WordsButton(tr(name), on = on) {
                    Settings.eqPreset.value = name
                    gains.forEachIndexed { i, g -> Settings.eqGains[i] = g }
                    Settings.eqOn.value = true
                    Settings.applyEqualizer(context)
                }
            }
        }
        Spacer(Modifier.height(Se.m))
        Row(Modifier.fillMaxWidth().height(Se.Size.EqualizerH).padding(horizontal = Se.m), horizontalArrangement = Arrangement.SpaceBetween) {
            for (band in 0 until 10) BandSlider(band, labels[band], Modifier.weight(1f)) {
                Settings.eqPreset.value = "Custom"
                Settings.eqOn.value = true
                Settings.applyEqualizer(context)
            }
        }
        Spacer(Modifier.height(Se.xl))
    }
}

@Composable
private fun BandSlider(band: Int, label: String, modifier: Modifier, changed: () -> Unit) {
    var height by remember { mutableIntStateOf(1) }
    val gain = Settings.eqGains[band]
    Column(modifier.fillMaxHeight(), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(tr("%+.0f").format(gain), style = Se.Caption)
        Box(
            Modifier.weight(1f).width(Se.Target).onSizeChanged { height = it.height.coerceAtLeast(1) }
                .bandSemantics(label, gain, MAX_DB) { Settings.eqGains[band] = it; changed() }
                .pointerInput(Unit) {
                    detectVerticalDragGestures { change, _ ->
                        val f = (1f - change.position.y / height).coerceIn(0f, 1f)
                        Settings.eqGains[band] = ((f * 2f - 1f) * MAX_DB).let { Math.round(it * 2f) / 2f }
                        changed()
                    }
                }
                .pointerInput(Unit) {
                    detectTapGestures { offset ->
                        val f = (1f - offset.y / height).coerceIn(0f, 1f)
                        Settings.eqGains[band] = ((f * 2f - 1f) * MAX_DB).let { Math.round(it * 2f) / 2f }
                        changed()
                    }
                },
            contentAlignment = Alignment.TopCenter,
        ) {
            Box(Modifier.fillMaxHeight().width(Se.Size.Rail).background(Se.Track))
            // The accent grows from the middle (0 dB) towards the gain.
            androidx.compose.foundation.Canvas(Modifier.fillMaxSize()) {
                val mid = size.height / 2f
                val y = mid - gain / MAX_DB * mid
                drawLine(Se.Accent, androidx.compose.ui.geometry.Offset(size.width / 2f, mid), androidx.compose.ui.geometry.Offset(size.width / 2f, y), strokeWidth = Se.Size.SeekBar.toPx())
                drawCircle(Se.Accent, Se.Size.EqualizerKnob.toPx(), androidx.compose.ui.geometry.Offset(size.width / 2f, y))
            }
        }
        Text(label, style = Se.Caption)
    }
}
