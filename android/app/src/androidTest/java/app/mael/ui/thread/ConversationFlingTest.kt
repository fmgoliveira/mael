package app.mael.ui.thread

import android.os.ParcelFileDescriptor
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.ui.components.Canvas
import app.mael.ui.theme.MaelTheme
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Flings through [LongThread] the way a finger does: an ordinary activity (real frame clock, not the test
 * clock) and real touch input from the system, timed by the platform's frame statistics.
 */
@RunWith(AndroidJUnit4::class)
class ConversationFlingTest {
    private fun shell(cmd: String): String {
        val pfd = InstrumentationRegistry.getInstrumentation().uiAutomation.executeShellCommand(cmd)
        return ParcelFileDescriptor.AutoCloseInputStream(pfd).bufferedReader().use { it.readText() }
    }

    @Test fun flingsKeepUp() {
        val server = "https://mail.example.test/".toHttpUrl()
        val http = OkHttpClient()
        ActivityScenario.launch(ComponentActivity::class.java).use { scenario ->
            scenario.onActivity { a ->
                a.setContent {
                    MaelTheme {
                        Canvas {
                            ConversationList(LongThread.messages, onDock = {}, head = { Head("Long thread", null, false, null, LongThread.count) }) { i, m ->
                                MessageCard(
                                    message = m, open = i in LongThread.open, own = setOf(LongThread.me.email),
                                    body = BodyState.Ready(LongThread.body(i)),
                                    allowImages = false, dark = false, original = false, server = server,
                                    baseHttp = http, apiHttp = http,
                                    onToggle = {}, onRetry = {}, onShowImages = {}, onTrustSender = {}, onToggleDark = {}, onReply = {},
                                )
                            }
                        }
                    }
                }
            }
            Thread.sleep(2_500)
            val dm = InstrumentationRegistry.getInstrumentation().targetContext.resources.displayMetrics
            val x = dm.widthPixels / 2
            val low = (dm.heightPixels * 0.8).toInt()
            val high = (dm.heightPixels * 0.25).toInt()
            // One pass down and back first, so every body has been laid out once (what a reader sees on a second pass).
            repeat(2) {
                repeat(5) { shell("input swipe $x $low $x $high 90"); Thread.sleep(600) }
                repeat(5) { shell("input swipe $x $high $x $low 90"); Thread.sleep(600) }
            }
            shell("dumpsys gfxinfo app.mael reset")
            repeat(6) { shell("input swipe $x $low $x $high 90"); Thread.sleep(700) }
            repeat(6) { shell("input swipe $x $high $x $low 90"); Thread.sleep(700) }
            val stats = shell("dumpsys gfxinfo app.mael")
            fun n(label: String) = Regex("""$label: (\d+)""").find(stats)?.groupValues?.get(1)?.toInt() ?: -1
            val frames = n("Total frames rendered")
            val janky = n("Janky frames")
            val p50 = n("50th percentile")
            val p90 = n("90th percentile")
            val p99 = n("99th percentile")
            Log.i(TAG, "frames=$frames janky=$janky p50=${p50}ms p90=${p90}ms p99=${p99}ms slowUi=${n("Number Slow UI thread")} slowDraw=${n("Number Slow issue draw commands")}")
            assertTrue("not enough frames measured: $frames", frames > 100)
            assertTrue("too many janky frames: $janky of $frames (p90 ${p90}ms)", janky.toFloat() / frames < 0.1f)
            assertTrue("frames too slow: p90 ${p90}ms", p90 <= 32)
        }
    }

    private companion object {
        const val TAG = "ConversationFling"
    }
}
