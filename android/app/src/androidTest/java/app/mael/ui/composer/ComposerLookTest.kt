package app.mael.ui.composer

import android.graphics.Bitmap
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.MaelApp
import app.mael.ui.nav.Routes
import app.mael.ui.theme.MaelTheme
import java.io.File
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A new, empty message drawn with the app's own container, light and dark, with the send-later sheet and
 * the colour menu. Nothing is typed, so no draft is saved.
 */
@RunWith(AndroidJUnit4::class)
class ComposerLookTest {
    @get:Rule val rule = createComposeRule()

    private val container get() = (InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as MaelApp).container

    private fun save(name: String) {
        rule.waitForIdle()
        val dir = File(InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null), "shots/composer").apply { mkdirs() }
        File(dir, "$name.png").outputStream().use { rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test fun newMessage() {
        var dark by mutableStateOf(false)
        rule.setContent { key(dark) { MaelTheme(darkTheme = dark) { ComposerScreen(container, Routes.Composer(), onClose = {}) } } }
        Thread.sleep(2500)
        save("new-light")
        rule.onNodeWithContentDescription("Text colour").performClick()
        Thread.sleep(400)
        save("colours-light")
        dark = true
        Thread.sleep(2500)
        save("new-dark")
        rule.onNodeWithContentDescription("Send later or add a reminder").performClick()
        Thread.sleep(800)
        save("send-later-dark")
    }
}
