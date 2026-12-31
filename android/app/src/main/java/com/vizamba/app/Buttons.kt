package com.vizamba.app

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.unit.dp

/** The fill, the hairline and the words of a words button. */
data class ButtonLook(val fill: Color, val edge: Color, val ink: Color)

/** What a words button looks like in `theme`: disabled, primary, a toggle that is on, or secondary. */
fun buttonLook(primary: Boolean, on: Boolean, enabled: Boolean, theme: Pal = Themes.now, accent: Color = Se.Accent): ButtonLook {
    val heavy = theme.heavy
    val surface = theme.primary.copy(alpha = Se.Tint.Surface)
    val edge = theme.primary.copy(alpha = Se.Tint.Edge)
    return when {
        !enabled -> ButtonLook(Color.Transparent, if (heavy) theme.line else theme.primary.copy(alpha = Se.Tint.EdgeOff), theme.disabled)
        primary -> ButtonLook(accent.copy(alpha = Se.Tint.Fill), if (heavy) accent else edge, inkOn(theme, accent, Se.Tint.Fill))
        on -> ButtonLook(accent.copy(alpha = Se.Tint.Current).compositeOver(surface), if (heavy) accent else accent.copy(alpha = Se.Tint.EdgeOn), accent)
        else -> ButtonLook(surface, if (heavy) theme.strong else edge, theme.primary)
    }
}

/** Whether a fill is pale as it lies on `under`: it takes a brighter line of light and hardly any shade. */
fun pale(fill: Color, under: Color): Boolean = fill.compositeOver(under).luminance() > Se.Tint.SheenPale

/** The fill, the light on it (not on a flat look or a button with no fill) and the hairline, with the theme's corner. */
fun Modifier.buttonFace(fill: Color, edge: Color, theme: Pal = Themes.now): Modifier {
    val shape = RoundedCornerShape(theme.soft)
    val raised = fill.alpha > 0f && theme.gradients && Settings.gradients.value && theme.frame <= 1.dp
    return background(fill, shape).then(if (raised) Modifier.sheen(theme, pale(fill, theme.base)) else Modifier).border(theme.frame, edge, shape)
}

private fun Modifier.sheen(theme: Pal, pale: Boolean): Modifier = drawBehind {
    val frame = theme.frame.toPx()
    val inside = Size(size.width - 2 * frame, size.height - 2 * frame)
    if (inside.width <= 0f || inside.height <= frame) return@drawBehind
    val white = { a: Float -> Color.White.copy(alpha = a) }
    val line = if (pale) Se.Tint.SheenLineLight else Se.Tint.SheenLine
    val top = if (pale) Se.Tint.SheenTopLight else Se.Tint.SheenTop
    val shade = if (pale) Se.Tint.SheenShadeLight else Se.Tint.SheenShade
    // A line one dp high along the top, a wash gone by the middle, and shade towards the foot.
    val at = (1.dp.toPx() / inside.height).coerceAtMost(0.4f)
    val fall = Brush.verticalGradient(
        0f to white(line), at to white(line), at to white(top), 0.5f to white(0f), 0.5f to Color.Transparent, 1f to Color.Black.copy(alpha = shade),
        startY = frame, endY = frame + inside.height,
    )
    val corner = (theme.soft.toPx() - frame).coerceAtLeast(0f)
    drawRoundRect(fall, Offset(frame, frame), inside, CornerRadius(corner))
}
