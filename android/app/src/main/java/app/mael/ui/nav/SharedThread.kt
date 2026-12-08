package app.mael.ui.nav

import androidx.compose.animation.AnimatedVisibilityScope
import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.SharedTransitionScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Modifier

/** The app-wide shared transition scope (set around the NavHost). */
@OptIn(ExperimentalSharedTransitionApi::class)
val LocalSharedTransition = compositionLocalOf<SharedTransitionScope?> { null }

/** The animated scope of the current navigation destination. */
val LocalNavAnimation = compositionLocalOf<AnimatedVisibilityScope?> { null }

/**
 * Ties a list row to the header of the thread it opens, so the row grows into the thread view and
 * shrinks back on (predictive) back. Does nothing outside the NavHost (previews, tests).
 */
@OptIn(ExperimentalSharedTransitionApi::class)
@Composable
fun Modifier.sharedThread(threadId: String): Modifier {
    val shared = LocalSharedTransition.current ?: return this
    val animated = LocalNavAnimation.current ?: return this
    return with(shared) {
        this@sharedThread.sharedBounds(
            rememberSharedContentState("thread-$threadId"),
            animatedVisibilityScope = animated,
        )
    }
}
