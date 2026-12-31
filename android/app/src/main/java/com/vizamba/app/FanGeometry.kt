package com.vizamba.app

import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.sin

/** Where a cover sits: its middle from the fan's middle line, its top from the fan's top, its tilt clockwise. */
data class FanPlace(val x: Float, val top: Float, val tilt: Float)

object Fan {
    /** The seats of `count` covers (at most three), left to right: -1, 0, 1 for three, -0.5, 0.5 for two, 0 for one. */
    fun seats(count: Int): List<Float> {
        val n = count.coerceIn(0, 3)
        return List(n) { it - (n - 1) / 2f }
    }

    /** The order the covers are drawn in, the bottom one first: the one nearest the middle lies on top (of two, the right one). */
    fun drawn(count: Int): List<Int> = seats(count).withIndex().sortedWith(compareByDescending<IndexedValue<Float>> { abs(it.value) }.thenBy { it.index }).map { it.index }

    fun lerp(a: Float, b: Float, t: Float) = a + (b - a) * t

    /** How wide (and high) a square of `side` is when tilted by `degrees`. */
    fun tilted(side: Float, degrees: Float): Float {
        val r = Math.toRadians(degrees.toDouble())
        return side * (cos(r) + sin(r)).toFloat()
    }

    /** The largest cover, at most `most`, whose fan fits `room` fully spread; on the 4 grid. */
    fun sideFor(room: Float, most: Float): Float = (min(most, (room - 2f * Se.xxs.value) / (1f + 2f * Se.Fan.Spread + Se.Fan.TiltRoom)) / 4f).toInt() * 4f

    /** The width a fan of three covers of `side` takes, fully spread. */
    fun width(side: Float): Float = side * (1f + 2f * Se.Fan.Spread + Se.Fan.TiltRoom) + 2f * Se.xxs.value

    /** Where the cover on `seat` is, `spread` from 0 (at rest) to 1 (a finger on the card). */
    fun place(side: Float, seat: Float, spread: Float) = FanPlace(
        x = seat * lerp(Se.Fan.Rest, Se.Fan.Spread, spread) * side,
        top = Se.xxs.value + abs(seat) * Se.Fan.Drop * side,
        tilt = seat * lerp(Se.Fan.Tilt, Se.Fan.TiltSpread, spread),
    )

    /** What is seen of the fan over the card's foot: the middle cover but for the part the foot cuts off, and the room over it. */
    fun shown(side: Float) = Se.xxs.value + side * (1f - Se.Fan.Hidden)
}
