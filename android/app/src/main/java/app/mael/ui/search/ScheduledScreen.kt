package app.mael.ui.search

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import app.mael.AppContainer
import app.mael.data.proto.Op
import app.mael.data.proto.ScheduledSend
import app.mael.data.proto.SendState
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.EmptyState
import app.mael.ui.components.Icon
import app.mael.ui.components.IconButton
import app.mael.ui.components.MaelIcons
import app.mael.ui.format.whenText
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Mail waiting to go out: scheduled for later, inside its undo window, or failed (web `ScheduledList`).
 * Edit takes the message back to a draft; Send now (or Retry) sends it at once.
 */
@Composable
fun ScheduledScreen(container: AppContainer, onBack: () -> Unit, onEdit: (draftId: String) -> Unit) {
    val colors = MaelTheme.colors
    var rows by remember { mutableStateOf<List<ScheduledSend>?>(null) }
    var busy by remember { mutableStateOf<String?>(null) }
    val scope = androidx.compose.runtime.rememberCoroutineScope()

    suspend fun load() {
        rows = runCatching { container.mail.scheduled() }.getOrDefault(rows ?: emptyList())
    }
    LaunchedEffect(Unit) {
        load()
        // Entries in their undo window leave within seconds: look again while any is on its way.
        while (rows?.any { !it.scheduled && it.state != SendState.Failed } == true) {
            delay(3_000)
            load()
        }
    }

    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        Row(
            Modifier.fillMaxWidth().height(68.dp).padding(start = MaelSpacing.space2, end = MaelSpacing.space4),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
        ) {
            IconButton(MaelIcons.ChevronLeft, "Back", onClick = onBack)
            Text(
                "Scheduled",
                style = MaelTheme.type.title.copy(fontWeight = FontWeight(650), letterSpacing = (-0.02).em),
                color = colors.ink,
                modifier = Modifier.semantics { heading() },
            )
        }
        val list = rows
        when {
            list == null -> Unit
            list.isEmpty() -> EmptyState("Nothing is waiting to be sent. Messages you schedule with Send later show up here until they go out.")
            else -> LazyColumn(
                Modifier.fillMaxSize(),
                contentPadding = androidx.compose.foundation.layout.PaddingValues(MaelSpacing.space3),
                verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
            ) {
                items(list, key = { it.id }) { s ->
                    Row(
                        Modifier.fillMaxWidth().padding(MaelSpacing.space2),
                        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(if (s.state == SendState.Failed) MaelIcons.Alert else MaelIcons.Clock, size = 18.dp, tint = if (s.state == SendState.Failed) colors.danger else colors.inkSubtle)
                        Column(Modifier.weight(1f)) {
                            Text(who(s), style = MaelTheme.type.body.copy(fontWeight = FontWeight.Medium), color = colors.ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(s.draft.subject.ifBlank { "(no subject)" }, style = MaelTheme.type.label, color = colors.inkMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(
                                status(s) + (s.error?.let { " · $it" } ?: ""),
                                style = MaelTheme.type.caption,
                                color = if (s.state == SendState.Failed) colors.danger else colors.inkSubtle,
                            )
                        }
                        // Scheduled with Gmail or Outlook: they send it, there is nothing to edit here.
                        if (!s.provider) Column(verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) {
                            Button(
                                "Edit",
                                variant = ButtonVariant.Ghost,
                                size = ButtonSize.Sm,
                                loading = busy == s.id,
                                enabled = s.state != SendState.Sending,
                                onClick = {
                                    busy = s.id
                                    scope.launch {
                                        // Take it back, then wait until the server lists it as a draft again.
                                        container.mail.perform(Op.CancelSend(s.draft.id))
                                        for (attempt in 0 until 10) {
                                            val back = runCatching { container.api.get("drafts", app.mael.data.proto.DraftList.serializer()) }.getOrNull()
                                            if (back?.drafts?.any { it.id == s.draft.id } == true) break
                                            delay(300)
                                        }
                                        busy = null
                                        onEdit(s.draft.id)
                                    }
                                },
                            )
                            if (s.state != SendState.Sending) {
                                Button(
                                    if (s.state == SendState.Failed) "Retry" else "Send now",
                                    size = ButtonSize.Sm,
                                    onClick = {
                                        scope.launch {
                                            container.mail.perform(Op.Send(s.draft.id, sendAt = null, remindAfterDays = null))
                                            delay(800)
                                            load()
                                        }
                                    },
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

private fun who(s: ScheduledSend) = s.draft.to.firstOrNull()?.display ?: s.draft.cc.firstOrNull()?.email ?: "No recipient"

private fun status(s: ScheduledSend): String = when {
    s.state == SendState.Failed -> "Could not be sent"
    s.state == SendState.Sending -> "Sending…"
    s.provider -> "Sends ${whenText(s.sendAt)} · scheduled with your mail provider"
    s.scheduled -> "Sends ${whenText(s.sendAt)}"
    else -> "Sending in a moment"
}
