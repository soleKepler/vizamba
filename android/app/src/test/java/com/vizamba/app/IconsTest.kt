package com.vizamba.app

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class IconsTest {
    private fun table(path: String, line: String): Map<String, String> =
        Regex(line).findAll(File(path).readText()).associate { it.groupValues[1] to it.groupValues[2].lowercase() }

    @Test
    fun aNameIsTheSameGlyphAsOnTheComputer() {
        val computer = table("../../crates/vizamba-app/src/theme.rs", """const (\w+): char = '\\u\{([0-9a-fA-F]+)\}'""")
        val phone = table("src/main/java/com/vizamba/app/Design.kt", """const val (\w+) = '\\u([0-9a-fA-F]{4})'""")
        val shared = computer.keys intersect phone.keys
        assertTrue(shared.size > 50)
        assertEquals(emptyList<String>(), shared.filter { computer[it] != phone[it] }.map { "$it: computer ${computer[it]}, phone ${phone[it]}" })
    }
}
