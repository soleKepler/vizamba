package com.vizamba.app

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext

/** The page of earlier versions: the changelog's "Previous versions" opens this address and no other. */
const val RELEASES_PAGE = "https://github.com/soleKepler/vizamba/releases"

class ChangeGroup(val name: String, val items: List<String>)

class Version(val title: String, val groups: List<ChangeGroup>)

/** The newest version of a changelog file: `## title`, `### group`, `- change` lines. */
fun newestVersion(text: String): Version? {
    var title: String? = null
    val groups = mutableListOf<Pair<String, MutableList<String>>>()
    for (line in text.lineSequence()) {
        when {
            line.startsWith("## ") -> { if (title != null) break; title = line.removePrefix("## ").trim() }
            title == null -> {}
            line.startsWith("### ") -> groups.add(line.removePrefix("### ").trim() to mutableListOf())
            line.startsWith("- ") -> groups.lastOrNull()?.second?.add(line.removePrefix("- ").trim())
        }
    }
    return title?.let { t -> Version(t, groups.map { ChangeGroup(it.first, it.second) }) }
}

/** The newest version in the app's language, or in English where that language does not say all of it. */
private fun readNewest(context: Context): Version? {
    fun read(name: String) = runCatching { context.assets.open("changelog/$name.md").bufferedReader().use { newestVersion(it.readText()) } }.getOrNull()
    val english = read("en") ?: return null
    val own = read(I18n.language.takeIf { it != "en" } ?: return english) ?: return english
    val complete = own.title.substringBefore(" · ") == english.title.substringBefore(" · ") && own.groups.size == english.groups.size && own.groups.zip(english.groups).all { (a, b) -> a.items.size == b.items.size }
    return if (complete) Version(english.title, own.groups) else english
}

/** Settings > Changelog: what is new in the newest version; earlier ones are on the releases page. */
@Composable
fun ChangelogPage(back: () -> Unit) {
    val context = LocalContext.current
    val newest = remember(I18n.language) { readNewest(context) }
    SettingsPage(
        tr("Changelog"), back,
        action = { IconButton(Ph.ARROW_SQUARE_OUT, tr("Previous versions"), Se.Secondary) { Links.ask(RELEASES_PAGE) } },
    ) {
        if (newest == null) return@SettingsPage
        Text(if (newest.title == "Next release") trf("Vizamba {0}", Updater.currentVersion(context)) else newest.title, style = Se.Subtitle, modifier = Modifier.apart())
        newest.groups.forEach { group ->
            GroupLabel(group.name)
            Column(verticalArrangement = Arrangement.spacedBy(Se.xs)) {
                group.items.forEach { item ->
                    Row {
                        Text("•", style = Se.Body.copy(color = Se.Muted), modifier = Modifier.width(Se.m))
                        Text(item, style = Se.Body)
                    }
                }
            }
        }
    }
}
