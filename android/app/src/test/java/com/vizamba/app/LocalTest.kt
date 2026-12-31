package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LocalTest {
    @Test
    fun aLocalIdTravelsThroughThePlayerAsItIs() {
        assertEquals("local:s:ab", mediaIdOf("local:s:ab"))
        assertEquals("srv:7", mediaIdOf("7"))
        assertEquals("7", libraryId("srv:7"))
        assertEquals("local:s:ab", libraryId("local:s:ab"))
        assertNull(libraryId("local:content://x"))
        assertNull(libraryId("car:songs|7"))
        assertNull(libraryId(null))
        assertNull(serverId("local:s:ab"))
        assertEquals("7", serverId("srv:7"))
    }

    @Test
    fun aLocalCoverIsNamedByItsFile() {
        assertEquals("local-abc", localCoverId("/data/x/localcovers/abc.jpg"))
        assertEquals("local-abc", coverIdIn("file:///data/x/localcovers/abc.jpg"))
        assertEquals("al-1", coverIdIn("https://music.example/rest/getCoverArt.view?u=a&id=al-1&size=512"))
        assertNull(coverIdIn("https://music.example/other"))
        assertNull(coverIdIn(null))
    }

    @Test
    fun aTrackNumberMayCarryTheTotal() {
        assertEquals(3, trackNumber("3/12"))
        assertNull(trackNumber(""))
        assertNull(trackNumber(null))
    }

    @Test
    fun aFolderThatCannotBeListedIsNotAnEmptyOne() {
        assertNull(audioFiles("root") { null })
        assertEquals(listOf<Doc>(), audioFiles("root") { emptyList() })
    }

    @Test
    fun theScanTakesAudioFromEveryFolderItCanRead() {
        val dir = "vnd.android.document/directory"
        val tree = mapOf(
            "root" to listOf(
                Doc("a", "one.mp3", "audio/mpeg", 1), Doc("d1", "broken", dir, 0), Doc("d2", "more", dir, 0), Doc("h", ".hidden", dir, 0),
                Doc("w", "a.wma", "audio/x-ms-wma", 1), Doc("t", "notes.txt", "text/plain", 1), Doc("n", "two.FLAC", null, 1),
            ),
            "d2" to listOf(Doc("b", "b.ogg", "application/ogg", 1)),
            "h" to listOf(Doc("x", "x.mp3", "audio/mpeg", 1)),
        )
        assertEquals(listOf("a", "n", "b"), audioFiles("root") { tree[it] }!!.map { it.id })
    }

    @Test
    fun aRowOfTheOldListBecomesAScannedFile() {
        val row = fromOldRow("content://t", "T", "", "", 5, "/d/localcovers/abc.jpg")
        assertEquals("local-abc", row.cover)
        assertNull(row.artist)
        assertNull(row.album)
        assertEquals(5, row.secs)
        assertEquals("content://t", row.key)
        assertEquals("Halden", fromOldRow("content://t", "T", "Halden", "Tides", 5, null).artist)
    }

    @Test
    fun musicThatWasAlreadyTheLibraryIsIncludedWhenAServerComes() {
        assertEquals(1, answerAtConnect(-1, usedWithoutServer = true, localSongs = 3))
        assertEquals(-1, answerAtConnect(-1, usedWithoutServer = false, localSongs = 3))
        assertEquals(0, answerAtConnect(0, usedWithoutServer = true, localSongs = 3))
        assertEquals(-1, answerAtConnect(-1, usedWithoutServer = true, localSongs = 0))
    }

    @Test
    fun includingIsAskedOnceThereIsAServerAndMusicOnThePhone() {
        assertTrue(mustAskInclude(hasServer = true, answer = -1, localSongs = 3))
        assertFalse(mustAskInclude(hasServer = false, answer = -1, localSongs = 3))
        assertFalse(mustAskInclude(hasServer = true, answer = 0, localSongs = 3))
        assertFalse(mustAskInclude(hasServer = true, answer = -1, localSongs = 0))
    }

    @Test
    fun onlyAPhoneWithoutAServerAndWithoutAFolderStartsOnLocalMusic() {
        assertTrue(startsOnLocal(serverLater = true, hasFolder = false))
        assertFalse(startsOnLocal(serverLater = true, hasFolder = true))
        assertFalse(startsOnLocal(serverLater = false, hasFolder = false))
    }

    @Test
    fun theLabelIsForWhatIsLocalBesideAServer() {
        assertTrue(showsLocal("local:s:ab", hasServer = true, labelOn = true))
        assertTrue(showsLocal("local:p:1", hasServer = true, labelOn = true))
        assertFalse(showsLocal("s1", hasServer = true, labelOn = true))
        assertFalse(showsLocal("local:s:ab", hasServer = false, labelOn = true))
        assertFalse(showsLocal("local:s:ab", hasServer = true, labelOn = false))
    }

    private fun album(id: String) = Album(id, id, "", null, null)

    @Test
    fun localAlbumsCompeteForMostPlayedByThisPhonesCounts() {
        val a = album("A"); val b = album("B"); val l = album("local:b:l"); val quiet = album("local:b:q")
        val plays = mapOf("A" to 5, "B" to 1, "local:b:l" to 3)
        assertEquals(listOf(a, l, b), mostPlayed(listOf(a, b), listOf(a, b, l, quiet), plays, 20))
        assertEquals(listOf(a, l), mostPlayed(listOf(a, b), listOf(a, b, l), plays, 2))
        assertEquals(listOf(l), mostPlayed(emptyList(), listOf(a, l), mapOf("local:b:l" to 2), 20))
    }

    @Test
    fun musicIsKeptApartOnlyBesideAServerThatWasNotToldToTakeIt() {
        assertTrue(keptApart(hasServer = true, answer = -1))
        assertTrue(keptApart(hasServer = true, answer = 0))
        assertFalse(keptApart(hasServer = true, answer = 1))
        assertFalse(keptApart(hasServer = false, answer = 0))
    }

    @Test
    fun aYearThatIsNoYearIsLeftOut() {
        // The library takes no year below zero: one such tag would turn the whole scan down.
        assertEquals(1999, yearNumber("1999-05-01"))
        assertNull(yearNumber("-001"))
        assertNull(yearNumber("0000"))
        assertNull(yearNumber(null))
    }

    @Test
    fun yourOtherDevicesHearNothingAboutAFileOfThisPhone() {
        assertEquals("" to "", toldElsewhere("local:s:content://a", "Morning", "Halden"))
        assertEquals("Harbour" to "Halden", toldElsewhere("srv:s1", "Harbour", "Halden"))
    }

    @Test
    fun aFileOfThisPhoneDoesNotSpeakOfAServer() {
        assertEquals("No lyrics for this file. Switch on Lyrics from LRCLIB in Settings > Online to look online.", noLyricsWords("local:s:ab", false))
        assertEquals("No lyrics from your server. Switch on Lyrics from LRCLIB in Settings > Online to look online.", noLyricsWords("7", false))
        assertEquals("No lyrics for this song.", noLyricsWords("local:s:ab", true))
        assertEquals("No lyrics for this song.", noLyricsWords("7", true))
    }
}
