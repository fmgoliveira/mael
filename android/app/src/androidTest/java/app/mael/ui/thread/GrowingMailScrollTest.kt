package app.mael.ui.thread

import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.SharedTransitionLayout
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.mael.data.proto.MessageBody
import app.mael.ui.components.Canvas
import app.mael.ui.theme.MaelTheme
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Real mail reaches the screen in steps: the card shows while the body loads, then a page that keeps growing
 * after its first layout. The card must follow the page's height, or the conversation has nothing to scroll
 * (Francisco's "it doesn't scroll at all"; the
 * lookahead layout the navigation wraps every screen in keeps a size measured earlier). Drags start on the mail text itself.
 */
@OptIn(ExperimentalSharedTransitionApi::class)
@RunWith(AndroidJUnit4::class)
class GrowingMailScrollTest {
    @get:Rule val rule = createComposeRule()

    private fun short(i: Int) = MessageBody(messageId = "m$i", html = "<p>Loading the rest of message $i.</p>", attachments = emptyList())

    /**
     * A page that grows after it has been laid out, the way real mail does when a picture without a set size
     * arrives (no new page load: only the page's own height changes). The picture comes slowly from [late].
     */
    private fun withLatePicture(i: Int) = MessageBody(
        messageId = "m$i",
        html = "<p>Message $i</p><img src=\"https://mail.example.test/api/v1/messages/m$i/inline/tall\"><p>End of message $i</p>",
        attachments = emptyList(),
    )

    /** Serves every inline picture after a second: a 40 x 1500 px PNG. */
    private val late = OkHttpClient.Builder().addInterceptor { chain ->
        Thread.sleep(1_000)
        val png = java.io.ByteArrayOutputStream().also {
            android.graphics.Bitmap.createBitmap(40, 1_500, android.graphics.Bitmap.Config.ARGB_8888)
                .apply { eraseColor(android.graphics.Color.LTGRAY) }
                .compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it)
        }.toByteArray()
        okhttp3.Response.Builder()
            .request(chain.request()).protocol(okhttp3.Protocol.HTTP_1_1).code(200).message("OK")
            .body(png.toResponseBody("image/png".toMediaType()))
            .build()
    }.build()

    @Test fun mailThatGrowsAfterLayoutStillScrolls() = scrollsAfter { i -> LongThread.body(i) }

    @Test fun mailThatGrowsWithoutANewLoadStillScrolls() = scrollsAfter(::withLatePicture)

    private fun scrollsAfter(last: (Int) -> MessageBody) {
        val messages = LongThread.messages.take(3)
        var stage by mutableStateOf(0)
        val server = "https://mail.example.test/".toHttpUrl()
        val http = OkHttpClient()
        rule.setContent {
            // As in the app: every screen lives in the navigation's shared-transition (lookahead) layout.
            SharedTransitionLayout {
            MaelTheme {
                Canvas {
                    ConversationList(messages, onDock = {}, head = { Head("Long thread", null, false, null, messages.size) }) { i, m ->
                        val body = when (stage) {
                            0 -> BodyState.Loading
                            1 -> BodyState.Ready(short(i))
                            else -> BodyState.Ready(last(i))
                        }
                        MessageCard(
                            message = m, open = true, own = setOf(LongThread.me.email), body = body,
                            allowImages = false, dark = false, original = false, server = server,
                            baseHttp = http, apiHttp = late,
                            onToggle = {}, onRetry = {}, onShowImages = {}, onTrustSender = {}, onToggleDark = {}, onReply = {},
                        )
                    }
                }
            }
            }
        }
        rule.waitForIdle()
        for (next in 1..2) {
            rule.runOnIdle { stage = next }
            Thread.sleep(2_500)
            rule.waitForIdle()
        }
        // Sizes in px, unclipped (bounds in root stop at the screen's edge).
        val screen = rule.onRoot().fetchSemanticsNode().size.height
        val first = rule.onAllNodesWithTag("reader").onFirst()
        fun height() = first.fetchSemanticsNode().size.height
        fun top() = first.fetchSemanticsNode().positionInRoot.y
        // Give a late picture time to arrive and the card time to follow it.
        val deadline = System.currentTimeMillis() + 10_000
        while (height() <= screen && System.currentTimeMillis() < deadline) {
            Thread.sleep(250)
            rule.waitForIdle()
        }
        assertTrue("the first message's card kept a stale height: ${height()} px on a $screen px screen", height() > screen)
        // Two drags that start on the mail text move the conversation by about as much as the fingers.
        val before = top()
        repeat(2) {
            val start = screen * 0.75f - top()
            first.performTouchInput { swipeUp(startY = start, endY = start - screen * 0.4f, durationMillis = 400) }
            rule.waitForIdle()
        }
        val moved = before - top()
        assertTrue("drags on the mail text should scroll the conversation; it moved $moved px", moved > screen * 0.5f)
    }
}
