package com.vizamba.app

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities

/** Is the connection metered (mobile data)? With "Wi-Fi only" on, offline downloads and the cover fetch wait for a free connection. */
object Net {
    @Volatile var metered = false
        set(value) { field = value; meteredState.value = value }
    /** The same, as state, so what shows "waiting for Wi-Fi" follows the connection. */
    val meteredState = androidx.compose.runtime.mutableStateOf(false)
    private var registered = false

    fun start(context: Context) {
        if (registered) return
        registered = true
        val manager = context.getSystemService(ConnectivityManager::class.java) ?: return
        // The callbacks report later: what is connected now is read at once, so that nothing is fetched on mobile data before
        // they do. With no connection nothing counts as free.
        val current = manager.getNetworkCapabilities(manager.activeNetwork)
        mainMetered = current?.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) != true
        vpn = current?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true
        changed()
        manager.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
            override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                mainMetered = !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
                vpn = caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
                changed()
            }
        })
        // Any Wi-Fi around, also one that is not the connection in use (for "only the main connection counts" off).
        val wifiRequest = android.net.NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_WIFI).addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED).build()
        manager.registerNetworkCallback(wifiRequest, object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) { wifi.add(network); changed() }
            override fun onLost(network: Network) { wifi.remove(network); changed() }
        })
    }

    private var mainMetered = false
    private var vpn = false
    private val wifi = java.util.Collections.synchronizedSet(mutableSetOf<Network>())

    /** The connection, or a setting about it, changed. */
    fun changed() {
        val now = if (vpn && OfflinePrefs.vpnIsMobile.value) true else mainMetered && (OfflinePrefs.now.value.mainOnly || wifi.isEmpty())
        val differs = now != metered
        metered = now
        runCatching { apply() }
        // The streaming quality follows the connection.
        if (differs) {
            PlaybackPrefs.applyEngine()
            CoverRounds.again()
        }
    }

    /** Tells the engine whether kept items may download now. */
    fun apply() {
        Native.cache("hold", if (Upkeep.paused.value || metered && Settings.wifiOnly.value) 1 else 0)
    }

    fun mayDownload() = !(meteredState.value && Settings.wifiOnly.value)
}
