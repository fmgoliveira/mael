package app.mael.ui.thread

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import app.mael.data.net.api
import app.mael.data.proto.AttachmentInfo
import app.mael.ui.components.Icon
import app.mael.ui.components.IconButton
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.Spinner
import app.mael.ui.format.formatBytes
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import java.io.File
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request

/**
 * Attachments of a received message: fetched from the server (`GET /messages/{id}/attachments/{aid}`) into
 * the app's cache, then handed to another app through a [FileProvider] — opened (View) or shared (Send, which
 * also offers "Save to Files" / Drive). Files never leave the cache except through the app the person picks.
 */
object AttachmentFiles {
    /** Folder under the cache dir that the FileProvider exposes (res/xml/file_paths.xml). */
    const val DIR = "attachments"

    /** Same as the manifest's provider authority. */
    fun authority(context: Context) = "${context.packageName}.files"

    /**
     * A file name safe to put on disk and show to another app: no folders, no control characters, no
     * characters file systems refuse, not hidden, at most 120 characters (the extension is kept).
     */
    fun safeName(name: String?, fallback: String = "attachment"): String {
        val cleaned = (name ?: "").map { c -> if (c.isISOControl() || c in "/\\:*?\"<>|") '_' else c }.joinToString("").trim().trimStart('.')
        val base = cleaned.ifBlank { fallback }
        if (base.length <= MAX_NAME) return base
        val ext = base.substringAfterLast('.', "").takeIf { it.isNotEmpty() && it.length <= 10 }
        return if (ext != null) base.take(MAX_NAME - ext.length - 1) + "." + ext else base.take(MAX_NAME)
    }

    /** Where attachment [a] of message [messageId] is kept: one folder per attachment, under its own name. */
    fun fileFor(cacheDir: File, a: AttachmentInfo): File {
        val folder = File(File(cacheDir, DIR), safeName(a.id, "id"))
        return File(folder, safeName(a.filename))
    }

    /** The server address of the attachment's bytes. */
    fun url(server: HttpUrl, messageId: String, a: AttachmentInfo): HttpUrl =
        server.api("messages/").newBuilder().addPathSegment(messageId).addPathSegment("attachments").addPathSegment(a.id).build()

    /** Fetches [a] (or reuses the copy already in the cache) with the signed-in client [http]. */
    suspend fun fetch(
        context: Context,
        http: OkHttpClient,
        server: HttpUrl,
        messageId: String,
        a: AttachmentInfo,
        onProgress: (Float) -> Unit = {},
    ): File =
        withContext(Dispatchers.IO) {
            val file = fileFor(context.cacheDir, a)
            if (file.isFile && file.length() == a.size) return@withContext file
            file.parentFile?.mkdirs()
            val part = File(file.parentFile, file.name + ".part")
            http.newCall(Request.Builder().url(url(server, messageId, a)).get().build()).execute().use { r ->
                if (!r.isSuccessful) throw IOException("HTTP ${r.code}")
                val total = r.body.contentLength().takeIf { it > 0 } ?: a.size
                part.outputStream().use { out ->
                    r.body.byteStream().use { input ->
                        val buf = ByteArray(64 * 1024)
                        var done = 0L
                        while (true) {
                            val n = input.read(buf)
                            if (n < 0) break
                            out.write(buf, 0, n)
                            done += n
                            if (total > 0) onProgress((done.toFloat() / total).coerceIn(0f, 1f))
                        }
                    }
                }
            }
            if (!part.renameTo(file)) {
                part.delete()
                throw IOException("could not keep the file")
            }
            file
        }

    private fun uri(context: Context, file: File): Uri = FileProvider.getUriForFile(context, authority(context), file)

    /** The media type to hand over: the attachment's own, or a generic one when it has none. */
    fun typeOf(a: AttachmentInfo): String = a.mime.lowercase().takeIf { it.contains('/') && !it.contains(' ') } ?: "application/octet-stream"

    /** Opens [file] in an app that can show it. False when no app can. */
    fun open(context: Context, file: File, a: AttachmentInfo): Boolean {
        val view = Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri(context, file), typeOf(a))
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        return try {
            context.startActivity(Intent.createChooser(view, "Open ${file.name}").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            true
        } catch (_: ActivityNotFoundException) {
            false
        }
    }

    /** Offers [file] to other apps (Save to Files, Drive, chat apps, …). */
    fun share(context: Context, file: File, a: AttachmentInfo) {
        val send = Intent(Intent.ACTION_SEND)
            .setType(typeOf(a))
            .putExtra(Intent.EXTRA_STREAM, uri(context, file))
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        context.startActivity(Intent.createChooser(send, "Save or share ${file.name}").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    private const val MAX_NAME = 120
}

/** One attachment: tap to open it, the download button to save or share it. Shows progress and failures. */
@Composable
internal fun AttachmentRow(messageId: String, a: AttachmentInfo, server: HttpUrl?, http: OkHttpClient) {
    val colors = MaelTheme.colors
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var busy by remember(a.id) { mutableStateOf(false) }
    var error by remember(a.id) { mutableStateOf<String?>(null) }
    var progress by remember(a.id) { mutableStateOf(0f) }
    val name = a.filename ?: "attachment"

    fun run(then: (File) -> Unit) {
        if (busy || server == null) return
        busy = true
        error = null
        progress = 0f
        scope.launch {
            try {
                then(AttachmentFiles.fetch(context, http, server, messageId, a) { p -> progress = p })
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                error = "Couldn't download $name. Check your connection and try again."
            } finally {
                busy = false
            }
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) {
        Row(
            Modifier
                .widthIn(max = 360.dp)
                .fillMaxWidth()
                .height(44.dp)
                .clip(RoundedCornerShape(MaelRadius.radiusMd))
                .background(colors.hoverFill)
                .clickable(enabled = server != null, onClickLabel = "Open $name", role = Role.Button) {
                    run { file -> if (!AttachmentFiles.open(context, file, a)) error = "No app on this phone can open $name. Use Save or share instead." }
                }
                .padding(start = MaelSpacing.space3)
                .testTag("attachment"),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
        ) {
            if (busy) Spinner() else Icon(MaelIcons.File, size = 18.dp, tint = colors.inkSubtle)
            Text(name, style = MaelTheme.type.label, color = colors.ink, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            // While it downloads, how far it got; the size otherwise.
            Text(if (busy) "${(progress * 100).toInt()}%" else formatBytes(a.size), style = MaelTheme.type.caption, color = colors.inkSubtle)
            IconButton(MaelIcons.Download, "Save or share $name", onClick = { run { AttachmentFiles.share(context, it, a) } }, enabled = server != null && !busy)
        }
        error?.let { Text(it, style = MaelTheme.type.caption, color = colors.danger) }
    }
}
