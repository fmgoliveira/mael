package app.mael.ui.settings

import org.junit.Assert.assertEquals
import org.junit.Test

class HealthTextTest {
    private val now = 1_000_000_000_000L

    @Test fun `says how long ago`() {
        assertEquals("never", ago(null, now))
        assertEquals("just now", ago(now - 10_000, now))
        assertEquals("5 min ago", ago(now - 5 * 60_000, now))
        assertEquals("3 h ago", ago(now - 3 * 3_600_000, now))
        assertEquals("3 d ago", ago(now - 3 * 86_400_000, now))
    }

    @Test fun `formats durations`() {
        assertEquals("45 s", duration(45))
        assertEquals("12 min", duration(720))
        assertEquals("3 h 5 min", duration(3 * 3600 + 5 * 60))
        assertEquals("2 d 4 h", duration(2 * 86_400 + 4 * 3600))
    }

    @Test fun `formats sizes`() {
        assertEquals("512 B", bytesText(512))
        assertEquals("2.0 KB", bytesText(2048))
    }
}
