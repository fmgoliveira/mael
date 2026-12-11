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
    private val dark = ReaderColors("#191919", "#1e1e1e", "#232b47", "#9baeff", "#ededeb", "#a5a4a0", "#3b3b3b", true)

    private fun inDark(h: String, invert: Boolean = false, card: Boolean = false) =
        readerDocument(MessageBody("m1", html = h, attachments = emptyList()), false, server, dark, colors, invert, card)

    @Test
    fun plainMailTakesTheAppColoursInBothThemes() {
        val h = """<p style="font-family: Comic Sans">Hello <b>there</b></p>"""
        assertTrue(isPlainHtml(h))
        val d = inDark(h)
        assertTrue(d.native)
        assertFalse(d.inverted)
        assertTrue(d.html.contains("color: #ededeb"))
        assertTrue(d.html.contains("background: transparent"))
        // The sender's own fonts make way for the app's.
        assertFalse(d.html.contains("Comic Sans"))
        assertTrue(html(h).native)
    }

    @Test
    fun styledMailIsNotPlain() {
        for (h in listOf(
            "<table><tr><td>x</td></tr></table>", "<center>x</center>", """<td bgcolor="#fff">x</td>""",
            """<font color="red">x</font>""", """<p style="color:#333">x</p>""", """<div style="background-image: linear-gradient(red, blue)">x</div>""",
        )) {
            assertFalse(h, isPlainHtml(h))
        }
    }

    @Test
    fun styledMailSitsOnAWhiteCardInADarkAppUnlessInverted() {
        val h = """<table bgcolor="#ffffff"><tr><td style="color:#222">News</td></tr></table>"""
        val card = inDark(h)
        assertFalse(card.native)
        assertFalse(card.inverted)
        assertTrue(card.html.contains("background: #ffffff"))
        assertFalse(card.html.contains("invert(1)"))

        val inverted = inDark(h, invert = true)
        assertTrue(inverted.inverted)
        assertTrue(inverted.html.contains("html { filter: invert(1) hue-rotate(180deg); }"))
        assertTrue(inverted.html.contains("body { color: #121214; }"))
        assertTrue(inverted.html.contains("background: transparent"))
        // Inversion is for dark apps only.
        assertFalse(html(h).let { readerDocument(MessageBody("m1", html = h, attachments = emptyList()), false, server, colors, colors, invert = true) }.inverted)
    }

    @Test
    fun mailWithItsOwnDarkThemeUsesItOnlyInADarkApp() {
        val h = """<table><tr><td class="x">Hi</td></tr></table><style data-mael-dark>.x { color: #eee; background: #111; }</style>"""
        val d = inDark(h, invert = true)
        assertTrue(d.native)
        assertFalse(d.inverted)
        assertTrue(d.html.contains(".x { color: #eee; background: #111; }"))
        // In the light app, and when the person asks for the original, the dark rules are dropped.
        assertFalse(html(h).html.contains("#111"))
        val original = inDark(h, card = true)
        assertFalse(original.native)
        assertFalse(original.html.contains("#111"))
        // Only one style element survives: the page's own.
        assertEquals(1, Regex("<style").findAll(d.html).count())
    }

    @Test
    fun darkRulesCannotCloseTheirStyleElement() {
        val d = inDark("""<table></table><style data-mael-dark>.x{color:#eee}</style><script>x</script></style>""")
        assertFalse(d.html.contains("<script"))
        // The page's own style element is closed once, in the head; the dark rules carry no markup.
        assertEquals(1, Regex("</style>").findAll(d.html.substringBefore("<body>")).count())
        assertTrue(d.html.substringBefore("<body>").contains(".x{color:#eee}"))
    }

    @Test
    fun invertHexFlipsEachChannel() {
        assertEquals("#121214", invertHex("#ededeb"))
        assertEquals("#000000", invertHex("#ffffff"))
        assertEquals("#000000", invertHex("nope"))
    }

    @Test
    fun aSignatureHasNoCardTakesTheAppColoursAndShowsItsOwnPictures() {
        val dark = ReaderColors("#191919", "#1e1e1e", "#232b47", "#9baeff", "#ededeb", "#a5a4a0", "#3b3b3b", true)
        val sig = """<table><tr><td><b>Ada</b></td><td><img src="https://cdn.example.test/logo.png?a=1&amp;b=2"></td></tr></table><script>x()</script>"""
        val doc = signatureDocument(sig, server, dark)
        assertTrue(doc.html, doc.html.contains("background: transparent"))
        assertTrue(doc.html, doc.html.contains("color: #ededeb"))
        assertTrue("its own pictures may load", doc.html.contains("img-src data: https://mail.example.test/api/v1/messages/ https:"))
        assertFalse(doc.html.contains("<script"))
        assertEquals(setOf("https://cdn.example.test/logo.png?a=1&b=2"), httpsImageSources(sig))
        // Exactly those pictures are fetched; any other address is still refused.
        val policy = ReaderPolicy(server, allowImages = false, own = httpsImageSources(sig))
        assertEquals(ReaderRequest.ProxyImage, policy.decide("https://cdn.example.test/logo.png?a=1&b=2"))
        assertEquals(ReaderRequest.Blocked, policy.decide("https://cdn.example.test/other.png"))
        assertEquals(ReaderRequest.Blocked, ReaderPolicy(server, allowImages = false).decide("https://cdn.example.test/logo.png?a=1&b=2"))
    }

    @Test
    fun onlyHttpsPicturesCount() {
        assertEquals(
            setOf("https://a.example/x.png"),
            httpsImageSources("""<IMG alt='x' SRC='https://a.example/x.png'><img src="http://b.example/y.png"><img src="data:image/png;base64,AA"><img data-src="https://c.example/z.png">"""),
        )
    }

    @Test
    fun ownDarkMailGetsItsForgottenColoursFixedAndFitZoomIsApplied() {
        val h = """<table bgcolor="#ffffff"><tr><td style="color:#252a35">Title</td></tr></table><style data-mael-dark>td { background: #111 !important; }</style>"""
        val d = inDark(h)
        assertTrue(d.native)
        assertFalse(d.html.contains("#252a35"))
        assertFalse(d.html.contains("""bgcolor="#ffffff""""))
        assertFalse(d.html.contains("zoom"))
        assertTrue(readerDocument(MessageBody("m1", html = h, attachments = emptyList()), false, server, dark, colors, fit = 0.6f).html.contains("html { zoom: 0.6; }"))
        assertTrue(readerDocument(MessageBody("m1", html = h, attachments = emptyList()), false, server, dark, colors, pinch = 1.5f).html.contains("transform: scale(1.5)"))
    }
}
