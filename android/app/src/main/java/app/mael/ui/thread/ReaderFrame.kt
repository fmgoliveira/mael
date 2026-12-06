package app.mael.ui.thread

import android.view.ViewGroup
import android.webkit.WebView
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.viewinterop.AndroidView
import app.mael.data.proto.MessageBody
import app.mael.data.reader.ReaderColors
import app.mael.data.reader.ReaderPolicy
import app.mael.data.reader.readerDocument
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

/** One message body in a locked-down WebView (see [lockDown] and [ReaderClient]). */
@Composable
fun ReaderFrame(
    body: MessageBody,
    allowImages: Boolean,
    server: HttpUrl,
    plainHttp: OkHttpClient,
    authHttp: OkHttpClient,
    modifier: Modifier = Modifier,
) {
    val colors = MaelTheme.colors
    val uri = LocalUriHandler.current
    val openLink = rememberUpdatedState<(String) -> Unit> { runCatching { uri.openUri(it) } }
    val doc = remember(body, allowImages, server, colors) {
        readerDocument(body, allowImages, server, colors.reader(), LightReader)
    }
    val policy = remember(server, allowImages) { ReaderPolicy(server, allowImages) }
    Box(
        modifier
            .fillMaxWidth()
            .heightIn(min = MaelSize.sizeControl)
            .clip(RoundedCornerShape(MaelRadius.radiusSm))
            .background(if (doc.native) Color.Transparent else MaelColorsLight.bg),
    ) {
        AndroidView(
            factory = { ctx ->
                readerWebView(ctx).apply {
                    layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
                }
            },
            update = { view: WebView ->
                if (view.tag != doc) {
                    view.tag = doc
                    view.webViewClient = ReaderClient(policy, plainHttp, authHttp, onLink = { openLink.value(it) })
                    view.loadDataWithBaseURL(server.newBuilder().encodedPath("/").build().toString(), doc.html, "text/html", "utf-8", null)
                }
            },
            onRelease = { it.destroy() },
            modifier = Modifier.fillMaxWidth().testTag("reader"),
        )
    }
}
