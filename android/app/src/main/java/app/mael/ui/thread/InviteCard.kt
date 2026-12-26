package app.mael.ui.thread

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.mael.data.net.ApiException
import app.mael.data.proto.Invite
import app.mael.data.proto.InviteMethod
import app.mael.data.proto.RsvpResponse
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.Icon
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.TouchTarget
import app.mael.ui.format.displayName
import app.mael.ui.format.formatInviteTime
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** The three answers, in button order. */
private val Choices = listOf(
    RsvpResponse.Accepted to "Accept",
    RsvpResponse.Tentative to "Maybe",
    RsvpResponse.Declined to "Decline",
)

/** "You accepted" and friends: the toast after answering and the line when the card cannot answer. */
internal fun answeredText(r: RsvpResponse): String = when (r) {
    RsvpResponse.Accepted -> "You accepted"
    RsvpResponse.Tentative -> "You answered maybe"
    RsvpResponse.Declined -> "You declined"
}

/**
 * The calendar invitation above a message body (web `InviteCard.svelte`): title (struck through when
 * cancelled), time in the phone's zone, location, organizer and how many are invited, and Accept /
 * Maybe / Decline when the user can answer. [onRespond] sends the answer and throws on failure;
 * [onToast] shows the outcome. The chosen answer comes back through [invite]'s `my_status`.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun InviteCard(
    invite: Invite,
    onRespond: suspend (RsvpResponse) -> Unit,
    onToast: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = MaelTheme.colors
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf<RsvpResponse?>(null) }
    val cancelled = invite.method == InviteMethod.Cancel
    val mine = invite.myStatus
    val whenText = remember(invite.start, invite.end) { formatInviteTime(invite.start, invite.end) }
    val going = invite.attendees.count { it.status == RsvpResponse.Accepted }

    Row(
        modifier
            .fillMaxWidth()
            .background(colors.accentSoft, RoundedCornerShape(MaelRadius.radiusLg))
            .padding(horizontal = MaelSpacing.space4, vertical = MaelSpacing.space3),
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
    ) {
        Box(
            Modifier.size(36.dp).background(colors.bg, RoundedCornerShape(MaelRadius.radiusMd)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(MaelIcons.Calendar, size = 20.dp, tint = colors.accentInk, label = "Calendar invitation")
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                Text(
                    invite.title.ifBlank { "Event" },
                    style = MaelTheme.type.heading.copy(textDecoration = if (cancelled) TextDecoration.LineThrough else null),
                    color = colors.ink,
                    modifier = Modifier.weight(1f, fill = false).semantics {
                        heading()
                        if (cancelled) stateDescription = "Cancelled"
                    },
                )
                if (cancelled) {
                    Text(
                        "Cancelled",
                        style = MaelTheme.type.caption,
                        color = colors.inkMuted,
                        modifier = Modifier.background(colors.bg, RoundedCornerShape(MaelRadius.radiusSm)).padding(horizontal = MaelSpacing.space2, vertical = 1.dp),
                    )
                }
            }
            if (whenText.isNotEmpty()) {
                InfoLine(MaelIcons.Clock, whenText, if (invite.recurring) "repeats" else null)
            }
            invite.location?.takeIf { it.isNotBlank() }?.let { InfoLine(MaelIcons.Pin, it) }
            invite.organizer?.let { org ->
                val more = if (invite.attendees.size > 1) {
                    "${invite.attendees.size} invited" + if (going > 0) ", $going going" else ""
                } else {
                    null
                }
                InfoLine(MaelIcons.User, "Organizer: ${displayName(org)}", more)
            }
            if (invite.conflicts.isNotEmpty() && !cancelled) {
                Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2), verticalAlignment = Alignment.Top) {
                    Icon(MaelIcons.Alert, size = 14.dp, tint = colors.danger, modifier = Modifier.padding(top = 3.dp))
                    Text(
                        app.mael.ui.agenda.conflictLine(invite.conflicts, java.time.ZoneId.systemDefault()),
                        style = MaelTheme.type.label.copy(fontWeight = FontWeight.Normal),
                        color = colors.danger,
                    )
                }
            }
            invite.description?.takeIf { it.isNotBlank() }?.let {
                Text(
                    it,
                    style = MaelTheme.type.caption,
                    color = colors.inkMuted,
                    maxLines = 4,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(top = MaelSpacing.space1),
                )
            }
            if (invite.canRespond) {
                FlowRow(
                    Modifier.padding(top = MaelSpacing.space1),
                    horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
                ) {
                    Choices.forEach { (r, label) ->
                        val chosen = mine == r
                        Button(
                            onClick = {
                                if (busy != null) return@Button
                                busy = r
                                scope.launch {
                                    try {
                                        onRespond(r)
                                        onToast(answeredText(r) + ".")
                                    } catch (e: CancellationException) {
                                        throw e
                                    } catch (e: ApiException) {
                                        onToast(e.error?.message ?: "Couldn't send your answer.")
                                    } catch (_: Exception) {
                                        onToast("Couldn't send your answer. Check your connection.")
                                    } finally {
                                        busy = null
                                    }
                                }
                            },
                            modifier = Modifier.defaultMinSize(minWidth = TouchTarget).semantics { selected = chosen },
                            variant = if (chosen) ButtonVariant.Primary else ButtonVariant.Default,
                            size = ButtonSize.Sm,
                            enabled = busy == null,
                        ) {
                            if (chosen) Icon(MaelIcons.Check, size = 14.dp)
                            Text(label, style = MaelTheme.type.label, color = androidx.compose.material3.LocalContentColor.current)
                        }
                    }
                }
            } else if (mine != null && !cancelled) {
                Text("${answeredText(mine)}.", style = MaelTheme.type.caption, color = colors.inkMuted)
            }
        }
    }
}

/** One fact with its icon: the time, the place, the organizer; [extra] follows in muted ink. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun InfoLine(icon: ImageVector, text: String, extra: String? = null) {
    val colors = MaelTheme.colors
    Row(verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
        Icon(icon, size = 14.dp, tint = colors.inkMuted, modifier = Modifier.padding(top = 3.dp))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) {
            Text(text, style = MaelTheme.type.label.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Normal), color = colors.ink)
            if (extra != null) Text("· $extra", style = MaelTheme.type.label.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Normal), color = colors.inkMuted)
        }
    }
}
