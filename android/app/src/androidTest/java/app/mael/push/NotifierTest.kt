package app.mael.push

import android.Manifest
import android.app.NotificationManager
import android.os.Build
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/** New-mail notifications on a real device: grouped per account, with Done / Mark read / inline Reply. */
@RunWith(AndroidJUnit4::class)
class NotifierTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val notifier = Notifier(context)
    private val nm = context.getSystemService(NotificationManager::class.java)

    @Before
    fun grant() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            InstrumentationRegistry.getInstrumentation().uiAutomation
                .grantRuntimePermission(context.packageName, Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    @After
    fun clear() = notifier.cancelAll()

    @Test
    fun showsAThreadWithItsActionsUnderAnAccountGroup() {
        notifier.show(NewMail("acc1", "t1"), null, NotificationText("Ada", "Lunch?", "Lunch?\nfree?"), replyable = true)
        eventually { nm.activeNotifications.size >= 2 }
        val active = nm.activeNotifications
        val thread = active.single { it.tag == Notifier.threadTag("t1") }.notification
        assertEquals("account:acc1", thread.group)
        assertEquals(listOf("Done", "Mark read", "Reply"), thread.actions.map { it.title.toString() })
        assertTrue("reply takes text inline", thread.actions[2].remoteInputs?.isNotEmpty() == true)
        assertTrue("group summary", active.any { it.tag == "account:acc1" && it.notification.group == "account:acc1" })
    }

    @Test
    fun showsTheButtonsChosenInSettings() {
        val chosen = listOf(NotifyAction.Done, NotifyAction.Delete, NotifyAction.Reply)
        notifier.show(NewMail("acc1", "t1"), null, NotificationText("Ada", "a", "a"), replyable = true, buttons = chosen)
        notifier.show(NewMail("acc1", "t2"), null, NotificationText("Bo", "b", "b"), replyable = false, buttons = chosen)
        eventually { nm.activeNotifications.count { it.tag?.startsWith("thread:") == true } == 2 }
        val active = nm.activeNotifications
        val t1 = active.single { it.tag == Notifier.threadTag("t1") }.notification
        val t2 = active.single { it.tag == Notifier.threadTag("t2") }.notification
        assertEquals(listOf("Done", "Delete", "Reply"), t1.actions.map { it.title.toString() })
        assertEquals("without a cached message there is no reply", listOf("Done", "Delete"), t2.actions.map { it.title.toString() })
    }

    @Test
    fun cancellingTheLastThreadOfAnAccountRemovesItsSummary() {
        notifier.show(NewMail("acc1", "t1"), null, NotificationText("Ada", "a", "a"), replyable = false)
        notifier.show(NewMail("acc1", "t2"), null, NotificationText("Bo", "b", "b"), replyable = false)
        eventually { nm.activeNotifications.count { it.tag?.startsWith("thread:") == true } == 2 }
        notifier.cancel("t1")
        eventually { nm.activeNotifications.none { it.tag == Notifier.threadTag("t1") } }
        assertTrue(nm.activeNotifications.any { it.tag == "account:acc1" })
        notifier.cancel("t2")
        eventually { nm.activeNotifications.none { it.tag == "account:acc1" || it.tag?.startsWith("thread:") == true } }
    }

    /** The notification service applies posts and cancels asynchronously. */
    private fun eventually(condition: () -> Boolean) {
        val until = System.currentTimeMillis() + 3_000
        while (!condition()) {
            assertTrue("condition not met in 3 s", System.currentTimeMillis() < until)
            Thread.sleep(50)
        }
    }
}
