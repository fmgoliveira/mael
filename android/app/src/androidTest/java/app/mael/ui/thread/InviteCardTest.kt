package app.mael.ui.thread

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.assertWidthIsAtLeast
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.mael.data.net.ApiException
import app.mael.data.proto.Address
import app.mael.data.proto.ApiError
import app.mael.data.proto.Invite
import app.mael.data.proto.InviteAttendee
import app.mael.data.proto.InviteMethod
import app.mael.data.proto.InviteTime
import app.mael.data.proto.RsvpResponse
import app.mael.ui.components.Canvas
import app.mael.ui.theme.MaelTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The invitation card: what it shows, the three answers, the answer coming back, and a failed answer. */
@RunWith(AndroidJUnit4::class)
class InviteCardTest {
    @get:Rule val rule = createComposeRule()

    private val base = Invite(
        method = InviteMethod.Request,
        title = "Sync",
        start = InviteTime("2024-12-05T15:00:00Z", null, false),
        end = InviteTime("2024-12-05T16:00:00Z", null, false),
        location = "Room 4",
        organizer = Address("Ana", "ana@example.com"),
        attendees = listOf(
            InviteAttendee(Address(null, "me@example.com"), null),
            InviteAttendee(Address(null, "bo@example.com"), RsvpResponse.Accepted),
            InviteAttendee(Address(null, "cy@example.com"), null),
        ),
        recurring = true,
        canRespond = true,
    )

    private val selected = SemanticsMatcher.expectValue(SemanticsProperties.Selected, true)
    private val notSelected = SemanticsMatcher.expectValue(SemanticsProperties.Selected, false)

    @Test fun showsTheInvitationAndAnswers() {
        var invite by mutableStateOf(base)
        val sent = mutableListOf<RsvpResponse>()
        val toasts = mutableListOf<String>()
        rule.setContent {
            MaelTheme {
                Canvas {
                    InviteCard(
                        invite,
                        onRespond = { r -> sent += r; invite = invite.copy(myStatus = r) },
                        onToast = { toasts += it },
                    )
                }
            }
        }
        rule.onNodeWithText("Sync").assertExists()
        rule.onNodeWithText("Room 4").assertExists()
        rule.onNodeWithText("Organizer: Ana").assertExists()
        rule.onNodeWithText("· 3 invited, 1 going").assertExists()
        rule.onNodeWithText("· repeats").assertExists()
        for (label in listOf("Accept", "Maybe", "Decline")) {
            rule.onNodeWithText(label).assertHasClickAction()
                .assertHeightIsAtLeast(44.dp).assertWidthIsAtLeast(44.dp).assert(notSelected)
        }
        rule.onNodeWithText("Maybe").performClick()
        rule.waitForIdle()
        assertEquals(listOf(RsvpResponse.Tentative), sent)
        assertEquals(listOf("You answered maybe."), toasts)
        rule.onNodeWithText("Maybe").assert(selected)
        rule.onNodeWithText("Accept").assert(notSelected)
    }

    @Test fun aFailedAnswerSaysSo() {
        val toasts = mutableListOf<String>()
        rule.setContent {
            MaelTheme {
                Canvas {
                    InviteCard(
                        base,
                        onRespond = { throw ApiException(502, ApiError("upstream", "The mail server refused the reply.")) },
                        onToast = { toasts += it },
                    )
                }
            }
        }
        rule.onNodeWithText("Decline").performClick()
        rule.waitForIdle()
        assertEquals(listOf("The mail server refused the reply."), toasts)
        rule.onNodeWithText("Decline").assert(notSelected)
    }

    @Test fun cancelledAndAnsweredWithoutButtons() {
        rule.setContent {
            MaelTheme {
                Canvas {
                    InviteCard(base.copy(method = InviteMethod.Cancel, canRespond = false), onRespond = {}, onToast = {})
                }
            }
        }
        rule.onNodeWithText("Cancelled").assertExists()
        rule.onNodeWithText("Accept").assertDoesNotExist()
    }

    @Test fun anAnswerWithoutButtonsIsWritten() {
        rule.setContent {
            MaelTheme {
                Canvas {
                    InviteCard(base.copy(canRespond = false, myStatus = RsvpResponse.Declined), onRespond = {}, onToast = {})
                }
            }
        }
        rule.onNodeWithText("You declined.").assertExists()
    }
}
