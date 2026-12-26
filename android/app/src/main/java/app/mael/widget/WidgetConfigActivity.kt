package app.mael.widget

import android.app.Activity
import android.appwidget.AppWidgetManager
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.mael.MaelApp
import app.mael.data.proto.Account
import app.mael.ui.components.Button
import app.mael.ui.components.Canvas
import app.mael.ui.components.Icon
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.SectionLabel
import app.mael.ui.components.Seg
import app.mael.ui.components.SettingsCard
import app.mael.ui.components.SettingsRow
import app.mael.ui.settings.SettingsScaffold
import app.mael.ui.theme.MaelTheme
import app.mael.ui.theme.isDark
import kotlinx.coroutines.launch

/**
 * Opened by the launcher when an Inbox or Unread widget is added (and from its reconfigure action):
 * picks the account (all accounts by default) and, for the Inbox widget, the mailbox.
 */
class WidgetConfigActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val widgetId = intent?.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID)
            ?: AppWidgetManager.INVALID_APPWIDGET_ID
        // Backing out cancels the add.
        setResult(RESULT_CANCELED, Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widgetId))
        if (widgetId == AppWidgetManager.INVALID_APPWIDGET_ID) return finish()
        val container = (application as MaelApp).container
        val store = WidgetConfigStore(this)
        val withMailbox = isInboxWidget(this, widgetId)

        setContent {
            val prefs by container.prefs.prefs.collectAsStateWithLifecycle(initialValue = null)
            val accounts by remember { container.cache.accounts() }.collectAsStateWithLifecycle(initialValue = emptyList<Account>())
            val scope = rememberCoroutineScope()
            var config by remember { mutableStateOf(store.get(widgetId)) }
            MaelTheme(darkTheme = (prefs?.theme ?: app.mael.ui.theme.ThemeMode.System).isDark()) {
                Canvas(Modifier.fillMaxSize()) {
                    SettingsScaffold("Widget", onBack = { finish() }, hint = "Choose what this widget shows.", back = "Cancel") {
                        SectionLabel("Account")
                        SettingsCard {
                            AccountRow("All accounts", config.accountId == null, first = true) { config = config.copy(accountId = null) }
                            accounts.forEach { a ->
                                AccountRow(a.email, config.accountId == a.id, first = false) { config = config.copy(accountId = a.id) }
                            }
                        }
                        if (withMailbox) {
                            SectionLabel("Mailbox")
                            SettingsCard {
                                SettingsRow("Show", stacked = true, first = true) {
                                    Seg(
                                        listOf(false to "Inbox", true to "Unread only"),
                                        config.unreadOnly,
                                        { config = config.copy(unreadOnly = it) },
                                        "Mailbox",
                                        Modifier.fillMaxWidth(),
                                    )
                                }
                            }
                        }
                        Button(
                            "Add widget",
                            onClick = {
                                scope.launch {
                                    store.put(widgetId, config)
                                    // Draw it now so the home screen never shows the loading layout for long.
                                    WidgetUpdater.request(this@WidgetConfigActivity)
                                    setResult(Activity.RESULT_OK, Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widgetId))
                                    finish()
                                }
                            },
                            modifier = Modifier.fillMaxWidth().padding(top = 16.dp),
                        )
                    }
                }
            }
        }
    }
}

@androidx.compose.runtime.Composable
private fun AccountRow(name: String, selected: Boolean, first: Boolean, onClick: () -> Unit) {
    SettingsRow(name, first = first, onClick = onClick) {
        if (selected) Icon(MaelIcons.Check, size = 18.dp, tint = MaelTheme.colors.accent)
    }
}
