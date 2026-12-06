package app.mael

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.lifecycle.lifecycleScope
import app.mael.ui.nav.MaelNavHost
import app.mael.ui.nav.routeFor
import app.mael.ui.theme.MaelTheme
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
        setContent {
            MaelTheme {
                MaelNavHost(container, links)
            }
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
