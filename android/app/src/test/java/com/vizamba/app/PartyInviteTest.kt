package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PartyInviteTest {
    private val undo = Notice(1, "Added.", NoticeKind.Done, "Undo" to {})
    private val news = Notice(2, "Saved.", NoticeKind.Done, null)
    private val question = Notice(3, "Not applied yet", NoticeKind.Problem, "Apply" to {}, "Discard" to {}, stays = true)

    @Test
    fun the_notice_answers_the_invitation_only_while_the_party_is_not_on_screen() {
        assertEquals(InviteNotice.Ask, inviteNotice(partyInView = false, current = null, undo = "Undo"))
        assertEquals(InviteNotice.Ask, inviteNotice(partyInView = false, current = news, undo = "Undo"))
        assertEquals(InviteNotice.Plain, inviteNotice(partyInView = true, current = null, undo = "Undo"))
    }

    @Test
    fun a_notice_that_still_offers_undo_or_asks_something_is_not_pushed_away() {
        assertEquals(InviteNotice.Later, inviteNotice(partyInView = false, current = undo, undo = "Undo"))
        assertEquals(InviteNotice.Later, inviteNotice(partyInView = true, current = question, undo = "Undo"))
    }

    @Test
    fun the_full_player_hides_the_party_behind_it() {
        assertTrue(partyOnScreen(places = 1, covered = false))
        assertFalse(partyOnScreen(places = 1, covered = true))
        assertFalse(partyOnScreen(places = 0, covered = false))
    }

    @Test
    fun a_notice_is_drawn_in_one_place_the_player_while_it_covers_the_page() {
        for (covered in listOf(false, true)) assertTrue("drawn once", drawsNotice(inPlayer = false, covered) != drawsNotice(inPlayer = true, covered))
        assertTrue(drawsNotice(inPlayer = true, covered = true))
    }

    @Test
    fun joining_from_a_party_with_others_asks_first() {
        assertFalse(mustLeaveFirst(null))
        assertFalse(mustLeaveFirst(Party(1, "me", listOf("me"))))
        assertTrue(mustLeaveFirst(Party(1, "me", listOf("me", "bo"))))
    }

    @Test
    fun an_invitation_stays_as_long_as_on_the_computer() {
        assertEquals(20_000, Se.Motion.InviteNotice)
        assertEquals(Se.Motion.Notice, Notice(4, "x", NoticeKind.Info, null).lasts)
    }
}
