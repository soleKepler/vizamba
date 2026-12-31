package com.vizamba.app

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ButtonsTest {
    private val accent = Color(0xFFB84A00)

    private fun look(primary: Boolean = false, on: Boolean = false, enabled: Boolean = true, theme: Pal = VizambaPal) = buttonLook(primary, on, enabled, theme, accent)

    @Test fun a_secondary_button_is_a_thin_surface_with_a_translucent_hairline() {
        val secondary = look()
        assertEquals(VizambaPal.primary.copy(alpha = Se.Tint.Surface), secondary.fill)
        assertEquals(VizambaPal.primary.copy(alpha = Se.Tint.Edge), secondary.edge)
        assertEquals(VizambaPal.primary, secondary.ink)
    }

    @Test fun heavy_borders_keep_solid_lines() {
        val heavy = VizambaPal.copy(frame = 2.dp)
        assertEquals(heavy.strong, look(theme = heavy).edge)
        assertEquals(accent, look(primary = true, theme = heavy).edge)
        assertEquals(accent, look(on = true, theme = heavy).edge)
    }

    @Test fun a_disabled_button_has_no_fill_and_faint_words() {
        for (primary in listOf(false, true)) {
            val off = look(primary = primary, enabled = false)
            assertEquals(Color.Transparent, off.fill)
            assertEquals(VizambaPal.disabled, off.ink)
        }
    }

    @Test fun the_light_goes_by_the_fill_not_by_the_theme() {
        assertFalse("a strong accent in a light theme takes no gloss", pale(accent.copy(alpha = Se.Tint.Fill), Color.White))
        assertTrue("a surface on a white page is pale", pale(Color.Black.copy(alpha = Se.Tint.Surface), Color.White))
        assertFalse("a surface on a black page is not", pale(Color.White.copy(alpha = Se.Tint.Surface), Color.Black))
    }
}
