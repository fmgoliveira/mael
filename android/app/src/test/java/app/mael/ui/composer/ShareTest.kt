package app.mael.ui.composer

import app.mael.ui.nav.Routes
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Same cases as web/src/lib/platform/mailto.test.ts, plus the shared-file guard. */
class ShareTest {
    @Test
    fun readsAPlainAddress() {
        assertEquals(Routes.Composer(to = "ana@example.com"), parseMailto("mailto:ana@example.com"))
    }

    @Test
    fun readsEveryFieldAndDecodesThem() {
        assertEquals(
            Routes.Composer(to = "a@x.io, b@x.io", cc = "c@x.io", bcc = "d@x.io", subject = "Hello there", body = "Hi\nbye now"),
            parseMailto("mailto:a@x.io,b@x.io?cc=c%40x.io&bcc=d@x.io&subject=Hello%20there&body=Hi%0D%0Abye+now"),
        )
    }

    @Test
    fun acceptsAnAddressOnlyInTo() {
        assertEquals(Routes.Composer(to = "a@x.io", subject = "s"), parseMailto("mailto:?to=a@x.io&subject=s"))
    }

    @Test
    fun opensAnEmptyComposerForABareMailto() {
        assertEquals(Routes.Composer(), parseMailto("mailto:"))
        assertEquals(Routes.Composer(to = "a@x.io"), parseMailto("MAILTO:a@x.io"))
    }

    @Test
    fun dropsInvalidAddressesAndStripsLineBreaksFromTheSubject() {
        val r = parseMailto("mailto:not-an-address,ok@x.io?subject=a%0D%0ABcc:%20evil@x.io")
        assertEquals("ok@x.io", r?.to)
        assertEquals("a Bcc: evil@x.io", r?.subject)
    }

    @Test
    fun ignoresOtherSchemes() {
        assertNull(parseMailto("https://x.io"))
        assertNull(parseMailto("javascript:alert(1)"))
    }

    @Test
    fun keepsBrokenEscapesAsTyped() {
        assertEquals("100%", parseMailto("mailto:?subject=100%")?.subject)
    }

    @Test
    fun onlyOtherAppsContentUrisAreShareable() {
        assertTrue(isShareableUri("content", "com.google.android.apps.photos.contentprovider", "app.mael"))
        assertTrue(isShareableUri("content", "media", "app.mael"))
        assertFalse(isShareableUri("file", null, "app.mael"))
        assertFalse(isShareableUri("content", "app.mael.androidx-startup", "app.mael"))
        assertFalse(isShareableUri("content", "app.mael", "app.mael"))
        assertFalse(isShareableUri("content", "media;app.mael.files", "app.mael"))
        assertFalse(isShareableUri("content", "", "app.mael"))
        assertFalse(isShareableUri("https", "example.com", "app.mael"))
    }
}
