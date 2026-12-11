package app.mael.ui.thread

import android.view.ViewGroup
import android.webkit.WebView
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.viewinterop.AndroidView
import app.mael.data.proto.MessageBody
import app.mael.data.reader.ReaderColors
import app.mael.data.reader.ReaderPolicy
import app.mael.data.reader.httpsImageSources
import app.mael.data.reader.readerDocument
import app.mael.data.reader.signatureDocument
import app.mael.ui.theme.MaelColors
import app.mael.ui.theme.MaelColorsLight
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSize
import app.mael.ui.theme.MaelTheme
import okhttp3.HttpUrl
import okhttp3.OkHttpClient

private fun Color.hex(): String = "#%06X".format(toArgb() and 0xFFFFFF)

/** Reader colours from the app theme. */
fun MaelColors.reader(): ReaderColors =
    ReaderColors(bg.hex(), bgInset.hex(), accentSoft.hex(), accentInk.hex(), ink.hex(), inkMuted.hex(), lineStrong.hex(), isDark)

/** The light theme, for styled mail (it is drawn on a white card, as on the web). */
val LightReader: ReaderColors = with(MaelColorsLight) {
    ReaderColors(bg.hex(), bgInset.hex(), accentSoft.hex(), accentInk.hex(), ink.hex(), inkMuted.hex(), lineStrong.hex(), false)
}

/**
 * One message body in a locked-down WebView (see [lockDown] and [ReaderClient]). In a dark app, styled mail
 * is inverted when [dark] is on and otherwise sits on a white card (web `MessageFrame`); mail with a dark
 * theme of its own uses it unless the person asked for the [original]. A [signature] (the person's own) has no
 * card, takes the app's colours and shows its own pictures ([signatureDocument]).
 */
@Composable
fun ReaderFrame(
    body: MessageBody,
    allowImages: Boolean,
    server: HttpUrl,
    plainHttp: OkHttpClient,
    authHttp: OkHttpClient,
    modifier: Modifier = Modifier,
    dark: Boolean = false,
    original: Boolean = false,
    signature: Boolean = false,
) {
    val colors = MaelTheme.colors
    val uri = LocalUriHandler.current
    val openLink = rememberUpdatedState<(String) -> Unit> { runCatching { uri.openUri(it) } }
    // Fixed-width mail wider than the screen is shrunk to fit: the reader measures the page and asks for a zoom.
    var fit by remember(body, allowImages, server, colors, dark, original, signature) { mutableFloatStateOf(1f) }
    // The person's pinch zoom on top of the fit (1 = none); reset when the message or its rendering changes.
    var pinch by remember(body, allowImages, server, colors, dark, original, signature) { mutableFloatStateOf(1f) }
    val doc = remember(body, allowImages, server, colors, dark, original, signature, fit, pinch) {
        if (signature) signatureDocument(body.html.orEmpty(), server, colors.reader())
        else readerDocument(body, allowImages, server, colors.reader(), LightReader, invert = dark, card = original, fit = fit, pinch = pinch)
    }
    val policy = remember(server, allowImages, signature, body) {
        ReaderPolicy(server, allowImages, own = if (signature) httpsImageSources(body.html.orEmpty()) else emptySet())
    }
    val pool = LocalReaderPool.current
    // The message's height in px, from its frame: Compose sizes the reader by it (see [ReaderTouchFrame.onFull]).
    var full by remember(body.messageId) { mutableIntStateOf(0) }
    val density = LocalDensity.current
    Box(
        modifier
            .fillMaxWidth()
            .heightIn(min = MaelSize.sizeControl)
            .clip(RoundedCornerShape(MaelRadius.radiusSm))
            // Styled mail in a dark app keeps its own colours on a white card; everywhere else it has no fill.
            .background(if (colors.isDark && !doc.native && !doc.inverted) MaelColorsLight.bg else Color.Transparent),
    ) {
        AndroidView(
            factory = { ctx ->
                val make = { c: android.content.Context ->
                    ReaderTouchFrame(c).apply {
                        addView(readerWebView(c), ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
                    }
                }
                pool?.obtain(body.messageId, ctx, make) ?: make(ctx)
            },
            update = { frame: ReaderTouchFrame ->
                frame.onFull = { full = it }
                frame.onTooWide = { if (!signature && fit == 1f && pinch == 1f) fit = it }
                frame.zoomable = !signature
                frame.pinch = pinch
                frame.onPinch = { pinch = it }
                if (frame.full > 0) full = frame.full
                val view = frame.getChildAt(0) as WebView
                if (view.tag != doc) {
                    view.tag = doc
                    // A reload at the fitted zoom is measured too, but never zoomed again.
                    if (fit == 1f && pinch == 1f) frame.rearmFit()
                    view.webViewClient = ReaderClient(policy, plainHttp, authHttp, onLink = { openLink.value(it) })
                    view.loadDataWithBaseURL(server.newBuilder().encodedPath("/").build().toString(), doc.html, "text/html", "utf-8", null)
                }
            },
            // A pooled reader outlives its card (see [ReaderPool]); any other is done with.
            onRelease = { frame -> if (pool?.owns(frame) != true) (frame.getChildAt(0) as? WebView)?.destroy() },
            modifier = Modifier
                .fillMaxWidth()
                .then(if (full > 0) Modifier.height(with(density) { full.toDp() }) else Modifier)
                .testTag("reader"),
        )
    }
}
