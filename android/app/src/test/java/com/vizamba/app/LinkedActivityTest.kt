package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** A link's Activity service is kept only for the very login the link holds: it is later given that login. */
class LinkedActivityTest {
    private val code = ScannedLogin("https://music.example.com", "ann", "pw", "https://activity.example.com")

    @Test fun theLoginOfTheCodeBringsItsService() {
        assertEquals("https://activity.example.com", linkedActivity(code, " https://music.example.com ", "ann ", "pw"))
    }

    @Test fun aChangedLoginBringsNothing() {
        assertNull(linkedActivity(code, "https://mine.example.com", "ann", "pw"))
        assertNull(linkedActivity(code, "https://music.example.com", "bob", "pw"))
        assertNull(linkedActivity(code, "https://music.example.com", "ann", "my real password"))
        assertNull(linkedActivity(null, "https://music.example.com", "ann", "pw"))
    }
}
