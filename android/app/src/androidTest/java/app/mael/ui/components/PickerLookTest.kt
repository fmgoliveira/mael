package app.mael.ui.components

import android.graphics.Bitmap
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextClearance
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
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
import app.mael.ui.theme.MaelTheme
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The Move to and Label as sheets with made-up folders: the tree, the ticks, search and a pick. */
@RunWith(AndroidJUnit4::class)
class PickerLookTest {
    @get:Rule val rule = createComposeRule()

    private fun box(id: String, name: String, role: MailboxRole = MailboxRole.Custom, parent: String? = null) =
        Mailbox(id = id, accountId = "a1", name = name, role = role, parentId = parent, unreadCount = 0, totalCount = 0)

    private val boxes = listOf(
        box("in", "Inbox", MailboxRole.Inbox), box("ar", "Archive", MailboxRole.Archive), box("se", "Sent", MailboxRole.Sent),
        box("tr", "Trash", MailboxRole.Trash), box("sp", "Spam", MailboxRole.Spam), box("dr", "Drafts", MailboxRole.Drafts),
        box("work", "Work"), box("clients", "Clients", parent = "work"), box("invoices", "Invoices", parent = "work"),
        box("travel", "Travel"), box("receipts", "Receipts"),
    )
    private val accounts = listOf(Account("a1", "Personal", "ada@example.com", Provider.Imap, 0, AccountStatus.Ok, position = 0))
    private val thread = ThreadSummary(
        id = "t", accountId = "a1", subject = "Trip", participants = listOf(Address("Grace", "grace@example.com")), snippet = "",
        lastDate = 0, unread = false, pinned = false, category = Category.People, labels = listOf("in", "travel"),
        hasAttachments = false, messageCount = 1,
    )

    private fun shot(name: String) {
        rule.waitForIdle()
        Thread.sleep(600)
        val dir = File(InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null), "shots/picker").apply { mkdirs() }
        File(dir, "$name.png").outputStream().use { rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun show(kind: PickerKind, dark: Boolean, onPick: (PickerRow) -> Unit) {
        rule.setContent {
            MaelTheme(darkTheme = dark) {
                Canvas { Box(Modifier.fillMaxSize()) }
                MailboxPickerSheet(kind, listOf(thread), boxes, accounts, onPick = onPick, onDismiss = {})
            }
        }
    }

    @Test fun moveTree() {
        var picked: PickerRow? = null
        show(PickerKind.Move, dark = false) { picked = it }
        rule.onNodeWithText("Move to").assertExists()
        rule.onNodeWithText("Clients").assertExists()
        rule.onAllNodesWithText("Drafts").assertCountEquals(0)
        shot("move-light")
        rule.onNodeWithText("Invoices").performClick()
        rule.runOnIdle { assertEquals("invoices", picked?.id) }
    }

    @Test fun createLabel() {
        var created: Pair<String, String>? = null
        // The host adds the new label to the mailboxes and the thread, as the pending ops do.
        var shownBoxes by mutableStateOf(boxes)
        var shownThread by mutableStateOf(thread)
        rule.setContent {
            MaelTheme(darkTheme = false) {
                Canvas { Box(Modifier.fillMaxSize()) }
                MailboxPickerSheet(
                    PickerKind.Label, listOf(shownThread), shownBoxes, accounts, onPick = {}, onDismiss = {},
                    onCreate = { account, name ->
                        created = account to name
                        shownBoxes = shownBoxes + box("mb-new", name)
                        shownThread = shownThread.copy(labels = shownThread.labels + "mb-new")
                    },
                )
            }
        }
        rule.onNode(hasSetTextAction()).performTextInput("work")
        rule.onAllNodesWithText("Create label", substring = true).assertCountEquals(0)
        rule.onNode(hasSetTextAction()).performTextClearance()
        rule.onNode(hasSetTextAction()).performTextInput("Spam")
        rule.onNodeWithText("Create label “Spam”").performClick()
        rule.onNodeWithText("A label or folder named Spam already exists.").assertExists()
        shot("create-taken")
        rule.onNode(hasSetTextAction()).performTextClearance()
        rule.onNode(hasSetTextAction()).performTextInput("Taxes 2026")
        shot("create-offer")
        rule.onNodeWithText("Create label “Taxes 2026”").performClick()
        rule.runOnIdle { assertEquals("a1" to "Taxes 2026", created) }
        rule.onAllNodesWithText("Create label", substring = true).assertCountEquals(0)
        // The search field and the new, ticked row.
        rule.onAllNodesWithText("Taxes 2026").assertCountEquals(2)
        shot("create-done")
    }

    @Test fun labelsSearchDark() {
        var picked: PickerRow? = null
        show(PickerKind.Label, dark = true) { picked = it }
        rule.onAllNodesWithText("Inbox").assertCountEquals(0)
        shot("labels-dark")
        rule.onNodeWithText("Search labels").performTextInput("trv")
        rule.onAllNodesWithText("Work").assertCountEquals(0)
        shot("labels-search-dark")
        rule.onNodeWithText("Travel").performClick()
        rule.runOnIdle { assertEquals(true, picked?.checked) }
    }
}
