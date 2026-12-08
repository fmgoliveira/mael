package app.mael.ui.thread

import android.content.Context
import android.view.ViewGroup
import android.webkit.WebView
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf

/**
 * Keeps each message's reader WebView for as long as the conversation is open. The conversation is a lazy
 * list, so a card that scrolls out of view is thrown away; without this its WebView was destroyed and, on the
 * way back, built again: the page parsed anew and its height grown from nothing, which stalled the scroll for
 * hundreds of milliseconds and pushed the content around. With the pool the same view, already laid out at
 * its full height, is simply attached again.
 */
class ReaderPool {
    private val frames = HashMap<String, ReaderTouchFrame>()

    /** The frame for [key], made by [make] the first time; detached from wherever it was shown before. */
    fun obtain(key: String, context: Context, make: (Context) -> ReaderTouchFrame): ReaderTouchFrame {
        val frame = frames.getOrPut(key) { make(context) }
        (frame.parent as? ViewGroup)?.removeView(frame)
        return frame
    }

    /** Whether [frame] belongs to the pool (then it outlives its card and is destroyed by [clear]). */
    fun owns(frame: ReaderTouchFrame): Boolean = frames.values.any { it === frame }

    /** Destroys every WebView. */
    fun clear() {
        frames.values.forEach { f ->
            (f.parent as? ViewGroup)?.removeView(f)
            (f.getChildAt(0) as? WebView)?.destroy()
        }
        frames.clear()
    }
}

/** The pool of the conversation on screen; null elsewhere (each reader then has its own WebView). */
val LocalReaderPool = staticCompositionLocalOf<ReaderPool?> { null }

/** Gives [content] a [ReaderPool] that lives, and is cleared, with this composition. */
@Composable
fun ProvideReaderPool(content: @Composable () -> Unit) {
    val pool = remember { ReaderPool() }
    DisposableEffect(pool) { onDispose { pool.clear() } }
    CompositionLocalProvider(LocalReaderPool provides pool, content = content)
}
