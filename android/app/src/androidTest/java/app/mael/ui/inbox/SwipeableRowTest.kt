package app.mael.ui.inbox

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Text
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipe
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.mael.ui.theme.MaelTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Swipe gestures reach the right callback for each slot, and the slots are exposed as accessibility actions. */
@RunWith(AndroidJUnit4::class)
class SwipeableRowTest {
    @get:Rule
    val rule = createComposeRule()

    private val fired = mutableListOf<SwipeAction>()

    private fun show(config: SwipeConfig = SwipeConfig(), enabled: Boolean = true) {
        rule.setContent {
            MaelTheme {
                SwipeableRow(config, enabled, onAction = { fired += it }, modifier = Modifier.fillMaxWidth()) {
                    Text("Row", Modifier.fillMaxWidth().height(64.dp))
                }
            }
        }
    }

    /** Swipes horizontally across [fraction] of the row width from its centre (negative = left). */
    private fun swipeBy(fraction: Float) {
        rule.onNodeWithTag("swipe-row").performTouchInput {
            val y = centerY
            val start = if (fraction > 0) Offset(left + 2f, y) else Offset(right - 2f, y)
            swipe(start, Offset(start.x + width * fraction, y), durationMillis = 300)
        }
        rule.waitForIdle()
    }

    @Test
    fun shortRightSwipeRunsRightShort() {
        show()
        swipeBy(0.35f)
        assertEquals(listOf(SwipeAction.Done), fired)
    }

    @Test
    fun longRightSwipeRunsRightLong() {
        show()
        swipeBy(0.8f)
        assertEquals(listOf(SwipeAction.Pin), fired)
    }

    @Test
    fun shortLeftSwipeRunsLeftShort() {
        show()
        swipeBy(-0.35f)
        assertEquals(listOf(SwipeAction.Snooze), fired)
    }

    @Test
    fun longLeftSwipeRunsLeftLong() {
        show()
        swipeBy(-0.8f)
        assertEquals(listOf(SwipeAction.Delete), fired)
    }

    @Test
    fun smallSwipeDoesNothing() {
        show()
        swipeBy(0.1f)
        assertEquals(emptyList<SwipeAction>(), fired)
    }

    @Test
    fun customConfigIsHonoured() {
        show(SwipeConfig(rightShort = SwipeAction.MarkRead, rightLong = SwipeAction.None))
        swipeBy(0.8f)
        assertEquals(listOf(SwipeAction.MarkRead), fired)
    }

    @Test
    fun disabledRowIgnoresSwipes() {
        show(enabled = false)
        swipeBy(0.8f)
        assertEquals(emptyList<SwipeAction>(), fired)
    }

    @Test
    fun slotsAreAccessibilityActions() {
        show()
        val node = rule.onNodeWithTag("swipe-row", useUnmergedTree = true)
        // The custom actions sit on the outer box; find them through the parent chain.
        var semantics = node.fetchSemanticsNode()
        while (SemanticsActions.CustomActions !in semantics.config && semantics.parent != null) {
            semantics = semantics.parent!!
        }
        val actions = semantics.config[SemanticsActions.CustomActions]
        assertEquals(listOf("Done", "Pin", "Snooze", "Delete"), actions.map { it.label })
        rule.runOnIdle { actions.first { it.label == "Snooze" }.action() }
        assertEquals(listOf(SwipeAction.Snooze), fired)
    }
}
