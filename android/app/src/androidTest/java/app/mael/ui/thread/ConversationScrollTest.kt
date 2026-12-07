package app.mael.ui.thread

import android.os.ParcelFileDescriptor
import android.util.Log
import androidx.compose.ui.test.getBoundsInRoot
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeUp
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.data.proto.Address
import app.mael.data.proto.Message
import app.mael.data.proto.MessageBody
import app.mael.data.proto.MessageFlags
import app.mael.data.proto.MessageHeaders
import app.mael.ui.components.Canvas
import app.mael.ui.theme.MaelTheme
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import kotlin.math.abs

/**
 * A long, real-looking conversation in the same list the thread screen uses: twelve messages, the newsletter
 * ones open with big HTML (tables, images that keep their space, quoted text). Measures what "sticks and lags"
 * means: frames that miss their deadline while flinging, content that moves while nobody touches it (bodies
 * loading or being rebuilt), and drags that do not move the list as far as the finger.
 */
@RunWith(AndroidJUnit4::class)
class ConversationScrollTest {
    @get:Rule val rule = createComposeRule()

    private val me = LongThread.me
    private val people = LongThread.people
    private val count = LongThread.count
    private val messages = LongThread.messages
    private val open = LongThread.open
    private fun body(i: Int) = LongThread.body(i)

    private fun show() {
        val server = "https://mail.example.test/".toHttpUrl()
        val http = OkHttpClient()
        rule.setContent {
            MaelTheme {
                Canvas {
                    ConversationList(messages = messages, onDock = {}, head = { Head("Long thread", null, false, null, count) }) { i, m ->
                        MessageCard(
                            message = m, open = i in open, own = setOf(me.email), body = BodyState.Ready(body(i)),
                            allowImages = false, dark = false, original = false, server = server,
                            baseHttp = http, apiHttp = http,
                            onToggle = {}, onRetry = {}, onShowImages = {}, onTrustSender = {}, onToggleDark = {}, onReply = {},
                        )
                    }
                }
            }
        }
        settle()
    }

    private fun settle() {
        Thread.sleep(2_000)
        rule.waitForIdle()
    }

    private fun shell(cmd: String): String {
        val pfd = InstrumentationRegistry.getInstrumentation().uiAutomation.executeShellCommand(cmd)
        return ParcelFileDescriptor.AutoCloseInputStream(pfd).bufferedReader().use { it.readText() }
    }

    /** Top of the header row of message [i], or null when it is not laid out. */
    private fun top(i: Int): Float? =
        runCatching { rule.onNodeWithText("Sender $i says hello", useUnmergedTree = true).getBoundsInRoot().top.value }.getOrNull()
            ?: runCatching { rule.onNodeWithText(people[i % 3].name!!, useUnmergedTree = true).getBoundsInRoot().top.value }.getOrNull()

    @Test fun flingsAreSmoothAndNothingJumps() {
        show()
        val list = rule.onNodeWithTag("conversation").getBoundsInRoot()
        val height = (list.bottom - list.top).value

        // 1. Flings down to the end and back, timed by the platform's frame stats (logged for comparison).
        shell("dumpsys gfxinfo app.mael reset")
        repeat(6) {
            rule.onNodeWithTag("conversation").performTouchInput { swipeUp(startY = bottom * 0.85f, endY = top + bottom * 0.1f, durationMillis = 120) }
            Thread.sleep(700)
        }
        repeat(6) {
            rule.onNodeWithTag("conversation").performTouchInput { swipeDown(startY = top + bottom * 0.1f, endY = bottom * 0.85f, durationMillis = 120) }
            Thread.sleep(700)
        }
        rule.waitForIdle()
        val stats = shell("dumpsys gfxinfo app.mael")
        val frames = Regex("""Total frames rendered: (\d+)""").find(stats)?.groupValues?.get(1)?.toInt() ?: 0
        val janky = Regex("""Janky frames: (\d+)""").find(stats)?.groupValues?.get(1)?.toInt() ?: 0
        val p90 = Regex("""90th percentile: (\d+)ms""").find(stats)?.groupValues?.get(1)?.toInt() ?: 0
        val p99 = Regex("""99th percentile: (\d+)ms""").find(stats)?.groupValues?.get(1)?.toInt() ?: 0
        Log.i(TAG, "frames=$frames janky=$janky p90=${p90}ms p99=${p99}ms")
        stats.lines().filter { it.trim().startsWith("Number ") || it.contains("percentile") }.take(14).forEach { Log.i(TAG, it.trim()) }

        // 2. Slow drags back up through the conversation: after each one, the content must stay put while idle
        // (no body reloading or resizing above the reader) and a drag must move it as far as the finger.
        var still = 0f
        var short = 0f
        // From the end of the conversation.
        repeat(8) {
            rule.onNodeWithTag("conversation").performTouchInput { swipeUp(startY = bottom * 0.85f, endY = top + bottom * 0.1f, durationMillis = 120) }
            Thread.sleep(500)
        }
        settle()
        repeat(14) { step ->
            val anchor = (0 until count).firstOrNull { i -> top(i)?.let { it > 80 && it < height * 0.7f } == true }
            val before = anchor?.let(::top)
            rule.onNodeWithTag("conversation").performTouchInput { swipeDown(startY = bottom * 0.3f, endY = bottom * 0.6f, durationMillis = 600) }
            rule.waitForIdle()
            val moved = anchor?.let(::top)
            Thread.sleep(1_500)
            rule.waitForIdle()
            val later = anchor?.let(::top)
            if (moved != null && later != null) still = maxOf(still, abs(later - moved))
            // Only early drags count: later ones may reach the top, where the list rightly stops.
            if (step < 5 && before != null && moved != null) short = maxOf(short, abs(abs(moved - before) - height * 0.3f))
        }
        Log.i(TAG, "idle drift max=${still}dp drag error max=${short}dp")
        // A look in the middle of a long body (the WebView is pinned over the visible part of it).
        rule.onNodeWithTag("conversation").performTouchInput { swipeUp(startY = bottom * 0.8f, endY = bottom * 0.2f, durationMillis = 800) }
        settle()
        val dir = java.io.File(InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null), "shots/scroll").apply { mkdirs() }
        java.io.File(dir, "mid-body.png").outputStream().use {
            rule.onRoot().captureToImage().asAndroidBitmap().compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it)
        }
        assertTrue("content moved by itself after scrolling: $still dp", still < 2f)
        assertTrue("a drag moved the content $short dp more or less than the finger", short < 2f)
        // Frame times are only logged here: this rule's swipes run on the test clock, not the display's.
        // ConversationFlingTest asserts them with real touches.
    }

    private companion object {
        const val TAG = "ConversationScroll"
    }
}
