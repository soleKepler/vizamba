package com.vizamba.app

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

enum class InviteNotice { Ask, Plain, Later }

/**
 * With the party out of sight the notice itself answers the invitation. A notice that still offers Undo, or asks something, is
 * not pushed away: the invitation's notice comes after it.
 */
fun inviteNotice(partyInView: Boolean, current: Notice?, undo: String): InviteNotice = when {
    current != null && (current.stays || current.action?.first == undo) -> InviteNotice.Later
    partyInView -> InviteNotice.Plain
    else -> InviteNotice.Ask
}

/** The service takes no one who is still in a party with others, and leaving one is the user's call. */
fun mustLeaveFirst(party: Party?): Boolean = party != null && party.members.size > 1

/** The party can be read only where no full player lies over it. */
fun partyOnScreen(places: Int, covered: Boolean): Boolean = places > 0 && !covered

/** Which of the two notice places draws `notice`: the page's, or the full player's while it covers the page. */
fun drawsNotice(inPlayer: Boolean, covered: Boolean): Boolean = inPlayer == covered

/** Invitations to a party: their notice and their answers, the same as on the computer. */
object PartyInvites {
    /** How many places show the party now (the Party page, the widget shortcut's popup). */
    var inView = 0
    /** The full player lies over the whole page (and so over the party and the page's notices). */
    var covered by mutableStateOf(false)
    /** The invitation whose Join waits for "leave your party?". */
    var leaveFirst by mutableStateOf<Invite?>(null)
    /** The party and notice ids of the notice that asks now. */
    private var asking: Pair<Long, Long>? = null
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    /** A new invitation: the sound is the caller's. */
    fun arrived(invite: Invite) {
        val words = trf("{0} invites you to a party.", invite.from)
        when (inviteNotice(partyOnScreen(inView, covered), Say.current.value, tr("Undo"))) {
            InviteNotice.Plain -> Say.it(words)
            InviteNotice.Ask -> asking = invite.partyId to Say.offer(words, Se.Motion.InviteNotice, tr("Join") to { join(invite) }, tr("Dismiss") to {})
            InviteNotice.Later -> scope.launch {
                snapshotFlow { Say.current.value }.first { inviteNotice(false, it, tr("Undo")) != InviteNotice.Later }
                // Decided again: with the party still out of sight the answers come with it.
                if (Activity.invites.value.any { it.partyId == invite.partyId }) arrived(invite)
            }
        }
    }

    /** An invitation that ran out, or was answered elsewhere, takes its notice and its question with it. */
    fun changed(invites: List<Invite>) {
        fun open(party: Long) = invites.any { it.partyId == party }
        asking?.let { (party, _) -> if (!open(party)) takeDown(party) }
        leaveFirst?.let { if (!open(it.partyId)) leaveFirst = null }
    }

    private fun takeDown(party: Long) {
        val (asked, notice) = asking ?: return
        if (asked != party) return
        if (Say.current.value?.id == notice) Say.clear()
        asking = null
    }

    /** Join, from the notice or the Party page. */
    fun join(invite: Invite) {
        takeDown(invite.partyId)
        if (mustLeaveFirst(Activity.party.value)) leaveFirst = invite else answer(invite.partyId, leave = false)
    }

    /** The yes to "leave your party to join theirs?". */
    fun leaveAndJoin() {
        val invite = leaveFirst ?: return
        leaveFirst = null
        // Only while the invitation still stands: leaving first and then finding it gone would strand the user.
        if (Activity.invites.value.none { it.partyId == invite.partyId }) Say.it(tr("That invitation is no longer open."))
        else answer(invite.partyId, leave = true)
    }

    private fun answer(party: Long, leave: Boolean) {
        scope.launch {
            if (!leave || Activity.simple("partyLeave").isEmpty()) Activity.simple("partyAccept", JSONObject().put("id", party))
            withContext(Dispatchers.IO) { Activity.reloadParty() }
        }
    }
}
