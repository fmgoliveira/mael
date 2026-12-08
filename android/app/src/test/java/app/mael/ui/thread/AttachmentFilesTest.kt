package app.mael.ui.thread

import app.mael.data.proto.AttachmentInfo
import java.io.File
import okhttp3.HttpUrl.Companion.toHttpUrl
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class AttachmentFilesTest {
    private fun a(name: String?, mime: String = "application/pdf", id: String = "att1") =
        AttachmentInfo(id = id, filename = name, mime = mime, size = 10, inline = false)

    @Test
    fun namesAreSafeOnDiskAndKeepTheirExtension() {
        assertEquals("Report Q4.pdf", AttachmentFiles.safeName("Report Q4.pdf"))
        assertEquals("_.._etc_passwd", AttachmentFiles.safeName("/../etc/passwd"))
        assertEquals("a_b_c.txt", AttachmentFiles.safeName("a\\b\nc.txt"))
        assertEquals("env", AttachmentFiles.safeName(".env"))
        assertEquals("attachment", AttachmentFiles.safeName(null))
        assertEquals("attachment", AttachmentFiles.safeName("   "))
        val long = AttachmentFiles.safeName("x".repeat(300) + ".docx")
        assertEquals(120, long.length)
        assertTrue(long.endsWith(".docx"))
    }

    @Test
    fun eachAttachmentHasItsOwnFolderUnderTheSharedOne() {
        val f = AttachmentFiles.fileFor(File("/cache"), a("../x.pdf", id = "../id"))
        assertEquals(File(File(File("/cache"), "attachments"), "_id"), f.parentFile)
        assertEquals("_x.pdf", f.name)
    }

    @Test
    fun theServerAddressAndTheTypeHandedOver() {
        assertEquals(
            "https://mail.example.test/api/v1/messages/m%2F1/attachments/att1",
            AttachmentFiles.url("https://mail.example.test/".toHttpUrl(), "m/1", a("x.pdf")).toString(),
        )
        assertEquals("application/pdf", AttachmentFiles.typeOf(a("x", "Application/PDF")))
        assertEquals("application/octet-stream", AttachmentFiles.typeOf(a("x", "")))
        assertEquals("application/octet-stream", AttachmentFiles.typeOf(a("x", "text/html; x")))
    }
}
