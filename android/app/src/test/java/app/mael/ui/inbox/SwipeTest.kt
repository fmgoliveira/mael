package app.mael.ui.inbox

import org.junit.Assert.assertEquals
import org.junit.Test

class SwipeTest {
    private val w = 1000f

    @Test fun `thresholds select the slot on each side`() {
        assertEquals(SwipeSlot.None, slotAt(199f, w))
        assertEquals(SwipeSlot.RightShort, slotAt(200f, w))
        assertEquals(SwipeSlot.RightShort, slotAt(549f, w))
        assertEquals(SwipeSlot.RightLong, slotAt(550f, w))
        assertEquals(SwipeSlot.None, slotAt(-199f, w))
        assertEquals(SwipeSlot.LeftShort, slotAt(-200f, w))
        assertEquals(SwipeSlot.LeftLong, slotAt(-550f, w))
        assertEquals(SwipeSlot.None, slotAt(500f, 0f))
    }

    @Test fun `defaults follow the design system`() {
        val c = SwipeConfig()
        assertEquals(SwipeAction.Done, c.actionFor(SwipeSlot.RightShort))
        assertEquals(SwipeAction.Pin, c.actionFor(SwipeSlot.RightLong))
        assertEquals(SwipeAction.Snooze, c.actionFor(SwipeSlot.LeftShort))
        assertEquals(SwipeAction.Delete, c.actionFor(SwipeSlot.LeftLong))
    }

    @Test fun `an empty long slot falls back to the short action`() {
        val c = SwipeConfig(rightLong = SwipeAction.None, leftShort = SwipeAction.MarkRead, leftLong = SwipeAction.None)
        assertEquals(SwipeAction.Done, c.actionFor(SwipeSlot.RightLong))
        assertEquals(SwipeAction.MarkRead, c.actionFor(SwipeSlot.LeftLong))
    }
}
