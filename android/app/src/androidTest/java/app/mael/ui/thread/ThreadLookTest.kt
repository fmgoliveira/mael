package app.mael.ui.thread

import android.graphics.Bitmap
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.data.proto.Address
import app.mael.data.proto.AttachmentInfo
import app.mael.data.proto.Message
import app.mael.data.proto.MessageBody
import app.mael.data.proto.MessageFlags
import app.mael.data.proto.MessageHeaders
import app.mael.ui.components.Canvas
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import java.io.File
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The conversation's cards and dock with made-up mail, light and dark, a newsletter inverted or not. */
@RunWith(AndroidJUnit4::class)
class ThreadLookTest {
    @get:Rule val rule = createComposeRule()

    private val now = System.currentTimeMillis()
    private val me = Address("Ada", "ada@example.com")
    private val grace = Address("Grace Hopper", "grace@example.com")
    private val news = Address("The Weekly", "news@weekly.example")

    private fun msg(id: String, from: Address, snippet: String, ago: Long, seen: Boolean = true, clip: Boolean = false) = Message(
        id = id, threadId = "t", accountId = "a1", mailboxIds = listOf("in1"),
        headers = MessageHeaders(
            subject = "Compiler notes", from = listOf(from), to = listOf(me), cc = emptyList(), bcc = emptyList(),
            replyTo = emptyList(), date = now - ago, references = emptyList(),
        ),
        flags = MessageFlags(seen = seen), snippet = snippet, hasAttachments = clip, size = 1000,
    )

    private val first = msg("m1", grace, "I've attached the draft and a few ideas.", 90_000_000, clip = true)
    private val second = msg("m2", me, "Thanks, looks good to me.", 7_200_000)
    private val third = msg("m3", news, "This week: compilers, coffee and conferences.", 600_000, seen = false)

    private val newsletter = MessageBody(
        messageId = "m3",
        html = """
            <table width="100%" style="background:#ffffff"><tr><td style="padding:16px">
            <h1 style="color:#1a1a2e;font-family:Georgia">The Weekly</h1>
            <p style="color:#333333">Three things worth your time this week.</p>
            <table style="background:#f3e8ff;border-radius:8px"><tr><td style="padding:12px;color:#5b21b6">Featured: why compilers still matter</td></tr></table>
            <p><a href="https://example.com/read" style="background:#2563eb;color:#ffffff;padding:8px 14px;border-radius:6px">Read more</a></p>
            </td></tr></table>
        """.trimIndent(),
        attachments = emptyList(),
    )
    private val plain = MessageBody(
        messageId = "m1",
        html = "<p>Hi Ada,</p><p>I've attached the draft and a few ideas for Thursday.</p><p>Grace</p>",
        attachments = listOf(AttachmentInfo(id = "f1", filename = "compiler-notes.pdf", mime = "application/pdf", size = 245_000, inline = false)),
    )

    private fun shot(name: String) {
        // The WebViews draw on their own schedule.
        Thread.sleep(2_500)
        rule.waitForIdle()
        val dir = File(InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null), "shots").apply { mkdirs() }
        File(dir, "$name.png").outputStream().use { rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun thread(dark: Boolean, invert: Boolean, openFirst: Boolean, name: String) {
        var replied by mutableStateOf<String?>(null)
        var open by mutableStateOf(setOf(if (openFirst) "m1" else "m3"))
        val server = "https://mail.example.test/".toHttpUrl()
        rule.setContent {
            MaelTheme(darkTheme = dark) {
                Canvas {
                    Box(Modifier.fillMaxSize()) {
                        Column(
                            Modifier.statusBarsPadding().verticalScroll(rememberScrollState()).padding(horizontal = MaelSpacing.space3),
                            verticalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
                        ) {
                            Head("Compiler notes for Thursday", account = null, pinned = true, snoozedUntil = null, count = 3, modifier = Modifier.padding(top = 52.dp))
                            listOf(first to plain, second to null, third to newsletter).forEach { (m, body) ->
                                MessageCard(
                                    message = m, open = m.id in open, own = setOf(me.email), body = body?.let { BodyState.Ready(it) },
                                    allowImages = false, dark = invert, original = false, server = server,
                                    baseHttp = OkHttpClient(), apiHttp = OkHttpClient(),
                                    onToggle = { open = if (m.id in open) open - m.id else open + m.id },
                                    onRetry = {}, onShowImages = {}, onTrustSender = {}, onToggleDark = {},
                                    onReply = { replied = it },
                                )
                            }
                        }
                        Dock(
                            shown = true, pinned = true, onReply = { replied = "dock" }, onReplyAll = {}, onForward = {},
                            onSnooze = {}, onDone = {}, onPin = {}, onMore = {}, modifier = Modifier.align(Alignment.BottomCenter),
                        )
                    }
                }
            }
        }
        rule.onNodeWithText("Compiler notes for Thursday").assertExists()
        shot(name)
        rule.onNodeWithContentDescription("Unpin").assertExists()
        rule.onNodeWithText("Thanks, looks good to me.").performClick()
        rule.runOnIdle { assertEquals(true, "m2" in open) }
    }

    @Test fun light() = thread(dark = false, invert = false, openFirst = true, name = "thread-light")
    @Test fun darkPlainMail() = thread(dark = true, invert = false, openFirst = true, name = "thread-dark")
    @Test fun darkNewsletterAsAWhiteCard() = thread(dark = true, invert = false, openFirst = false, name = "thread-dark-newsletter-original")
    @Test fun darkNewsletterInverted() = thread(dark = true, invert = true, openFirst = false, name = "thread-dark-newsletter-inverted")
}
