package com.vizamba.app

import android.Manifest
import android.content.pm.PackageManager
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import java.util.concurrent.Executors

/** A login read from a code the desktop showed (Settings > Server > QR code for your phone): server, user, password and, when it was asked for, the Activity service. */
data class ScannedLogin(val server: String, val user: String, val password: String, val activity: String?)

/** What the code holds: `vizamba://connect?server=...&user=...&password=...&activity=...` (null when it is something else). */
fun parseLogin(text: String?): ScannedLogin? {
    val uri = runCatching { Uri.parse(text ?: return null) }.getOrNull() ?: return null
    // "soundera" is the program's earlier name: a computer not yet updated shows codes with it.
    if (uri.scheme !in setOf("vizamba", "soundera") || uri.host != "connect") return null
    val server = uri.getQueryParameter("server")?.trim().orEmpty()
    val user = uri.getQueryParameter("user").orEmpty()
    val password = uri.getQueryParameter("password").orEmpty()
    if (server.isEmpty() || user.isEmpty() || password.isEmpty()) return null
    return ScannedLogin(server, user, password, uri.getQueryParameter("activity")?.trim()?.takeIf { it.isNotEmpty() })
}

/** Lets one code through: frames go on being read until the scanner is gone. */
class ScanGate {
    private var taken = false
    fun take(): Boolean = !taken.also { taken = true }
}

/** A login that arrived as a link (the phone's camera, a message) waits here for the first screen to take it. */
object Launch2 { val login = mutableStateOf<ScannedLogin?>(null) }

@Composable
fun QrScanner(onFound: (ScannedLogin) -> Unit, onClose: () -> Unit, onPair: ((String) -> Unit)? = null) {
    val context = LocalContext.current
    var granted by remember { mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) }
    var asked by remember { mutableStateOf(false) }
    // Refused for good (twice, or "don't ask again"): Android shows no dialog any more, only its settings can allow it.
    var blocked by remember { mutableStateOf(false) }
    // 0 nothing yet, 1 a code that is not a login, 2 a code that signs a computer in (needs a phone that is signed in)
    var other by remember { mutableStateOf(0) }
    // A code that is not for us does not close the gate: the camera can be aimed again.
    val gate = remember { ScanGate() }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        granted = it
        asked = true
        val screen = context as? android.app.Activity
        blocked = !it && screen != null && !screen.shouldShowRequestPermissionRationale(Manifest.permission.CAMERA)
    }
    androidx.compose.runtime.LaunchedEffect(Unit) { if (!granted) ask.launch(Manifest.permission.CAMERA) }
    // Back from Android's settings, where the camera may have been allowed.
    val owner = LocalLifecycleOwner.current
    DisposableEffect(owner) {
        val look = LifecycleEventObserver { _, event -> if (event == Lifecycle.Event.ON_RESUME) granted = ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED }
        owner.lifecycle.addObserver(look)
        onDispose { owner.lifecycle.removeObserver(look) }
    }
    Box(Modifier.fillMaxSize().background(Se.Base)) {
        if (granted) {
            CameraPreview { text ->
                if (text.startsWith("vizamba://pair") || text.startsWith("soundera://pair")) { if (onPair == null) other = 2 else if (gate.take()) onPair(text) }
                else parseLogin(text)?.let { if (gate.take()) onFound(it) } ?: run { other = 1 }
            }
            // The frame: the code goes inside it.
            Box(Modifier.align(Alignment.Center).fillMaxWidth(0.7f).widthIn(max = Se.Size.CodeFrame).aspectRatio(1f).border(Se.Size.Rail, Se.Accent))
        } else {
            Column(Modifier.align(Alignment.Center)) {
                EmptyState(Ph.SEARCH, tr("The camera is needed to read the code"), tr("Vizamba uses it only on this screen to read the code from your computer. Nothing it sees is kept or sent."), (if (blocked) tr("Open app settings") else if (asked) tr("Ask again") else tr("Allow the camera")) to { if (blocked) openAppSettings(context) else ask.launch(Manifest.permission.CAMERA) })
            }
        }
        // The words keep off the system's bars and a cutout, also with the phone on its side.
        Column(Modifier.fillMaxWidth().background(Se.Base.copy(alpha = Se.Tint.Fill)).windowInsetsPadding(WindowInsets.systemBars.union(WindowInsets.displayCutout).only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))) {
            Header(tr("Scan the code"), onClose)
            Text(
                when (other) {
                    1 -> tr("That code is not a Vizamba login. On your computer: Settings > Server > QR code for your phone.")
                    2 -> tr("That code signs a computer in. Sign in on this phone first, then scan it from Profile > Settings > Server.")
                    else -> if (onPair != null) tr("Scan the code the computer shows when it asks to sign in with a phone.") else tr("On your computer open Settings > Server and press QR CODE FOR YOUR PHONE, then hold this camera over it.")
                },
                style = Se.Body.copy(color = Se.Secondary), modifier = Modifier.padding(start = Se.m, end = Se.m, bottom = Se.s),
            )
        }
    }
}

@Composable
private fun CameraPreview(onText: (String) -> Unit) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val executor = remember { Executors.newSingleThreadExecutor() }
    val reader = remember { MultiFormatReader().apply { setHints(mapOf(DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE), DecodeHintType.TRY_HARDER to true)) } }
    // A texture view (not the default surface) so the picture is drawn in step with the rest of the screen and the frame over it.
    val preview = remember { PreviewView(context).apply { implementationMode = PreviewView.ImplementationMode.COMPATIBLE } }
    DisposableEffect(owner) {
        val future = ProcessCameraProvider.getInstance(context)
        // The scanner may be closed before the camera is ready: it must not be switched on after that.
        var gone = false
        future.addListener({
            if (gone) return@addListener
            val provider = future.get()
            val use = Preview.Builder().build().also { it.setSurfaceProvider(preview.surfaceProvider) }
            val analysis = ImageAnalysis.Builder().setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST).build()
            analysis.setAnalyzer(executor) { image ->
                try {
                    // The brightness plane is all a code needs.
                    val plane = image.planes[0]
                    val bytes = ByteArray(plane.buffer.remaining()).also { plane.buffer.get(it) }
                    val source = PlanarYUVLuminanceSource(bytes, plane.rowStride, image.height, 0, 0, image.width.coerceAtMost(plane.rowStride), image.height, false)
                    val found = runCatching { reader.decodeWithState(BinaryBitmap(HybridBinarizer(source))) }.getOrNull()
                    reader.reset()
                    if (found != null) ContextCompat.getMainExecutor(context).execute { onText(found.text) }
                } finally {
                    image.close()
                }
            }
            runCatching { provider.unbindAll(); provider.bindToLifecycle(owner, CameraSelector.DEFAULT_BACK_CAMERA, use, analysis) }
        }, ContextCompat.getMainExecutor(context))
        onDispose { gone = true; runCatching { if (future.isDone) future.get().unbindAll() }; executor.shutdown() }
    }
    AndroidView({ preview }, Modifier.fillMaxSize())
}
