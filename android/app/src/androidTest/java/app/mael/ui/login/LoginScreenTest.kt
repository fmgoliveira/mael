package app.mael.ui.login

import android.graphics.Bitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.data.auth.AuthRepository
import app.mael.data.auth.InMemorySessionStore
import app.mael.ui.components.Canvas
import app.mael.ui.theme.MaelTheme
import java.io.File
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The three sign-in steps on a device, against a fake server; screenshots are kept for review. */
@RunWith(AndroidJUnit4::class)
class LoginScreenTest {
    @get:Rule val rule = createComposeRule()

    /** Answers health with a Mael status and refuses every sign-in. */
    private val fakeServer = OkHttpClient.Builder().addInterceptor { chain ->
        val req = chain.request()
        val (code, body) = when {
            req.url.encodedPath.endsWith("/api/v1/health") -> 200 to """{"status":"ok"}"""
            else -> 401 to """{"code":"invalid_credentials","message":"Invalid email, password or code."}"""
        }
        Response.Builder().request(req).protocol(Protocol.HTTP_1_1).code(code).message("")
            .body(body.toResponseBody("application/json".toMediaType())).build()
    }.build()

    private fun shot(name: String) {
        rule.waitForIdle()
        val dir = File(InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null), "shots").apply { mkdirs() }
        File(dir, "$name.png").outputStream().use { rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun show(dark: Boolean): LoginViewModel {
        val vm = LoginViewModel(AuthRepository(InMemorySessionStore(), fakeServer, deviceName = "Test"))
        rule.setContent {
            MaelTheme(darkTheme = dark) {
                Canvas {
                    val status by vm.status.collectAsStateWithLifecycle()
                    LoginForm(vm, status)
                }
            }
        }
        return vm
    }

    private fun walkThrough(theme: String) {
        rule.onNodeWithText("Where is your Mael server?").assertExists()
        shot("login-server-$theme")
        rule.onNodeWithContentDescription("Server address").performTextInput("mail.example.com")
        rule.onNodeWithText("Continue").performClick()
        rule.waitUntil(5_000) { rule.onAllNodesWithText("Sign in to your mail.").fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithText("Change server (mail.example.com)").assertExists()
        rule.onNodeWithContentDescription("Email").performTextInput("ada@example.com")
        rule.onNodeWithContentDescription("Password").performTextInput("hunter2")
        shot("login-password-$theme")
        rule.onNodeWithText("Continue").performClick()
        rule.waitUntil(5_000) { rule.onAllNodesWithText("Authenticator code").fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithContentDescription("Authenticator code").performTextInput("123456")
        rule.waitUntil(5_000) { rule.onAllNodesWithText("Email, password or code is wrong.").fetchSemanticsNodes().isNotEmpty() }
        shot("login-code-error-$theme")
        rule.onNodeWithText("Back").performClick()
        rule.waitUntil(5_000) { rule.onAllNodesWithText("Sign in to your mail.").fetchSemanticsNodes().isNotEmpty() }
    }

    @Test fun lightSteps() {
        show(dark = false)
        walkThrough("light")
    }

    @Test fun darkSteps() {
        show(dark = true)
        walkThrough("dark")
    }
}
