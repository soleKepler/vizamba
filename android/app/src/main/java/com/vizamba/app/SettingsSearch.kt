package com.vizamba.app

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.text.input.KeyboardType

/** One thing found, and where it is. */
private class SettingHit(val title: String, val category: Category, val page: SubPage?)

private val OnPages: Map<SubPage, List<String>> = mapOf(
    SubPage.Transitions to listOf("Pause between songs", "Fade out and in", "Overlap", "Smart fade", "Longest smart fade"),
    SubPage.SoundQuality to listOf("Loudness levelling", "Levelling preamp", "Streaming quality on Wi-Fi", "Streaming quality on mobile data", "Converted format", "Equalizer"),
    SubPage.AutoActions to listOf("Play when headphones are plugged in", "Play when a Bluetooth device connects", "Pause when the output goes away", "When the output device changes", "Pause when the app is swiped away", "Skipping keeps the pause", "Skipping with Repeat One", "Repeat One after closing", "Ignore remote stop", "Volume autoplay"),
    SubPage.Outputs to listOf("Sound output", "Use the default settings", "Equalizer bands"),
    SubPage.Connection to listOf("Disconnect", "Connect a server"),
    SubPage.OtherSounds to listOf("When another app plays", "Resume afterwards", "At a notification", "Quieter level", "Resume after a call"),
    SubPage.Headset to listOf("One press", "Two presses", "Three presses", "Long press"),
    SubPage.AndroidAuto to listOf("Longest list", "Covers in the car", "Play when the car connects", "Voice requests"),
    SubPage.SignCode to listOf("Sign in a computer", "Include the Activity service"),
    SubPage.Devices to listOf("Show this device to my other devices", "Name of this device"),
    SubPage.LibrarySync to listOf("Sync library", "Sync automatically"),
    SubPage.OfflineFiles to listOf("Download queue", "Pause all", "Retry failed", "Keep favourites offline", "Keep newest albums", "Most space for automatic files", "Keep chosen playlists", "Remove files not played for", "Unused files", "All offline files", "Space used", "Kept offline"),
    SubPage.LocalMusic to listOf("Include local music in your library", "Show the Local label"),
    SubPage.Language to listOf("Language"),
    SubPage.Colour to listOf("Player bar glow", "Glow strength", "Player bar animation", "Moving colour", "Animations", "Page glows", "Home albums", "Under the cover", "Animated covers", "Accent from the cover", "Widget shortcut"),
    SubPage.Themes to listOf("Brightness", "Vizamba", "Elegant", "Playful", "Minimalist", "Brutalist", "Ocean", "Forest", "Sunset", "Neon", "My theme", "New theme", "Background", "Text", "Accent", "Title font", "Body font", "Corners", "Thick borders", "Gradients"),
    SubPage.Activity to listOf("Activity service", "Online activity", "Share my listening for mixes", "Blocked people"),
    SubPage.Lookups to listOf("Biography from your server", "Biography from Wikipedia", "Artist pictures from TheAudioDB", "Lyrics from LRCLIB", "Fill artists from your server", "Then from the internet", "Save lyrics for all songs ahead", "Empty artists"),
    SubPage.Storage to listOf("Where songs are kept", "Space for recently played", "Space for playback", "Recently played songs"),
    SubPage.Downloads to listOf("Quality of saved files", "Downloads at once", "Downloads on Wi-Fi only", "Only the main connection counts"),
    SubPage.Ahead to listOf("Next songs on Wi-Fi", "Next songs on mobile data", "First song of a list you open"),
    SubPage.Images to listOf("Keep covers on this phone", "Medium covers on mobile data", "Original cover in the player"),
    SubPage.Diagnostics to listOf("Detailed logging", "Share a log"),
    SubPage.Network to listOf("A VPN counts as mobile data"),
    SubPage.Cleanup to listOf("Image cache", "Unused files"),
    SubPage.Reset to listOf("Reset all settings"),
)

private val OnCategories: Map<Category, List<String>> = mapOf(
    Category.Library to listOf("Search in lyrics"),
    Category.Screen to listOf("Keep the screen on in the player", "Haptic feedback"),
    Category.Edit to listOf("Bottom bar places", "Library tabs"),
    Category.Updates to listOf("Check for updates", "Download update"),
    Category.Support to listOf("Sponsor on GitHub", "Remind me now and then"),
)

/** Small letters without their accents, so "sarki" finds "Şarkı". */
/** Words as a search compares them: without accents, all small. */
internal fun fold(words: String) = java.text.Normalizer.normalize(words.lowercase(java.util.Locale.ROOT), java.text.Normalizer.Form.NFKD).replace(Regex("\\p{Mn}+"), "").replace('ı', 'i')

private fun search(typed: String): List<SettingHit> {
    val words = fold(typed).split(' ').filter { it.isNotBlank() }
    if (words.isEmpty()) return emptyList()
    // 2: in the name; 1: only with the line under it; 0: not at all.
    fun rank(title: String, line: String) = when {
        words.all { it in fold(title) } -> 2
        words.all { it in fold("$title $line") } -> 1
        else -> 0
    }
    val found = mutableListOf<Pair<Int, SettingHit>>()
    fun offer(title: String, line: String, category: Category, page: SubPage?) {
        val rank = rank(title, line)
        if (rank > 0 && found.none { it.second.title == title && it.second.page == page && it.second.category == category }) found.add(rank to SettingHit(title, category, page))
    }
    settingsCategories().forEach { c ->
        offer(c.title(), c.line(), c, null)
        OnCategories[c]?.forEach { offer(tr(it), "", c, null) }
        SubPage.values().filter { it.category == c }.forEach { s ->
            offer(s.title(), s.line(), c, s)
            OnPages[s]?.forEach { offer(tr(it), "", c, s) }
        }
    }
    return found.sortedByDescending { it.first }.map { it.second }
}

@Composable
fun SettingsSearchField(query: String, onChange: (String) -> Unit) {
    Field("", query, KeyboardType.Text, placeholder = tr("Search settings"), leading = Ph.SEARCH, onClear = { onChange("") }, onChange = onChange)
}

/** What was found, under the category it belongs to (the category with the best match first); a tap goes there. */
@Composable
fun SettingsResults(query: String, clear: () -> Unit, open: (Category, SubPage?) -> Unit) {
    val hits = search(query)
    if (hits.isEmpty()) EmptyState(Ph.SEARCH, tr("No matches"), trf("No setting matches “{0}”.", query.trim()), tr("Clear search") to clear, compact = true)
    Column(verticalArrangement = Arrangement.spacedBy(Se.l)) {
        hits.groupBy { it.category }.forEach { (category, inside) ->
            Column {
                SectionLabel(category.title())
                LinkList {
                    inside.forEach { hit ->
                        val line = if (hit.page != null && hit.page.title() != hit.title) hit.page.title() else ""
                        LinkRow(hit.page?.icon ?: hit.category.icon, hit.title, line) { open(hit.category, hit.page) }
                    }
                }
            }
        }
    }
}
