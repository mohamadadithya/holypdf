package io.github.mohamadadithya.holypdf

import android.content.Context
import android.net.Uri

data class RecentFile(val uri: Uri, val name: String, val openedAt: Long)

/** The last files opened in the viewer, newest first, kept in SharedPreferences. */
class RecentFiles(context: Context) {
    private val preferences = context.getSharedPreferences("recent_files", Context.MODE_PRIVATE)

    fun list(): List<RecentFile> =
        preferences.getString(KEY, null).orEmpty().lines().mapNotNull(::parse)

    fun add(uri: Uri, name: String) {
        val entries = listOf(RecentFile(uri, name, System.currentTimeMillis())) + list().filter { it.uri != uri }
        save(entries.take(MAX_ENTRIES))
    }

    fun remove(uri: Uri) = save(list().filter { it.uri != uri })

    private fun save(entries: List<RecentFile>) {
        val text = entries.joinToString("\n") { "${it.openedAt}\t${it.name.replace('\t', ' ')}\t${it.uri}" }
        preferences.edit().putString(KEY, text).apply()
    }

    private fun parse(line: String): RecentFile? {
        val parts = line.split('\t', limit = 3)
        if (parts.size != 3) return null
        val openedAt = parts[0].toLongOrNull() ?: return null
        return RecentFile(Uri.parse(parts[2]), parts[1], openedAt)
    }

    private companion object {
        const val KEY = "entries"
        const val MAX_ENTRIES = 10
    }
}
