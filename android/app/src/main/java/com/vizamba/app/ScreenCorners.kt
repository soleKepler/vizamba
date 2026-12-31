package com.vizamba.app

import android.os.Build
import android.view.RoundedCorner
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.absolutePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * How far in from the screen's side something must start so that the corner does not cut it: `radius` is the corner's radius and
 * `rise` how far above the screen's bottom edge the lowest point of the thing is (all in the same unit). Something touching the
 * bottom edge needs the whole radius; the room needed falls along the arc to nothing where `rise` reaches the radius.
 */
fun cornerInset(radius: Float, rise: Float): Float {
    if (radius <= 0f || rise >= radius) return 0f
    val up = radius - rise.coerceAtLeast(0f)
    return radius - kotlin.math.sqrt(radius * radius - up * up)
}

/** The radii of the screen's two bottom corners, left and right as the glass is (not start and end). */
data class ScreenCorners(val left: Dp, val right: Dp) {
    companion object { val Square = ScreenCorners(0.dp, 0.dp) }
}

/**
 * The corner radii from the display (Android 12 and later), asked again when the screen turns or changes size. Before Android 12
 * the system does not say, so a corner of `Se.Size.CornerFallback` is taken to be there.
 */
@Composable
fun rememberScreenCorners(): ScreenCorners {
    val view = LocalView.current
    val configuration = LocalConfiguration.current
    val density = LocalDensity.current
    fun read(): ScreenCorners {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return ScreenCorners(Se.Size.CornerFallback, Se.Size.CornerFallback)
        val insets = view.rootWindowInsets ?: return ScreenCorners.Square
        fun radius(position: Int) = with(density) { (insets.getRoundedCorner(position)?.radius ?: 0).toDp() }
        return ScreenCorners(radius(RoundedCorner.POSITION_BOTTOM_LEFT), radius(RoundedCorner.POSITION_BOTTOM_RIGHT))
    }
    var corners by remember(view, configuration.orientation, configuration.screenWidthDp, configuration.screenHeightDp) { mutableStateOf(read()) }
    // The window may not be attached when the screen is first drawn: ask again once it is.
    LaunchedEffect(view, configuration.orientation, configuration.screenWidthDp, configuration.screenHeightDp) {
        androidx.compose.runtime.withFrameNanos { }
        corners = read()
    }
    return corners
}

/**
 * Side padding that keeps what lies `rise` above the bottom edge (plus the system's navigation bar, which is under it) out of the
 * screen's rounded corners: `0.dp` where the corner is square or the thing is high enough. `margin` is what the thing already
 * keeps from the side.
 */
@Composable
fun Modifier.outOfCorners(rise: Dp, margin: Dp = 0.dp, left: Boolean = true, right: Boolean = true): Modifier {
    val corners = rememberScreenCorners()
    val density = LocalDensity.current
    val nav = with(density) { WindowInsets.navigationBars.getBottom(density).toDp() }
    fun room(radius: Dp) = with(density) { (cornerInset(radius.toPx(), (nav + rise).toPx()).toDp() - margin).coerceAtLeast(0.dp) }
    return absolutePadding(left = if (left) room(corners.left) else 0.dp, right = if (right) room(corners.right) else 0.dp)
}
