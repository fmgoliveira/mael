package app.mael.ui.settings

import app.mael.data.proto.AccountStatus
import app.mael.data.proto.BackfillState

/** Wording of the server health page (same words as web `lib/health.ts`). Pure, so unit tests cover it. */

/** "just now", "5 min ago", "3 h ago", "2 d ago"; "never" when [ts] is null. */
internal fun ago(ts: Long?, now: Long = System.currentTimeMillis()): String {
    if (ts == null) return "never"
    val s = maxOf(0L, (now - ts) / 1000)
    return when {
        s < 45 -> "just now"
        s < 90 * 60 -> "${maxOf(1L, (s + 30) / 60)} min ago"
        s < 36 * 3600 -> "${(s + 1800) / 3600} h ago"
        else -> "${(s + 43_200) / 86_400} d ago"
    }
}

/** "45 s", "12 min", "3 h 5 min", "2 d 4 h". */
internal fun duration(seconds: Long): String {
    val s = maxOf(0L, seconds)
    if (s < 60) return "$s s"
    val m = s / 60
    if (m < 60) return "$m min"
    val h = m / 60
    if (h < 24) return if (m % 60 != 0L) "$h h ${m % 60} min" else "$h h"
    val d = h / 24
    return if (h % 24 != 0L) "$d d ${h % 24} h" else "$d d"
}

/** "2.0 KB", "12 MB". */
internal fun bytesText(n: Long): String = when {
    n < 1024 -> "$n B"
    n < 1024 * 1024 -> "%.1f KB".format(n / 1024.0)
    n < 1024L * 1024 * 1024 -> "%.1f MB".format(n / 1048576.0)
    else -> "%.1f GB".format(n / 1073741824.0)
}

internal fun syncStatusText(s: AccountStatus): String = when (s) {
    AccountStatus.Ok -> "Syncing normally"
    AccountStatus.Syncing -> "Syncing"
    AccountStatus.Offline -> "Cannot reach the provider"
    AccountStatus.AuthError -> "Sign-in needed"
}

internal fun backfillText(state: BackfillState, missing: Long): String = when (state) {
    BackfillState.Complete -> "All message bodies downloaded"
    BackfillState.Paused -> "$missing bodies waiting (provider is throttling)"
    BackfillState.Running -> "Downloading $missing message bodies"
}
