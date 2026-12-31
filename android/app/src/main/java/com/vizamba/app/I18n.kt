package com.vizamba.app

import java.util.Locale

object I18n {
    // Both are state, so every text on screen is written again when the language changes (no restart, nothing typed is lost).
    private val table = androidx.compose.runtime.mutableStateOf<Map<String, String>>(emptyMap())
    private val current = androidx.compose.runtime.mutableStateOf("en")
    val language: String get() = current.value

    /** What the user chose: "" = the phone's language, else "en", "tr" or "es". */
    fun choice(context: android.content.Context): String = context.getSharedPreferences("settings", android.content.Context.MODE_PRIVATE).getString("language", "") ?: ""

    fun load(context: android.content.Context) {
        val chosen = choice(context)
        val code = chosen.ifEmpty { Locale.getDefault().language }
        val language = if (code == "tr" || code == "es") code else "en"
        current.value = language
        table.value = if (language == "en") emptyMap() else runCatching {
            context.assets.open("i18n/$language.tsv").bufferedReader().useLines { lines ->
                lines.filter { it.isNotBlank() && '\t' in it }.associate { it.substringBefore('\t') to it.substringAfter('\t').replace("\\n", "\n") }
            }
        }.getOrDefault(emptyMap())
    }

    fun choose(context: android.content.Context, code: String) {
        context.getSharedPreferences("settings", android.content.Context.MODE_PRIVATE).edit().putString("language", code).apply()
        load(context)
    }

    fun tr(text: String): String = table.value[text] ?: text
}

/** Capitals in the user's language: Turkish writes i as İ and ı as I, which the default rules do not (the desktop's `i18n::upper`). */
fun String.upper(): String = if (I18n.language == "tr") uppercase(Locale.forLanguageTag("tr")) else uppercase()

/** The text of the interface in the user's language. */
fun tr(text: String): String = I18n.tr(text)

/** The same with a changing part: `trf("Block {0}?", name)` ({0}, {1}... stand for the arguments). */
fun trf(text: String, vararg args: Any?): String {
    var out = I18n.tr(text)
    args.forEachIndexed { i, a -> out = out.replace("{$i}", a.toString()) }
    return out
}

/** A number as it is read: long ones in groups, the way the language writes them (12,345 · 12.345). */
fun grouped(n: Int, language: String = I18n.language): String =
    java.text.NumberFormat.getIntegerInstance(if (language == "en") Locale.US else Locale.forLanguageTag("$language-${language.uppercase(Locale.US)}")).format(n.toLong())

/** "1 song", "3 songs" in the user's language. */
fun count(n: Int, noun: String): String = when (I18n.language) {
    "tr" -> "${grouped(n)} ${tr(noun)}"
    "es" -> "${grouped(n)} ${if (n == 1) tr(noun) else tr(noun + "s")}"
    else -> if (n == 1) "1 $noun" else "${grouped(n)} ${noun}s"
}
