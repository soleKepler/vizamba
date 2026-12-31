package com.vizamba.app

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.PowerManager
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver

/**
 * While Android saves battery on Vizamba, a line saying so; a tap says what that can stop and leads to the app's own system settings page
 * (Google Play restricts asking for the exemption directly). Looked at again whenever the app comes back to the front.
 */
@Composable
fun BatteryNotice() {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    fun optimised() = !context.getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(context.packageName)
    var on by remember { mutableStateOf(optimised()) }
    DisposableEffect(owner) {
        val look = LifecycleEventObserver { _, event -> if (event == Lifecycle.Event.ON_RESUME) on = optimised() }
        owner.lifecycle.addObserver(look)
        onDispose { owner.lifecycle.removeObserver(look) }
    }
    if (!on) return
    var asked by remember { mutableStateOf(false) }
    Boxed(Modifier.apart(), strong = true) { LinkRow(Ph.WARNING, tr("Android is saving battery"), tr("It can stop music in the background."), lead = true) { asked = true } }
    if (asked) ConfirmDialog(
        tr("Android is saving battery on Vizamba"), "It can stop music in the background, stop playback from starting when headphones or Bluetooth connect, and limit Android Auto. Under Battery, choose Unrestricted.",
        "Open app settings", { asked = false }, cancel = "Not now", icon = Ph.WARNING,
    ) { asked = false; openAppSettings(context) }
}

/** Vizamba's own page in Android's settings. */
fun openAppSettings(context: Context) {
    runCatching { context.startActivity(Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${context.packageName}")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
}
