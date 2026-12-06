package app.mael

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import app.mael.ui.nav.MaelNavHost
import app.mael.ui.theme.MaelTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val container = (application as MaelApp).container
        setContent {
            MaelTheme {
                MaelNavHost(container)
            }
        }
    }
}
