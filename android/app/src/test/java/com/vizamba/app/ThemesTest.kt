package com.vizamba.app

import androidx.compose.ui.graphics.Color
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ThemesTest {
    /** Every built-in look with its own accent and a ring of cover colours, as the app would take them. */
    private fun looks(check: (String, Pal, Color) -> Unit) {
        for (style in ThemeStyle.entries.filter { it != ThemeStyle.Mine }) {
            for (light in listOf(false, true)) {
                val p = paletteOf(style, light, builtIn(ThemeStyle.Vizamba, false))
                val covers = listOf(Color(0xFFE06666), Color(0xFFE0E066), Color(0xFF66E066), Color(0xFF66E0E0), Color(0xFF6666E0), Color(0xFFE066E0))
                for (accent in listOf(p.accent) + covers.map { shownOn(it, p.base) }) check("$style light=$light", p, accent)
            }
        }
    }

    /** Menus, sheets, dialogs, notices and the dock are the page's own colour, told apart by their border. */
    @Test
    fun floatingSurfacesAreTheBackgroundsColourInEveryTheme() {
        for (style in ThemeStyle.entries) for (light in listOf(false, true)) {
            val p = paletteOf(style, light, builtIn(ThemeStyle.Vizamba, false))
            assertEquals("$style light=$light", p.base, p.overlay)
        }
    }

    @Test
    fun theMiniPlayerReadsOnTheStrongestItsColourGets() = looks { name, p, accent ->
        val second = secondColour(accent)
        for (strong in listOf(1f, 1.5f, Se.Glow.MiniStrength, 1.5f * Se.Glow.MiniStrength)) {
            val hard = hardestFill(p.secondary, p.overlay, accent, second, strong)
            val artist = held(p.secondary, p.overlay, hard, 4.5f)
            val title = held(p.primary, p.overlay, hard, contrast(artist, hard))
            val play = held(accent, p.overlay, hardestFill(accent, p.overlay, accent, second, strong), 3f)
            // The fill runs from one colour to the other, so what lies between them counts too.
            for (c in listOf(0f, 0.25f, 0.5f, 0.75f, 1f).map { mix(accent, second, it) }) for (strength in listOf(0f, 0.5f, 1f)) {
                val on = mix(p.overlay, c, fillAlpha(c, strength, strong))
                assertTrue("$name $strong artist ${contrast(artist, on)}", contrast(artist, on) >= 4.5f)
                assertTrue("$name $strong title ${contrast(title, on)}", contrast(title, on) >= contrast(artist, on) - 0.01f)
                assertTrue("$name $strong play ${contrast(play, on)}", contrast(play, on) >= 3f)
            }
        }
    }

    /** The full player's panel: its icons rest, are on (on their own wash), and Play, over the strongest its colour gets. */
    @Test
    fun theFullPlayersPanelIsSeenUnderItsIcons() = looks { name, p, accent ->
        for (strong in listOf(Se.Glow.PanelStrength, Se.Glow.PanelStrength * Se.Glow.StrengthMost / 100f)) {
            for ((want, least, wash) in listOf(Triple(p.secondary, 3f, 0f), Triple(p.primary, 4.5f, 0f), Triple(accent, 3f, 0f), Triple(accent, 3f, Se.Tint.On))) {
                val on = mix(hardestFill(want, p.overlay, accent, secondColour(accent), strong), accent, wash)
                val ink = held(want, p.base, on, least)
                assertTrue("$name $strong $wash ${contrast(ink, on)}", contrast(ink, on) >= least)
            }
        }
    }

    /** A playing card's quiet words and accent title, on its own wash. */
    @Test
    fun aPlayingCardsWordsReadOnItsWash() = looks { name, p, accent ->
        val on = mix(p.base, accent, Se.Tint.Current)
        for (want in listOf(p.secondary, accent)) {
            val ink = held(want, p.base, on, 4.5f)
            assertTrue("$name ${contrast(ink, on)}", contrast(ink, on) >= 4.5f)
        }
    }

    /** The computer's `every_built_in_theme_reads_on_all_its_surfaces`, for the supporting words. */
    @Test
    fun supportingWordsReadOnEverySurfaceOfEveryBuiltInTheme() {
        for (style in ThemeStyle.entries.filter { it != ThemeStyle.Mine }) {
            for (light in listOf(false, true)) {
                val p = paletteOf(style, light, builtIn(ThemeStyle.Vizamba, false))
                for (surface in listOf(p.base, p.raised, p.overlay, p.hover, p.field)) {
                    val supporting = contrast(p.secondary, surface)
                    assertTrue("$style light=$light: $supporting", supporting >= 4.5f && supporting < contrast(p.primary, surface))
                }
            }
        }
    }

    /** Before the first cover, and wherever none is followed, Vizamba is orange (the computer's test names the same two). */
    @Test
    fun vizambasOwnColourIsOrange() {
        assertEquals(Color(0xFFFF7A1A), VizambaPal.accent)
        assertEquals(Color(0xFFFF7A1A), Se.accent.value)
        assertEquals(Color(0xFFFF7A1A), rgb(builtIn(ThemeStyle.Vizamba, false).accent))
        assertEquals(Color(0xFFB84A00), rgb(builtIn(ThemeStyle.Vizamba, true).accent))
        assertTrue("the home-screen widgets", java.io.File("src/main/res/values/colors.xml").readText().contains("<color name=\"widget_accent\">#FFFF7A1A</color>"))
    }
}
