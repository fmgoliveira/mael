package app.mael.widget

import android.content.Context

/** Each widget's own choices, kept by its appWidgetId and dropped when the widget is removed. */
class WidgetConfigStore(context: Context) {
    private val p = context.applicationContext.getSharedPreferences("widgets", Context.MODE_PRIVATE)

    fun get(id: Int) = WidgetConfig(
        accountId = p.getString("account.$id", null),
        unreadOnly = p.getBoolean("unread.$id", false),
    )

    fun put(id: Int, config: WidgetConfig) {
        p.edit().putString("account.$id", config.accountId).putBoolean("unread.$id", config.unreadOnly).apply()
    }

    fun remove(ids: IntArray) {
        p.edit().apply { ids.forEach { remove("account.$it"); remove("unread.$it") } }.apply()
    }
}
