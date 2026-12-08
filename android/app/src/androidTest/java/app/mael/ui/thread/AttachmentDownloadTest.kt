package app.mael.ui.thread

import androidx.core.content.FileProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.data.proto.AttachmentInfo
import kotlinx.coroutines.runBlocking
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * An attachment is fetched from the server's attachment address into the cache (with progress), and the app's
 * FileProvider can hand it to another app. Opening it in another app is left to the person.
 */
@RunWith(AndroidJUnit4::class)
class AttachmentDownloadTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun fetchesIntoTheCacheAndCanBeHandedToAnotherApp(): Unit = runBlocking {
        val bytes = ByteArray(300_000) { (it % 251).toByte() }
        val asked = mutableListOf<String>()
        val http = OkHttpClient.Builder().addInterceptor { chain ->
            asked += chain.request().url.toString()
            Response.Builder().request(chain.request()).protocol(Protocol.HTTP_1_1).code(200).message("OK")
                .body(bytes.toResponseBody("application/pdf".toMediaType())).build()
        }.build()
        val a = AttachmentInfo(id = "att-test", filename = "Plan Q4.pdf", mime = "application/pdf", size = bytes.size.toLong(), inline = false)
        AttachmentFiles.fileFor(context.cacheDir, a).delete()
        val steps = mutableListOf<Float>()
        val file = AttachmentFiles.fetch(context, http, "https://mail.example.test/".toHttpUrl(), "m1", a) { steps += it }
        assertEquals(listOf("https://mail.example.test/api/v1/messages/m1/attachments/att-test"), asked)
        assertArrayEquals(bytes, file.readBytes())
        assertEquals("Plan Q4.pdf", file.name)
        assertTrue("progress grows to 100%: $steps", steps.size > 1 && steps.zipWithNext().all { (x, y) -> y >= x } && steps.last() == 1f)
        // A second open reuses the copy.
        AttachmentFiles.fetch(context, http, "https://mail.example.test/".toHttpUrl(), "m1", a)
        assertEquals(1, asked.size)
        val uri = FileProvider.getUriForFile(context, AttachmentFiles.authority(context), file)
        assertEquals("content", uri.scheme)
        context.contentResolver.openInputStream(uri)!!.use { assertArrayEquals(bytes, it.readBytes()) }
        file.delete()
        Unit
    }
}
