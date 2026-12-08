package app.mael.ui.login

import android.graphics.Bitmap
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.getBoundsInRoot
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.ui.components.Canvas
import app.mael.ui.components.TextField
import app.mael.ui.theme.MaelTheme
import java.io.File
import kotlin.math.abs
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The 6-digit code sits exactly in the middle of its field, whatever its length, placeholder included. */
@RunWith(AndroidJUnit4::class)
class CodeFieldTest {
    @get:Rule val rule = createComposeRule()

    private val state = TextFieldState()

    /** Middle of the inked columns inside the field (border and corners left out), against the field's middle, in px. */
    private fun offCentre(): Float {
        val density = InstrumentationRegistry.getInstrumentation().targetContext.resources.displayMetrics.density
        val b = rule.onNodeWithContentDescription("Authenticator code").getBoundsInRoot()
        val img = rule.onRoot().captureToImage().asAndroidBitmap()
        val inset = (8 * density).toInt()
        val left = (b.left.value * density).toInt() + inset
        val right = (b.right.value * density).toInt() - inset
        val top = (b.top.value * density).toInt() + inset
        val bottom = (b.bottom.value * density).toInt() - inset
        val bg = img.getPixel(left, (top + bottom) / 2)
        fun far(c: Int) = abs(((c shr 16) and 255) - ((bg shr 16) and 255)) + abs(((c shr 8) and 255) - ((bg shr 8) and 255)) + abs((c and 255) - (bg and 255)) > 90
        val inked = (left until right).filter { x -> (top until bottom).any { y -> far(img.getPixel(x, y)) } }
        assertTrue("no text found in the field", inked.isNotEmpty())
        return abs((inked.first() + inked.last()) / 2f - (left + right) / 2f)
    }

    private fun shot(name: String) {
        val dir = File(InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null), "shots").apply { mkdirs() }
        File(dir, "$name.png").outputStream().use { rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test fun digitsAreCentred() {
        val density = InstrumentationRegistry.getInstrumentation().targetContext.resources.displayMetrics.density
        rule.setContent {
            MaelTheme(darkTheme = true) {
                Canvas {
                    TextField(
                        state = state, label = "Authenticator code", placeholder = "000000",
                        textStyle = codeTextStyle(), minHeight = 48.dp,
                        modifier = Modifier.padding(24.dp).width(300.dp),
                    )
                }
            }
        }
        for (code in listOf("", "4", "40", "405", "4052", "40522", "405221")) {
            rule.runOnIdle { state.setTextAndPlaceCursorAtEnd(code) }
            rule.waitForIdle()
            val off = offCentre()
            if (code == "40522") shot("login-code-centred-dark")
            assertTrue("\"$code\" is ${off / density}dp off centre", off <= 2 * density)
        }
    }
}
