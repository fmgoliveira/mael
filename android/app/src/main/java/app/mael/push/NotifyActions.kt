package app.mael.push

/** A button on a new-mail notification. [wire] is how it is stored and the receiver's intent action. */
enum class NotifyAction(val label: String, val wire: String) {
    Done("Done", "app.mael.action.DONE"),
    MarkRead("Mark read", "app.mael.action.MARK_READ"),
    Reply("Reply", "app.mael.action.REPLY"),
    Delete("Delete", "app.mael.action.DELETE"),
    Pin("Pin", "app.mael.action.PIN"),
    Snooze("Snooze", "app.mael.action.SNOOZE"),
    Spam("Spam", "app.mael.action.SPAM"),
    ;

    companion object {
        /** Android shows at most three buttons on a notification. */
        const val MAX = 3

        val DEFAULT = listOf(Done, MarkRead, Reply)

        fun fromWire(wire: String?): NotifyAction? = entries.firstOrNull { it.wire == wire }

        /** Stored form: names separated by commas. Unknown names and repeats are dropped; at most [MAX]. */
        fun parse(stored: String?): List<NotifyAction> {
            if (stored == null) return DEFAULT
            if (stored.isBlank()) return emptyList()
            return stored.split(',').mapNotNull { n -> entries.firstOrNull { it.name == n.trim() } }.distinct().take(MAX)
        }

        fun format(actions: List<NotifyAction>): String = actions.distinct().take(MAX).joinToString(",") { it.name }
    }
}

/**
 * The buttons a notification gets, in order: the chosen ones, without Reply when the thread cannot be
 * answered from the notification (its message is not cached).
 */
fun notificationButtons(chosen: List<NotifyAction>, replyable: Boolean): List<NotifyAction> =
    chosen.distinct().filter { it != NotifyAction.Reply || replyable }.take(NotifyAction.MAX)
