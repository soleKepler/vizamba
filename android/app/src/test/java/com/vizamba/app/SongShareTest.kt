package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Test

class SongShareTest {
    @Test fun aSuggestionGoesToTheOthersOfThePartyElseToThoseYouFollowNeverToYourselfOrABlockedPerson() {
        val party = Party(1, "dj", listOf("dj", "me", "ann", "bob"))
        assertEquals(listOf("ann", "dj"), suggestees("me", party, setOf("zed"), setOf("bob")))
        // Alone in a party, or in none: the people you follow.
        assertEquals(listOf("ann", "Zed"), suggestees("me", Party(2, "me", listOf("me")), setOf("ann", "Zed", "me"), emptySet()))
        assertEquals(listOf("ann"), suggestees("me", null, setOf("ann", "bob"), setOf("bob")))
        assertEquals(emptyList<String>(), suggestees("me", null, emptySet(), emptySet()))
    }

    @Test fun theLineCarriesTheTitleAndTheArtistWhenThereIsOne() {
        assertEquals("🎵 Song · Artist", songLine("Song", "Artist"))
        assertEquals("🎵 Song", songLine("Song", ""))
    }
}
