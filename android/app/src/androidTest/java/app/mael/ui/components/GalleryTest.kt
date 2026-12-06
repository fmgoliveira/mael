package app.mael.ui.components

import android.graphics.Bitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.longClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.ui.theme.MaelTheme
import java.io.File
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The component library on a device: it renders, the custom controls behave, and screenshots are kept for review. */
@RunWith(AndroidJUnit4::class)
class GalleryTest {
    @get:Rule val rule = createComposeRule()

    private fun shot(name: String) {
        val dir = File(InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null), "shots").apply { mkdirs() }
        File(dir, "$name.png").outputStream().use { rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test
    fun lightGalleryAndControls() {
        rule.setContent { MaelTheme(darkTheme = false) { Gallery() } }
        shot("gallery-light")
        rule.onNodeWithContentDescription("Dark mode for styled mail").assertIsOn().performClick().assertIsOff()
        rule.onNodeWithText("Split").performClick().assertIsSelected()
        rule.onNodeWithText("Newsletters").performClick().assertIsSelected()
        rule.onNodeWithContentDescription("Search").performTouchInput { longClick() }
        rule.waitForIdle()
        rule.onNodeWithContentDescription("Mark as read: After one second").performClick()
        rule.onNodeWithText("Only when I choose").performClick()
        rule.onNodeWithContentDescription("Mark as read: Only when I choose").assertExists()
    }

    @Test
    fun darkGalleryWithSheetAndDialog() {
        rule.setContent { MaelTheme(darkTheme = true) { Gallery() } }
        shot("gallery-dark")
        rule.onNodeWithText("Open sheet").performClick()
        rule.onNodeWithText("Snooze until").assertExists()
        rule.onNodeWithText("Tomorrow").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("Open dialog").performClick()
        rule.onNodeWithText("Delete this signature?").assertExists()
        rule.onNodeWithText("Cancel").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("Delete this signature?").assertDoesNotExist()
    }
}
