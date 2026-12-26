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

    /** Not a choice in Settings: added by itself to a notification whose mail carries a one-time code. */
    CopyCode("Copy code", "app.mael.action.COPY_CODE"),
    ;

    companion object {
        /** Android shows at most three buttons on a notification. */
        const val MAX = 3

        val DEFAULT = listOf(Done, MarkRead, Reply)

        fun fromWire(wire: String?): NotifyAction? = entries.firstOrNull { it.wire == wire }

        /** The buttons Settings lets you choose from. */
        val choosable: List<NotifyAction> get() = entries.filter { it != CopyCode }

        /** Stored form: names separated by commas. Unknown names and repeats are dropped; at most [MAX]. */
        fun parse(stored: String?): List<NotifyAction> {
            if (stored == null) return DEFAULT
            if (stored.isBlank()) return emptyList()
            return stored.split(',').mapNotNull { n -> choosable.firstOrNull { it.name == n.trim() } }.distinct().take(MAX)
        }

        fun format(actions: List<NotifyAction>): String = actions.distinct().take(MAX).joinToString(",") { it.name }
    }
}

/**
 * The buttons a notification gets, in order: "Copy code" first when the mail carries a code, then the
 * chosen ones, without Reply when the thread cannot be answered from the notification (its message is not
 * cached). Android shows at most [NotifyAction.MAX].
 */
fun notificationButtons(chosen: List<NotifyAction>, replyable: Boolean, hasCode: Boolean = false): List<NotifyAction> =
    (listOfNotNull(NotifyAction.CopyCode.takeIf { hasCode }) +
        chosen.distinct().filter { it != NotifyAction.CopyCode && (it != NotifyAction.Reply || replyable) })
        .take(NotifyAction.MAX)

/**
 * The code a conversation's notification can copy: the one fresh code among its messages. None when no
 * message has one, and none when there are several (a bundled notification must not guess).
 */
fun uniqueCode(messages: List<app.mael.data.proto.Message>): String? =
    messages.mapNotNull { it.code }.distinct().singleOrNull()
