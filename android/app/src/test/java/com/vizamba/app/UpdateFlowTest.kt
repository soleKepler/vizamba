package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class UpdateFlowTest {
    @Test fun checkingIsDisabledAndNothingStartsTwice() {
        assertEquals(UpdateButton.Checking, buttonFor(UpdateStage.Checking))
        assertFalse(buttonFor(UpdateStage.Checking).enabled)
        assertFalse(canCheck(UpdateStage.Checking))
        assertTrue(canCheck(UpdateStage.Idle) && canCheck(UpdateStage.UpToDate) && canCheck(UpdateStage.Failed) && canCheck(UpdateStage.Available))
    }

    @Test fun anOfferedVersionTurnsTheButtonIntoDownload() {
        val b = buttonFor(UpdateStage.Available)
        assertEquals(UpdateButton.Download, b)
        assertTrue(b.enabled && b.primary && canDownload(UpdateStage.Available))
    }

    @Test fun whileDownloadingTheButtonIsDisabledAndNoSecondDownloadOrCheckStarts() {
        val b = buttonFor(UpdateStage.Downloading)
        assertEquals(UpdateButton.Downloading, b)
        assertFalse(b.enabled)
        assertFalse(canDownload(UpdateStage.Downloading) || canCheck(UpdateStage.Downloading))
    }

    @Test fun whenDoneItOffersTheInstallAndAFailureAnotherTry() {
        assertEquals(UpdateButton.Install, buttonFor(UpdateStage.Ready))
        assertTrue(buttonFor(UpdateStage.Ready).primary && !canCheck(UpdateStage.Ready) && !canDownload(UpdateStage.Ready))
        assertEquals(UpdateButton.TryAgain, buttonFor(UpdateStage.Failed))
        assertFalse(canDownload(UpdateStage.Failed))
        // Only the answer the row asks for is primary.
        assertEquals(listOf(UpdateButton.Download, UpdateButton.Install), UpdateButton.values().filter { it.primary })
    }

    @Test fun theRateIsSmoothed() {
        val m = RateMeter()
        assertEquals(0.0, m.sample(0, 0), 0.0)
        val steady = m.sample(1000, 1_000_000)
        assertEquals(1_000_000.0, steady, 1.0)
        val slower = m.sample(2000, 1_000_000)
        assertTrue(slower in 400_000.0..steady)
        // Many small readings count like one of the same span.
        val a = RateMeter(); val b = RateMeter()
        a.sample(0, 0); b.sample(0, 0)
        for (step in 1..20) a.sample(step * 100L, step * 100_000L)
        b.sample(2000, 2_000_000)
        assertEquals(b.rate, a.rate, b.rate * 0.05)
    }

    @Test fun readingsTooCloseOrGoingBackChangeNothing() {
        val m = RateMeter()
        m.sample(1000, 0)
        val first = m.sample(2000, 500_000)
        assertEquals(first, m.sample(2050, 900_000), 0.0)
        assertEquals(first, m.sample(1500, 900_000), 0.0)
        assertTrue(m.sample(3000, 0) >= 0.0)
    }

    @Test fun theMeterNamesWhatIsKnown() {
        val of = { a: String, b: String -> "$a of $b" }
        assertEquals("", meterText(DownloadProgress(), of))
        assertEquals("12.0 MB of 29.0 MB · 2.4 MB/s", meterText(DownloadProgress(12L * 1024 * 1024, 29L * 1024 * 1024, 2.4 * 1024 * 1024), of))
        assertEquals("2.0 KB", meterText(DownloadProgress(2048, 0, 0.0), of))
        assertEquals(25, DownloadProgress(250, 1000).percent)
        assertEquals(0, DownloadProgress(5, 0).percent)
        assertEquals(100, DownloadProgress(2000, 1000).percent)
    }
}
