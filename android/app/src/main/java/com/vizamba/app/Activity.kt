package com.vizamba.app

import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executors

data class Listener(val user: String, val songId: String, val title: String, val artist: String, val playing: Boolean, val positionMs: Long, val durationMs: Long, val updatedAtMs: Long)
data class Chat(val id: Long, val from: String, val body: String, val createdAtMs: Long, val to: String?, val songId: String?)
data class Party(val id: Long, val leader: String, val members: List<String>)
data class Invite(val partyId: Long, val from: String, val leader: String)
data class UserProfile(val user: String, val plays: Int, val liked: Int, val playlists: Int, val topArtists: List<Pair<String, Int>>, val topGenres: List<Pair<String, Int>>, val followers: Int, val following: Int, val youFollow: Boolean, val playingNow: Boolean, val followerNames: List<String>? = null, val followingNames: List<String>? = null)

/** Whether one list of the service has answered yet: until it has, an empty list is not "nobody". */
class Answered {
    val heard = mutableStateOf(false)
    val failed = mutableStateOf(false)
    fun got() { heard.value = true; failed.value = false }
    fun missed() { failed.value = true }
    fun forget() { heard.value = false; failed.value = false }
}

/** The line shown instead of "nobody" before the service has answered; null once it has. */
fun waitingWords(heard: Boolean, failed: Boolean): String? = when {
    heard -> null
    failed -> tr("The Activity service cannot be reached.")
    else -> tr("Looking…")
}

fun waitingWords(list: Answered): String? = waitingWords(list.heard.value, list.failed.value)

/**
 * What the service is still to be told about the Online activity switch (the computer's `ShareTelling`). Off wins: a switch
 * that is off is told at every sign-in and until it arrives. An on is told only when the user switches it on, and only once,
 * so that a phone never switches sharing back on by itself after another device switched it off.
 */
class ShareTelling {
    data class Ticket(val on: Boolean, val signIn: Int)
    private var owed: Boolean? = null
    private var signIn = 0

    @Synchronized fun signedIn(on: Boolean) { signIn++; owed = if (on) null else false }
    @Synchronized fun switched(on: Boolean) { owed = on }
    @Synchronized fun next(): Ticket? = owed?.let { Ticket(it, signIn) }

    /** The service's answer. False when it belongs to an earlier sign-in and settles nothing. */
    @Synchronized fun answered(ticket: Ticket, arrived: Boolean): Boolean {
        if (ticket.signIn != signIn) return false
        if (owed == ticket.on && (arrived || ticket.on)) owed = null
        return true
    }
}

object Activity {
    val connected = mutableStateOf(false)
    val error = mutableStateOf("")
    val me = mutableStateOf("")
    /** How the service spells this user's name, which may differ in case from what was typed (null with an older service). */
    val stored = mutableStateOf<String?>(null)

    /** Whether the name is this user's, in either spelling. */
    fun isMe(name: String?): Boolean = name != null && (name == me.value || name == stored.value)

    /** This user as the party spells them, for the questions that compare names (else as typed). */
    fun partyMe(): String = party.value?.members?.firstOrNull(::isMe) ?: me.value
    private val people = mutableStateOf<List<Listener>>(emptyList())
    /** Who is listening, one entry a person. Always a whole list: refreshes on other threads replace it. */
    val listeners: List<Listener> get() = people.value
    val following = mutableStateOf<Set<String>>(emptySet())
    /** Who follows you. */
    val followers = mutableStateOf<Set<String>>(emptySet())
    /** Refreshes on other threads change it while holding it: read it with [chat]. */
    val messages = mutableStateListOf<Chat>()

    /** The messages as they stand, copied under the writers' lock: the live list must not be walked while a refresh changes it. */
    fun chat(): List<Chat> = synchronized(messages) { messages.toList() }
    val party = mutableStateOf<Party?>(null)
    val invites = mutableStateOf<List<Invite>>(emptyList())
    val blocked = mutableStateOf<Set<String>>(emptySet())
    val presenceAnswered = Answered()
    val followsAnswered = Answered()
    private fun forgetAnswers() { presenceAnswered.forget(); followsAnswered.forget() }
    /** New things to tell the user (a reaction, an invitation): shown as notices. */
    val news = mutableStateListOf<String>()

    /** The DJ you are following in a party (null when you are the DJ or in none). */
    fun followingDj(): String? = party.value?.takeIf { !isMe(it.leader) }?.leader
    private val seenReactions = java.util.Collections.synchronizedSet(HashSet<String>())
    private var reactionsKnown = false
    private val sender = Executors.newSingleThreadExecutor()
    private val sharing = ShareTelling()
    /** The service has sharing switched off though this phone did not switch it off. */
    val unshared = mutableStateOf(false)
    private fun noteSharing() { unshared.value = Native.activity("unshared", "{}") == "true" }

    /** The user switched Online activity. */
    fun shareSwitched(on: Boolean) {
        sharing.switched(on)
        // An on is not kept for a later sign-in (another device may switch off meanwhile), so say that it did not arrive.
        if (on && !connected.value) Say.it(tr("The Activity service cannot be reached."), NoticeKind.Problem)
        tellShare()
    }

    /** Sends what the service is still owed about the switch, in turn with what plays. */
    private fun tellShare() {
        if (!connected.value) return
        sender.execute {
            val ticket = sharing.next() ?: return@execute
            val arrived = !Native.activity("setSharing", JSONObject().put("on", ticket.on).toString()).startsWith("ERR:")
            noteSharing()
            if (!sharing.answered(ticket, arrived) || !ticket.on) return@execute
            // An on is not tried again, so a failure is said. Once it has arrived, what plays is told again at once.
            if (arrived) lastSentAt = 0L else Say.it(tr("The Activity service cannot be reached."), NoticeKind.Problem)
        }
    }

    /** `null` when the call failed (the reason is in `error`), else the JSON. */
    private fun ask(call: String, args: JSONObject = JSONObject()): Any? {
        val answer = Native.activity(call, args.toString())
        if (answer.startsWith("ERR:")) {
            error.value = tr(answer.removePrefix("ERR:"))
            return null
        }
        error.value = ""
        return runCatching { org.json.JSONTokener(answer).nextValue() }.getOrNull() ?: JSONObject.NULL
    }

    suspend fun connect(address: String): String = withContext(Dispatchers.IO) {
        if (address.isBlank()) {
            Native.activity("off", "{}")
            connected.value = false
            return@withContext ""
        }
        val at = asking()
        val answer = Native.activity("connect", JSONObject().put("address", address).toString())
        // The server was left meanwhile: this is no longer anybody's sign-in.
        if (at != asking()) return@withContext ""
        if (answer.startsWith("ERR:")) {
            connected.value = false
            answer.removePrefix("ERR:")
        } else {
            Devices.reset()
            forgetAnswers()
            sharing.signedIn(Settings.onlineActivity.value)
            unshared.value = false
            val name = ask("myName") as? String
            if (stillHere(at) { stored.value = name; connected.value = true }) tellShare()
            ""
        }
    }

    /** Goes up when a login is left: what was asked under it and answers late belongs to nobody any more. */
    private var login = 0
    private val gate = Any()
    private fun asking(): Int = synchronized(gate) { login }

    /** Takes an answer in, unless the login it was asked under (`at`) has been left; false then. */
    private fun stillHere(at: Int, take: () -> Unit): Boolean = synchronized(gate) { (at == login).also { if (it) take() } }

    fun reload() {
        val at = asking()
        val list = ask("presence") as? JSONArray
        if (list == null) {
            presenceAnswered.missed()
            followsAnswered.missed()
            return
        }
        val next = List(list.length()) { list.getJSONObject(it) }.filter { !isMe(it.optString("user")) && it.optString("user") !in blocked.value }.map {
            Listener(it.optString("user"), it.optString("songId"), it.optString("title"), it.optString("artist"), it.optBoolean("playing"), it.optLong("positionMs"), it.optLong("durationMs"), it.optLong("updatedAtMs"))
        }
        val known = stillHere(at) { people.value = next.distinctBy { it.user }; presenceAnswered.got() }
        if (!known) return
        (ask("follows") as? JSONObject)?.let { f ->
            fun names(key: String) = f.optJSONArray(key)?.let { a -> List(a.length()) { a.getString(it) }.toSet() } ?: emptySet()
            stillHere(at) {
                following.value = names("following"); followers.value = names("followers")
                followsAnswered.got()
            }
        } ?: followsAnswered.missed()
        (ask("blocks") as? JSONArray)?.let { a -> stillHere(at) { blocked.value = List(a.length()) { a.getString(it) }.toSet() } }
        Widgets.partyChanged(VizambaApp.app)
    }

    fun reloadParty() {
        val at = asking()
        val p = ask("party") as? JSONObject ?: return
        val inParty = p.optJSONObject("party")?.let { x -> Party(x.getLong("id"), x.getString("leader"), x.getJSONArray("members").let { a -> List(a.length()) { a.getString(it) } }) }
        val invited = p.getJSONArray("invites").let { a -> List(a.length()) { a.getJSONObject(it).let { i -> Invite(i.getLong("partyId"), i.getString("from"), i.getString("leader")) } } }
        if (!stillHere(at) { DjLock.heard = System.currentTimeMillis(); party.value = inParty; invites.value = invited }) return
        // The service answers: an off that did not reach it is tried again.
        tellShare()
        Widgets.partyChanged(VizambaApp.app)
    }

    /** The messages the service holds for you: songs suggested to you and, for a DJ, the party's. */
    fun reloadChat() {
        val at = asking()
        val after = chat().maxOfOrNull { it.id } ?: 0L
        val list = ask("chat", JSONObject().put("after", after)) as? JSONArray ?: return
        val fresh = List(list.length()) { list.getJSONObject(it) }.map { m ->
            Chat(
                m.getLong("id"), m.getString("from"), m.optString("body"), m.optLong("createdAtMs"),
                m.optString("to").takeIf { !m.isNull("to") }, m.optString("songId").takeIf { !m.isNull("songId") },
            )
        }.filter { it.from !in blocked.value }
        stillHere(at) {
            synchronized(messages) {
                for (m in fresh) {
                    val place = messages.indexOfFirst { it.id == m.id }
                    if (place >= 0) messages[place] = m else messages.add(m)
                }
            }
        }
    }

    /** Forgets everything about the server that is left: nothing of it shows under the next one. */
    fun reset() {
        Native.activity("off", "{}")
        synchronized(gate) {
            login++
            connected.value = false
            error.value = ""
            me.value = ""
            stored.value = null
            people.value = emptyList()
            synchronized(messages) { messages.clear() }
            following.value = emptySet()
            followers.value = emptySet()
            blocked.value = emptySet()
            forgetAnswers()
            party.value = null
            invites.value = emptyList()
            news.clear()
            seenReactions.clear()
            reactionsKnown = false
            avatars.clear()
        }
        Widgets.partyChanged(VizambaApp.app)
    }

    /** Looks for reactions to what you play: the first look only learns what is already there. */
    fun checkReactions() {
        val at = asking()
        val list = ask("reactions") as? JSONArray ?: return
        val fresh = ArrayList<String>()
        val seen = ArrayList<String>()
        for (i in 0 until list.length()) {
            val r = list.getJSONObject(i)
            val key = "${r.optString("from")}|${r.optLong("createdAtMs")}"
            if (key in seenReactions || key in seen) continue
            seen.add(key)
            if (!reactionsKnown) continue
            val kind = r.optString("kind")
            val emoji = if (kind.startsWith("emoji:")) kind.removePrefix("emoji:") else mapOf("like" to "😊", "fire" to "🔥", "sad" to "😢", "laugh" to "😂")[kind] ?: kind
            val title = Library.songTitle(r.optString("songId"))
            fresh.add(if (title.isNotEmpty()) trf("{0} reacted {1} to “{2}”", r.optString("from"), emoji, title) else trf("{0} reacted {1}", r.optString("from"), emoji))
        }
        stillHere(at) { seenReactions.addAll(seen); news.addAll(fresh); reactionsKnown = true }
    }

    /** A call that only says whether it worked; a failure is told to the user. */
    suspend fun simple(call: String, args: JSONObject = JSONObject()): String = withContext(Dispatchers.IO) { if (ask(call, args) == null) error.value.also { Say.it(it, NoticeKind.Problem) } else "" }

    suspend fun profile(user: String): UserProfile? = withContext(Dispatchers.IO) {
        val p = ask("profile", JSONObject().put("user", user)) as? JSONObject ?: return@withContext null
        fun ranked(a: JSONArray) = List(a.length()) { a.getJSONObject(it).let { o -> o.getString("name") to o.getInt("plays") } }
        fun names(key: String) = p.optJSONArray(key)?.let { a -> List(a.length()) { a.getString(it) } }
        UserProfile(p.getString("user"), p.optInt("plays"), p.optInt("liked"), p.optInt("playlists"), ranked(p.getJSONArray("topArtists")), ranked(p.getJSONArray("topGenres")), p.optInt("followers"), p.optInt("following"), p.optBoolean("youFollow"), p.optBoolean("playingNow"), names("followerNames"), names("followingNames"))
    }

    private val avatars = java.util.concurrent.ConcurrentHashMap<String, Pair<Long, String?>>()

    /** The picture of a person, as a file (kept ten minutes), or null when they have none. */
    suspend fun avatar(user: String, dir: String): String? = withContext(Dispatchers.IO) {
        val known = avatars[user]
        if (known != null && System.currentTimeMillis() - known.first < 600_000) return@withContext known.second
        // `null`: the service could not be asked. What was known stays, and it is asked again next time.
        val answer = ask("avatar", JSONObject().put("user", user).put("dir", dir)) ?: return@withContext known?.second
        val path = answer as? String
        avatars[user] = System.currentTimeMillis() to path
        path
    }

    // ---- what you play, told to the service ----

    private var lastSong = ""
    private var lastPlaying = false
    @Volatile private var lastSentAt = 0L

    /** Tells the service what plays now: when the song or its state changes, and every 15 seconds. Cleared when nothing plays. */
    fun sendPresence(songId: String?, title: String, artist: String, album: String, playing: Boolean, positionMs: Long, durationMs: Long) {
        if (!connected.value || !Settings.onlineActivity.value) return
        val now = System.currentTimeMillis()
        val changed = (songId ?: "") != lastSong || playing != lastPlaying
        if (!changed && now - lastSentAt < 15_000) return
        lastSong = songId ?: ""
        lastPlaying = playing
        lastSentAt = now
        val device = Settings.deviceId.value
        sender.execute {
            if (songId == null) {
                Native.activity("clearPresence", JSONObject().put("deviceId", device).toString())
            } else {
                Native.activity("putPresence", JSONObject().put("songId", songId).put("title", title).put("artist", artist).put("album", album).put("playing", playing).put("positionMs", positionMs).put("durationMs", durationMs).put("deviceId", device).toString())
                noteSharing()
            }
        }
    }
}

/**
 * What other people suggested to `me`, the newest first. `members` are left out: a DJ's party suggestions are in the queue.
 */
internal fun suggestedTo(messages: List<Chat>, me: String, members: List<String>, blocked: Set<String>): List<Chat> =
    messages.filter { m ->
        val id = m.songId
        id != null && !id.startsWith("add:") && !id.startsWith("drop:") && m.to != null &&
            !m.from.equals(me, ignoreCase = true) && m.from !in members && m.from !in blocked
    }.sortedByDescending { it.id }
