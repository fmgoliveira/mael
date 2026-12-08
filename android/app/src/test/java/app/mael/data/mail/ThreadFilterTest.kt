package app.mael.data.mail

import app.mael.data.proto.Category
import app.mael.data.proto.WakeReason
import org.junit.Assert.assertTrue
import org.junit.Test

class ThreadFilterTest {
    private val mb = MailboxIndex(testMailboxes)

    private val sample = listOf(
        thread("inbox"),
        thread("pinned", pinned = true),
        thread("news", category = Category.Newsletters),
        thread("archived", labels = listOf("ar")),
        thread("trash", labels = listOf("tr")),
        thread("spam", labels = listOf("sp")),
        thread("work", labels = listOf("work", "ar")),
        thread("snoozed", labels = listOf("ar")).copy(snoozedUntil = 9),
        thread("screened").copy(screened = true),
        thread("reminder", labels = listOf("ar")).copy(wakeReason = WakeReason.Reminder),
    )

    @Test fun `a filter never drops a thread its view holds`() {
        val views = listOf(
            "all_inboxes", "category:newsletters", "category:people", "snoozed", "new_senders",
            "mailbox:work", "pinned", "drafts", "sent", "spam", "trash",
        )
        for (view in views) {
            val f = filterFor(view, mb) ?: continue
            for (t in sample.filter { inView(it, view, mb) }) {
                assertTrue("${t.id} is in $view but the filter drops it", f.accepts(t))
            }
        }
    }

    @Test fun `done has no filter and reads everything`() {
        assertTrue(filterFor("done", mb) == null)
    }
}
