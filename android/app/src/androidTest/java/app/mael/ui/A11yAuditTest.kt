package app.mael.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.MaelApp
import app.mael.ui.components.Canvas
import app.mael.ui.composer.ComposerScreen
import app.mael.ui.inbox.InboxScreen
import app.mael.ui.nav.Routes
import app.mael.ui.settings.SettingsPage
import app.mael.ui.settings.SettingsScreen
import app.mael.ui.thread.ThreadScreen
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Accessibility audit of the main screens, drawn with the app's own container (the signed-in account):
 * every element that can be tapped or toggled must be at least 44dp in both directions, have a name
 * (text or content description) and a role, and each screen must have a heading. Read-only: nothing is
 * tapped that changes mail; the conversation opened is one that is already read.
 */
@RunWith(AndroidJUnit4::class)
class A11yAuditTest {
    @get:Rule val rule = createComposeRule()

    private val container get() = (InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as MaelApp).container

    private enum class Screen { Inbox, Thread, Composer, SettingsHub, Notifications, Appearance, Sending }

    private var shown by mutableStateOf<Screen?>(null)
    private var threadId: String? = null

    private fun show(s: Screen) {
        if (shown == null) {
            rule.setContent {
                val current = shown ?: return@setContent
                key(current) {
                    MaelTheme {
                        Canvas {
                            when (current) {
                                Screen.Inbox -> InboxScreen(container, onOpenThread = {}, onCompose = {}, onSettings = {})
                                Screen.Thread -> ThreadScreen(container, threadId!!, onBack = {}, onCompose = {})
                                Screen.Composer -> ComposerScreen(container, Routes.Composer(), onClose = {})
                                Screen.SettingsHub -> SettingsScreen(container, onBack = {})
                                Screen.Notifications -> SettingsScreen(container, onBack = {}, start = SettingsPage.Notifications)
                                Screen.Appearance -> SettingsScreen(container, onBack = {}, start = SettingsPage.Appearance)
                                Screen.Sending -> SettingsScreen(container, onBack = {}, start = SettingsPage.Sending)
                            }
                        }
                    }
                }
            }
        }
        shown = s
        // Lists come from the cache and the server; give them a moment.
        Thread.sleep(2500)
        rule.waitForIdle()
    }

    private val actionable = SemanticsMatcher("can be tapped or toggled") {
        (SemanticsActions.OnClick in it.config || SemanticsProperties.ToggleableState in it.config) &&
            SemanticsProperties.Disabled !in it.config
    }

    private fun name(n: SemanticsNode): String? {
        val c = n.config
        val parts = c.getOrNull(SemanticsProperties.ContentDescription).orEmpty() +
            c.getOrNull(SemanticsProperties.Text).orEmpty().map { it.text } +
            listOfNotNull(c.getOrNull(SemanticsProperties.EditableText)?.text)
        return parts.joinToString(" ").trim().ifEmpty { null }
    }

    /** Problems with the tappable elements on screen now, as readable lines. */
    private fun audit(screen: String): List<String> {
        val nodes = rule.onAllNodes(actionable).fetchSemanticsNodes()
        assertTrue("$screen: nothing to tap was found", nodes.isNotEmpty())
        val min: Dp = 44.dp
        val problems = mutableListOf<String>()
        for (n in nodes) {
            // Unclipped layout size: a row half scrolled away is still its full size.
            val w = with(rule.density) { n.size.width.toDp() }
            val h = with(rule.density) { n.size.height.toDp() }
            if (w == 0.dp || h == 0.dp) continue
            val label = name(n)
            val isField = SemanticsProperties.EditableText in n.config
            val what = label ?: "(unnamed ${n.config.getOrNull(SemanticsProperties.Role) ?: "element"})"
            if (w < min - 0.5.dp || h < min - 0.5.dp) problems += "$screen: \"$what\" is ${"%.0f".format(w.value)}×${"%.0f".format(h.value)}dp"
            if (label == null) problems += "$screen: an element at ${n.boundsInRoot} has no name"
            if (!isField && n.config.getOrNull(SemanticsProperties.Role) == null) problems += "$screen: \"$what\" has no role"
        }
        val headings = rule.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.Heading)).fetchSemanticsNodes()
        if (headings.isEmpty()) problems += "$screen: no heading"
        return problems
    }

    @Test fun mainScreens() {
        val problems = mutableListOf<String>()

        show(Screen.Inbox)
        problems += audit("Inbox")

        threadId = runBlocking { container.mail.threads.first().firstOrNull { !it.unread }?.id }
        if (threadId != null) {
            show(Screen.Thread)
            // The conversation refreshes from the server before its cards settle.
            runCatching { rule.waitUntil(10_000) { rule.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.Heading)).fetchSemanticsNodes().isNotEmpty() } }
            problems += audit("Conversation")
        } else {
            problems += "Conversation: no read conversation in the cache to open"
        }

        show(Screen.Composer)
        problems += audit("Composer")

        show(Screen.SettingsHub)
        problems += audit("Settings")
        show(Screen.Notifications)
        problems += audit("Notifications (top)")
        rule.onNodeWithText("Pause notifications").performScrollTo()
        rule.waitForIdle()
        problems += audit("Notifications (rules)")
        show(Screen.Appearance)
        problems += audit("Appearance")
        show(Screen.Sending)
        problems += audit("Sending")

        if (problems.isNotEmpty()) fail(problems.distinct().joinToString("\n", prefix = "${problems.distinct().size} accessibility problems:\n"))
    }
}
