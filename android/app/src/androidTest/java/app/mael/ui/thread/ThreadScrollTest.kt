package app.mael.ui.thread

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.mael.data.proto.Address
import app.mael.data.proto.Message
import app.mael.data.proto.MessageBody
import app.mael.data.proto.MessageFlags
import app.mael.data.proto.MessageHeaders
import app.mael.ui.components.Canvas
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** A long conversation scrolls in the same lazy list as the thread screen, even when the drag starts on a mail body. */
@RunWith(AndroidJUnit4::class)
class ThreadScrollTest {
    @get:Rule val rule = createComposeRule()

    private val me = Address("Ada", "ada@example.com")
    private val grace = Address("Grace Hopper", "grace@example.com")

    private fun msg(i: Int) = Message(
        id = "m$i", threadId = "t", accountId = "a1", mailboxIds = listOf("in1"),
        headers = MessageHeaders(
            subject = "Long thread", from = listOf(if (i % 2 == 0) grace else me), to = listOf(me), cc = emptyList(), bcc = emptyList(),
            replyTo = emptyList(), date = 1_700_000_000_000 + i * 60_000L, references = emptyList(),
        ),
        flags = MessageFlags(seen = true), snippet = "Message $i", hasAttachments = false, size = 1000,
    )

    private fun body(i: Int, wide: Boolean) = MessageBody(
        messageId = "m$i",
        html = buildString {
            if (wide) append("<table width=\"900\"><tr><td>")
            repeat(30) { append("<p>Paragraph $it of message $i: compilers, coffee and conferences.</p>") }
            if (wide) append("</td></tr></table>")
        },
        attachments = emptyList(),
    )

    private fun position(list: LazyListState) = list.firstVisibleItemIndex to list.firstVisibleItemScrollOffset

    private fun scrolls(wide: Boolean) {
        val messages = (0 until 6).map(::msg)
        lateinit var list: LazyListState
        val server = "https://mail.example.test/".toHttpUrl()
        rule.setContent {
            list = rememberLazyListState()
            MaelTheme {
                Canvas {
                    LazyColumn(
                        state = list,
                        contentPadding = PaddingValues(start = MaelSpacing.space3, end = MaelSpacing.space3, top = MaelSpacing.space2, bottom = 120.dp),
                        verticalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
                        modifier = Modifier.fillMaxSize(),
                    ) {
                        items(messages, key = { it.id }) { m ->
                            MessageCard(
                                message = m, open = true, own = setOf(me.email), body = BodyState.Ready(body(m.id.drop(1).toInt(), wide)),
                                allowImages = false, dark = false, original = false, server = server,
                                baseHttp = OkHttpClient(), apiHttp = OkHttpClient(),
                                onToggle = {}, onRetry = {}, onShowImages = {}, onTrustSender = {}, onToggleDark = {}, onReply = {},
                            )
                        }
                    }
                }
            }
        }
        // Let the WebViews lay out their pages.
        Thread.sleep(2_500)
        rule.waitForIdle()

        // A drag that starts on the first body moves the list.
        val start = rule.runOnIdle { position(list) }
        // Loading the bodies must not move the list by itself (the subject would slide out of view).
        assertEquals(0 to 0, start)
        rule.onAllNodesWithTag("reader").onFirst().performTouchInput { swipeUp(startY = top + 400f, endY = top - 300f) }
        rule.waitForIdle()
        val after = rule.runOnIdle { position(list) }
        assertTrue("swipe on a body should scroll: $start -> $after", after.first > start.first || after.second > start.second)

        // The list can be driven to the last message and back.
        rule.runOnIdle { kotlinx.coroutines.runBlocking { list.scrollToItem(messages.lastIndex) } }
        rule.waitForIdle()
        Thread.sleep(1_000)
        val end = rule.runOnIdle { position(list) }
        rule.onAllNodesWithTag("reader").onLast().performTouchInput { swipeDown(startY = top + 100f, endY = top + 800f) }
        rule.waitForIdle()
        val back = rule.runOnIdle { position(list) }
        assertTrue("swipe down on a body should scroll back: $end -> $back", back.first < end.first || back.second < end.second)
    }

    @Test fun plainMail() = scrolls(wide = false)
    @Test fun wideMail() = scrolls(wide = true)
}
