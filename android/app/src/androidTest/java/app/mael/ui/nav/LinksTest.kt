package app.mael.ui.nav

import android.content.ComponentName
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.MainActivity
import app.mael.push.Notifier
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Share and mailto: intents (#61): the system offers Mael for them, and each opens the right composer. */
@RunWith(AndroidJUnit4::class)
class LinksTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val own = context.packageName
    private val photo = Uri.parse("content://media/external/images/media/42")
    private val main = ComponentName(context, MainActivity::class.java)

    private fun handledByMael(intent: Intent): Boolean =
        context.packageManager.queryIntentActivities(intent.setPackage(own), PackageManager.MATCH_DEFAULT_ONLY)
            .any { it.activityInfo.name == main.className }

    @Test
    fun theSystemOffersMaelForSharesAndMailto() {
        assertTrue(handledByMael(Intent(Intent.ACTION_SEND).setType("image/jpeg")))
        assertTrue(handledByMael(Intent(Intent.ACTION_SEND).setType("text/plain")))
        assertTrue(handledByMael(Intent(Intent.ACTION_SEND_MULTIPLE).setType("image/*")))
        assertTrue(handledByMael(Intent(Intent.ACTION_SENDTO, Uri.parse("mailto:ada@example.com"))))
        assertTrue(handledByMael(Intent(Intent.ACTION_VIEW, Uri.parse("mailto:ada@example.com"))))
    }

    @Test
    fun aSharedPhotoOpensTheComposerWithTheAttachment() {
        val intent = Intent(Intent.ACTION_SEND)
            .setType("image/jpeg")
            .putExtra(Intent.EXTRA_STREAM, photo)
            .putExtra(Intent.EXTRA_SUBJECT, "Trip\r\nphotos")
            .putExtra(Intent.EXTRA_TEXT, "Look at this")
        assertEquals(
            Routes.Composer(subject = "Trip photos", body = "Look at this", attachments = listOf(photo.toString())),
            routeFor(intent, own),
        )
    }

    @Test
    fun severalSharedFilesAndRecipients() {
        val second = Uri.parse("content://com.example.files/doc/7")
        val intent = Intent(Intent.ACTION_SEND_MULTIPLE)
            .setType("*/*")
            .putParcelableArrayListExtra(Intent.EXTRA_STREAM, arrayListOf(photo, second))
            .putExtra(Intent.EXTRA_EMAIL, arrayOf("ada@example.com", "bo@example.com"))
            .putExtra(Intent.EXTRA_CC, arrayOf("cy@example.com"))
        val r = routeFor(intent, own) as Routes.Composer
        assertEquals(listOf(photo.toString(), second.toString()), r.attachments)
        assertEquals("ada@example.com, bo@example.com", r.to)
        assertEquals("cy@example.com", r.cc)
    }

    @Test
    fun aShareCannotAttachMaelsOwnFiles() {
        val intent = Intent(Intent.ACTION_SEND_MULTIPLE)
            .setType("*/*")
            .putParcelableArrayListExtra(
                Intent.EXTRA_STREAM,
                arrayListOf(
                    Uri.parse("file:///data/data/$own/databases/mael.db"),
                    Uri.parse("content://$own.androidx-startup/x"),
                    photo,
                ),
            )
        assertEquals(listOf(photo.toString()), (routeFor(intent, own) as Routes.Composer).attachments)
    }

    @Test
    fun mailtoOpensAPrefilledComposer() {
        val intent = Intent(Intent.ACTION_SENDTO, Uri.parse("mailto:ada@example.com?subject=Hi%20there&body=Line"))
        assertEquals(Routes.Composer(to = "ada@example.com", subject = "Hi there", body = "Line"), routeFor(intent, own))
        assertNull(routeFor(Intent(Intent.ACTION_VIEW, Uri.parse("https://example.com")), own))
    }

    @Test
    fun aNotificationOpensItsThread() {
        val intent = Intent(Notifier.ACTION_OPEN).putExtra(Notifier.EXTRA_THREAD, "t1")
        assertEquals(Routes.Thread("t1"), routeFor(intent, own))
        assertNull(routeFor(Intent(Intent.ACTION_MAIN), own))
    }
}
