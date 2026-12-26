package app.mael.data.settings

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import app.mael.push.NotifyAction
import app.mael.ui.inbox.SwipeAction
import app.mael.ui.theme.ThemeMode
import app.mael.ui.inbox.SwipeConfig
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

/** List density. Android keeps its own (default Comfortable); the plan makes density per device. */
enum class Density { Compact, Cozy, Comfortable }

/** Preferences of this device only. */
data class DevicePrefs(
    val theme: ThemeMode = ThemeMode.System,
    val density: Density = Density.Comfortable,
    val swipe: SwipeConfig = SwipeConfig(),
    /** The server this device last signed in to, offered again on the sign-in screen. */
    val lastServer: String? = null,
    /** The buttons on a new-mail notification, in order (at most three). */
    val notifyActions: List<NotifyAction> = NotifyAction.DEFAULT,
    /** Home-screen widgets show only initials and counts, never senders or subjects. */
    val hideWidgetContent: Boolean = false,
)

private val Context.prefsStore: DataStore<Preferences> by preferencesDataStore(name = "prefs")

class PrefsRepository(context: Context) {
    private val store = context.applicationContext.prefsStore

    val prefs: Flow<DevicePrefs> = store.data.map { p ->
        val d = DevicePrefs()
        DevicePrefs(
            theme = p[THEME]?.let { v -> ThemeMode.entries.firstOrNull { it.name == v } } ?: d.theme,
            density = p[DENSITY]?.let { v -> Density.entries.firstOrNull { it.name == v } } ?: d.density,
            swipe = SwipeConfig(
                rightShort = p.action(RIGHT_SHORT) ?: d.swipe.rightShort,
                rightLong = p.action(RIGHT_LONG) ?: d.swipe.rightLong,
                leftShort = p.action(LEFT_SHORT) ?: d.swipe.leftShort,
                leftLong = p.action(LEFT_LONG) ?: d.swipe.leftLong,
            ),
            lastServer = p[LAST_SERVER],
            notifyActions = NotifyAction.parse(p[NOTIFY_ACTIONS]),
            hideWidgetContent = p[HIDE_WIDGET_CONTENT] ?: d.hideWidgetContent,
        )
    }

    suspend fun setTheme(mode: ThemeMode) {
        store.edit { it[THEME] = mode.name }
    }

    suspend fun setLastServer(url: String) {
        store.edit { it[LAST_SERVER] = url }
    }

    suspend fun setDensity(density: Density) {
        store.edit { it[DENSITY] = density.name }
    }

    suspend fun setSwipe(config: SwipeConfig) {
        store.edit {
            it[RIGHT_SHORT] = config.rightShort.name
            it[RIGHT_LONG] = config.rightLong.name
            it[LEFT_SHORT] = config.leftShort.name
            it[LEFT_LONG] = config.leftLong.name
        }
    }

    suspend fun setNotifyActions(actions: List<NotifyAction>) {
        store.edit { it[NOTIFY_ACTIONS] = NotifyAction.format(actions) }
    }

    suspend fun setHideWidgetContent(hide: Boolean) {
        store.edit { it[HIDE_WIDGET_CONTENT] = hide }
    }

    private fun Preferences.action(key: Preferences.Key<String>) =
        this[key]?.let { v -> SwipeAction.entries.firstOrNull { it.name == v } }

    private companion object {
        val THEME = stringPreferencesKey("theme")
        val DENSITY = stringPreferencesKey("density")
        val LAST_SERVER = stringPreferencesKey("last_server")
        val RIGHT_SHORT = stringPreferencesKey("swipe.right_short")
        val RIGHT_LONG = stringPreferencesKey("swipe.right_long")
        val LEFT_SHORT = stringPreferencesKey("swipe.left_short")
        val LEFT_LONG = stringPreferencesKey("swipe.left_long")
        val NOTIFY_ACTIONS = stringPreferencesKey("notify.actions")
        val HIDE_WIDGET_CONTENT = booleanPreferencesKey("widgets.hide_content")
    }
}
