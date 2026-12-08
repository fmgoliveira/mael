package app.mael

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.compose.runtime.CompositionLocalProvider
import app.mael.ui.components.LocalAvatars
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.lifecycle.lifecycleScope
import app.mael.data.settings.NotifyPolicy
import app.mael.data.settings.localOffsetMin
import app.mael.data.settings.quietOffsetRefresh
import app.mael.ui.inbox.ALL_INBOXES
import app.mael.ui.nav.MaelNavHost
import app.mael.ui.nav.routeFor
import app.mael.ui.theme.MaelTheme
import app.mael.ui.theme.ThemeMode
import app.mael.ui.theme.isDark
import app.mael.ui.components.Canvas
import android.graphics.Color
import androidx.activity.SystemBarStyle
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    /** The screen the launching intent (notification, share, mailto:) asks for; the nav host consumes it. */
    private val links = MutableStateFlow<Any?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val container = (application as MaelApp).container
        if (savedInstanceState == null) links.value = routeFor(intent, packageName)
        // The inbox and its drawer counts, read while the window and first frame are set up.
        container.mail.prewarm(ALL_INBOXES, "new_senders", "drafts")
        setContent {
            val prefs by container.prefs.prefs.collectAsStateWithLifecycle(initialValue = null)
            val mode = prefs?.theme ?: ThemeMode.System
            val dark = mode.isDark()
            // Status and navigation bar icons follow the app's theme, not only the system's.
            LaunchedEffect(dark) {
                val style = if (dark) SystemBarStyle.dark(Color.TRANSPARENT) else SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
                enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
            }
            MaelTheme(darkTheme = dark) {
                CompositionLocalProvider(LocalAvatars provides container.avatars) {
                    Canvas(Modifier.fillMaxSize()) {
                        MaelNavHost(container, links)
                    }
                }
            }
        }
        // Quiet hours are judged by the server in UTC plus a stored offset: after daylight saving or
        // travel, store this phone's current one (web `refreshQuietOffset`).
        lifecycleScope.launch {
            container.auth.session.first { it != null }
            val quiet = container.mail.settings.first().notify.quiet
            quietOffsetRefresh(quiet, localOffsetMin())?.let { container.mail.setSetting(NotifyPolicy.QUIET, it) }
        }
        // Push is on (the build has a Firebase project): ask to notify once signed in.
        if (container.push.available && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            lifecycleScope.launch {
                container.auth.session.first { it != null }
                if (ContextCompat.checkSelfPermission(this@MainActivity, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                    // The plain request: the answer needs no handling (the notifier checks before each post).
                    ActivityCompat.requestPermissions(this@MainActivity, arrayOf(Manifest.permission.POST_NOTIFICATIONS), 0)
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        routeFor(intent, packageName)?.let { links.value = it }
    }
}
