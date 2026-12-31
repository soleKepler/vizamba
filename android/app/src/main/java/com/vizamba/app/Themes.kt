package com.vizamba.app

import android.content.Context
import androidx.compose.foundation.Image
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight

enum class Face(val title: String, val forBody: Boolean) {
    Inter("Inter", true), Fraunces("Fraunces", false), Baloo("Baloo 2", true), Grotesk("Space Grotesk", true), Plex("IBM Plex Sans", true);

    val family: FontFamily by lazy {
        val (regular, bold) = when (this) {
            Inter -> R.font.inter_regular to R.font.inter_bold
            Fraunces -> R.font.fraunces_semibold to R.font.fraunces_semibold
            Baloo -> R.font.baloo2_regular to R.font.baloo2_bold
            Grotesk -> R.font.spacegrotesk_regular to R.font.spacegrotesk_bold
            Plex -> R.font.ibmplexsans_regular to R.font.ibmplexsans_bold
        }
        if (this == Inter) FontFamily(Font(regular, FontWeight.Normal), Font(R.font.inter_medium, FontWeight.Medium), Font(bold, FontWeight.Bold))
        else FontFamily(Font(regular, FontWeight.Normal), Font(bold, FontWeight.Bold))
    }
}

/** What a theme decides. Spacing, shadows and sizes are not part of it. */
data class Pal(
    val base: Color, val raised: Color, val lifted: Color, val overlay: Color, val hover: Color, val field: Color, val sheen: Color,
    val line: Color, val strong: Color, val track: Color, val primary: Color, val secondary: Color, val muted: Color, val disabled: Color,
    /** The accent while it does not follow a cover. */
    val accent: Color,
    val soft: Dp, val frame: Dp, val light: Boolean,
    val title: Face = Face.Inter, val body: Face = Face.Inter, val gradients: Boolean = true,
) {
    /** Its borders are thick: such a theme keeps solid lines and has no light and no dots. */
    val heavy: Boolean get() = frame > 1.dp
}

/** How rounded controls are. */
enum class Corners(val radius: Dp, val title: String) { Sharp(0.dp, "Sharp"), Soft(4.dp, "Soft"), Round(8.dp, "Round") }

/** The themes to choose from; `Mine` is the user's own. */
enum class ThemeStyle(val title: String) { Vizamba("Vizamba"), Elegant("Elegant"), Playful("Playful"), Minimalist("Minimalist"), Brutalist("Brutalist"), Ocean("Ocean"), Forest("Forest"), Sunset("Sunset"), Neon("Neon"), Mine("My theme") }

val BuiltInThemes = ThemeStyle.values().filter { it != ThemeStyle.Mine }

/** A theme of the user's own: what they pick (colours as 0xRRGGBB); the rest is worked out. */
data class OwnTheme(val bg: Int, val text: Int, val accent: Int, val corners: Corners, val heavy: Boolean, val title: Face = Face.Inter, val body: Face = Face.Inter, val gradients: Boolean = true)

/** An own theme and its name. */
data class NamedOwn(val name: String, val own: OwnTheme)

/** The picks a built-in theme is made of: where My theme starts from. */
fun builtIn(style: ThemeStyle, light: Boolean): OwnTheme {
    // The fonts each one pairs, as on the computer (`Style::faces`).
    val (title, body) = when (style) {
        ThemeStyle.Elegant -> Face.Fraunces to Face.Inter
        ThemeStyle.Playful -> Face.Baloo to Face.Baloo
        ThemeStyle.Minimalist -> Face.Plex to Face.Plex
        ThemeStyle.Brutalist -> Face.Grotesk to Face.Grotesk
        ThemeStyle.Ocean -> Face.Plex to Face.Inter
        ThemeStyle.Forest -> Face.Fraunces to Face.Plex
        ThemeStyle.Sunset -> Face.Baloo to Face.Inter
        ThemeStyle.Neon -> Face.Grotesk to Face.Inter
        else -> Face.Inter to Face.Inter
    }
    fun t(bg: Int, text: Int, accent: Int, corners: Corners) = OwnTheme(bg, text, accent, corners, style == ThemeStyle.Brutalist, title, body)
    return when (style) {
        ThemeStyle.Vizamba, ThemeStyle.Mine -> if (light) t(0xFFFFFF, 0x141414, 0xB84A00, Corners.Soft) else t(0x000000, 0xF2F2F2, 0xFF7A1A, Corners.Soft)
        ThemeStyle.Elegant -> if (light) t(0xFAF7F0, 0x2A241C, 0x82621F, Corners.Soft) else t(0x0F0D0B, 0xEDE6DA, 0xC9A45C, Corners.Soft)
        ThemeStyle.Playful -> if (light) t(0xFFF7FB, 0x2B1B45, 0xC21B69, Corners.Round) else t(0x14102A, 0xF4F0FF, 0xFF6BAA, Corners.Round)
        ThemeStyle.Minimalist -> if (light) t(0xFCFCFC, 0x2E2E2E, 0x000000, Corners.Soft) else t(0x111111, 0xD6D6D6, 0xFFFFFF, Corners.Soft)
        ThemeStyle.Brutalist -> if (light) t(0xF2EFE6, 0x000000, 0xB82000, Corners.Sharp) else t(0x000000, 0xFFFFFF, 0xFFE100, Corners.Sharp)
        ThemeStyle.Ocean -> if (light) t(0xF3F9FB, 0x10303D, 0x0B7A93, Corners.Soft) else t(0x0A1620, 0xE3F1F7, 0x3FC1D9, Corners.Soft)
        ThemeStyle.Forest -> if (light) t(0xF5F7F0, 0x1E2A1D, 0x3D7A36, Corners.Soft) else t(0x0E140F, 0xE4EDE2, 0x7FC47A, Corners.Soft)
        ThemeStyle.Sunset -> if (light) t(0xFFF6EF, 0x3A1E17, 0xC2410C, Corners.Round) else t(0x1A0F14, 0xFBEDE6, 0xFF8A4C, Corners.Round)
        ThemeStyle.Neon -> if (light) t(0xF4F6FA, 0x0A0D14, 0xD6006F, Corners.Sharp) else t(0x05060A, 0xEAF6FF, 0x00E5FF, Corners.Sharp)
    }
}

fun rgb(v: Int) = Color(0xFF000000.toInt() or v)

/**
 * `a` taken `t` of the way to `b`, channel by channel, as the desktop mixes them and as a see-through fill lands on the
 * screen. (Compose's own `lerp` blends in another colour space and comes out much darker for small steps.)
 */
fun mix(a: Color, b: Color, t: Float) = Color(a.red + (b.red - a.red) * t, a.green + (b.green - a.green) * t, a.blue + (b.blue - a.blue) * t, a.alpha + (b.alpha - a.alpha) * t)

/** How strong the player bar's colour `c` is laid where its fill shows `strength` (0 the floor, 1 the peak); a bright one thinner. */
fun fillAlpha(c: Color, strength: Float, strong: Float): Float {
    val thin = maxOf(Se.Glow.FillLight / maxOf(0.2126f * c.red + 0.7152f * c.green + 0.0722f * c.blue, Se.Glow.FillLight), Se.Glow.FillLeast)
    return ((Se.Glow.FillFloor + (Se.Glow.FillPeak - Se.Glow.FillFloor) * strength) * thin * strong).coerceAtMost(Se.Glow.FillMost)
}

/**
 * What the fill makes of `ground` at its strongest, at the point between its two colours that leaves `want` the least room.
 * (Halfway between two hues can be darker than either.)
 */
fun hardestFill(want: Color, ground: Color, first: Color, second: Color, strong: Float): Color {
    val end = away(want, ground)
    var hardest = ground
    var room = Float.MAX_VALUE
    for (step in 0..8) {
        val c = mix(first, second, step / 8f)
        val on = mix(ground, c, fillAlpha(c, 1f, strong))
        if (contrast(end, on) < room) {
            room = contrast(end, on)
            hardest = on
        }
    }
    return hardest
}

@androidx.compose.runtime.Composable
fun onWash(want: Color, least: Float): Color = held(want, Se.Base, mix(Se.Base, Se.Accent, Se.Tint.Current), least)

/** Black for what is darker than its ground, white for what is lighter: the way it moves to stand out further. */
private fun away(want: Color, ground: Color) = if (want.luminance() < ground.luminance()) Color.Black else Color.White

fun held(want: Color, ground: Color, on: Color, least: Float): Color {
    val end = away(want, ground)
    var out = want
    repeat(20) {
        if (away(out, on) == end && contrast(out, on) >= least) return out
        out = mix(out, end, 0.1f)
    }
    return end
}

/** The contrast ratio of two colours, 1 (the same) to 21 (black on white). */
fun contrast(a: Color, b: Color): Float {
    val x = a.luminance() + 0.05f
    val y = b.luminance() + 0.05f
    return maxOf(x, y) / minOf(x, y)
}

/** Why My theme cannot be used as it is picked (a key for `tr`), or null. */
fun unreadable(own: OwnTheme): String? = when {
    // The supporting words are dimmer than the text that is picked, so they have to hold up as well.
    contrast(rgb(own.text), rgb(own.bg)) < 4.5f || contrast(derive(own).secondary, rgb(own.bg)) < 3f -> "The text would be too hard to read on this background."
    contrast(rgb(own.accent), rgb(own.bg)) < 2.5f -> "The accent would hardly show on this background."
    else -> null
}

/** `accent` moved towards white (on a dark background) or black (on a light one) until it shows against `bg`. */
fun shownOn(accent: Color, bg: Color): Color {
    val end = if (bg.luminance() > 0.4f) Color.Black else Color.White
    var out = accent
    var steps = 0
    while (contrast(out, bg) < 3f && steps++ < 16) out = mix(out, end, 0.1f)
    return out
}

/**
 * The words on a fill of `accent` laid over the background at `share` (a primary button): the theme's text or its
 * background, whichever reads better. Vizamba keeps its own light words.
 */
fun inkOn(theme: Pal, accent: Color, share: Float): Color {
    if (theme == VizambaPal) return theme.primary
    val fill = mix(theme.base, accent, share)
    return if (contrast(theme.primary, fill) >= contrast(theme.base, fill)) theme.primary else theme.base
}

val VizambaPal = Pal(
    base = Color(0xFF000000), raised = Color(0xFF0A0A0A), lifted = Color(0xFF050505), overlay = Color(0xFF000000), hover = Color(0xFF141414),
    field = Color(0xFF1C1C1C), sheen = Color(0xFF262626), line = Color(0xFF212121), strong = Color(0xFF474747), track = Color(0xFF4D4D4D),
    primary = Color(0xFFF2F2F2), secondary = Color(0xFF8C8C8C), muted = Color(0xFF595959), disabled = Color(0xFF404040),
    accent = Color(0xFFFF7A1A), soft = 4.dp, frame = 1.dp, light = false,
)

/** How far from the background towards the words a field lies, and the furthest the supporting words go. */
private const val FIELD_STEP = 0.11f
private const val SUPPORTING_MOST = 0.9f

/**
 * The supporting grey (the computer's `supporting`): `share` of the way to the words, and further where it would not read in a
 * field, the lightest surface words rest on. It stays short of the words' own colour. A text too weak for its own grey is left
 * as it is, for `unreadable` to refuse: a lift would hide that.
 */
private fun supporting(bg: Color, text: Color, share: Float): Color {
    val field = mix(bg, text, FIELD_STEP)
    var t = share
    while (contrast(mix(bg, text, share), bg) >= 3f && contrast(mix(bg, text, t), field) < 4.5f && t < SUPPORTING_MOST) t += 0.01f
    return mix(bg, text, t)
}

/** A whole theme from the few colours that are picked. */
fun derive(own: OwnTheme): Pal {
    val bg = rgb(own.bg)
    val text = rgb(own.text)
    val light = bg.luminance() > text.luminance()
    fun step(t: Float) = mix(bg, text, t)
    // Dim words need a little more of the text colour on a bright background to stay legible.
    return Pal(
        base = bg, raised = step(0.04f), lifted = step(0.02f), overlay = bg, hover = step(0.085f), field = step(FIELD_STEP), sheen = step(0.15f),
        line = step(if (own.heavy) 0.36f else 0.14f), strong = step(if (own.heavy) 0.72f else 0.29f), track = step(0.31f),
        primary = text, secondary = supporting(bg, text, if (light) 0.68f else 0.58f), muted = step(if (light) 0.50f else 0.40f), disabled = step(if (light) 0.34f else 0.28f),
        accent = rgb(own.accent), soft = own.corners.radius, frame = if (own.heavy) 2.dp else 1.dp, light = light,
        title = own.title, body = own.body, gradients = own.gradients,
    )
}

fun paletteOf(style: ThemeStyle, light: Boolean, own: OwnTheme): Pal = when {
    style == ThemeStyle.Mine -> derive(own)
    style == ThemeStyle.Vizamba && !light -> VizambaPal
    else -> derive(builtIn(style, light))
}

/** What the Themes page chooses. */
data class ThemeChoice(val style: ThemeStyle = ThemeStyle.Vizamba, val light: Boolean = false, val own: OwnTheme = builtIn(ThemeStyle.Vizamba, false)) {
    fun pal() = paletteOf(style, light, own)
}

object Themes {
    val chosen = mutableStateOf(ThemeChoice())
    /** The user's own themes, named; the one being used or tried is `ownIndex`. */
    val owns = mutableStateOf(listOf(NamedOwn("My theme", builtIn(ThemeStyle.Vizamba, false))))
    val ownIndex = mutableStateOf(0)
    /** The own theme in use (`ownIndex` may be another one while it is tried). */
    val ownApplied = mutableStateOf(0)

    /** The name of the own theme whose colours wait for Apply, if any. */
    fun ownEditsWait(): String? {
        val shown = shown()
        val t = owns.value.getOrNull(ownIndex.value) ?: return null
        return if (shown.style == ThemeStyle.Mine && t.own != shown.own) t.name else null
    }
    private val inUse = mutableStateOf(VizambaPal)
    val now: Pal get() = inUse.value
    private val waiting = mutableStateOf<ThemeChoice?>(null)

    private fun prefs(context: Context) = context.getSharedPreferences("theme", Context.MODE_PRIVATE)

    fun load(context: Context) {
        val p = prefs(context)
        val d = ThemeChoice()
        fun face(key: String) = Face.values().firstOrNull { it.name == p.getString(key, null) } ?: Face.Inter
        val one = OwnTheme(p.getInt("bg", d.own.bg), p.getInt("text", d.own.text), p.getInt("accent", d.own.accent), Corners.values().firstOrNull { it.name == p.getString("corners", null) } ?: d.own.corners, p.getBoolean("heavy", d.own.heavy), face("title"), face("body"), p.getBoolean("gradients", true))
        // Before there were several own themes there was one, My theme.
        owns.value = p.getString("owns", null)?.let { readOwns(it) }?.takeIf { it.isNotEmpty() } ?: listOf(NamedOwn("My theme", one))
        ownIndex.value = p.getInt("ownIndex", 0).coerceIn(0, owns.value.size - 1)
        ownApplied.value = ownIndex.value
        use(
            ThemeChoice(
                ThemeStyle.values().firstOrNull { it.name == p.getString("style", null) } ?: d.style,
                p.getBoolean("light", d.light),
                one,
            ),
        )
    }

    private fun use(choice: ThemeChoice) {
        chosen.value = choice
        inUse.value = choice.pal()
        // The accent moves to the new theme at once; while it follows the cover, the cover's stays (a widget's button loads
        // the settings again while the app is open, and nothing would put the colour back).
        Se.accent.value = Accents.shown(inUse.value)
    }

    fun shown(): ThemeChoice = waiting.value ?: chosen.value

    val waits: Boolean get() = waiting.value != null

    fun want(next: ThemeChoice) {
        waiting.value = if (next == chosen.value) null else next
    }

    fun discard() {
        waiting.value = null
        // The own theme in use is the one being edited again.
        ownIndex.value = ownApplied.value.coerceIn(0, owns.value.size - 1)
    }

    /** Puts what waits to use, unless it could not be read. */
    fun apply(context: Context) {
        val next = waiting.value ?: return
        if (next.style == ThemeStyle.Mine && unreadable(next.own) != null) return
        waiting.value = null
        use(next)
        val o = next.own
        if (next.style == ThemeStyle.Mine) {
            owns.value = owns.value.mapIndexed { i, t -> if (i == ownIndex.value) t.copy(own = o) else t }
            ownApplied.value = ownIndex.value
        }
        prefs(context).edit().putString("style", next.style.name).putBoolean("light", next.light)
            .putInt("bg", o.bg).putInt("text", o.text).putInt("accent", o.accent).putString("corners", o.corners.name).putBoolean("heavy", o.heavy)
            .putString("title", o.title.name).putString("body", o.body.name).putBoolean("gradients", o.gradients).apply()
        saveOwns(context)
    }

    /** Keeps the list of own themes (their names and picks) on this phone. */
    fun saveOwns(context: Context) {
        val list = org.json.JSONArray()
        owns.value.forEach { (name, o) ->
            list.put(org.json.JSONObject().put("name", name).put("bg", o.bg).put("text", o.text).put("accent", o.accent).put("corners", o.corners.name).put("heavy", o.heavy).put("title", o.title.name).put("body", o.body.name).put("gradients", o.gradients))
        }
        prefs(context).edit().putString("owns", list.toString()).putInt("ownIndex", ownApplied.value).apply()
    }

    private fun readOwns(json: String): List<NamedOwn>? = runCatching {
        val list = org.json.JSONArray(json)
        (0 until list.length()).map { i ->
            val o = list.getJSONObject(i)
            fun face(key: String) = Face.values().firstOrNull { it.name == o.optString(key) } ?: Face.Inter
            NamedOwn(o.getString("name"), OwnTheme(o.getInt("bg"), o.getInt("text"), o.getInt("accent"), Corners.values().firstOrNull { it.name == o.optString("corners") } ?: Corners.Soft, o.optBoolean("heavy"), face("title"), face("body"), o.optBoolean("gradients", true)))
        }
    }.getOrNull()
}

/** "#1a2b3c" or "1A2B3C" as a colour, or null. */
fun parseColourCode(words: String): Int? {
    val hex = words.trim().removePrefix("#")
    return if (hex.length == 6 && hex.all { it.digitToIntOrNull(16) != null }) hex.toInt(16) else null
}

fun colourCode(v: Int) = "#%06X".format(java.util.Locale.ROOT, v and 0xFFFFFF)

/** The logo: a light tile with a dark wave and a light name, turned inside out on a light theme so that it shows there. */
@Composable
fun Wordmark(modifier: Modifier) {
    val turned = if (Themes.now.light) ColorFilter.colorMatrix(ColorMatrix(floatArrayOf(-1f, 0f, 0f, 0f, 255f, 0f, -1f, 0f, 0f, 255f, 0f, 0f, -1f, 0f, 255f, 0f, 0f, 0f, 1f, 0f))) else null
    Image(painterResource(R.drawable.logo_wordmark), contentDescription = "Vizamba", modifier = modifier, colorFilter = turned)
}
