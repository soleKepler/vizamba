package com.vizamba.app

import android.Manifest
import android.os.Build
import android.os.Bundle
import androidx.compose.ui.graphics.toArgb
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.LaunchedEffect

/** A page a widget asked for ("party", "equalizer"); the app opens on it once and clears it. */
object Launch { val page = androidx.compose.runtime.mutableStateOf<String?>(null) }

class MainActivity : ComponentActivity() {
    override fun onNewIntent(intent: android.content.Intent) {
        super.onNewIntent(intent)
        intent.getStringExtra("open")?.let { Launch.page.value = it }
        if (intent.getBooleanExtra("playSent", false)) Devices.playWhenShown = true
        parseLogin(intent.dataString)?.let { Launch2.login.value = it }
    }

    override fun onResume() {
        super.onResume()
        CoverRounds.again()
        Settings.readSystemScale(this)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        intent?.getStringExtra("open")?.let { Launch.page.value = it }
        if (savedInstanceState == null && intent?.getBooleanExtra("playSent", false) == true) Devices.playWhenShown = true
        parseLogin(intent?.dataString)?.let { Launch2.login.value = it }
        enableEdgeToEdge()
        // Read before anything is drawn: loaded during the first drawing, a light theme left the system's icons white.
        Themes.load(applicationContext)
        Tv.read(applicationContext)
        setContent {
            // The system's bars and the window behind the app follow the theme: dark icons on a light one.
            val theme = Themes.now
            androidx.compose.runtime.SideEffect {
                themedBars(window)
                window.decorView.setBackgroundColor(theme.base.toArgb())
            }
            val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
            val tapNotes = Devices.supported.value && Settings.showDevices.value
            LaunchedEffect(tapNotes) { if (tapNotes && Build.VERSION.SDK_INT >= 33) ask.launch(Manifest.permission.POST_NOTIFICATIONS) }
            val density = androidx.compose.ui.platform.LocalDensity.current
            val tvDensity = if (Tv.on.value) androidx.compose.ui.unit.Density(density.density, density.fontScale * Se.TvText) else density
            androidx.compose.runtime.CompositionLocalProvider(androidx.compose.foundation.LocalIndication provides PressWash, androidx.compose.ui.platform.LocalDensity provides tvDensity) { App() }
        }
    }
}
