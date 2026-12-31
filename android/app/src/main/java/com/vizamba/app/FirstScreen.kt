package com.vizamba.app

import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import kotlinx.coroutines.launch

@Composable
fun SetupScreen(saved: Login?, error: String, busy: Boolean, onFolder: (Uri) -> Unit, onLater: () -> Unit, onConnect: (Login) -> Unit) {
    val draft = rememberLoginDraft(saved)
    var scanning by remember { mutableStateOf(false) }
    // A code that was scanned here, or by the phone's camera (which opened the app).
    val take: (ScannedLogin) -> Unit = { takeScanned(draft, it); scanning = false }
    LaunchedEffect(Launch2.login.value) { Launch2.login.value?.let { take(it); Launch2.login.value = null } }
    BackHandler(enabled = scanning) { scanning = false }
    // The server type and TEST come once a connect has failed, and stay while it is tried again.
    var failed by rememberSaveable { mutableStateOf(error.isNotEmpty()) }
    LaunchedEffect(error) { if (error.isNotEmpty()) failed = true }
    val folder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri -> if (uri != null) onFolder(uri) }
    if (scanning) { QrScanner(onFound = take, onClose = { scanning = false }); return }
    Box(Modifier.fillMaxSize()) {
        // No cover has given a colour yet, so this is the theme's own.
        HeadWash(Se.Accent, 0) { 0 }
        Column(Modifier.fillMaxSize().imePadding().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.Center) {
            Column(Modifier.widthIn(max = Se.Size.Form + Se.m * 2).fillMaxWidth().align(Alignment.CenterHorizontally).padding(horizontal = Se.m, vertical = Se.l)) {
                Wordmark(Modifier.height(Se.Size.SetupLogo))
                Text(tr("Connect to your music server to get started."), style = Se.Body.copy(color = Se.Secondary), modifier = Modifier.padding(top = Se.s))
                Spacer(Modifier.height(Se.l))
                LoginBox(draft, saved, busy, failed, onConnect)
                LoginRemarks(draft, saved, error, failed, busy)
                Spacer(Modifier.height(Se.l))
                SectionLabel(tr("Other ways in"))
                Spacer(Modifier.height(Se.xxs))
                WaysIn({ scanning = true }) { folder.launch(null) }
                QuietButton(tr("I'll add a server later"), modifier = Modifier.fillMaxWidth().padding(vertical = Se.s), onClick = onLater)
                Text(tr("Works with Navidrome, other OpenSubsonic servers and Jellyfin. The password is kept in your phone's encrypted storage, not in a file."), style = Se.Caption)
            }
        }
    }
}

@Composable
private fun LoginBox(draft: LoginDraft, saved: Login?, busy: Boolean, more: Boolean, onConnect: (Login) -> Unit) {
    val context = LocalContext.current
    val password = passwordFor(draft.password, draft.url, draft.user, saved)
    val connect = {
        linkedActivity(draft.code, draft.url, draft.user, draft.password)?.let { Settings.setActivity(context, it, Settings.onlineActivity.value) }
        onConnect(Login(draft.url.trim(), draft.user.trim(), password, draft.kind))
    }
    // Connect is never a dead button: while something is missing it leads to the first empty line.
    val (address, user, secret) = remember { List(3) { FocusRequester() } }
    val press = {
        when {
            busy -> Unit
            draft.url.isBlank() -> address.requestFocus()
            draft.user.isBlank() -> user.requestFocus()
            password.isEmpty() -> secret.requestFocus()
            else -> connect()
        }
    }
    // On the gradient the box has a ground of its own, so what is typed always reads.
    Column(Modifier.fillMaxWidth().background(Se.Base, coverShape(Se.Size.CoverLarge)).songCard()) {
        BoxField(tr("Server address"), draft.url, KeyboardType.Uri, address, placeholder = "https://music.example.com") { draft.url = it }
        Hairline()
        BoxField(tr("User name"), draft.user, KeyboardType.Text, user) { draft.user = it }
        Hairline()
        BoxField(tr("Password"), draft.password, KeyboardType.Password, secret, hidden = true, onGo = press) { draft.password = it }
        if (more) {
            Hairline()
            KindField(draft)
        }
        ConnectFoot(busy, press)
    }
}

/** A line of the login box: its name over what is typed. The whole line takes the finger. */
@Composable
private fun BoxField(label: String, value: String, keyboard: KeyboardType, focus: FocusRequester, hidden: Boolean = false, placeholder: String = "", onGo: (() -> Unit)? = null, onChange: (String) -> Unit) {
    var focused by remember { mutableStateOf(false) }
    val words = Se.Body.copy(fontWeight = FontWeight.Bold)
    BasicTextField(
        value = value,
        onValueChange = onChange,
        singleLine = true,
        textStyle = words,
        cursorBrush = SolidColor(Se.Accent),
        // Kept as typed: no capital put at its start, no word put right.
        keyboardOptions = KeyboardOptions(keyboardType = keyboard, capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false, imeAction = if (onGo != null) ImeAction.Go else ImeAction.Next),
        keyboardActions = KeyboardActions(onGo = { onGo?.invoke() }),
        visualTransformation = if (hidden) PasswordVisualTransformation() else VisualTransformation.None,
        modifier = Modifier.fillMaxWidth().focusRequester(focus).onFocusChanged { focused = it.isFocused }.then(if (focused) Modifier.background(Se.Accent.copy(alpha = Se.Tint.Current)) else Modifier),
        decorationBox = { inner ->
            Column(Modifier.fillMaxWidth().heightIn(min = Se.Size.SongRow).padding(horizontal = Se.m, vertical = Se.s), verticalArrangement = Arrangement.spacedBy(Se.xxs)) {
                Text(label, style = Se.Caption.copy(color = if (focused) Se.Accent else Se.Secondary))
                Box {
                    if (value.isEmpty() && placeholder.isNotEmpty()) Text(placeholder, style = words.copy(color = Se.Secondary, fontWeight = FontWeight.Normal), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    inner()
                }
            }
        },
    )
}

/** The server type as a line of the box: what is chosen, and a press opens the choices. */
@Composable
private fun KindField(draft: LoginDraft) {
    val kinds = listOf("" to tr("Find out when connecting"), "subsonic" to tr("Navidrome or another Subsonic server"), "jellyfin" to "Jellyfin")
    var open by remember { mutableStateOf(false) }
    Box {
        Row(
            Modifier.fillMaxWidth().clickable(role = Role.DropdownList) { open = true }.heightIn(min = Se.Size.SongRow).padding(horizontal = Se.m, vertical = Se.s),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs),
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Se.xxs)) {
                Text(tr("Server type"), style = Se.Caption)
                Text((kinds.firstOrNull { it.first == draft.kind } ?: kinds[0]).second, style = Se.Body.copy(fontWeight = FontWeight.Bold))
            }
            Icon(Ph.CARET_DOWN, Se.Secondary, Se.Size.IconS)
        }
        SeMenu(open, { open = false }) {
            kinds.forEach { (code, label) ->
                androidx.compose.material3.DropdownMenuItem(text = { Text(label, style = Se.Body.copy(color = if (code == draft.kind) Se.Accent else Se.Primary)) }, onClick = { open = false; draft.kind = code })
            }
        }
    }
}

/** Connect, as the coloured foot of the box. */
@Composable
private fun ConnectFoot(busy: Boolean, press: () -> Unit) {
    val inks = boxInksOf(Se.Accent)
    OnBox(inks) {
        Row(
            Modifier.fillMaxWidth().nameBoxFill(inks).clickable(enabled = !busy, role = Role.Button, onClick = press).heightIn(min = Se.Size.SongRow).padding(horizontal = Se.m, vertical = Se.s),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(if (busy) tr("Connecting…") else tr("Connect"), style = Se.Subtitle.copy(color = inks.words, fontWeight = FontWeight.Bold), modifier = Modifier.weight(1f))
            if (!busy) Icon(Ph.ARROW_RIGHT, inks.words)
        }
    }
}

/** The other ways in, as two equal cards: a code from the computer and the phone's own music. */
@Composable
private fun WaysIn(scan: () -> Unit, folder: () -> Unit) {
    if (stacks()) Column(verticalArrangement = Arrangement.spacedBy(Se.s)) {
        WayIn(Ph.QR_CODE, tr("Scan a code"), tr("From your computer"), Modifier.fillMaxWidth(), scan)
        WayIn(Ph.FOLDER_OPEN, tr("Music folder"), tr("Files on this phone"), Modifier.fillMaxWidth(), folder)
    } else Row(Modifier.height(IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(Se.s)) {
        WayIn(Ph.QR_CODE, tr("Scan a code"), tr("From your computer"), Modifier.weight(1f).fillMaxHeight(), scan)
        WayIn(Ph.FOLDER_OPEN, tr("Music folder"), tr("Files on this phone"), Modifier.weight(1f).fillMaxHeight(), folder)
    }
}

@Composable
private fun WayIn(glyph: Char, title: String, line: String, modifier: Modifier, go: () -> Unit) {
    Column(modifier.background(Se.Base, coverShape(Se.Size.CoverLarge)).songCard().clickable(role = Role.Button, onClick = go).padding(Se.m)) {
        Icon(glyph, Se.Primary, Se.Size.IconL)
        Text(title, style = Se.Body.copy(fontWeight = FontWeight.Bold), modifier = Modifier.padding(top = Se.s))
        Text(line, style = Se.Caption)
    }
}

/** What is said about what was typed, under the box: a warning for plain http over the internet, why connecting did not work, and TEST. */
@Composable
private fun LoginRemarks(draft: LoginDraft, saved: Login?, error: String, failed: Boolean, busy: Boolean) {
    val scope = rememberCoroutineScope()
    val own = error.isNotEmpty() && error != ReachTest.connectWords
    Column(Modifier.padding(top = Se.s), verticalArrangement = Arrangement.spacedBy(Se.s)) {
        if (failed) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.s)) {
            Box(Modifier.weight(1f)) { if (own) Remark(error) else ReachResult(draft.url) }
            WordsButton(testWords(ReachTest.testing.value), enabled = !busy && !ReachTest.testing.value && draft.url.isNotBlank()) {
                scope.launch { ReachTest.run(draft.url.trim(), draft.user.trim(), passwordFor(draft.password, draft.url, draft.user, saved)) }
            }
        }
        if (exposedPlainHttp(draft.url)) Remark(tr("Careful: this address is http, not https. Everything, including the login's token, can be read on the way. Use https unless the server is on your own network."))
        // What a try found already says where the address works.
        if (ReachTest.report.value?.first != draft.url.trim()) ReachLine(draft.url)
    }
}

/** What went wrong or needs care, with its sign. */
@Composable
private fun Remark(words: String) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
        Icon(Ph.WARNING, Se.Accent, Se.Size.IconM)
        Text(words, style = Se.Caption, modifier = Modifier.weight(1f))
    }
}

/** The hairline between two lines of a box. */
@Composable
private fun Hairline() = Box(Modifier.fillMaxWidth().height(Se.Size.Hairline).background(Se.Primary.copy(alpha = Se.Tint.EdgeOff)))

/** Is this address plain `http://` to a machine that is not on the user's own network? (Then the login's token can be read on the way.) */
private fun exposedPlainHttp(address: String): Boolean {
    val typed = address.trim()
    if (!typed.startsWith("http://", ignoreCase = true)) return false
    val host = typed.substring(7).substringBefore('/').substringBefore(':').substringAfterLast('@').lowercase()
    if (host.isEmpty() || host == "localhost" || '.' !in host || host.endsWith(".local") || host.endsWith(".lan") || host.endsWith(".home.arpa")) return false
    val p = host.split('.').mapNotNull { it.toIntOrNull() }
    if (p.size == 4) { if (p[0] == 10 || p[0] == 127 || (p[0] == 192 && p[1] == 168) || (p[0] == 172 && p[1] in 16..31) || (p[0] == 169 && p[1] == 254)) return false }
    return true
}
