package app.mael.ui.thread

import app.mael.data.proto.TrackerHit
import app.mael.data.proto.TrackerKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TrackersTest {
    private fun hit(kind: TrackerKind) = TrackerHit("t.example.com", kind)

    @Test
    fun noChipWhenNotAnalysedOrNoneFound() {
        assertNull(trackerChipText(null))
        assertNull(trackerChipText(emptyList()))
    }

    @Test
    fun wordsMatchTheWebClient() {
        assertEquals("1 tracker blocked", trackerChipText(listOf(hit(TrackerKind.Pixel))))
        assertEquals("2 trackers blocked", trackerChipText(listOf(hit(TrackerKind.Pixel), hit(TrackerKind.Beacon))))
        assertEquals("1 tracked link", trackerChipText(listOf(hit(TrackerKind.Link))))
        assertEquals("2 known trackers", trackerChipText(listOf(hit(TrackerKind.Pixel), hit(TrackerKind.Link))))
    }
}
