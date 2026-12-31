package com.vizamba.app

import androidx.media3.common.Player
import androidx.media3.session.SessionCommand

object DjLock {
    val Begin = SessionCommand("vizamba.dj.begin", android.os.Bundle.EMPTY)
    val End = SessionCommand("vizamba.dj.end", android.os.Bundle.EMPTY)

    /** Set in the session while the DJ's playback is being applied. */
    var driving = false

    /** How long the party may go unconfirmed before a member gets their player back. */
    private const val STALE_MS = 30_000L

    /** When the service last told us about the party. */
    @Volatile var heard = 0L

    fun heardLately(): Boolean = System.currentTimeMillis() - heard < STALE_MS

    /** The member's own repeat setting, put away while the DJ drives. */
    var repeatBefore: Int? = null

    /** Following someone else's party that the service still confirms, unless the music was moved to another device. */
    fun on(): Boolean = Activity.connected.value && Activity.followingDj() != null && !Devices.handedOver && heardLately()

    /** True when a control must do nothing, after saying why. */
    fun refuse(): Boolean {
        if (!on()) return false
        Say.it(why())
        return true
    }

    /** Why a member's control does nothing. */
    fun why(): String = tr("The DJ controls the music. Leave the party to play your own.")

    /** The player's commands that change what plays or where in it. */
    private val taken = setOf(
        Player.COMMAND_PLAY_PAUSE, Player.COMMAND_STOP, Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM, Player.COMMAND_SEEK_TO_DEFAULT_POSITION,
        Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM, Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
        Player.COMMAND_SEEK_TO_MEDIA_ITEM, Player.COMMAND_SEEK_BACK, Player.COMMAND_SEEK_FORWARD, Player.COMMAND_SET_SHUFFLE_MODE,
        Player.COMMAND_SET_REPEAT_MODE, Player.COMMAND_SET_MEDIA_ITEM, Player.COMMAND_CHANGE_MEDIA_ITEMS, Player.COMMAND_SET_SPEED_AND_PITCH,
    )

    fun turnsDown(command: Int): Boolean = !driving && command in taken && on() && !(command == Player.COMMAND_PLAY_PAUSE && PartyFollow.active)

    fun playPauseLocked(): Boolean = playLocked(on(), PartyFollow.active, PartyFollow.held.value)

    /** A phone that paused by itself may be played again also under the older following (no shared state). */
    fun refusePlayPause(): Boolean = if (PartyFollow.active || PartyFollow.held.value) false else refuse()
}

/** Whether Play and Pause are the DJ's alone: not with the shared state, and not on a phone that paused by itself. */
fun playLocked(following: Boolean, shared: Boolean, held: Boolean): Boolean = following && !shared && !held
