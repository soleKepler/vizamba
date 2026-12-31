package com.vizamba.app

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** Where an address is. */
enum class AddressPlace { ThisDevice, HomeNetwork, Vpn, Internet }

/** What kind of address was typed: where it is, and whether it is `https`. */
data class AddressKind(val place: AddressPlace, val secure: Boolean)

/** What to tell the user about an address. */
enum class Advice { None, AwayFromHome, AwayFromHomeAndPlain, Unencrypted }

private fun v4(host: String): List<Int>? = host.split('.').map { it.toIntOrNull() ?: return null }.takeIf { it.size == 4 && it.all { n -> n in 0..255 } }

private fun placeOfName(host: String): AddressPlace {
    val name = host.trimEnd('.')
    return when {
        name == "localhost" || name.endsWith(".localhost") -> AddressPlace.ThisDevice
        name.endsWith(".ts.net") -> AddressPlace.Vpn
        name.endsWith(".local") || name.endsWith(".lan") || name.endsWith(".home.arpa") || name.endsWith(".internal") || name.endsWith(".home") || '.' !in name -> AddressPlace.HomeNetwork
        else -> AddressPlace.Internet
    }
}

/** Reads what was typed in the address field (no scheme means https); null when it is not an address at all. */
fun classifyAddress(typed: String): AddressKind? {
    val text = typed.trim()
    if (text.isEmpty()) return null
    val scheme = if ("://" in text) text.substringBefore("://").lowercase() else "https"
    if (scheme != "http" && scheme != "https") return null
    val rest = if ("://" in text) text.substringAfter("://") else text
    val authority = rest.substringBefore('/').substringBefore('?').substringBefore('#').substringAfterLast('@')
    val host = (if (authority.startsWith("[")) authority.substringAfter('[').substringBefore(']') else authority.substringBefore(':')).lowercase()
    if (host.isEmpty() || host.any { !(it.isLetterOrDigit() || it in ".-:_") }) return null
    val place = when {
        ':' in host -> {
            val first = host.substringBefore(':').toIntOrNull(16) ?: 0
            when {
                host == "::1" || host == "::" -> AddressPlace.ThisDevice
                first == 0xfd7a -> AddressPlace.Vpn
                (first and 0xfe00) == 0xfc00 || (first and 0xffc0) == 0xfe80 -> AddressPlace.HomeNetwork
                else -> AddressPlace.Internet
            }
        }
        v4(host) != null -> {
            val (a, b) = v4(host)!!
            when {
                a == 127 || a == 0 -> AddressPlace.ThisDevice
                a == 100 && b in 64..127 -> AddressPlace.Vpn
                a == 10 || (a == 192 && b == 168) || (a == 172 && b in 16..31) || (a == 169 && b == 254) -> AddressPlace.HomeNetwork
                else -> AddressPlace.Internet
            }
        }
        else -> placeOfName(host)
    }
    return AddressKind(place, scheme == "https")
}

fun adviceOf(kind: AddressKind): Advice = when {
    (kind.place == AddressPlace.ThisDevice || kind.place == AddressPlace.HomeNetwork) && kind.secure -> Advice.AwayFromHome
    kind.place == AddressPlace.ThisDevice || kind.place == AddressPlace.HomeNetwork -> Advice.AwayFromHomeAndPlain
    kind.place == AddressPlace.Internet && !kind.secure -> Advice.Unencrypted
    else -> Advice.None
}

fun adviceFor(typed: String): Advice = classifyAddress(typed)?.let(::adviceOf) ?: Advice.None

/** The one muted line about an address that only works at home (none for one that works from anywhere; plain http on the internet has its own warning). */
fun adviceWords(advice: Advice): String? = when (advice) {
    Advice.AwayFromHome -> tr("This address only works at home. To listen away from home, use a VPN such as Tailscale, or reach your server over HTTPS.")
    Advice.AwayFromHomeAndPlain -> tr("This address only works at home, and it is not encrypted. To listen away from home, use a VPN such as Tailscale, or reach your server over HTTPS.")
    Advice.None, Advice.Unencrypted -> null
}

/** What a test found (`code` as the core names it), in words. `advice` is for the address that was tried. */
fun findingWords(found: JSONObject, advice: Advice): String {
    val homeOnly = advice == Advice.AwayFromHome || advice == Advice.AwayFromHomeAndPlain
    return when (found.optString("code")) {
        "reached" -> trf("Reached {0} in {1} ms, and the login works.", "${found.optString("server")} ${found.optString("version")}".trim(), found.optLong("millis"))
        "wrong-login" -> tr("Reached the server, but it does not accept this user name and password.")
        "server-says" -> trf("The server answered, but said: {0}", found.optString("words"))
        "not-a-music-server" -> tr("Something answered, but it is not a music server. Check the address: it may need a path such as /navidrome.")
        "http-status" -> trf("The web server answered with the error {0}. Check the address: it may need a path such as /navidrome.", found.optInt("status"))
        "unreachable" -> if (homeOnly) tr("Nothing answered at this address. It only works on your home network: are you on it? Away from home you need a VPN such as Tailscale.") else tr("Nothing answered at this address. Check the address, and that the server is running.")
        "timed-out" -> if (homeOnly) tr("The server did not answer in time. This address only works on your home network: are you on it? Away from home you need a VPN such as Tailscale.") else tr("The server did not answer in time. Check the address, and that the server is running.")
        "certificate" -> tr("The server answered, but its certificate is not trusted (it may be expired, self-signed or for another name).")
        "bad-address" -> trf("This address cannot be used: {0}", found.optString("words"))
        else -> trf("Could not reach the server: {0}", found.optString("words"))
    }
}

/** Why a sync failed, in words. A finding (JSON) is worded as Test would, but a web error says nothing about the address's
 *  path, which has worked before; anything else is the reason itself. */
fun syncProblem(problem: String, address: String): String {
    val found = runCatching { JSONObject(problem) }.getOrNull() ?: return tr(problem)
    return if (found.optString("code") == "http-status") trf("The web server answered with the error {0}.", found.optInt("status")) else findingWords(found, adviceFor(address))
}

/** What the last test found, and for which address: a changed address does not show it. */
object ReachTest {
    val testing = mutableStateOf(false)
    val report = mutableStateOf<Pair<String, JSONObject>?>(null)
    /** The words of a failed Connect, which the result's line shows: they are not said a second time above it. */
    var connectWords = ""

    /** A failed Connect says what Test would say, in Test's place (one line, not two). Returns the words. */
    fun failed(address: String, found: JSONObject): String {
        report.value = address.trim() to found
        return findingWords(found, adviceFor(address)).also { connectWords = it }
    }

    /** Asks the server at `address` with this login. Off the main thread for the call. */
    suspend fun run(address: String, user: String, password: String) {
        testing.value = true
        // Also when the page is left while it asks: the button would say "Testing…" and take no press until the app is started again.
        try {
            val found = withContext(Dispatchers.IO) { runCatching { JSONObject(Native.reachTest(address, user, password)) }.getOrElse { JSONObject().put("code", "other").put("words", tr("no answer")) } }
            report.value = address to found
        } finally {
            testing.value = false
        }
    }
}

/** The TEST button's label. */
fun testWords(testing: Boolean) = if (testing) tr("Testing…") else tr("Test")

/** The muted line for an address that only works at home. */
@Composable
fun ReachLine(address: String) {
    adviceWords(adviceFor(address))?.let { Text(it, style = Se.Caption.copy(color = Se.Secondary)) }
}

/** What the last test found, for `address` (nothing for another one). */
@Composable
fun ReachResult(address: String) {
    val (tried, found) = ReachTest.report.value?.takeIf { it.first == address.trim() } ?: return
    val good = found.optString("code") == "reached"
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
        Icon(if (good) Ph.CHECK_CIRCLE else Ph.WARNING, if (good) Se.Accent else Se.Secondary, Se.Size.IconM)
        Text(findingWords(found, adviceFor(tried)), style = Se.Caption.copy(color = Se.Secondary), modifier = Modifier.weight(1f).padding(start = Se.xs))
    }
}
