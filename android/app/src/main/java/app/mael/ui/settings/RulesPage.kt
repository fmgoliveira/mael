package app.mael.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.mael.AppContainer
import app.mael.data.proto.Action
import app.mael.data.proto.Condition
import app.mael.data.proto.MailboxRole
import app.mael.data.proto.Rule
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.Dropdown
import app.mael.ui.components.IconButton
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.SectionLabel
import app.mael.ui.components.SettingsCard
import app.mael.ui.components.SettingsRow
import app.mael.ui.components.TextField
import app.mael.ui.components.Toggle
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch

/**
 * Web `Rules.svelte`: rules run on new mail as it reaches the inbox, in the order listed. Each can be
 * switched off, moved, tried against the mail already there, edited or deleted. Rules made from a
 * category choice are listed but only deleted, as on the web.
 */
@Composable
internal fun RulesPage(container: AppContainer, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    val accounts by container.mail.accounts.collectAsStateWithLifecycle(emptyList())
    val mailboxes by container.mail.mailboxes.collectAsStateWithLifecycle(emptyList())
    var rules by remember { mutableStateOf<List<Rule>?>(null) }
    var reload by remember { mutableIntStateOf(0) }
    var error by remember { mutableStateOf<String?>(null) }
    var editing by remember { mutableStateOf<Rule?>(null) }
    LaunchedEffect(reload) {
        runCatching { container.settingsApi.rules() }.onSuccess { rules = it }.onFailure { error = it.say("Could not load rules.") }
    }
    fun run(fallback: String, block: suspend () -> Unit) = scope.launch {
        runCatching { block() }.onSuccess { error = null }.onFailure { error = it.say(fallback) }
        reload++
    }

    val e = editing
    if (e != null) {
        RuleEditor(
            container,
            e,
            accounts.map { it.id to it.name },
            mailboxes.filter { it.role != MailboxRole.Snoozed && it.role != MailboxRole.Drafts }.map { m ->
                val account = accounts.firstOrNull { it.id == m.accountId }?.name
                m.id to if (account != null && accounts.size > 1) "${m.name} · $account" else m.name
            },
            onCancel = { editing = null },
            onSaved = { editing = null; reload++ },
        )
        return
    }

    SettingsScaffold(
        "Rules",
        onBack,
        hint = "Rules run on new mail as it reaches your inbox, in the order listed. They never touch mail that is " +
            "already there. When you move a sender to another category, Mael keeps that as a rule too.",
        action = { Button("New", onClick = { error = null; editing = blankRule(newId()) }, variant = ButtonVariant.Primary, size = ButtonSize.Sm) },
    ) {
        ErrorText(error)
        SettingsCard {
            val list = rules
            when {
                list == null -> SettingsRow("Loading…", first = true)
                list.isEmpty() -> SettingsRow("No rules yet.", first = true)
                else -> list.forEachIndexed { i, r ->
                    val sub = describe(r, accounts, mailboxes) + if (r.origin == "category") "\nMade from a category you chose." else ""
                    SettingsRow(
                        r.name,
                        hint = sub,
                        first = i == 0,
                        stacked = true,
                        lead = { Toggle(r.enabled, { on -> run("Could not save the rule.") { container.settingsApi.saveRule(r.copy(enabled = on)) } }, "Rule ${r.name} is on") },
                    ) {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1), verticalAlignment = Alignment.CenterVertically) {
                            IconButton(MaelIcons.ChevronUp, "Move ${r.name} up", {
                                run("Could not reorder the rules.") { container.settingsApi.orderRules(list.map { it.id }.swap(i, i - 1)) }
                            }, enabled = i > 0)
                            IconButton(MaelIcons.ChevronDown, "Move ${r.name} down", {
                                run("Could not reorder the rules.") { container.settingsApi.orderRules(list.map { it.id }.swap(i, i + 1)) }
                            }, enabled = i < list.size - 1)
                            Spacer(Modifier.weight(1f))
                            if (r.origin != "category") {
                                Button("Edit", onClick = { error = null; editing = r }, variant = ButtonVariant.Ghost, size = ButtonSize.Sm)
                            }
                            Button("Delete", onClick = { run("Could not delete the rule.") { container.settingsApi.deleteRule(r.id) } }, variant = ButtonVariant.Danger, size = ButtonSize.Sm)
                        }
                    }
                }
            }
        }
    }
}

private fun <T> List<T>.swap(a: Int, b: Int): List<T> = toMutableList().also { val t = it[a]; it[a] = it[b]; it[b] = t }

@Composable
private fun RuleEditor(
    container: AppContainer,
    start: Rule,
    accounts: List<Pair<String, String>>,
    folders: List<Pair<String, String>>,
    onCancel: () -> Unit,
    onSaved: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var rule by remember { mutableStateOf(start) }
    var tested by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    val invalid = problem(rule)
    val categories = CategoryLabels.entries.map { it.key to it.value }
    fun edit(r: Rule) { rule = r; tested = null }

    SettingsScaffold(if (start.name.isBlank()) "New rule" else "Edit rule", onCancel, back = "Back to rules") {
        TextValue(rule.name, { edit(rule.copy(name = it.take(120))) }, "Name", placeholder = "Receipts")

        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom) {
            SectionLabel("When", Modifier.weight(1f))
            Dropdown(
                if (rule.matchAny) "any" else "all",
                listOf("all" to "all of these match", "any" to "any of these match"),
                "Match all or any condition",
                { edit(rule.copy(matchAny = it == "any")) },
                flat = true,
            )
        }
        SettingsCard {
            rule.conditions.forEachIndexed { i, c ->
                fun set(n: Condition) = edit(rule.copy(conditions = rule.conditions.toMutableList().also { it[i] = n }))
                // Keyed by kind so a fresh text field starts when the kind changes.
                key(i, kindOf(c)) {
                    SettingsRow("Condition ${i + 1}", first = i == 0, stacked = true) {
                        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                                Dropdown(
                                    kindOf(c),
                                    ConditionKinds.map { it.first to it.second },
                                    "Condition ${i + 1}",
                                    { k -> set(ConditionKinds.first { it.first == k }.third) },
                                    Modifier.weight(1f),
                                )
                                IconButton(MaelIcons.X, "Remove condition ${i + 1}", {
                                    edit(rule.copy(conditions = rule.conditions.filterIndexed { j, _ -> j != i }))
                                }, enabled = rule.conditions.size > 1)
                            }
                            when (c) {
                                is Condition.From -> TextValue(c.value, { set(Condition.From(it.take(200))) }, null, placeholder = "name or address")
                                is Condition.To -> TextValue(c.value, { set(Condition.To(it.take(200))) }, null, placeholder = "name or address")
                                is Condition.SubjectContains -> TextValue(c.value, { set(Condition.SubjectContains(it.take(200))) }, null, placeholder = "invoice")
                                is Condition.HasAttachment -> Dropdown(
                                    c.value,
                                    listOf(true to "has an attachment", false to "has none"),
                                    "Has attachment",
                                    { set(Condition.HasAttachment(it)) },
                                    Modifier.fillMaxWidth(),
                                )
                                is Condition.InCategory -> Dropdown(c.category, categories, "Category", { set(Condition.InCategory(it)) }, Modifier.fillMaxWidth())
                                is Condition.Account -> Dropdown(c.accountId, accounts, "Account", { set(Condition.Account(it)) }, Modifier.fillMaxWidth(), placeholder = "Choose…")
                            }
                        }
                    }
                }
            }
        }
        Button(
            "Add condition",
            onClick = { edit(rule.copy(conditions = rule.conditions + Condition.From(""))) },
            variant = ButtonVariant.Ghost,
            size = ButtonSize.Sm,
            icon = MaelIcons.Plus,
            enabled = rule.conditions.size < MAX_CONDITIONS,
        )

        SectionLabel("Then")
        SettingsCard {
            rule.actions.forEachIndexed { i, a ->
                fun set(n: Action) = edit(rule.copy(actions = rule.actions.toMutableList().also { it[i] = n }))
                SettingsRow("Action ${i + 1}", first = i == 0, stacked = true) {
                    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                            Dropdown(
                                kindOf(a),
                                ActionKinds.map { it.first to it.second },
                                "Action ${i + 1}",
                                { k -> set(ActionKinds.first { it.first == k }.third) },
                                Modifier.weight(1f),
                            )
                            IconButton(MaelIcons.X, "Remove action ${i + 1}", {
                                edit(rule.copy(actions = rule.actions.filterIndexed { j, _ -> j != i }))
                            }, enabled = rule.actions.size > 1)
                        }
                        when (a) {
                            is Action.Move -> Dropdown(a.mailboxId, folders, "Folder", { set(Action.Move(it)) }, Modifier.fillMaxWidth(), placeholder = "Choose a folder…")
                            is Action.Label -> Dropdown(a.mailboxId, folders, "Folder", { set(Action.Label(it)) }, Modifier.fillMaxWidth(), placeholder = "Choose a folder…")
                            is Action.SetCategory -> Dropdown(a.category, categories, "Category", { set(Action.SetCategory(it)) }, Modifier.fillMaxWidth())
                            else -> Unit
                        }
                    }
                }
            }
        }
        Button(
            "Add action",
            onClick = { edit(rule.copy(actions = rule.actions + Action.MarkRead)) },
            variant = ButtonVariant.Ghost,
            size = ButtonSize.Sm,
            icon = MaelIcons.Plus,
            enabled = rule.actions.size < MAX_ACTIONS,
        )

        if (invalid != null) Text(invalid, style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted)
        tested?.let { Text(it, style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted) }
        ErrorText(error)
        Actions {
            Button("Cancel", onClick = onCancel, variant = ButtonVariant.Ghost)
            Button("Try it", onClick = {
                busy = true
                scope.launch {
                    runCatching { container.settingsApi.testRule(rule.copy(name = rule.name.trim())) }
                        .onSuccess { n ->
                            error = null
                            tested = when (n) {
                                0 -> "None of your 200 newest inbox conversations match."
                                else -> "$n of your 200 newest inbox conversations match."
                            }
                        }
                        .onFailure { error = it.say("Could not try the rule.") }
                    busy = false
                }
            }, enabled = invalid == null && !busy)
            Button("Save", onClick = {
                busy = true
                scope.launch {
                    runCatching { container.settingsApi.saveRule(rule.copy(name = rule.name.trim())) }
                        .onSuccess { onSaved() }
                        .onFailure { error = it.say("Could not save the rule.") }
                    busy = false
                }
            }, variant = ButtonVariant.Primary, enabled = invalid == null && !busy)
        }
    }
}

/** A text field bound to a plain value (the editor keeps the whole rule as one immutable value). */
@Composable
internal fun TextValue(value: String, onChange: (String) -> Unit, label: String?, modifier: Modifier = Modifier.fillMaxWidth(), placeholder: String? = null) {
    val state = rememberTextFieldState(value)
    val latest by rememberUpdatedState(onChange)
    LaunchedEffect(state) {
        snapshotFlow { state.text.toString() }.drop(1).collect { latest(it) }
    }
    TextField(state, label, modifier, placeholder = placeholder)
}
