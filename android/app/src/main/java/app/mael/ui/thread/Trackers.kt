package app.mael.ui.thread

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.mael.data.proto.TrackerHit
import app.mael.data.proto.TrackerKind
import app.mael.ui.components.Icon
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.Sheet
import app.mael.ui.components.TouchTarget
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/**
 * Text of the tracker chip, or null when there is nothing to show (not analysed yet, or none found).
 * Same wording as the web client: pixels and beacons are blocked, links are only reported, and the list
 * is a heuristic so it says "known trackers".
 */
fun trackerChipText(hits: List<TrackerHit>?): String? {
    if (hits.isNullOrEmpty()) return null
    val blocked = hits.count { it.kind != TrackerKind.Link }
    val links = hits.size - blocked
    fun part(n: Int, one: String, many: String) = "$n ${if (n == 1) one else many}"
    return when {
        blocked > 0 && links > 0 -> part(hits.size, "known tracker", "known trackers")
        blocked > 0 -> part(blocked, "tracker", "trackers") + " blocked"
        else -> part(links, "tracked link", "tracked links")
    }
}

private fun kindName(k: TrackerKind) = when (k) {
    TrackerKind.Pixel -> "Pixel"
    TrackerKind.Beacon -> "Beacon"
    TrackerKind.Link -> "Link"
}

private fun kindText(k: TrackerKind) = when (k) {
    TrackerKind.Pixel -> "Tracking image: tells the sender you opened this message."
    TrackerKind.Beacon -> "Hidden image: loads from the sender’s server when the message is opened."
    TrackerKind.Link -> "Tracked link: the sender learns when you click it."
}

/** The "N trackers blocked" chip of a message header; opens a sheet that lists the hosts. */
@Composable
internal fun TrackerChip(hits: List<TrackerHit>?, messageId: String) {
    val text = trackerChipText(hits) ?: return
    val colors = MaelTheme.colors
    var open by rememberSaveable(messageId) { mutableStateOf(false) }
    Row(
        Modifier
            .clip(RoundedCornerShape(MaelRadius.radiusPill))
            .clickable(role = Role.Button, onClickLabel = "Show trackers") { open = true }
            .defaultMinSize(minHeight = TouchTarget)
            .padding(horizontal = MaelSpacing.space1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            Modifier
                .background(colors.bgHover, RoundedCornerShape(MaelRadius.radiusPill))
                .padding(horizontal = MaelSpacing.space2, vertical = 3.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
        ) {
            Icon(MaelIcons.Shield, size = 12.dp, tint = colors.inkMuted)
            Text(text, style = MaelTheme.type.caption, color = colors.inkMuted, maxLines = 1)
        }
    }
    Sheet(visible = open, onDismiss = { open = false }, title = "Known trackers") {
        Column(
            Modifier.padding(horizontal = MaelSpacing.space3),
            verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
        ) {
            hits.orEmpty().forEach { h ->
                Column {
                    Row(horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2)) {
                        Text(h.host, style = MaelTheme.type.body, color = colors.ink, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                        Text(kindName(h.kind), style = MaelTheme.type.caption, color = colors.inkMuted)
                    }
                    Text(kindText(h.kind), style = MaelTheme.type.caption, color = colors.inkMuted)
                }
            }
            Text(
                "Mael blocks remote images until you allow them. This list only covers trackers Mael knows about.",
                style = MaelTheme.type.caption,
                color = colors.inkMuted,
            )
        }
    }
}
