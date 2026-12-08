package app.mael.ui.settings

import android.graphics.Bitmap
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.MaelApp
import app.mael.ui.components.Canvas
import app.mael.ui.theme.MaelTheme
import java.io.File
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Every settings page drawn with the app's own container, light and dark. Read-only: nothing is
 * clicked that saves; the editors are opened with New and left without saving.
 */
@RunWith(AndroidJUnit4::class)
class SettingsLookTest {
    @get:Rule val rule = createComposeRule()

    private val container get() = (InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as MaelApp).container

    private fun save(name: String) {
        rule.waitForIdle()
        val dir = File(InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null), "shots/settings").apply { mkdirs() }
        File(dir, "$name.png").outputStream().use { rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private var shown by mutableStateOf<Pair<SettingsPage?, Boolean>?>(null)

    private fun show(page: SettingsPage?, dark: Boolean) {
        if (shown == null) {
            rule.setContent {
                val (p, d) = shown ?: return@setContent
                key(p, d) { MaelTheme(darkTheme = d) { Canvas { SettingsScreen(container, onBack = {}, start = p) } } }
            }
        }
        shown = page to dark
        // Lists load from the server; give them a moment.
        Thread.sleep(2500)
    }

    @Test fun hubAndPages() {
        for (dark in listOf(false, true)) {
            val mode = if (dark) "dark" else "light"
            show(null, dark)
            save("hub-$mode")
            for (p in SettingsPage.entries) {
                show(p, dark)
                save("${p.name.lowercase()}-$mode")
            }
        }
    }

    @Test fun editors() {
        show(SettingsPage.Rules, true)
        rule.onNodeWithText("New").performClick()
        save("rule-editor-dark")
        show(SettingsPage.Signatures, false)
        rule.onNodeWithText("New").performClick()
        save("signature-editor-light")
        show(SettingsPage.Templates, false)
        rule.onNodeWithText("New").performClick()
        save("template-editor-light")
    }

    @Test fun notificationButtons() {
        for (dark in listOf(false, true)) {
            show(SettingsPage.Notifications, dark)
            rule.onNodeWithText("Button 1").performScrollTo().assertIsDisplayed()
            rule.onNodeWithText("Button 3").performScrollTo()
            rule.waitForIdle()
            saveTo("notification-actions", "buttons-${if (dark) "dark" else "light"}")
        }
    }

    private fun saveTo(folder: String, name: String) {
        rule.waitForIdle()
        val dir = File(InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null), "shots/$folder").apply { mkdirs() }
        File(dir, "$name.png").outputStream().use { rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }
}
