package com.vizamba.app

import android.app.UiModeManager
import android.content.Context
import android.content.pm.PackageManager
import androidx.compose.foundation.focusable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.unit.Dp

object Tv {
    /** This device is a television (set once at the start). */
    val on = mutableStateOf(false)

    fun read(context: Context) {
        val mode = context.getSystemService(Context.UI_MODE_SERVICE) as? UiModeManager
        on.value = isTelevision(mode?.currentModeType ?: 0, context.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK))
    }
}

/** `UI_MODE_TYPE_TELEVISION` is 4. A device that declares the leanback feature is a television too. */
fun isTelevision(uiModeType: Int, hasLeanback: Boolean): Boolean = uiModeType == 4 || hasLeanback

/** Which of the two wide layouts a window has: the places down the left, and the player beside the page. */
data class Places(val rail: Boolean, val wide: Boolean)

fun placesFor(widthDp: Float, heightDp: Float, lowBelow: Float, railFrom: Float, panelFrom: Float, wideFrom: Float, tv: Boolean): Places {
    val low = heightDp < lowBelow
    return Places(rail = tv || widthDp >= railFrom, wide = tv || widthDp >= panelFrom || (low && widthDp >= wideFrom))
}

/**
 * How wide the player is beside the page on a television: a little over a third of the window, between the phone's low panel
 * (320) and `Se.Size.TvPanel` (480), so the page keeps room for two columns of covers at 960 dp and the player is large at 1920.
 */
fun tvPanelWidthDp(windowDp: Float, least: Float, most: Float): Float = (windowDp * Se.TvPanelShare).coerceIn(least, most)

/** What Left and Right do on the progress line of a song `durationMs` long: a step of a tenth (between ten seconds and a minute). */
fun tvSeekStepMs(durationMs: Long): Long = (durationMs / Se.TvSeekParts).coerceIn(Se.TvSeekLeastMs, Se.TvSeekMostMs)

/** The position a D-pad press on the progress line goes to, or null when the key is not a seek key. Kept inside the song. */
fun tvSeekTarget(key: Key, positionMs: Long, durationMs: Long): Long? {
    if (durationMs <= 0) return null
    val step = tvSeekStepMs(durationMs)
    return when (key) {
        Key.DirectionRight -> (positionMs + step).coerceAtMost(durationMs)
        Key.DirectionLeft -> (positionMs - step).coerceAtLeast(0L)
        else -> null
    }
}

@Composable
fun Modifier.tvFocusRing(radius: Dp = Themes.now.soft): Modifier {
    if (!Tv.on.value) return this
    var focused by remember { mutableStateOf(false) }
    return this.onFocusChanged { focused = it.isFocused }.drawWithContent {
        drawContent()
        if (focused) {
            val stroke = Se.Size.TvRing.toPx()
            drawRoundRect(Se.Accent, Offset(stroke / 2, stroke / 2), Size(size.width - stroke, size.height - stroke), CornerRadius(radius.toPx()), style = Stroke(stroke))
        }
    }
}

/** A progress line the remote can take hold of: it takes the focus, shows the ring, and Left and Right seek. */
@Composable
fun Modifier.tvSeek(positionMs: Long, durationMs: Long, locked: Boolean, onSeek: (Float) -> Unit): Modifier {
    if (!Tv.on.value) return this
    return this.tvFocusRing(Se.xxs).focusable().onKeyEvent { event ->
        if (event.type != KeyEventType.KeyDown) return@onKeyEvent false
        val target = tvSeekTarget(event.key, positionMs, durationMs) ?: return@onKeyEvent false
        if (!locked && !DjLock.refuse()) onSeek(target.toFloat() / durationMs)
        true
    }
}
