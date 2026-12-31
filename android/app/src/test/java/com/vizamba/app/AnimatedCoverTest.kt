package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The same judgement as `vizamba_core::animcover`: what a file is, its limits, the size frames are decoded at, and when a cover may move. */
class AnimatedCoverTest {
    private fun bytes(vararg v: Int) = ByteArray(v.size) { v[it].toByte() }
    private fun le16(n: Int) = intArrayOf(n and 0xFF, (n shr 8) and 0xFF)
    private fun le24(n: Int) = intArrayOf(n and 0xFF, (n shr 8) and 0xFF, (n shr 16) and 0xFF)
    private fun le32(n: Int) = intArrayOf(n and 0xFF, (n shr 8) and 0xFF, (n shr 16) and 0xFF, (n shr 24) and 0xFF)
    private fun text(s: String) = s.map { it.code }.toIntArray()

    /** A GIF of `n` frames of `delayCs` hundredths of a second, with no picture data worth the name (the container is what is read). */
    private fun gif(w: Int, h: Int, n: Int, delayCs: Int): ByteArray {
        val out = ArrayList<Int>()
        out += text("GIF89a").toList(); out += le16(w).toList(); out += le16(h).toList(); out += listOf(0, 0, 0)
        repeat(n) {
            out += listOf(0x21, 0xF9, 0x04, 0x00); out += le16(delayCs).toList(); out += listOf(0, 0)
            out += listOf(0x2C, 0, 0, 0, 0); out += le16(w).toList(); out += le16(h).toList(); out += listOf(0, 0x02, 0x02, 0x44, 0x01, 0x00)
        }
        out += 0x3B
        return bytes(*out.toIntArray())
    }

    /** A WebP of `n` frames of `delayMs`, as a container (the frames' own data is not read). */
    private fun webp(w: Int, h: Int, n: Int, delayMs: Int, animated: Boolean = true): ByteArray {
        val out = ArrayList<Int>()
        out += text("VP8X").toList(); out += le32(10).toList(); out += (if (animated) 0x02 else 0x00); out += listOf(0, 0, 0); out += le24(w - 1).toList(); out += le24(h - 1).toList()
        repeat(n) {
            val body = ArrayList<Int>()
            body += listOf(0, 0, 0, 0, 0, 0); body += le24(w - 1).toList(); body += le24(h - 1).toList(); body += le24(delayMs).toList(); body += 0
            body += text("VP8L").toList(); body += le32(0).toList()
            out += text("ANMF").toList(); out += le32(body.size).toList(); out += body
        }
        val all = ArrayList<Int>()
        all += text("RIFF").toList(); all += le32(4 + out.size).toList(); all += text("WEBP").toList(); all += out
        return bytes(*all.toIntArray())
    }

    @Test fun a_gif_is_read_from_its_container() {
        val b = gif(16, 12, 5, 8)
        val scan = scanAnimated(b)!!
        assertEquals(AnimKind.Gif, scan.kind)
        assertEquals(listOf(16, 12, 5), listOf(scan.width, scan.height, scan.frames))
        assertTrue(scan.delaysMs.all { it == 80 })
        assertTrue(couldBeAnimated(b))
        assertNull(judgeAnimated(b.size.toLong(), scan))
    }

    @Test fun a_webp_is_read_from_its_container_and_its_first_bytes_are_enough() {
        val b = webp(20, 10, 4, 120)
        val scan = scanAnimated(b)!!
        assertEquals(listOf(20, 10, 4), listOf(scan.width, scan.height, scan.frames))
        assertEquals(listOf(120, 120, 120, 120), scan.delaysMs)
        assertTrue(couldBeAnimated(b.copyOf(AnimLimits.ProbeBytes)))
    }

    @Test fun a_still_picture_is_not_animated() {
        val still = webp(8, 8, 0, 0, animated = false)
        assertFalse(couldBeAnimated(still.copyOf(AnimLimits.ProbeBytes)))
        assertEquals(AnimRefusal.NotAnimated, judgeAnimated(still.size.toLong(), scanAnimated(still)!!))
        assertEquals(AnimRefusal.NotAnimated, judgeAnimated(100, scanAnimated(gif(8, 8, 1, 5))!!))
        assertFalse(couldBeAnimated(bytes(0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0)))
        assertFalse(couldBeAnimated(bytes(0xFF, 0xD8, 0xFF, 0xE0)))
        assertNull(scanAnimated("not a picture at all".toByteArray()))
    }

    @Test fun a_damaged_file_is_refused_without_a_crash() {
        val b = gif(8, 8, 3, 5)
        for (cut in listOf(0, 3, 7, 12, 20, b.size / 2, b.size - 1)) runCatching { scanAnimated(b.copyOf(cut)) }.also { assertTrue("cut $cut", it.isSuccess) }
        val w = webp(8, 8, 3, 50)
        for (cut in listOf(0, 12, 16, 24, 40, w.size / 2)) runCatching { scanAnimated(w.copyOf(cut)) }.also { assertTrue("cut $cut", it.isSuccess) }
    }

    @Test fun the_limits_are_judged_before_anything_is_decoded() {
        fun scan(w: Int, h: Int, n: Int) = AnimScan(AnimKind.Gif, w, h, List(n) { 50 })
        assertNull(judgeAnimated(1000, scan(500, 500, 10)))
        assertEquals(AnimRefusal.TooLarge, judgeAnimated(AnimLimits.MaxBytes + 1, scan(500, 500, 10)))
        assertNull(judgeAnimated(AnimLimits.MaxBytes, scan(500, 500, 10)))
        assertEquals(AnimRefusal.NotAnimated, judgeAnimated(1000, scan(500, 500, 1)))
        assertNull(judgeAnimated(1000, scan(500, 500, AnimLimits.MaxSourceFrames)))
        assertEquals(AnimRefusal.TooManyFrames, judgeAnimated(1000, scan(500, 500, AnimLimits.MaxSourceFrames + 1)))
        assertEquals(AnimRefusal.TooManyPixels, judgeAnimated(1000, scan(AnimLimits.MaxSourceSide + 1, 100, 10)))
        assertNull(judgeAnimated(1000, scan(2048, 2048, 10)))
        assertEquals(AnimRefusal.TooManyPixels, judgeAnimated(1000, scan(1500, 2800, 10)))
        assertEquals(AnimRefusal.TooManyPixels, judgeAnimated(1000, scan(0, 500, 10)))
    }

    @Test fun counting_stops_one_frame_past_the_limit() {
        val many = gif(2, 2, AnimLimits.MaxSourceFrames + 20, 1)
        val scan = scanAnimated(many)!!
        assertEquals(AnimLimits.MaxSourceFrames + 1, scan.frames)
        assertEquals(AnimRefusal.TooManyFrames, judgeAnimated(many.size.toLong(), scan))
    }

    @Test fun frames_are_decoded_no_larger_than_the_cap_and_keep_their_shape() {
        assertEquals(300 to 200, animFrameSize(300, 200))
        assertEquals(512 to 256, animFrameSize(1024, 512))
        assertEquals(102 to 512, animFrameSize(400, 2000))
        assertEquals(1 to 1, animFrameSize(1, 1))
    }

    @Test fun only_a_servers_cover_id_is_ever_asked_for() {
        assertEquals("al-4f2a_5e1c", serverCoverId("al-4f2a_5e1c"))
        assertEquals("123", serverCoverId("123"))
        assertNull(serverCoverId(null))
        assertNull(serverCoverId(""))
        assertNull("a local cover id", serverCoverId("local-9f3a"))
        assertNull("a local song's id", serverCoverId("local:s:x"))
        // The full player names a phone file's cover by its path: it must never reach the server.
        assertNull(serverCoverId("/data/user/0/com.vizamba.app/files/localcovers/9f3a.jpg"))
        assertNull(serverCoverId("file:///data/user/0/com.vizamba.app/files/localcovers/9f3a.jpg"))
        assertNull(serverCoverId("content://media/external/audio/albumart/12"))
    }

    @Test fun a_cover_moves_only_when_the_switch_and_both_animation_switches_allow_it() {
        assertTrue(animatedCoverAllowed(true, true, 1f))
        assertFalse(animatedCoverAllowed(false, true, 1f))
        assertFalse("our Animations switch off", animatedCoverAllowed(true, false, 1f))
        assertFalse("Android's remove animations", animatedCoverAllowed(true, true, 0f))
    }
}
