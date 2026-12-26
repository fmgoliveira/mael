package app.mael.ui.agenda

import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.mael.data.proto.CalendarEvent
import app.mael.data.proto.EventResponse
import app.mael.data.proto.Provider
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.Icon
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.Sheet
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

/**
 * What opens when an event is tapped (web: the popover over the agenda panel): a header in the
 * calendar's colour with the title and day, short status pills (now / in 25 min, your answer, free),
 * a card with the time and length, the place (opens in maps), the calendar and the guests, and a
 * button to open the event in the provider's own calendar. Read-only.
 */
@Composable
internal fun EventSheet(
    e: CalendarEvent,
    provider: Provider?,
    zone: ZoneId,
    now: Long,
    onOpenLink: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    val colors = MaelTheme.colors
    val day = DateTimeFormatter.ofLocalizedDate(FormatStyle.FULL).withZone(zone).format(Instant.ofEpochMilli(e.startMs))
    Sheet(visible = true, onDismiss = onDismiss) {
        Row(
            Modifier.fillMaxWidth().height(IntrinsicSize.Min).padding(horizontal = MaelSpacing.space4),
            horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
        ) {
            Box(Modifier.width(5.dp).fillMaxHeight().background(colors.account(e.color - 1), RoundedCornerShape(3.dp)))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    e.title.ifBlank { "(no title)" },
                    style = MaelTheme.type.body.copy(fontWeight = FontWeight.SemiBold),
                    color = colors.ink,
                    maxLines = 3,
                    modifier = Modifier.semantics { heading() },
                )
                Text(day, style = MaelTheme.type.label.copy(fontWeight = FontWeight.Normal), color = colors.inkMuted)
            }
        }
        val pills = listOfNotNull(
            whenText(e, now)?.let { it to (it == "Happening now") },
            responseLabel(e.response)?.let { it to false },
            if (!e.busy) "Free" to false else null,
        )
        if (pills.isNotEmpty()) {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = MaelSpacing.space4, vertical = MaelSpacing.space3),
                horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
            ) { pills.forEach { (text, hot) -> Pill(text, hot) } }
        } else {
            Box(Modifier.height(MaelSpacing.space3))
        }
        Column(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = MaelSpacing.space3)
                .background(colors.bgInset, RoundedCornerShape(MaelRadius.radiusLg))
                .padding(vertical = MaelSpacing.space1),
        ) {
            Detail(
                MaelIcons.Clock,
                timeRange(e, zone),
                sub = durationText(e),
            )
            e.location?.takeIf { it.isNotBlank() }?.let { place ->
                Detail(
                    MaelIcons.Pin,
                    place,
                    sub = "Open in maps",
                    onClick = { onOpenLink("https://www.google.com/maps/search/?api=1&query=" + Uri.encode(place)) },
                )
            }
            Detail(MaelIcons.Calendar, e.calendarName, dot = colors.account(e.color - 1))
            if (e.attendeeCount > 1) Detail(MaelIcons.User, "${e.attendeeCount} invited")
        }
        e.webLink?.let { link ->
            Box(Modifier.fillMaxWidth().padding(MaelSpacing.space3)) {
                Button(
                    "Open in ${if (provider == Provider.Graph) "Outlook" else "Google Calendar"}",
                    onClick = { onDismiss(); onOpenLink(link) },
                    variant = ButtonVariant.Primary,
                    icon = MaelIcons.ExternalLink,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        } ?: Box(Modifier.height(MaelSpacing.space3))
    }
}

@Composable
private fun Pill(text: String, hot: Boolean) {
    val colors = MaelTheme.colors
    Text(
        text,
        style = MaelTheme.type.caption.copy(fontWeight = FontWeight.Medium),
        color = if (hot) colors.accentInk else colors.inkMuted,
        modifier = Modifier
            .background(if (hot) colors.accentSoft else colors.bgInset, CircleShape)
            .padding(horizontal = MaelSpacing.space3, vertical = 5.dp),
    )
}

@Composable
private fun Detail(icon: ImageVector, text: String, sub: String? = null, dot: Color? = null, onClick: (() -> Unit)? = null) {
    val colors = MaelTheme.colors
    Row(
        Modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 52.dp)
            .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
            .padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space2),
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(32.dp).background(colors.bgPanel, CircleShape), contentAlignment = Alignment.Center) {
            Icon(icon, size = 16.dp, tint = colors.inkMuted)
        }
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                if (dot != null) Box(Modifier.size(8.dp).background(dot, CircleShape))
                Text(text, style = MaelTheme.type.body, color = colors.ink)
            }
            if (sub != null) Text(sub, style = MaelTheme.type.caption, color = if (onClick != null) colors.accentInk else colors.inkMuted)
        }
    }
}
