package com.vizamba.app

import androidx.compose.ui.graphics.Color

/** Hue in degrees, saturation and lightness, 0 to 1. */
fun hslOf(c: Color): Triple<Float, Float, Float> {
    val max = maxOf(c.red, c.green, c.blue)
    val min = minOf(c.red, c.green, c.blue)
    val l = (max + min) / 2f
    val d = max - min
    if (d < 1e-6f) return Triple(0f, 0f, l)
    val s = d / (1f - kotlin.math.abs(2f * l - 1f))
    val h = when (max) {
        c.red -> ((c.green - c.blue) / d).mod(6f)
        c.green -> (c.blue - c.red) / d + 2f
        else -> (c.red - c.green) / d + 4f
    } * 60f
    return Triple(h, s.coerceIn(0f, 1f), l)
}

fun colourOfHsl(h: Float, s: Float, l: Float): Color {
    val c = (1f - kotlin.math.abs(2f * l - 1f)) * s
    val x = c * (1f - kotlin.math.abs((h.mod(360f) / 60f).mod(2f) - 1f))
    val m = l - c / 2f
    val (r, g, b) = when ((h.mod(360f) / 60f).toInt()) {
        0 -> Triple(c, x, 0f)
        1 -> Triple(x, c, 0f)
        2 -> Triple(0f, c, x)
        3 -> Triple(0f, x, c)
        4 -> Triple(x, 0f, c)
        else -> Triple(c, 0f, x)
    }
    return Color((r + m).coerceIn(0f, 1f), (g + m).coerceIn(0f, 1f), (b + m).coerceIn(0f, 1f))
}

/** How many degrees of hue lie between two colours; greys are all alike, and unlike any colour. */
fun coloursApart(a: Color, b: Color): Float {
    val (ha, sa, _) = hslOf(a)
    val (hb, sb, _) = hslOf(b)
    val greyA = sa < Se.Fan.Grey
    val greyB = sb < Se.Fan.Grey
    return when {
        greyA && greyB -> 0f
        !greyA && !greyB -> (ha - hb).mod(360f).let { minOf(it, 360f - it) }
        else -> 180f
    }
}

/**
 * Which of each shuffle card's covers stands in front (an index into its colours) and the colour the card takes. `fans` holds,
 * for each card that can be used, the colours of the covers in its fan (null where one has not arrived). A card whose front
 * cover has no colour gets none. The front cover keeps its place unless its colour is close to an earlier card's; then another cover of the fan that differs comes forward, and only
 * when none does is the colour itself turned.
 */
fun cardColours(fans: List<List<Color?>?>): List<Pair<Int, Color?>> {
    val taken = ArrayList<Color>()
    return fans.map { card ->
        val fan = card.orEmpty()
        val front = Fan.drawn(fan.size).lastOrNull() ?: 0
        // A card whose front cover has no colour (none yet, or none at all) stays plain and takes none from the others.
        val base = fan.getOrNull(front) ?: return@map front to null
        fun far(c: Color) = taken.all { coloursApart(c, it) >= Se.Fan.HueNear }
        val other = fan.indices.firstOrNull { i -> fan[i]?.let(::far) == true }
        val chosen: Pair<Int, Color> = when {
            far(base) -> front to base
            other != null -> other to fan[other]!!
            else -> {
                val (h, s, l) = hslOf(base)
                val turned = listOf(Se.Fan.HueTurn, -Se.Fan.HueTurn, 2f * Se.Fan.HueTurn).map { colourOfHsl(h + it, maxOf(s, Se.Fan.TurnedSaturation), l) }
                front to (turned.firstOrNull(::far) ?: turned.first())
            }
        }
        taken.add(chosen.second)
        chosen
    }
}

/** The covers of a card (at most three) with the one its colour comes from (`front`, of [cardColours]) in front. */
fun <T> fronted(covers: List<T>, front: Int): List<T> {
    val shown = covers.take(3).toMutableList()
    val top = Fan.drawn(shown.size).lastOrNull()
    if (top != null && front < shown.size) java.util.Collections.swap(shown, top, front)
    return shown
}

/**
 * How far (degrees) the second colour of a gradient is turned from a colour of this hue. Orange turns towards red; the way it
 * turns goes over within a few degrees at either end of the oranges.
 */
fun secondTurn(hue: Float): Float {
    val outside = maxOf(Se.Second.OrangeFrom - hue, hue - Se.Second.OrangeTo, 0f)
    return Se.Second.Turn * (2f * minOf(outside / Se.Second.Edge, 1f) - 1f)
}

fun secondColour(c: Color): Color {
    val (h, s, l) = hslOf(c)
    return colourOfHsl(h + secondTurn(h), s, l)
}
