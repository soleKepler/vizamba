package com.vizamba.app

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Test
import kotlin.concurrent.thread

class SuggestionsTest {
    private fun message(id: Long, from: String, songId: String?, to: String? = "alice") = Chat(id, from, "🎵 Song", 0L, to, songId)

    @After
    fun tidy() = synchronized(Activity.messages) { Activity.messages.clear() }

    @Test
    fun only_what_others_sent_you_is_listed_newest_first() {
        val all = listOf(
            message(1, "bob", "s1"),
            message(2, "bob", "add:s2"),
            message(3, "bob", "drop:s2"),
            message(4, "Alice", "s3", to = "bob"),
            message(5, "carol", null),
            message(6, "carol", "s4", to = null),
            message(7, "carol", "album:a1"),
            message(8, "dan", "s5"),
            message(9, "eve", "s6"),
        )
        assertEquals(listOf(7L, 1L), suggestedTo(all, "alice", members = listOf("dan"), blocked = setOf("eve")).map { it.id })
    }

    /** Two refreshes overlap: whoever reads the messages sees one whole list, never one that changes under it. */
    @Test
    fun the_messages_are_read_whole_while_a_refresh_replaces_them() {
        val all = List(200) { message(it + 1L, "bob", "s$it") }
        synchronized(Activity.messages) { Activity.messages.clear(); Activity.messages.addAll(all) }
        val done = java.util.concurrent.atomic.AtomicBoolean(false)
        val writer = thread {
            while (!done.get()) synchronized(Activity.messages) { Activity.messages.clear(); Activity.messages.addAll(all) }
        }
        try {
            repeat(5_000) { assertEquals(all.size, Activity.chat().size) }
        } finally {
            done.set(true)
            writer.join()
        }
    }
}
