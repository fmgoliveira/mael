package app.mael.ui.thread

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class NotesTest {
    @Test fun previewUsesTheFirstNonEmptyLine() = assertEquals("call back Monday", notePreview("\n  call back Monday \nsecond"))

    @Test fun previewIsCutWithAnEllipsis() {
        val p = notePreview("x".repeat(200), 10)
        assertEquals(10, p.length)
        assertTrue(p.endsWith("…"))
    }

    @Test fun previewOfNoNoteIsEmpty() = assertEquals("", notePreview(null))

    @Test fun surroundingWhitespaceIsNotAChange() = assertFalse(noteChanged("hi", " hi\n"))

    @Test fun aMissingNoteCountsAsEmpty() {
        assertFalse(noteChanged(null, ""))
        assertTrue(noteChanged(null, "a"))
    }
}
