package app.mael.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.mael.AppContainer
import app.mael.data.settings.NotifyPolicy
import app.mael.data.settings.QuietHours
import app.mael.data.settings.localOffsetMin
import app.mael.data.settings.normalizeVip
import app.mael.data.settings.toggleDay
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.Dropdown
import app.mael.ui.components.IconButton
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.SectionLabel
import app.mael.ui.components.SettingsCard
import app.mael.ui.components.SettingsRow
import app.mael.ui.components.TextField
import app.mael.ui.components.Toggle
import app.mael.ui.components.TouchTarget
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.serialization.json.JsonElement

/** Name and hint of each category, in the page's order (web `categoryText`). */
internal val CategoryText = mapOf(
    "people" to ("People" to "Real conversations with a person."),
    "invitations" to ("Invitations" to "Calendar invitations and replies to them."),
    "notifications" to ("Notifications" to "Receipts, alerts and automatic messages."),
    "newsletters" to ("Newsletters" to "Mailing lists and promotions."),
)

/** "07:30" for 450 minutes after midnight. */
internal fun clockText(min: Int): String = "%02d:%02d".format(min / 60, min % 60)

/** Every half hour of the day, for the quiet-hours choices. */
internal val HalfHours: List<Pair<Int, String>> = (0 until 48).map { it * 30 to clockText(it * 30) }

private val DayNames = listOf("Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun")
private val DayFull = listOf("Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday")

/**
 * The server's notification rules (web `settings/Notifications.svelte`): which categories notify, which
 * accounts, VIP senders who always do, and quiet hours. All synced; [set] writes one setting.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun NotifyPolicySections(container: AppContainer, policy: NotifyPolicy, set: (String, JsonElement) -> Unit) {
    val colors = MaelTheme.colors
    val accounts by container.mail.accounts.collectAsStateWithLifecycle(emptyList())
    val quiet = policy.quietOrDefault
    // Quiet hours are judged by the server in UTC plus this offset: stamp the phone's current one.
    val saveQuiet: (QuietHours) -> Unit = { q -> set(NotifyPolicy.QUIET, q.copy(utcOffsetMin = localOffsetMin()).toJson()) }

    SectionLabel("What notifies")
    SettingsCard {
        NotifyPolicy.ALL_CATEGORIES.forEachIndexed { i, c ->
            val (name, hint) = CategoryText.getValue(c)
            SettingsRow(name, hint = hint, first = i == 0) {
                Toggle(c in policy.categories, { on -> set(NotifyPolicy.CATEGORIES, policy.withCategory(c, on)) }, "Notify about $name")
            }
        }
    }

    SectionLabel("Accounts")
    SettingsCard {
        if (accounts.isEmpty()) SettingsRow("Add an account first.", first = true)
        accounts.forEachIndexed { i, a ->
            SettingsRow(a.name, hint = a.email, first = i == 0) {
                Toggle(a.id !in policy.mutedAccounts, { on -> set(NotifyPolicy.MUTED_ACCOUNTS, policy.withAccount(a.id, on)) }, "Notify for ${a.name}")
            }
        }
    }

    SectionLabel("VIP senders")
    Text(
        "Mail from these addresses always notifies, whatever the category, account or quiet hours.",
        style = MaelTheme.type.label.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Normal),
        color = colors.inkSubtle,
        modifier = Modifier.padding(bottom = MaelSpacing.space2),
    )
    SettingsCard {
        policy.vips.forEachIndexed { i, v ->
            SettingsRow(v, first = i == 0) {
                IconButton(MaelIcons.X, "Remove $v", onClick = { set(NotifyPolicy.VIPS, policy.withoutVip(v)) }, iconSize = 16.dp)
            }
        }
        val field = rememberTextFieldState()
        var error by remember { mutableStateOf<String?>(null) }
        val add = {
            val e = normalizeVip(field.text.toString())
            if (e == null) {
                error = "Enter an email address."
            } else {
                error = null
                set(NotifyPolicy.VIPS, policy.withVip(e))
                field.clearText()
            }
        }
        SettingsRow("Add a VIP sender", first = policy.vips.isEmpty(), stacked = true) {
            TextField(
                field,
                label = null,
                placeholder = "name@example.com",
                error = error != null,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Done),
                onKeyboardAction = { add() },
                modifier = Modifier.weight(1f).semantics { contentDescription = "VIP sender address" },
            )
            Box(Modifier.padding(start = MaelSpacing.space2)) { Button("Add", onClick = add, size = ButtonSize.Sm) }
        }
        error?.let {
            Text(
                it,
                style = MaelTheme.type.label,
                color = colors.danger,
                modifier = Modifier.padding(horizontal = MaelSpacing.space4).padding(bottom = MaelSpacing.space3).semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
    }

    SectionLabel("Quiet hours")
    SettingsCard {
        SettingsRow(
            "Pause notifications",
            hint = "Mail that arrives in this window waits silently in your inbox. Notifications resume when it ends.",
            first = true,
        ) {
            Toggle(quiet.enabled, { on -> saveQuiet(quiet.copy(enabled = on)) }, "Quiet hours")
        }
        if (quiet.enabled) {
            SettingsRow("From") {
                Dropdown(quiet.startMin, HalfHours, "Quiet hours start", { saveQuiet(quiet.copy(startMin = it)) })
                Text("to", style = MaelTheme.type.label, color = colors.inkSubtle)
                Dropdown(quiet.endMin, HalfHours, "Quiet hours end", { saveQuiet(quiet.copy(endMin = it)) })
            }
            SettingsRow("Days", hint = "A night belongs to the day it starts on.", stacked = true) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1), verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) {
                    DayNames.forEachIndexed { d, label ->
                        DayChip(label, DayFull[d], quiet.dayOn(d)) { saveQuiet(quiet.toggleDay(d)) }
                    }
                }
            }
        }
    }
}

/** One day of the week (web `.day`): `bg-inset`, or `accent-soft` with `accent-ink` when on; 44dp to touch. */
@Composable
private fun DayChip(label: String, full: String, on: Boolean, onToggle: () -> Unit) {
    val colors = MaelTheme.colors
    val shape = RoundedCornerShape(MaelRadius.radiusMd)
    Box(
        Modifier
            .defaultMinSize(minWidth = TouchTarget, minHeight = TouchTarget)
            .semantics { contentDescription = full }
            .toggleable(on, role = Role.Checkbox, interactionSource = null, indication = null) { onToggle() },
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier
                .defaultMinSize(minWidth = TouchTarget)
                .height(32.dp)
                .background(if (on) colors.accentSoft else colors.bgInset, shape)
                .padding(horizontal = MaelSpacing.space2),
            contentAlignment = Alignment.Center,
        ) {
            Text(label, style = MaelTheme.type.caption, color = if (on) colors.accentInk else colors.inkMuted)
        }
    }
}
