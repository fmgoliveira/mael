package app.mael.ui.agenda

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.mael.AppContainer
import app.mael.data.net.MaelJson
import app.mael.data.proto.Agenda
import app.mael.data.proto.CalendarEvent
import app.mael.data.proto.CalendarState
import app.mael.data.proto.Provider
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.EmptyState
import app.mael.ui.components.Icon
import app.mael.ui.components.IconButton
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.Sheet
import app.mael.ui.settings.openUrl
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private const val CACHE_KEY = "agenda"

/**
 * The agenda (web `AgendaPanel.svelte`): today's events, tomorrow's once today is over. Read-only.
 * Pull to refresh; the last answer is kept on the phone so it still shows offline.
 */
@Composable
fun AgendaScreen(container: AppContainer, onBack: () -> Unit) {
    val colors = MaelTheme.colors
    val zone = remember { ZoneId.systemDefault() }
    val accounts by container.mail.accounts.collectAsStateWithLifecycle(emptyList())
    var agenda by remember { mutableStateOf<Agenda?>(null) }
    var error by remember { mutableStateOf(false) }
    var refreshing by remember { mutableStateOf(false) }
    var now by remember { mutableStateOf(System.currentTimeMillis()) }
    var picked by remember { mutableStateOf<CalendarEvent?>(null) }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current

    suspend fun load() {
        refreshing = true
        val today = Instant.ofEpochMilli(System.currentTimeMillis()).atZone(zone).toLocalDate()
        val from = today.atStartOfDay(zone).toInstant().toEpochMilli()
        val to = today.plusDays(2).atStartOfDay(zone).toInstant().toEpochMilli()
        runCatching { container.settingsApi.agenda(from, to) }
            .onSuccess {
                agenda = it
                error = false
                container.calendarEnabled.value = it.status.anyEnabled
                runCatching { container.cache.putMeta(CACHE_KEY, MaelJson.encodeToString(Agenda.serializer(), it)) }
            }
            .onFailure { error = true }
        refreshing = false
    }
    LaunchedEffect(Unit) {
        // Show the last answer at once, then ask for a fresh one.
        container.cache.meta(CACHE_KEY)?.let { raw ->
            runCatching { MaelJson.decodeFromString(Agenda.serializer(), raw) }.onSuccess { if (agenda == null) agenda = it }
        }
        while (true) {
            load()
            delay(5 * 60_000)
        }
    }
    // The running event and "tomorrow" follow the clock.
    LaunchedEffect(Unit) {
        while (true) {
            delay(60_000)
            now = System.currentTimeMillis()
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
                "Agenda",
                style = MaelTheme.type.title.copy(fontWeight = FontWeight(650), letterSpacing = (-0.02).em),
                color = colors.ink,
                modifier = Modifier.weight(1f).semantics { heading() },
            )
        }
        val a = agenda
        PullToRefreshBox(isRefreshing = refreshing, onRefresh = { scope.launch { load() } }, modifier = Modifier.fillMaxSize()) {
            if (a == null) {
                if (!refreshing) EmptyState(if (error) "Could not load the agenda." else "No agenda yet.")
            } else if (!a.status.anyEnabled) {
                EmptyState("No calendar is shared yet. Reconnect a Google or Microsoft account in Settings → Accounts.")
            } else {
                val (first, second) = agendaFor(a.events, now, zone)
                LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) {
                    day("Today", first, now, zone) { picked = it }
                    if (second != null) day("Tomorrow", second, now, zone) { picked = it }
                    if (error) item { Note("Could not refresh. Showing the last answer.") }
                    if (a.status.accounts.any { it.state == CalendarState.NeedsReconnect }) {
                        item { Note("Some accounts do not share their calendar yet. Reconnect them in Settings → Accounts.") }
                    }
                }
            }
        }
    }

    picked?.let { e ->
        val provider = accounts.firstOrNull { it.id == e.accountId }?.provider
        Sheet(visible = true, onDismiss = { picked = null }, title = e.title.ifBlank { "(no title)" }) {
            val day = DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withZone(zone).format(Instant.ofEpochMilli(e.startMs))
            EventLine(MaelIcons.Clock, "$day · ${timeRange(e, zone)}")
            e.location?.takeIf { it.isNotBlank() }?.let { EventLine(MaelIcons.Pin, it) }
            EventLine(MaelIcons.Calendar, e.calendarName + if (e.attendeeCount > 1) " · ${e.attendeeCount} invited" else "")
            e.webLink?.let { link ->
                Box(Modifier.padding(MaelSpacing.space3)) {
                    Button(
                        "Open in ${if (provider == Provider.Graph) "Outlook" else "Google Calendar"}",
                        onClick = { picked = null; runCatching { context.openUrl(link) } },
                        size = ButtonSize.Sm,
                    )
                }
            }
        }
    }
}

private fun androidx.compose.foundation.lazy.LazyListScope.day(
    title: String,
    d: AgendaDay,
    now: Long,
    zone: ZoneId,
    onPick: (CalendarEvent) -> Unit,
) {
    item(key = "h-$title") {
        val date = DateTimeFormatter.ofLocalizedDate(FormatStyle.FULL).withZone(zone).format(d.day.atStartOfDay(zone))
        Text(
            "$title · $date",
            style = MaelTheme.type.caption,
            color = MaelTheme.colors.inkMuted,
            modifier = Modifier.padding(horizontal = MaelSpacing.space4, vertical = MaelSpacing.space2).semantics { heading() },
        )
    }
    if (d.isEmpty) item(key = "e-$title") { Note("Nothing planned.") }
    items(d.allDay.size, key = { "ad-$title-${d.allDay[it].id}" }) { EventRow(d.allDay[it], EventState.Upcoming, zone, onPick) }
    items(d.timed.size, key = { "t-$title-${d.timed[it].event.id}" }) { EventRow(d.timed[it].event, d.timed[it].state, zone, onPick) }
}

@Composable
private fun EventRow(e: CalendarEvent, state: EventState, zone: ZoneId, onPick: (CalendarEvent) -> Unit) {
    val colors = MaelTheme.colors
    val shape = RoundedCornerShape(10.dp)
    Row(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = MaelSpacing.space3)
            .defaultMinSize(minHeight = 56.dp)
            .background(if (state == EventState.Current) colors.accentSoft else androidx.compose.ui.graphics.Color.Transparent, shape)
            .clickable(role = Role.Button) { onPick(e) }
            .padding(MaelSpacing.space2),
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(4.dp).height(36.dp).background(colors.account(e.color - 1), RoundedCornerShape(2.dp)))
        Column(Modifier.weight(1f)) {
            Text(
                e.title.ifBlank { "(no title)" },
                style = MaelTheme.type.body.copy(fontWeight = FontWeight.Medium),
                color = if (state == EventState.Past) colors.inkMuted else colors.ink,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                timeRange(e, zone) + if (state == EventState.Current) " · now" else "",
                style = MaelTheme.type.caption,
                color = if (state == EventState.Current) colors.accentInk else colors.inkMuted,
            )
        }
    }
}

@Composable
private fun EventLine(icon: androidx.compose.ui.graphics.vector.ImageVector, text: String) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = MaelSpacing.space3, vertical = MaelSpacing.space1),
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, size = 16.dp, tint = MaelTheme.colors.inkMuted)
        Text(text, style = MaelTheme.type.label.copy(fontWeight = FontWeight.Normal), color = MaelTheme.colors.ink)
    }
}

@Composable
private fun Note(text: String) {
    Text(text, style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted, modifier = Modifier.padding(horizontal = MaelSpacing.space4, vertical = MaelSpacing.space2))
}
