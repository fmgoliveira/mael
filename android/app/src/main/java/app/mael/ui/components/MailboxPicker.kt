package app.mael.ui.components

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import app.mael.data.proto.Account
import app.mael.data.proto.Mailbox
import app.mael.data.proto.MailboxRole
import app.mael.data.proto.ThreadSummary
import app.mael.ui.format.fuzzyFilter
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/** Move-to-folder or label picker (web `Picker`). */
enum class PickerKind(val title: String, val placeholder: String, val empty: String) {
    Move("Move to", "Search folders", "No folders match."),
    Label("Label as", "Search labels", "No labels match."),
    ;

    val icon: ImageVector get() = if (this == Move) MaelIcons.Folder else MaelIcons.Tag
}

/** One choice: [checked] when every thread has it, [partly] when some do; [depth] indents the folder tree. */
data class PickerRow(
    val id: String,
    val name: String,
    val account: String,
    val depth: Int,
    val checked: Boolean,
    val partly: Boolean,
)

/**
 * The choices for [threads], as on the web: every folder of their accounts but Snoozed and Drafts for a
 * move, only the person's own labels for labelling. Unfiltered, folders follow their tree (children under
 * their parent, indented); a [query] ranks them flat by fuzzy match on name and account.
 */
fun pickerRows(
    kind: PickerKind,
    threads: List<ThreadSummary>,
    mailboxes: List<Mailbox>,
    accounts: List<Account>,
    query: String,
): List<PickerRow> {
    val accountIds = threads.map { it.accountId }.toSet()
    val multi = accounts.size > 1
    val candidates = mailboxes.filter { m ->
        m.accountId in accountIds && when (kind) {
            PickerKind.Move -> m.role != MailboxRole.Snoozed && m.role != MailboxRole.Drafts
            PickerKind.Label -> m.role == MailboxRole.Custom
        }
    }
    // Depth-first, keeping the server's order among siblings.
    val ids = candidates.map { it.id }.toSet()
    val children = candidates.groupBy { it.parentId?.takeIf { p -> p in ids } }
    val ordered = mutableListOf<Pair<Mailbox, Int>>()
    fun walk(parent: String?, depth: Int) {
        children[parent].orEmpty().forEach { m ->
            ordered += m to depth
            if (depth < 16) walk(m.id, depth + 1)
        }
    }
    walk(null, 0)
    val rows = ordered.map { (m, depth) ->
        val have = threads.count { m.id in it.labels }
        PickerRow(
            id = m.id,
            name = m.name,
            account = if (multi) accounts.firstOrNull { it.id == m.accountId }?.name.orEmpty() else "",
            depth = depth,
            checked = have == threads.size && have > 0,
            partly = have > 0 && have < threads.size,
        )
    }
    if (query.isBlank()) return rows
    return fuzzyFilter(query, rows) { "${it.name} ${it.account}" }.map { it.copy(depth = 0) }
}

/**
 * Bottom sheet with a search field and the folders or labels for [threads]. A tap chooses: [onPick] gets the
 * row (for a label, its [PickerRow.checked] says whether it comes off).
 */
@Composable
fun MailboxPickerSheet(
    kind: PickerKind,
    threads: List<ThreadSummary>,
    mailboxes: List<Mailbox>,
    accounts: List<Account>,
    onPick: (PickerRow) -> Unit,
    onDismiss: () -> Unit,
) {
    val query = rememberTextFieldState()
    val text = query.text.toString()
    val rows = remember(kind, threads, mailboxes, accounts, text) { pickerRows(kind, threads, mailboxes, accounts, text) }
    val colors = MaelTheme.colors
    Sheet(visible = true, onDismiss = onDismiss, title = kind.title) {
        TextField(
            query,
            label = null,
            placeholder = kind.placeholder,
            modifier = Modifier.padding(start = MaelSpacing.space3, end = MaelSpacing.space3, bottom = MaelSpacing.space2),
        )
        if (rows.isEmpty()) {
            Text(kind.empty, style = MaelTheme.type.body, color = colors.inkMuted, modifier = Modifier.padding(MaelSpacing.space4))
        }
        rows.forEach { r ->
            MenuItem(
                r.name,
                onClick = { onPick(r) },
                icon = kind.icon,
                selected = r.checked,
                modifier = Modifier.padding(start = MaelSpacing.space4 * r.depth),
                trailing = {
                    Box(contentAlignment = Alignment.CenterEnd) {
                        when {
                            r.account.isNotEmpty() && !r.checked && !r.partly ->
                                Text(r.account, style = MaelTheme.type.label, color = colors.inkMuted)
                            r.checked -> Icon(MaelIcons.Check, size = 16.dp, tint = colors.accentInk)
                            r.partly -> Icon(MaelIcons.Minus, size = 16.dp, tint = colors.inkSubtle)
                            else -> Box(Modifier.size(16.dp))
                        }
                    }
                },
            )
        }
    }
}
