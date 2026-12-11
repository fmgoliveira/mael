package app.mael.ui.inbox

import org.junit.Assert.assertEquals
import org.junit.Test

class SwipeTest {
    @Test fun `thresholds are dp distances on a wide row`() {
        // A 1600 dp tablet at density 2: 72 dp = 144 px, 180 dp = 360 px, however wide the row.
        val w = 3200f
        val d = 2f
        assertEquals(SwipeSlot.None, slotAt(143f, w, d))
        assertEquals(SwipeSlot.RightShort, slotAt(144f, w, d))
        assertEquals(SwipeSlot.RightShort, slotAt(359f, w, d))
        assertEquals(SwipeSlot.RightLong, slotAt(360f, w, d))
        assertEquals(SwipeSlot.None, slotAt(-143f, w, d))
        assertEquals(SwipeSlot.LeftShort, slotAt(-144f, w, d))
        assertEquals(SwipeSlot.LeftLong, slotAt(-360f, w, d))
        assertEquals(SwipeSlot.None, slotAt(500f, 0f, d))
    }

    @Test fun `thresholds are capped by a narrow row`() {
        // 200 px row at density 1: caps are 40 px and 110 px.
        assertEquals(SwipeSlot.None, slotAt(39f, 200f, 1f))
        assertEquals(SwipeSlot.RightShort, slotAt(40f, 200f, 1f))
        assertEquals(SwipeSlot.RightLong, slotAt(110f, 200f, 1f))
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
