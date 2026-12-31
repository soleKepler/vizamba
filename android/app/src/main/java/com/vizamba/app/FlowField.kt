package com.vizamba.app

import android.graphics.RuntimeShader
import android.os.Build
import androidx.annotation.RequiresApi
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.composed
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.Dp
import kotlin.math.cbrt
import kotlin.math.pow

/** The lightest (under light words) or darkest (under dark words) the gradient may get, so `words` still read on it. */
fun flowLimit(base: Color, words: Color, least: Float = Se.FlowField.Words): Float {
    val b = base.luminance()
    val w = words.luminance()
    return if (w > b) maxOf((w + 0.05f) / least - 0.05f, b) else ((w + 0.05f) * least - 0.05f).coerceIn(0f, b)
}

/** `c`, moved towards `base` until its brightness is inside `cap`. */
private fun held(c: Color, base: Color, cap: Float, light: Boolean): Color {
    fun inside(x: Color) = if (light) x.luminance() >= cap - 0.001f else x.luminance() <= cap + 0.001f
    if (inside(c)) return c
    var low = 0f
    var high = 1f
    repeat(12) {
        val mid = (low + high) / 2f
        if (inside(lerp(base, c, mid))) low = mid else high = mid
    }
    return lerp(base, c, low)
}

/** The five colours the field runs through: the ground, `colour`, a dim one, the colour turned and a dim one, inside `cap`. */
fun flowRamp(colour: Color, base: Color, cap: Float): List<Color> {
    val light = base.luminance() > 0.5f
    val turned = secondColour(colour)
    val under = if (light) cap + (1f - cap) * (1f - Se.FlowField.Headroom) else cap * Se.FlowField.Headroom
    // `share` is how much of the way from the ground's brightness to the limit's a step may go.
    val ground = base.luminance()
    val room = if (light) minOf(under - ground, 0f) else maxOf(under - ground, 0f)
    fun near(c: Color, share: Float) = held(c, base, ground + room * share, light)
    return listOf(base, near(colour, 1f), near(colour, Se.FlowField.Low), near(turned, 1f), near(colour, Se.FlowField.Tail))
}

/** `far` gone out to `turn` and back, again and again, so the number stays fine enough to draw with and never jumps. */
fun flowSwing(far: Double, turn: Double): Float = (turn - kotlin.math.abs(far % (2 * turn) - turn)).toFloat()

/** The brightness-as-the-eye-sees-it space (OKLab) the colours are mixed in. */
private fun oklab(c: Color): FloatArray {
    fun lin(v: Float) = if (v <= 0.04045f) v / 12.92f else ((v + 0.055f) / 1.055f).pow(2.4f)
    val r = lin(c.red)
    val g = lin(c.green)
    val b = lin(c.blue)
    val l = cbrt(0.41222147f * r + 0.53633254f * g + 0.05144599f * b)
    val m = cbrt(0.2119035f * r + 0.68069955f * g + 0.10739696f * b)
    val s = cbrt(0.08830246f * r + 0.28171884f * g + 0.6299787f * b)
    return floatArrayOf(
        0.21045426f * l + 0.7936178f * m - 0.004072047f * s,
        1.9779985f * l - 2.4285922f * m + 0.4505937f * s,
        0.025904037f * l + 0.78277177f * m - 0.80867577f * s,
    )
}

/**
 * Draws the gradient behind what the modifier is on: `colour` over `base`, never past `cap` in brightness, thinning out from
 * `fadeFrom` (a share of the height) to nothing at the bottom. `seed` sets one drift apart from another. It drifts while
 * Animations are on, on the shared beat (`Se.Motion.Beat`), and only while it is on screen. `rise` is how far down from the top
 * it takes to come in from `base`, so that a page whose head it lies behind shows no hard edge under what is above it.
 */
fun Modifier.flowField(colour: Color, base: Color, cap: Float, seed: Int, fadeFrom: Float = 1f, speed: Float = Se.FlowField.Speed, rise: Dp = 0.dp): Modifier = composed {
    val ramp = remember(colour, base, cap) { flowRamp(colour, base, cap) }
    // A shader a phone refuses to compile is not worth a crash: that phone gets the still one too.
    val shader = remember { if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) compiled() else null }
    if (shader == null || Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
        Modifier.drawBehind {
            drawRect(Brush.verticalGradient(listOf(ramp[1], if (fadeFrom < 1f) ramp[0].copy(alpha = 0f) else ramp[0])))
            comeIn(base, rise)
        }
    } else {
        flowing(shader, ramp, base, cap, seed, fadeFrom, speed, rise)
    }
}

/** The page's colour over the top of the field, thinning to nothing `rise` down. */
internal fun DrawScope.comeIn(base: Color, rise: Dp) {
    val down = rise.toPx()
    if (down <= 0f) return
    drawRect(Brush.verticalGradient(listOf(base, base.copy(alpha = 0f)), startY = 0f, endY = down), size = Size(size.width, down))
}

@RequiresApi(Build.VERSION_CODES.TIRAMISU)
private fun compiled(): RuntimeShader? = runCatching { RuntimeShader(SHADER) }.onFailure { android.util.Log.w("Vizamba", "gradient shader", it) }.getOrNull()

@RequiresApi(Build.VERSION_CODES.TIRAMISU)
@Composable
private fun flowing(shader: RuntimeShader, ramp: List<Color>, base: Color, cap: Float, seed: Int, fadeFrom: Float, speed: Float, rise: Dp): Modifier {
    var time by remember { mutableFloatStateOf(Se.FlowField.Still) }
    val moving = moves()
    val covered = LocalCovered.current
    LaunchedEffect(moving, speed) {
        if (moving) drifts(Se.FlowField.FrameMillis, covered) { time = flowSwing(it / 1e9 * speed, Se.FlowField.Turn) } else time = Se.FlowField.Still
    }
    val brush = remember(shader) { ShaderBrush(shader) }
    val labs = remember(ramp) { ramp.map(::oklab) }
    val light = base.luminance() > 0.5f
    val grain = remember(light, cap) { grainTile(grainGround(cap, light)) }
    // The soft field is worked out small and spread out: a phone cannot do it for every pixel in time. Its grain stays sharp: it
    // stands still, so it is a tile that lies over it.
    return Modifier.keptDrawing(Se.FlowField.Shrink, { listOf(ramp, cap, seed, fadeFrom, light, time) }) { whole ->
        labs.forEachIndexed { i, lab -> shader.setFloatUniform("ramp$i", lab[0], lab[1], lab[2]) }
        shader.setFloatUniform("shape", whole.width / Se.FlowField.Shrink, whole.height / Se.FlowField.Shrink, time)
        shader.setFloatUniform("look", fadeFrom, cap, if (light) -1f else 1f)
        shader.setFloatUniform("more", seed * Se.FlowField.SeedX, seed * Se.FlowField.SeedY)
        drawRect(brush)
    }.drawWithCache {
        val dot = kotlin.math.floor(maxOf(density * 0.5f, 1f))
        val tile = android.graphics.BitmapShader(grain, android.graphics.Shader.TileMode.REPEAT, android.graphics.Shader.TileMode.REPEAT).apply { setLocalMatrix(android.graphics.Matrix().apply { setScale(dot, dot) }) }
        val over = if (fadeFrom >= 1f) tile else android.graphics.ComposeShader(
            tile, android.graphics.LinearGradient(0f, size.height * fadeFrom, 0f, size.height, android.graphics.Color.BLACK, android.graphics.Color.TRANSPARENT, android.graphics.Shader.TileMode.CLAMP), android.graphics.PorterDuff.Mode.DST_IN,
        )
        val specks = ShaderBrush(over)
        onDrawBehind {
            drawRect(specks)
            comeIn(base, rise)
        }
    }
}

/** About how bright (as a colour's number, 0 to 1) the field is where its grain is matched to it: halfway from the ground to its limit. */
private fun grainGround(cap: Float, light: Boolean): Float {
    val end = if (cap <= 0.0031308f) cap * 12.92f else 1.055f * cap.pow(1f / 2.4f) - 0.055f
    return if (light) (end + 1f) / 2f else maxOf(end / 2f, 0.05f)
}

/** How strongly a speck `g` (-1 to 1) is laid over `ground`: white above nought, black under it, so that it changes the colour as much either way. */
internal fun grainAlpha(g: Float, ground: Float): Float {
    val by = kotlin.math.abs(g) * Se.FlowField.Grain * (0.45f + 2.2f * ground * (1f - ground))
    return (by / (if (g > 0f) 1f - ground else ground)).coerceIn(0f, 1f)
}

/** The still grain as a tile, a pixel a speck; each is two random numbers together, so most are faint. */
private fun grainTile(ground: Float): android.graphics.Bitmap {
    val side = Se.FlowField.GrainTile
    val random = java.util.Random(side.toLong())
    val pixels = IntArray(side * side) {
        val g = random.nextFloat() + random.nextFloat() - 1f
        val alpha = (grainAlpha(g, ground) * 255f).toInt()
        android.graphics.Color.argb(alpha, if (g > 0f) 255 else 0, if (g > 0f) 255 else 0, if (g > 0f) 255 else 0)
    }
    return android.graphics.Bitmap.createBitmap(pixels, side, side, android.graphics.Bitmap.Config.ARGB_8888)
}

/** The computer's `flowfield.wgsl` in Android's shading language. */
private const val SHADER = """
uniform float3 ramp0;
uniform float3 ramp1;
uniform float3 ramp2;
uniform float3 ramp3;
uniform float3 ramp4;
uniform float3 shape; // width, height, time
uniform float3 look;  // fade from, brightness limit, side of the limit
uniform float2 more;  // seed x, seed y

// The way across the bands (a unit arrow), how far the slopes of the field show as light and shade, and the step the slope
// is measured over.
const float2 ACROSS = float2(0.8, 0.6);
const float SHEEN = 0.2;
const float STEP = 0.01;

// Where a point is carried to by three waves, each shorter and lower than the one before and bending it. Only sines: no
// random numbers, so there is nothing that could leave a line in the field.
float2 bent(float2 p, float t) {
    p += 0.24 * float2(sin(2.1 * p.y + 0.50 * t + 0.6), sin(1.7 * p.x - 0.39 * t + 2.4));
    p += 0.13 * float2(sin(3.4 * p.y - 0.31 * t + 4.3), sin(2.8 * p.x + 0.55 * t + 1.1));
    p += 0.05 * float2(sin(5.9 * p.x + 0.42 * t + 5.2), sin(5.1 * p.y - 0.63 * t + 0.2));
    return p;
}

// How far along the ramp a point is: 0 in the lower left corner, 1 in the upper right one, bent on the way.
float along(float2 p, float reach) {
    float2 start = p + more.xy;
    return dot(bent(start, shape.z) - more.xy, ACROSS) / reach + 0.5;
}

// The mixing space back to linear colour (OKLab, Björn Ottosson, public domain).
float3 toLinear(float3 lab) {
    float3 root = float3(
        lab.x + 0.3963377774 * lab.y + 0.2158037573 * lab.z,
        lab.x - 0.1055613458 * lab.y - 0.0638541728 * lab.z,
        lab.x - 0.0894841775 * lab.y - 1.2914855480 * lab.z);
    float3 cone = root * root * root;
    return clamp(float3(
        dot(cone, float3(4.0767416621, -3.3077115913, 0.2309699292)),
        dot(cone, float3(-1.2684380046, 2.6097574011, -0.3413193965)),
        dot(cone, float3(-0.0041960863, -0.7034186147, 1.7076147010))), 0.0, 1.0);
}

float3 encode(float3 c) {
    float3 low = c * 12.92;
    float3 high = 1.055 * pow(c, float3(1.0 / 2.4)) - 0.055;
    return float3(c.x > 0.0031308 ? high.x : low.x, c.y > 0.0031308 ? high.y : low.y, c.z > 0.0031308 ? high.z : low.z);
}

half4 main(float2 at) {
    float2 uv = at / shape.xy;
    float aspect = shape.x / shape.y;
    // The box's middle is nought and its height one.
    float2 p = float2((uv.x - 0.5) * aspect, 0.5 - uv.y);
    float reach = dot(float2(aspect, 1.0), abs(ACROSS));
    float here = along(p, reach);

    // The ramp's colours, one blending into the next.
    float place = clamp(here, 0.0, 1.0) * 4.0;
    float3 lab = mix(ramp0, ramp1, smoothstep(0.0, 1.0, place));
    lab = mix(lab, ramp2, smoothstep(1.0, 2.0, place));
    lab = mix(lab, ramp3, smoothstep(2.0, 3.0, place));
    lab = mix(lab, ramp4, smoothstep(3.0, 4.0, place));

    // Light and shade: brighter where the waves press the bands together, dimmer where they pull them apart.
    float squeeze = clamp((along(p + ACROSS * STEP, reach) - here) / STEP * reach - 1.0, -1.0, 1.0);
    lab = ramp0 + (lab - ramp0) * (1.0 + SHEEN * squeeze);

    // Held to the brightness the words over it can stand.
    float3 lin = toLinear(lab);
    float lum = dot(lin, float3(0.2126, 0.7152, 0.0722));
    float cap = look.y;
    if (look.z > 0.0) {
        if (lum > cap) { lin *= cap / lum; }
    } else if (lum < cap) {
        lin = mix(lin, float3(1.0), (cap - lum) / max(1.0 - lum, 0.0001));
    }

    float3 color = encode(lin);
    float alpha = 1.0;
    if (look.x < 1.0) { alpha = 1.0 - smoothstep(look.x, 1.0, uv.y); }
    return half4(half3(color) * half(alpha), half(alpha));
}
"""
