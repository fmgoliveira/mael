package app.mael.ui

import android.graphics.Bitmap
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performScrollTo
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.MaelApp
import app.mael.data.proto.Address
import app.mael.data.proto.Invite
import app.mael.data.proto.InviteAttendee
import app.mael.data.proto.InviteMethod
import app.mael.data.proto.InviteTime
import app.mael.data.proto.RsvpResponse
import app.mael.data.settings.NotifyPolicy
import app.mael.data.settings.QuietHours
import app.mael.ui.components.Canvas
import app.mael.ui.settings.NotifyPolicySections
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import app.mael.ui.thread.InviteCard
import java.io.File
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Screenshots of the M7 screens for review: the invitation card in its states and the notification
 * rules with quiet hours on. Read-only: the settings are drawn from a fixed policy and nothing is saved.
 */
@RunWith(AndroidJUnit4::class)
class M7LookTest {
    @get:Rule val rule = createComposeRule()

    private val container get() = (InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as MaelApp).container

    private fun save(name: String) {
        rule.waitForIdle()
        val dir = File(InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null), "shots/m7").apply { mkdirs() }
        File(dir, "$name.png").outputStream().use { rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private val invite = Invite(
        method = InviteMethod.Request,
        title = "Quarterly planning",
        start = InviteTime("2026-12-10T14:00:00", "Europe/Berlin", false),
        end = InviteTime("2026-12-10T15:30:00", "Europe/Berlin", false),
        location = "Room 4 · Lisbon office",
        description = "Agenda: roadmap for Q1, hiring, and the offsite.",
        organizer = Address("Ana Ribeiro", "ana@example.com"),
        attendees = listOf(
            InviteAttendee(Address(null, "me@example.com"), null),
            InviteAttendee(Address(null, "bo@example.com"), RsvpResponse.Accepted),
            InviteAttendee(Address(null, "cy@example.com"), RsvpResponse.Accepted),
            InviteAttendee(Address(null, "di@example.com"), null),
        ),
        recurring = true,
        myStatus = RsvpResponse.Accepted,
        canRespond = true,
    )

    private var dark by mutableStateOf<Boolean?>(null)
    private var page by mutableStateOf("invite")

    private fun show(p: String, d: Boolean) {
        if (dark == null) {
            rule.setContent {
                val isDark = dark ?: return@setContent
                key(page, isDark) {
                    MaelTheme(darkTheme = isDark) {
                        Canvas {
                            Column(
                                Modifier.statusBarsPadding().verticalScroll(rememberScrollState()).padding(MaelSpacing.space4),
                                verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
                            ) {
                                if (page == "invite") {
                                    InviteCard(invite, onRespond = {}, onToast = {})
                                    InviteCard(invite.copy(title = "Design review", myStatus = null, recurring = false, description = null), onRespond = {}, onToast = {})
                                    InviteCard(invite.copy(method = InviteMethod.Cancel, canRespond = false, title = "Team lunch", description = null), onRespond = {}, onToast = {})
                                    InviteCard(
                                        invite.copy(
                                            title = "Vendor call",
                                            start = InviteTime("2026-12-11T09:00:00", "W. Europe Standard Time", false),
                                            end = null,
                                            canRespond = false,
                                            myStatus = RsvpResponse.Declined,
                                            description = null,
                                            recurring = false,
                                        ),
                                        onRespond = {},
                                        onToast = {},
                                    )
                                } else {
                                    NotifyPolicySections(
                                        container,
                                        NotifyPolicy(
                                            categories = listOf("people", "invitations"),
                                            vips = listOf("boss@example.com"),
                                            quiet = QuietHours(enabled = true, startMin = 22 * 60 + 30, endMin = 7 * 60, days = listOf(0, 1, 2, 3, 4)),
                                        ),
                                        set = { _, _ -> },
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
        page = p
        dark = d
        Thread.sleep(1500)
    }

    @Test fun shots() {
        for (d in listOf(false, true)) {
            val mode = if (d) "dark" else "light"
            show("invite", d)
            save("invite-card-$mode")
            show("notify", d)
            save("notification-rules-$mode")
            rule.onNodeWithText("Sun").performScrollTo()
            save("notification-quiet-$mode")
        }
    }
}
