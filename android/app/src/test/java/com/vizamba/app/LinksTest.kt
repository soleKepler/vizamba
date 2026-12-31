package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LinksTest {
    @Test fun aShortAddressIsShownWhole() {
        assertEquals("https://example.com/a", shortenAddress("https://example.com/a"))
        assertEquals("abcdef", shortenAddress("abcdef", 6))
    }

    @Test fun aLongAddressLosesOnlyItsMiddleAndNoLetterIsCut() {
        val long = "https://example.com/" + "é😀".repeat(300) + "/end"
        val shown = shortenAddress(long, 40)
        assertEquals(40, shown.codePointCount(0, shown.length))
        assertTrue(shown.startsWith("https://example.com/"))
        assertTrue(shown.endsWith("/end"))
        assertEquals(1, shown.count { it == '…' })
        // Whole characters: a pair of surrogates is never split.
        assertTrue(shown.indices.none { shown[it].isHighSurrogate() && (it + 1 >= shown.length || !shown[it + 1].isLowSurrogate()) })
        assertEquals(7, shortenAddress("0123456789", 7).length)
        assertEquals(6, shortenAddress("0123456789", 6).length)
    }

    @Test fun onlyPlainWebAddressesLeaveForTheBrowser() {
        assertTrue(openableAddress("https://github.com/soleKepler/vizamba/releases"))
        assertTrue(openableAddress("http://music.local/a?b=1&c=2"))
        for (bad in listOf("vizamba://connect?server=x", "mailto:a@b.c", "file:///etc/passwd", "javascript:alert(1)", "https://x.example/a b", "https://x.example/\n", "")) assertFalse(bad, openableAddress(bad))
    }
}
