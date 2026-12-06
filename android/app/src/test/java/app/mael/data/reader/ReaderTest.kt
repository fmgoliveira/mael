package app.mael.data.reader

import app.mael.data.proto.MessageBody
import okhttp3.HttpUrl.Companion.toHttpUrl
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ReaderTest {
    private val server = "https://mail.example.test/".toHttpUrl()
    private val colors = ReaderColors("#ffffff", "#f3f3f1", "#edeff9", "#3e4fa8", "#1f1f1d", "#6b6a66", "#d6d6d3", false)

    private fun html(h: String, allow: Boolean = false) =
        readerDocument(MessageBody("m1", html = h, attachments = emptyList()), allow, server, colors, colors)

    @Test
    fun activeContentIsRemoved() {
        val doc = html(
            """<p onclick="steal()">Hi</p><script>alert(1)</script><SCRIPT src=x></SCRIPT>""" +
                """<iframe src="https://evil.example/"></iframe><object data="x"></object><embed src="x">""" +
                """<form action="https://evil.example/"><input></form><meta http-equiv="refresh" content="0;url=https://evil.example/">""" +
                """<link rel="stylesheet" href="https://evil.example/x.css"><base href="https://evil.example/">""" +
                """<img src="x" onerror='steal()'><svg onload=steal()></svg><div srcdoc="<script>">x</div>""",
        )
        val body = doc.html.substringAfter("<body>")
        for (bad in listOf("<script", "<SCRIPT", "<iframe", "<object", "<embed", "<form", "<link", "<base", "onclick", "onerror", "onload", "srcdoc")) {
            assertFalse("$bad survived", body.contains(bad))
        }
        // The page's own meta tags (CSP, referrer) are in the head only.
        assertFalse(body.contains("http-equiv=\"refresh\""))
        assertTrue(body.contains("<p>Hi</p>"))
    }

    @Test
    fun remoteImagesAreHeldUntilAllowed() {
        val h = """<img data-mael-src="/api/v1/img?u=a&amp;s=1"><img data-mael-src="https://evil.example/t.png">"""
        val held = html(h)
        assertEquals(2, held.blockedImages)
        assertTrue(held.html.contains("data-mael-src=\"/api/v1/img?u=a&amp;s=1\""))
        assertFalse(held.html.contains("<img src=\"/api/v1/img"))
        assertFalse(held.html.contains("evil.example/t.png"))

        val shown = html(h, allow = true)
        assertEquals(1, shown.blockedImages)
        assertTrue(shown.html.contains("<img src=\"/api/v1/img?u=a&amp;s=1\">"))
        assertFalse(shown.html.contains("evil.example/t.png"))
    }

    @Test
    fun cspAllowsTheProxyOnlyWhenImagesAreAllowed() {
        assertEquals(
            "default-src 'none'; img-src data: https://mail.example.test/api/v1/messages/; style-src 'unsafe-inline'; font-src data:",
            readerCsp(server, allowImages = false),
        )
        assertTrue(readerCsp(server, allowImages = true).contains(" https://mail.example.test/api/v1/img;"))
        assertTrue(html("<p>x</p>").html.contains("Content-Security-Policy"))
    }

    @Test
    fun plainTextIsEscapedAndLinked() {
        val doc = readerDocument(
            MessageBody("m1", text = "<b>hi</b> see https://example.com/a?b=1&c=2 ok", attachments = emptyList()),
            false, server, colors, colors,
        )
        assertTrue(doc.native)
        assertTrue(doc.html.contains("&lt;b&gt;hi&lt;/b&gt;"))
        assertTrue(doc.html.contains("<a href=\"https://example.com/a?b=1&amp;c=2\">"))
    }

    @Test
    fun policyLetsOnlyTheProxyAndInlineImagesThrough() {
        val closed = ReaderPolicy(server, allowImages = false)
        val open = ReaderPolicy(server, allowImages = true)
        val proxy = "https://mail.example.test/api/v1/img?u=abc&s=sig"
        assertEquals(ReaderRequest.Blocked, closed.decide(proxy))
        assertEquals(ReaderRequest.ProxyImage, open.decide(proxy))
        assertEquals(ReaderRequest.InlineImage, closed.decide("https://mail.example.test/api/v1/messages/m1/inline/logo%40x.com"))
        for (u in listOf(
            "https://evil.example/api/v1/img?u=1",
            "http://mail.example.test/api/v1/img?u=1",
            "https://mail.example.test:8443/api/v1/img?u=1",
            "https://user:pw@mail.example.test/api/v1/img?u=1",
            "https://mail.example.test/api/v1/messages/m1/body",
            "https://mail.example.test/api/v1/messages/m1/attachments/a1",
            "https://mail.example.test/api/v1/messages/m1/inline/x?y=1",
            "https://mail.example.test/api/v1/auth/logout",
            "https://mail.example.test/",
            "file:///data/data/app.mael/databases/mael.db",
            "content://app.mael/x",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
        )) {
            assertEquals(u, ReaderRequest.Blocked, open.decide(u))
        }
    }

    @Test
    fun onlyTheMainFrameDocumentIsLetThrough() {
        assertTrue(isReaderDocument("data:text/html;charset=utf-8;base64,", mainFrame = true))
        assertFalse(isReaderDocument("data:text/html;base64,PHNjcmlwdD4=", mainFrame = false))
        assertFalse(isReaderDocument("https://mail.example.test/", mainFrame = true))
        assertFalse(isReaderDocument("data:image/svg+xml,<svg/>", mainFrame = true))
    }

    @Test
    fun onlyWebAndMailLinksLeaveTheApp() {
        assertTrue(isExternalLink("https://example.com"))
        assertTrue(isExternalLink("mailto:a@b.c"))
        assertFalse(isExternalLink("javascript:alert(1)"))
        assertFalse(isExternalLink("intent://x#Intent;end"))
        assertFalse(isExternalLink("file:///sdcard/x"))
        assertFalse(isExternalLink("content://x"))
    }
}
