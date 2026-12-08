package app.mael.data.mail

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertSame
import org.junit.Test

class KeepSameTest {
    private val a = thread("a")
    private val b = thread("b")

    @Test fun `an equal list is the previous list`() {
        val prev = listOf(a, b)
        assertSame(prev, keepSame(prev, listOf(a.copy(), b.copy())))
    }

    @Test fun `unchanged threads keep their instance, changed ones take the new one`() {
        val prev = listOf(a, b)
        val read = b.copy(unread = false)
        val out = keepSame(prev, listOf(a.copy(), read))
        assertNotSame(prev, out)
        assertSame(a, out[0])
        assertSame(read, out[1])
    }

    @Test fun `a reorder or a new thread is a new list with old instances kept`() {
        val c = thread("c")
        val out = keepSame(listOf(a, b), listOf(b.copy(), c, a.copy()))
        assertEquals(listOf("b", "c", "a"), out.map { it.id })
        assertSame(b, out[0])
        assertSame(a, out[2])
        assertNotSame(listOf(a, b), out)
    }
}
