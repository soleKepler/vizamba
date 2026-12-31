package com.vizamba.app

import android.content.Context
import android.media.AudioDeviceInfo
import android.media.AudioManager
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.platform.LocalContext
import org.json.JSONArray
import org.json.JSONObject

/** The sound settings an output can have of its own (the desktop's `Sound`). */
data class OwnSound(val joins: Joins, val levelling: Int, val preamp: Int, val eqOn: Boolean, val eqGains: List<Float>)

/** What an output is: decides its icon. */
enum class OutputKind { Speaker, Earphones, Headset, Call }

/** One output: what the phone calls it, what it is, and its own sound settings when it does not use the defaults. */
data class Output(val name: String, val own: OwnSound? = null, val kind: OutputKind = OutputKind.Speaker)

/**
 * Android can accept an output when the stream opens and close it as soon as it plays (the call speaker, while it keeps
 * the sound on the main speaker). Asked again each time, it closes each time: after [most] losses within [withinMs] the
 * chosen output is given up.
 */
class LossGuard(private val most: Int = 3, private val withinMs: Long = 5_000) {
    private val times = ArrayDeque<Long>()

    /** One more loss at [now]; true when the output should be given up. */
    fun lost(now: Long): Boolean {
        times.addLast(now)
        while (now - times.first() > withinMs) times.removeFirst()
        if (times.size <= most) return false
        reset()
        return true
    }

    fun reset() = times.clear()
}

/**
 * The outputs seen (speaker, wired headphones, each Bluetooth and USB device) and which one the sound goes to. A device is
 * known by its kind and a number made from its address; the address itself is neither kept nor logged.
 */
object Outputs {
    val all = mutableStateOf<Map<String, Output>>(emptyMap())
    val current = mutableStateOf<String?>(null)
    /** The outputs the phone had at the last look. */
    val here = mutableStateOf<Set<String>>(emptySet())
    /** The output Android plays to by itself (a Bluetooth device before headphones before the speaker). */
    val system = mutableStateOf<String?>(null)
    /** The output the user chose in Vizamba (the output button); `null` follows the system's. Never saved: the next start goes back to the system's choice. */
    val pick = mutableStateOf<String?>(null)
    /** What is said wherever the call speaker can be chosen. */
    fun callWarning() = tr("Made for calls: music may sound poor.")
    /** The open list of outputs (a sheet from the bottom edge). */
    val sheet = mutableStateOf(false)
    /** What the engine is told to reopen the output with: where the player is told to move. Set by the playback service. */
    var reopenHook: (() -> Unit)? = null
    /** Android's number for each output of the last look: the engine opens a stream on a device by it. */
    private val deviceIds = mutableMapOf<String, Int>()
    private var pickLost = false

    private fun prefs(context: Context) = context.getSharedPreferences("outputs", Context.MODE_PRIVATE)

    fun load(context: Context) {
        val text = prefs(context).getString("all", null) ?: return
        all.value = runCatching {
            val o = JSONObject(text)
            o.keys().asSequence().associateWith { id ->
                val e = o.getJSONObject(id)
                val s = e.optJSONObject("own")
                Output(
                    e.getString("name"),
                    s?.let {
                        val g = it.getJSONArray("gains")
                        OwnSound(Joins(it.getInt("pause"), it.getInt("fade"), it.getInt("overlap"), it.getBoolean("smart"), it.getInt("smartMost")), it.getInt("levelling"), it.getInt("preamp"), it.getBoolean("eqOn"), List(g.length()) { i -> g.getDouble(i).toFloat() })
                    },
                    OutputKind.entries.getOrElse(e.optInt("kind")) { OutputKind.Speaker },
                )
            }
        }.getOrDefault(emptyMap())
    }

    private fun save(context: Context) {
        val o = JSONObject()
        all.value.forEach { (id, out) ->
            val e = JSONObject().put("name", out.name).put("kind", out.kind.ordinal)
            out.own?.let { s -> e.put("own", JSONObject().put("pause", s.joins.pause).put("fade", s.joins.fade).put("overlap", s.joins.overlap).put("smart", s.joins.smart).put("smartMost", s.joins.smartMost).put("levelling", s.levelling).put("preamp", s.preamp).put("eqOn", s.eqOn).put("gains", JSONArray(s.eqGains.map { it.toDouble() }))) }
            o.put(id, e)
        }
        prefs(context).edit().putString("all", o.toString()).apply()
    }

    /** The default sound settings, as an output without its own uses them. */
    fun defaults() = OwnSound(PlaybackPrefs.joins.value, PlaybackPrefs.quality.value.levelling, PlaybackPrefs.quality.value.preamp, Settings.eqOn.value, Settings.eqGains.toList())

    /** The sound settings in force: the current output's own, when it has them. */
    fun inForce(): OwnSound = current.value?.let { all.value[it]?.own } ?: defaults()

    fun set(context: Context, id: String, own: OwnSound?) {
        val out = all.value[id] ?: return
        all.value = all.value + (id to out.copy(own = own))
        save(context)
        PlaybackPrefs.applyEngine()
    }

    /** Lists every output the phone has now, notes where the sound goes (a Bluetooth device before headphones before the speaker) and applies its settings. */
    fun look(context: Context) {
        val devices = context.getSystemService(AudioManager::class.java).getDevices(AudioManager.GET_DEVICES_OUTPUTS)
        val found = devices.mapNotNull { d -> rank(d.type)?.let { it to d } }.sortedBy { it.first }.map { (rank, d) -> describe(rank, d) }.distinctBy { it.first }
        val first = found.firstOrNull() ?: return
        here.value = found.map { it.first }.toSet()
        system.value = first.first
        var changed = false
        found.forEach { (id, out) ->
            val known = all.value[id]
            if (known == null || known.name != out.name || known.kind != out.kind) {
                all.value = all.value + (id to out.copy(own = known?.own))
                changed = true
            }
        }
        if (changed) save(context)
        // The output the user chose went away: the system's choice again, and the service pauses or goes on as "Pause when the output goes away" says.
        if (pick.value != null && pick.value !in here.value) {
            all.value[pick.value]?.let { Say.it(trf("{0} is gone, so Vizamba uses the system's output.", it.name), NoticeKind.Problem) }
            pick.value = null
            pickLost = true
        }
        val target = pick.value ?: first.first
        if (current.value != target) {
            current.value = target
            PlaybackPrefs.applyEngine()
        }
    }

    /** Did the output the user chose go away since this was last asked? (Once.) */
    fun takePickLost(): Boolean = pickLost.also { pickLost = false }

    /** What the engine opens its stream on: the chosen output's device, or empty for the system's. */
    fun engineOutput(): String = pick.value?.let { deviceIds[it] }?.let { "aaudio:$it" } ?: ""

    /** Sends Vizamba's sound to output `id`. Choosing the one Android plays to means the system's choice again. It never changes the system's choice. */
    fun choose(context: Context, id: String) {
        look(context)
        if (id !in here.value) return
        val next = id.takeIf { it != system.value }
        if (current.value == id && pick.value == next) return
        pick.value = next
        current.value = id
        PlaybackPrefs.applyEngine()
        all.value[id]?.let {
            val words = trf("Playing on {0}.", it.name)
            if (it.kind == OutputKind.Call) Say.it("$words ${callWarning()}", NoticeKind.Problem) else Say.it(words)
        }
        reopenHook?.invoke()
    }

    /** The chosen output could not be opened: the system's choice takes over. */
    fun dropPick() {
        pick.value = null
        current.value = system.value
        PlaybackPrefs.applyEngine()
        Say.it(tr("That output could not be used, so Vizamba uses the system's."), NoticeKind.Problem)
    }

    private fun describe(rank: Int, device: AudioDeviceInfo): Pair<String, Output> {
        val product = device.productName?.toString()?.takeIf { it.isNotBlank() }
        val (kind, words) = when (rank) {
            0 -> "bluetooth" to (product ?: tr("Bluetooth device"))
            1 -> "usb" to (product ?: tr("USB audio"))
            2 -> "wired" to tr("Wired headphones")
            4 -> "earpiece" to tr("Call speaker")
            else -> "speaker" to tr("Phone speaker")
        }
        deviceIds[kind.let { if (it == "bluetooth" || it == "usb") "$it:${(device.address.ifBlank { words }).hashCode()}" else it }] = device.id
        val id = if (kind == "bluetooth" || kind == "usb") "$kind:${(device.address.ifBlank { words }).hashCode()}" else kind
        return id to Output(words, kind = kindOf(device.type, words))
    }

    /** From the name first (earbuds with a microphone are still earphones), then from what Android says the plug or radio is. */
    private fun kindOf(type: Int, name: String): OutputKind {
        val said = name.lowercase(java.util.Locale.ROOT)
        fun says(vararg words: String) = words.any { it in said }
        return when {
            type == AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> OutputKind.Call
            type == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER || type == AudioDeviceInfo.TYPE_BLE_SPEAKER || says("speaker") -> OutputKind.Speaker
            says("headset") -> OutputKind.Headset
            says("earphone", "earbud", "earpod", "airpod", "buds", "in-ear") -> OutputKind.Earphones
            type == AudioDeviceInfo.TYPE_WIRED_HEADSET || type == AudioDeviceInfo.TYPE_USB_HEADSET -> OutputKind.Headset
            else -> OutputKind.Earphones
        }
    }

    private fun rank(type: Int): Int? = when (type) {
        AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, AudioDeviceInfo.TYPE_BLE_HEADSET, AudioDeviceInfo.TYPE_BLE_SPEAKER, AudioDeviceInfo.TYPE_HEARING_AID -> 0
        AudioDeviceInfo.TYPE_USB_HEADSET, AudioDeviceInfo.TYPE_USB_DEVICE -> 1
        AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES -> 2
        AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> 3
        // The call speaker (the earpiece) is somewhere to send the sound to, never where it goes by itself.
        AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> 4
        else -> null
    }
}

@Composable
fun OutputList(open: (String) -> Unit) {
    val context = LocalContext.current
    // What is plugged in or paired now is listed as soon as the page opens, whether or not music has played through it.
    LaunchedEffect(Unit) { Outputs.look(context) }
    Text(modifier = Modifier.apart(), text = tr("An output without its own settings uses the ones on the Transitions and Sound quality pages and the equalizer."), style = Se.Caption)
    if (Outputs.all.value.isEmpty()) EmptyState(Ph.SPEAKER_HIFI, tr("No outputs yet"), tr("Play something once to find your outputs."), compact = true, modifier = Modifier.apart())
    LinkList {
        Outputs.all.value.forEach { (id, out) ->
            val line = if (out.own != null) tr("Own settings") else tr("Uses the default settings")
            val state = when {
                id == Outputs.current.value -> "${tr("In use")} · "
                Outputs.here.value.isNotEmpty() && id !in Outputs.here.value -> "${tr("Not connected")} · "
                else -> ""
            }
            LinkRow(outputGlyph(out.kind), out.name, state + line) { open(id) }
        }
    }
}

@Composable
fun OutputRows(id: String) {
    val context = LocalContext.current
    val out = Outputs.all.value[id] ?: return
    Text(out.name, style = Se.Subtitle, modifier = Modifier.apart())
    val inUse = id == Outputs.current.value
    if (id == Outputs.system.value) Text(tr("System’s choice"), style = Se.Caption)
    if (out.kind == OutputKind.Call) Text(Outputs.callWarning(), style = Se.Caption)
    if (inUse || id in Outputs.here.value) ActionRow(tr("Sound output"), tr("Send Vizamba’s sound here. The system keeps its own choice, and Vizamba follows it again the next time it starts."), (if (inUse) tr("In use") else tr("Use this output")) to { Outputs.choose(context, id) }, still = inUse)
    else Text(tr("Connect this output to use it."), style = Se.Caption)
    SwitchRow(tr("Use the default settings"), out.own == null, tr("Off: this output has its own transitions, levelling and equalizer.")) { Outputs.set(context, id, if (it) null else Outputs.defaults()) }
    val s = out.own ?: return
    fun set(next: OwnSound) = Outputs.set(context, id, next)
    val j = s.joins
    fun seconds(v: Int) = if (v == 0) tr("Off") else "$v s"
    NumberRow(tr("Pause between songs"), null, j.pause, Ranges.Pause, 1, "s", default = Outputs.defaults().joins.pause) { set(s.copy(joins = j.copy(pause = it))) }
    val fades = listOf(0, 3, 6)
    ChoiceRow(tr("Fade out and in"), null, fades.indexOf(j.fade).coerceAtLeast(0), fades.map(::seconds)) { set(s.copy(joins = j.copy(fade = fades[it], overlap = if (fades[it] > 0) 0 else j.overlap, smart = j.smart && fades[it] == 0))) }
    val overlaps = listOf(0, 4, 8)
    ChoiceRow(tr("Overlap"), null, overlaps.indexOf(j.overlap).coerceAtLeast(0), overlaps.map(::seconds)) { set(s.copy(joins = j.copy(overlap = overlaps[it], fade = if (overlaps[it] > 0) 0 else j.fade))) }
    SwitchRow(tr("Smart fade"), j.smart) { set(s.copy(joins = j.copy(smart = it, fade = if (it) 0 else j.fade))) }
    NumberRow(tr("Longest smart fade"), null, j.smartMost, Ranges.SmartMost, 1, "s", default = Outputs.defaults().joins.smartMost, enabled = j.smart, why = tr("Switch Smart fade on to set it.")) { set(s.copy(joins = j.copy(smartMost = it))) }
    ChoiceRow(tr("Loudness levelling"), null, s.levelling, listOf(tr("By track"), tr("By album"), tr("Off"))) { set(s.copy(levelling = it)) }
    NumberRow(tr("Levelling preamp"), null, s.preamp, Ranges.Preamp, 1, "dB", default = Outputs.defaults().preamp) { set(s.copy(preamp = it)) }
    SwitchRow(tr("Equalizer"), s.eqOn) { set(s.copy(eqOn = it)) }
    ActionRow(tr("Equalizer bands"), tr("Gives this output the bands the equalizer shows now."), tr("Use the current ones") to { set(s.copy(eqGains = Settings.eqGains.toList(), eqOn = true)) })
}

/** The icon of what an output is (the same as Settings > Playback > Outputs). */
fun outputGlyph(kind: OutputKind) = when (kind) {
    OutputKind.Speaker -> Ph.SPEAKER_HIFI
    OutputKind.Earphones -> Ph.HEADPHONES
    OutputKind.Headset -> Ph.HEADSET
    OutputKind.Call -> Ph.EAR
}

@Composable
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
fun OutputSheet() {
    val context = LocalContext.current
    val close = { Outputs.sheet.value = false }
    LaunchedEffect(Unit) { Outputs.look(context) }
    androidx.compose.material3.ModalBottomSheet(onDismissRequest = close, containerColor = Se.Overlay, shape = sheetShape(), dragHandle = null) {
        SheetBars()
        Column(Modifier.fillMaxWidth().background(Se.Overlay).edge(Se.Strong, top = true).heightIn(max = Se.Size.SheetMax).verticalScroll(rememberScrollState()).padding(vertical = Se.xs)) {
            Column(Modifier.padding(horizontal = Se.m, vertical = Se.xs)) {
                Text(tr("Sound output"), style = Se.Body.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Bold))
            }
            Spacer(Modifier.fillMaxWidth().height(Se.Size.Hairline).background(Se.Line))
            val outputs = Outputs.all.value.filterKeys { it in Outputs.here.value }
            if (outputs.isEmpty()) Text(tr("Looking for your outputs…"), style = Se.Caption.copy(color = Se.Secondary), modifier = Modifier.padding(horizontal = Se.m, vertical = Se.s))
            outputs.forEach { (id, out) ->
                val current = id == Outputs.current.value
                Row(Modifier.fillMaxWidth().heightIn(min = Se.Target).clickable { close(); Outputs.choose(context, id) }.padding(horizontal = Se.m, vertical = Se.xs), verticalAlignment = Alignment.CenterVertically) {
                    Icon(outputGlyph(out.kind), if (current) Se.Accent else Se.Secondary, Se.Size.MenuIcon)
                    Spacer(Modifier.width(Se.s))
                    Column(Modifier.weight(1f)) {
                        Text(out.name, style = Se.Body, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
                        if (id == Outputs.system.value) Text(tr("System’s choice"), style = Se.Caption)
                        if (out.kind == OutputKind.Call) Text(Outputs.callWarning(), style = Se.Caption)
                    }
                    if (current) Icon(Ph.CHECK, Se.Accent, Se.Size.MenuIcon)
                }
            }
            Spacer(Modifier.fillMaxWidth().height(Se.Size.Hairline).background(Se.Line))
            // The remark starts in the words' column of the rows it is about.
            Text(tr("Only Vizamba’s sound moves. The system keeps its own choice."), style = Se.Caption.copy(color = Se.Secondary), modifier = Modifier.padding(start = Se.m + Se.Size.MenuIcon + Se.s, end = Se.m, top = Se.s, bottom = Se.xxs))
        }
    }
}
