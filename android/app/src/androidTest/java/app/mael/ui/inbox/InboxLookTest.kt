package app.mael.ui.inbox

import android.graphics.Bitmap
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.data.proto.Account
import app.mael.data.proto.AccountStatus
import app.mael.data.proto.Address
import app.mael.data.proto.Category
import app.mael.data.proto.Mailbox
import app.mael.data.proto.MailboxRole
import app.mael.data.proto.Provider
import app.mael.data.proto.ThreadSummary
import app.mael.data.proto.WakeReason
import app.mael.data.settings.Density
import app.mael.data.settings.DevicePrefs
import app.mael.ui.components.Canvas
import app.mael.ui.theme.MaelTheme
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The list and the drawer with made-up mail, in both themes and all densities; screenshots are kept for review. */
@RunWith(AndroidJUnit4::class)
class InboxLookTest {
    @get:Rule val rule = createComposeRule()

    private val now = System.currentTimeMillis()
    private val accounts = listOf(
        Account("a1", "Personal", "ada@example.com", Provider.Gmail, 1, AccountStatus.Ok, position = 0),
        Account("a2", "University", "ada@uni.example", Provider.Imap, 4, AccountStatus.AuthError, position = 1),
    )
    private val mailboxes = listOf(
        Mailbox("in1", "a1", "INBOX", MailboxRole.Inbox, unreadCount = 3, totalCount = 40),
        Mailbox("sent1", "a1", "Sent", MailboxRole.Sent, unreadCount = 0, totalCount = 9),
        Mailbox("work", "a1", "Work", MailboxRole.Custom, unreadCount = 1, totalCount = 5),
        Mailbox("clients", "a1", "Work/Clients", MailboxRole.Custom, unreadCount = 0, totalCount = 2),
        Mailbox("in2", "a2", "INBOX", MailboxRole.Inbox, unreadCount = 1, totalCount = 12),
    )

    private fun t(
        id: String,
        name: String,
        subject: String,
        snippet: String,
        ago: Long,
        unread: Boolean = false,
        category: Category = Category.People,
        account: String = "a1",
        labels: List<String> = listOf("in1"),
        pinned: Boolean = false,
        count: Int = 1,
        clip: Boolean = false,
        snoozed: Long? = null,
        wake: WakeReason? = null,
    ) = ThreadSummary(
        id = id, accountId = account, subject = subject, participants = listOf(Address(name, "${id}@example.com")),
        snippet = snippet, lastDate = now - ago, unread = unread, pinned = pinned, category = category, labels = labels,
        hasAttachments = clip, messageCount = count, snoozedUntil = snoozed, wakeReason = wake,
    )

    private val threads = listOf(
        t("p", "Grace Hopper", "Compiler notes for Thursday", "I've attached the draft and a few ideas.", 3_600_000, pinned = true, clip = true, count = 3),
        t("n1", "GitHub", "Your weekly digest", "12 new stars", 7_200_000, unread = true, category = Category.Notifications),
        t("n2", "Revolut", "Statement ready", "Your November statement", 9_000_000, category = Category.Notifications),
        t("nl", "The Verge", "Installer: the best gadgets", "This week in tech", 20_000_000, category = Category.Newsletters),
        t("a", "Alan Turing", "Lunch on Friday?", "Thinking of the place by the river, around one.", 600_000, unread = true, labels = listOf("in1", "work")),
        t("b", "Katherine Johnson", "Trajectory review", "Numbers attached, have a look before we meet.", 5_400_000, unread = true, account = "a2", labels = listOf("in2"), count = 2, wake = WakeReason.Reminder),
        t("c", "Linus", "Re: patch v3", "Applied, thanks.", 90_000_000, labels = listOf("in1", "work", "clients")),
        t("d", "Margaret Hamilton", "Flight software", "Back from a snooze.", 200_000_000, wake = WakeReason.Snooze),
    )

    private fun state(density: Density, view: String = ALL_INBOXES, collapsed: Set<String> = setOf("newsletters")) = InboxState(
        loaded = true,
        view = view,
        entries = buildEntries(threads.sortedByDescending { it.lastDate }, SmartOptions(collapsed = collapsed)),
        threads = threads.associateBy { it.id },
        accounts = accounts,
        prefs = DevicePrefs(density = density),
        mailboxes = mailboxes,
        counts = mapOf(ALL_INBOXES to 4, "account:a1" to 3, "account:a2" to 1, "drafts" to 2),
    )

    private fun shot(name: String) {
        rule.waitForIdle()
        val dir = File(InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null), "shots").apply { mkdirs() }
        File(dir, "$name.png").outputStream().use { rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun list(dark: Boolean, density: Density, collapsed: Set<String> = setOf("newsletters"), name: String? = null) {
        var opened by mutableStateOf<String?>(null)
        rule.setContent {
            MaelTheme(darkTheme = dark) {
                Canvas {
                    Column(Modifier.statusBarsPadding()) {
                        ListBar("Inbox", offline = false, onMenu = {})
                        ThreadList(state(density, collapsed = collapsed), onOpen = { opened = it }, onLongPress = {}, onSwipe = { _, _ -> }, onToggleGroup = {}, onDoneAll = {})
                    }
                }
            }
        }
        rule.onNodeWithText("Lunch on Friday?", substring = true).assertExists()
        shot(name ?: "inbox-${density.name.lowercase()}-${if (dark) "dark" else "light"}")
        rule.onNodeWithText("Lunch on Friday?", substring = true).performClick()
        rule.runOnIdle { assertEquals("a", opened) }
    }

    @Test fun comfortableLight() = list(dark = false, Density.Comfortable)
    @Test fun comfortableDark() = list(dark = true, Density.Comfortable)
    @Test fun cozyLight() = list(dark = false, Density.Cozy)
    @Test fun compactDark() = list(dark = true, Density.Compact)

    private val allFolded = setOf("pinned", "invitations", "notifications", "newsletters")

    @Test fun categoriesFoldedLight() = list(dark = false, Density.Comfortable, allFolded, "categories-folded-light")
    @Test fun categoriesFoldedDark() = list(dark = true, Density.Comfortable, allFolded, "categories-folded-dark")
    @Test fun categoriesOpenDark() = list(dark = true, Density.Comfortable, emptySet(), "categories-open-dark")
    @Test fun categoriesFoldedCompact() = list(dark = false, Density.Compact, allFolded, "categories-folded-compact-light")

    @Test fun drawerShowsViewsAccountsAndFolders() {
        var view by mutableStateOf(ALL_INBOXES)
        rule.setContent {
            MaelTheme(darkTheme = true) {
                Canvas {
                    MailDrawer(
                        open = true, onClose = {}, state = state(Density.Comfortable, view), online = true, syncing = false,
                        onView = { view = it }, onCompose = {}, onSettings = {},
                    )
                }
            }
        }
        rule.onNodeWithText("All inboxes").assertIsSelected()
        rule.onNodeWithContentDescription("Show folders of Personal").performClick()
        rule.onNodeWithText("Clients").assertExists()
        shot("drawer-dark")
        rule.onNodeWithText("Work").performClick()
        rule.runOnIdle { assertEquals("mailbox:work", view) }
        rule.onNodeWithText("Spam").performClick()
        rule.runOnIdle { assertEquals("spam", view) }
    }
}
