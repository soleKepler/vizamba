package com.vizamba.app

import android.content.Context

/** The Rust library (`vizamba-android`): the shared core, audio and storage crates. */
object Native {
    init {
        System.loadLibrary("vizamba_android")
    }

    @JvmStatic external fun describe(): String

    /** Gives the Rust https code the phone's certificate checker. Call once, before any connection. */
    @JvmStatic external fun initTls(context: Context)

    /** Starts the engine; an empty string when it worked, else the reason it did not. */
    @JvmStatic external fun start(context: Context): String
    /** Starts a file as track `id`, `startMs` into it, playing or paused. */
    @JvmStatic external fun play(path: String, id: Long, startMs: Long, paused: Boolean)
    /** A file by its path as the track that follows the current one (gapless). */
    @JvmStatic external fun queueNextPath(path: String, id: Long)
    /** The equalizer: on or off and the gain in dB of each of the ten bands (31 Hz to 16 kHz). */
    @JvmStatic external fun setEqualizer(on: Boolean, gains: FloatArray)
    /** What the visualizer draws: kind 0 the 40 bars (0 to 1), kind 1 the wave (160 points, -1 to 1). */
    @JvmStatic external fun visualizer(kind: Int): FloatArray
    /** The accent a cover gives, from its ARGB pixels; 0 when there is none. The computer's picker (`vizamba_core::accent`). */
    @JvmStatic external fun accent(pixels: IntArray, width: Int, height: Int): Int
    @JvmStatic external fun setVolume(volume: Float)
    @JvmStatic external fun setPaused(paused: Boolean)
    /** Nothing is playing: the engine may stop the sound, so a paused app uses no processor time. */
    @JvmStatic external fun rest()
    @JvmStatic external fun isResting(): Boolean
    @JvmStatic external fun seek(ms: Long)
    @JvmStatic external fun position(): Long
    @JvmStatic external fun duration(): Long
    @JvmStatic external fun isPaused(): Boolean
    /** What is left of the silent pause before the next song, in milliseconds; -1 when none runs. */
    @JvmStatic external fun waiting(): Long

    /** What happened since the last call, one event per line: "changed:<id>", "finished", "failed:<id>:<reason>". */
    @JvmStatic external fun poll(): String
    @JvmStatic external fun release()
    /** Offline files and Advanced: "sizes", "rules", "removeUnused", "removeAll", "unplayed", "retry", "redact", "detailed". */
    @JvmStatic external fun upkeep(call: String, args: String): String
    /** The folder songs are kept in: 0 only says so, 1 moves everything there, 2 only the kept songs. Empty = done. */
    @JvmStatic external fun setSongDir(path: String, moving: Int): String
    /** Fetch songs (library ids, one a line) before they are played, while they take less than `roomMb`. */
    @JvmStatic external fun loadAhead(songIds: String, roomMb: Long)
    /** An overlap or a fade out and in of `joinMs`, and a silent pause of `gapMs` between songs. */
    @JvmStatic external fun setJoins(joinMs: Long, fadeOutIn: Boolean, gapMs: Long)
    /** Loudness levelling: 0 by track, 1 by album, 2 off, with a preamp in dB. */
    @JvmStatic external fun setLevelling(mode: Int, preampDb: Float)
    /** The quality asked for playing and for kept songs, in kbit/s (0: the original), converted to MP3 or Opus. */
    @JvmStatic external fun setQuality(streamKbps: Int, keptKbps: Int, mp3: Boolean)
    /** The playing and the following track and their library songs ("" for a file): their loudness, and smart fade's join. */
    @JvmStatic external fun join(track: Long, song: String, nextTrack: Long, nextSong: String, mostMs: Long)
    /** The output the engine plays on has gone (a call, headphones in or out): [reopenOutput] gives it a new one. */
    /** Measures a file of the phone from `path` (kept open until this returns), once; blocks while it listens. */
    @JvmStatic external fun measureLocal(songId: String, path: String)
    @JvmStatic external fun outputLost(): Boolean
    /** A new engine on `output` (`aaudio:<number>`, or empty for the system's), with no song yet. Empty string = done, else the reason. */
    @JvmStatic external fun reopenOutput(output: String): String

    // The server and the library. Empty string = it worked, otherwise the reason.
    // `kind` is "subsonic" or "jellyfin"; "" finds it out from the server when `verify` asks it anyway.
    @JvmStatic external fun connect(url: String, user: String, password: String, kind: String, dataDir: String, verify: Boolean, include: Boolean): String
    /** The kind of server the session talks to: "subsonic", "jellyfin", or "" without one. */
    @JvmStatic external fun serverKind(): String
    // The library without a server: the music files on the phone. `forgetServer` removes a stored copy of a server's library.
    @JvmStatic external fun openLocal(dataDir: String, forgetServer: Boolean, include: Boolean): String
    @JvmStatic external fun sync(): String
    @JvmStatic external fun syncStatus(): String
    @JvmStatic external fun query(kind: String, arg: String, offset: Long, limit: Long): String
    /** Internet radio: start fetching the station at `url`; the path to play it from (as for a file), or empty for a bad address. */
    @JvmStatic external fun radioOpen(url: String): String
    /** The title line the station on air sends: "Artist\nTitle", or the title alone; empty when none. */
    @JvmStatic external fun radioTitle(): String
    @JvmStatic external fun radioStop()
    /** Can the server at `url` be reached? JSON of what was found (`Reach.kt`); blocks. */
    @JvmStatic external fun reachTest(url: String, user: String, password: String): String
    @JvmStatic external fun playSong(songId: String, id: Long, startMs: Long, paused: Boolean): String

    /** The track that follows, started gaplessly when the current one ends; an empty song id clears it. */
    @JvmStatic external fun queueNext(songId: String, id: Long): String

    /** Keeps an album, playlist or song for offline listening (kind: "album", "playlist" or "song") and starts downloading it. */
    @JvmStatic external fun keepOffline(kind: String, id: String): String
    /** Lets a kept item go; its id is as listed by the "offline" query ("album:<id>"). */
    @JvmStatic external fun releaseOffline(id: String): String
    /** "limit" (bytes), "clear" (what is not kept) and "resume" (unfinished downloads). */
    @JvmStatic external fun cache(action: String, value: Long)
    /** A call to the Activity service: JSON out, or "ERR:" and the reason. See `vizamba-android/src/activity.rs` for the calls. */
    @JvmStatic external fun activity(call: String, args: String): String
    /** App updates: "check" and "download" (JSON in and out, or "ERR:" and the reason). */
    @JvmStatic external fun update(action: String, args: String): String
    @JvmStatic external fun star(songId: String, on: Boolean): String
    /** One look at the song that plays, for its count: `play` is the same for one play, `track` the engine track it should be on. When it began, once, as it counts; else -1. */
    @JvmStatic external fun listen(songId: String, play: Long, track: Long, playing: Boolean): Long
    /** A counted play of a server's song, begun at `startedMs`: sent to the server, kept until it takes it. Off the main thread. */
    @JvmStatic external fun countPlay(songId: String, startedMs: Long)
}
