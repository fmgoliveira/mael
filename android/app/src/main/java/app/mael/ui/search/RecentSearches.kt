package app.mael.ui.search

import android.content.Context

private const val MAX = 8

/** The searches the person ran lately, newest first, kept on this device (web `search/recent.ts`). */
class RecentSearches(context: Context) {
    private val store = context.applicationContext.getSharedPreferences("recent-searches", Context.MODE_PRIVATE)

    fun list(): List<String> = store.getString("list", "")!!.split('\n').filter { it.isNotBlank() }.take(MAX)

    /** Remembers [q], moving it to the front. */
    fun remember(q: String) {
        val t = q.trim().replace('\n', ' ')
        if (t.isEmpty()) return
        store.edit().putString("list", (listOf(t) + list().filter { it != t }).take(MAX).joinToString("\n")).apply()
    }

    fun clear() {
        store.edit().remove("list").apply()
    }
}
