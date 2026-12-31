package com.vizamba.app

import android.content.Context
import android.content.SharedPreferences
import android.util.Log
import androidx.security.crypto.EncryptedSharedPreferences
import androidx.security.crypto.MasterKey

/** `kind` is "subsonic" or "jellyfin", or "" when it has not been found out yet (a login from before Jellyfin, or just typed). */
data class Login(val url: String, val user: String, val password: String, val kind: String = "")

object ServerKind {
    val jellyfin = androidx.compose.runtime.mutableStateOf(false)
    fun set(kind: String) { jellyfin.value = kind == "jellyfin" }
}

/** The server login, kept encrypted with a key that never leaves the phone's hardware-backed keystore. */
class Credentials(context: Context) {
    private val app = context.applicationContext

    /** Null without a login, and also while the one that is stored cannot be opened ([locked]). */
    fun load(): Login? = read().onFailure { Log.w("Vizamba", "the stored login cannot be opened: ${it.javaClass.simpleName}") }.getOrNull()

    /**
     * There is a login that cannot be opened now. A phone can lose the key it is sealed with (a system update, a restored
     * phone), or the keystore may only be busy: nothing of that server is forgotten because of it.
     */
    val locked: Boolean get() = read().isFailure

    private fun read(): Result<Login?> = runCatching {
        val prefs = open(app)
        prefs.getString("url", null)?.let { url ->
            Login(url, prefs.getString("user", "") ?: "", prefs.getString("password", "") ?: "", prefs.getString("kind", "") ?: "")
        }
    }

    /** Takes the place of the login that was stored; one that cannot be opened is thrown away only here. */
    fun save(login: Login) {
        runCatching { write(login) }.recoverCatching {
            startAfresh(app)
            write(login)
        }.onFailure { Log.w("Vizamba", "the login could not be stored: ${it.javaClass.simpleName}") }
    }

    private fun write(login: Login) = open(app).edit().putString("url", login.url).putString("user", login.user).putString("password", login.password).putString("kind", login.kind).apply()

    fun clear() {
        runCatching { open(app).edit().clear().apply() }.onFailure { startAfresh(app) }
    }

    private companion object {
        private var opened: SharedPreferences? = null

        @Synchronized
        fun open(context: Context): SharedPreferences = opened ?: EncryptedSharedPreferences.create(
            context,
            "login",
            MasterKey.Builder(context).setKeyScheme(MasterKey.KeyScheme.AES256_GCM).build(),
            EncryptedSharedPreferences.PrefKeyEncryptionScheme.AES256_SIV,
            EncryptedSharedPreferences.PrefValueEncryptionScheme.AES256_GCM,
        ).also { opened = it }

        /** Throws away the sealed login and its key. */
        @Synchronized
        fun startAfresh(context: Context) {
            opened = null
            context.deleteSharedPreferences("login")
            runCatching { java.security.KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.deleteEntry(MasterKey.DEFAULT_MASTER_KEY_ALIAS) }
        }
    }
}
