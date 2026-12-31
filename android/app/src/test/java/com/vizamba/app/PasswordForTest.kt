package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Test

/** The kept password stands for an empty field only at the very login it belongs to: another address must never be given it. */
class PasswordForTest {
    private val saved = Login("https://music.example.com", "ann", "kept")

    @Test fun anEmptyFieldTakesTheKeptOneForTheSameLogin() {
        assertEquals("kept", passwordFor("", " https://music.example.com/ ", "ann ", saved))
        assertEquals("typed", passwordFor("typed", "https://music.example.com", "ann", saved))
    }

    @Test fun anotherServerOrUserIsNotGivenIt() {
        assertEquals("", passwordFor("", "https://other.example.com", "ann", saved))
        assertEquals("", passwordFor("", "http://music.example.com", "ann", saved))
        assertEquals("", passwordFor("", "https://music.example.com", "bob", saved))
        assertEquals("", passwordFor("", "https://music.example.com", "ann", null))
    }
}
