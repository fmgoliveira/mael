package app.mael.ui.settings

import app.mael.data.proto.Account
import app.mael.data.proto.Action
import app.mael.data.proto.Category
import app.mael.data.proto.Condition
import app.mael.data.proto.Mailbox
import app.mael.data.proto.Rule

// Port of web/src/lib/library/rules.ts: how a rule reads, its blank start and what stops it saving.

val CategoryLabels = linkedMapOf(
    Category.People to "People",
    Category.Invitations to "Invitations",
    Category.Notifications to "Notifications",
    Category.Newsletters to "Newsletters",
)

const val MAX_CONDITIONS = 10
const val MAX_ACTIONS = 10

/** "from “shop”", "has an attachment", "in Work", … */
fun conditionText(c: Condition, accounts: List<Account>): String = when (c) {
    is Condition.From -> "from “${c.value}”"
    is Condition.To -> "sent to “${c.value}”"
    is Condition.SubjectContains -> "subject contains “${c.value}”"
    is Condition.HasAttachment -> if (c.value) "has an attachment" else "has no attachment"
    is Condition.Account -> "in ${accounts.firstOrNull { it.id == c.accountId }?.name ?: "an account"}"
    is Condition.InCategory -> "is in ${CategoryLabels[c.category]}"
}

/** "mark read", "move to Receipts", … */
fun actionText(a: Action, mailboxes: List<Mailbox>): String {
    fun box(id: String) = mailboxes.firstOrNull { it.id == id }?.name ?: "a folder"
    return when (a) {
        is Action.Label -> "add label ${box(a.mailboxId)}"
        Action.Done -> "mark done"
        Action.MarkRead -> "mark read"
        is Action.Move -> "move to ${box(a.mailboxId)}"
        is Action.SetCategory -> "put in ${CategoryLabels[a.category]}"
        Action.Trash -> "move to Trash"
        Action.Mute -> "mute"
    }
}

/** "If from “shop” and has an attachment: mark read, move to Receipts". */
fun describe(r: Rule, accounts: List<Account>, mailboxes: List<Mailbox>): String {
    val joiner = if (r.matchAny) " or " else " and "
    val whenText = r.conditions.joinToString(joiner) { conditionText(it, accounts) }
    val thenText = r.actions.joinToString(", ") { actionText(it, mailboxes) }
    return "If $whenText: $thenText"
}

/** A rule with nothing filled in (the editor's starting point). */
fun blankRule(id: String) = Rule(
    id = id,
    name = "",
    enabled = true,
    matchAny = false,
    conditions = listOf(Condition.From("")),
    actions = listOf(Action.MarkRead),
    position = 0,
    origin = null,
)

/** Why a rule cannot be saved yet, or null. Mirrors the server's checks. */
fun problem(r: Rule): String? {
    if (r.name.isBlank()) return "Give the rule a name."
    if (r.conditions.isEmpty()) return "Add a condition."
    if (r.actions.isEmpty()) return "Add an action."
    for (c in r.conditions) {
        val text = when (c) {
            is Condition.From -> c.value
            is Condition.To -> c.value
            is Condition.SubjectContains -> c.value
            else -> null
        } ?: continue
        if (text.isBlank()) return "Fill in every condition."
        if (text.length > 200) return "Conditions can be 200 characters long at most."
    }
    for (a in r.actions) {
        val box = when (a) {
            is Action.Move -> a.mailboxId
            is Action.Label -> a.mailboxId
            else -> null
        }
        if (box != null && box.isEmpty()) return "Choose a folder for every action that needs one."
    }
    if (r.actions.count { it is Action.Move || it == Action.Done } > 1) return "A rule can file a message in one place only."
    return null
}

/** Condition kinds the editor offers, each with the value it starts with. */
val ConditionKinds: List<Triple<String, String, Condition>> = listOf(
    Triple("from", "From", Condition.From("")),
    Triple("to", "To or Cc", Condition.To("")),
    Triple("subject_contains", "Subject contains", Condition.SubjectContains("")),
    Triple("has_attachment", "Attachment", Condition.HasAttachment(true)),
    Triple("category", "Category", Condition.InCategory(Category.Newsletters)),
    Triple("account", "Account", Condition.Account("")),
)

val ActionKinds: List<Triple<String, String, Action>> = listOf(
    Triple("mark_read", "Mark as read", Action.MarkRead),
    Triple("done", "Mark as done", Action.Done),
    Triple("move", "Move to…", Action.Move("")),
    Triple("label", "Add label…", Action.Label("")),
    Triple("set_category", "Put in category…", Action.SetCategory(Category.Notifications)),
    Triple("trash", "Move to Trash", Action.Trash),
    Triple("mute", "Mute", Action.Mute),
)

fun kindOf(c: Condition): String = when (c) {
    is Condition.From -> "from"
    is Condition.To -> "to"
    is Condition.SubjectContains -> "subject_contains"
    is Condition.HasAttachment -> "has_attachment"
    is Condition.Account -> "account"
    is Condition.InCategory -> "category"
}

fun kindOf(a: Action): String = when (a) {
    is Action.Label -> "label"
    Action.Done -> "done"
    Action.MarkRead -> "mark_read"
    is Action.Move -> "move"
    is Action.SetCategory -> "set_category"
    Action.Trash -> "trash"
    Action.Mute -> "mute"
}
