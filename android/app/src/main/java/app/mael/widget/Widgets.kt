package app.mael.widget

import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.Image
import androidx.glance.ImageProvider
import androidx.glance.LocalContext
import androidx.glance.LocalSize
import androidx.glance.action.Action
import androidx.glance.action.clickable
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetManager
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.appwidget.cornerRadius
import androidx.glance.appwidget.provideContent
import androidx.glance.background
import androidx.glance.color.ColorProvider
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.Column
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.size
import androidx.glance.layout.width
import androidx.glance.text.FontWeight
import androidx.glance.text.Text
import androidx.glance.text.TextStyle
import app.mael.MainActivity
import app.mael.R
import app.mael.push.Notifier
import app.mael.ui.nav.ACTION_COMPOSE
import app.mael.ui.theme.MaelColorsDark
import app.mael.ui.theme.MaelColorsLight

// Colours come from the generated tokens, light by day and dark by night with the system. Material You
// dynamic colour is deliberately not used (docs/DESIGN_SYSTEM.md); the font is the system's.
private fun pick(light: Color, dark: Color) = ColorProvider(day = light, night = dark)

private object WidgetColors {
    val bg = pick(MaelColorsLight.bg, MaelColorsDark.bg)
    val ink = pick(MaelColorsLight.ink, MaelColorsDark.ink)
    val inkMuted = pick(MaelColorsLight.inkMuted, MaelColorsDark.inkMuted)
    val inkSubtle = pick(MaelColorsLight.inkSubtle, MaelColorsDark.inkSubtle)
    val accent = pick(MaelColorsLight.accent, MaelColorsDark.accent)
    val onAccent = pick(MaelColorsLight.onAccent, MaelColorsDark.onAccent)
    val accentSoft = pick(MaelColorsLight.accentSoft, MaelColorsDark.accentSoft)
    val line = pick(MaelColorsLight.line, MaelColorsDark.line)
}

private val RADIUS = 20.dp
private val ROW_HEIGHT = 44.dp
private val HEADER_HEIGHT = 44.dp

private fun Context.activity(action: String?, uri: String, thread: String? = null): Action =
    actionStartActivity(
        Intent(this, MainActivity::class.java).apply {
            this.action = action ?: Intent.ACTION_MAIN
            // A distinct data URI keeps each tap's PendingIntent apart; routeFor ignores it.
            data = Uri.parse(uri)
            if (thread != null) putExtra(Notifier.EXTRA_THREAD, thread)
            if (action == null) addCategory(Intent.CATEGORY_LAUNCHER)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        },
    )

private fun Context.openInbox() = activity(null, "mael-widget://inbox")
private fun Context.compose() = activity(ACTION_COMPOSE, "mael-widget://compose")
private fun Context.openThread(id: String) = activity(Notifier.ACTION_OPEN, "mael-widget://thread/${Uri.encode(id)}", id)

private suspend fun Context.configOf(id: GlanceId): WidgetConfig =
    WidgetConfigStore(this).get(GlanceAppWidgetManager(this).getAppWidgetId(id))

@Composable
private fun Label(text: String, size: Int, color: androidx.glance.unit.ColorProvider, bold: Boolean = false, modifier: GlanceModifier = GlanceModifier) {
    Text(
        text,
        modifier = modifier,
        maxLines = 1,
        style = TextStyle(color = color, fontSize = size.sp, fontWeight = if (bold) FontWeight.Bold else FontWeight.Normal),
    )
}

@Composable
private fun Shell(onClick: Action, content: @Composable () -> Unit) {
    Box(
        GlanceModifier.fillMaxSize().background(WidgetColors.bg).cornerRadius(RADIUS).clickable(onClick),
    ) { content() }
}

@Composable
private fun SignedOut(context: Context) {
    Shell(context.openInbox()) {
        Column(GlanceModifier.fillMaxSize().padding(12.dp), verticalAlignment = Alignment.CenterVertically, horizontalAlignment = Alignment.CenterHorizontally) {
            Label("Sign in to Mael", 14, WidgetColors.ink, bold = true)
        }
    }
}

// ---- Inbox -----------------------------------------------------------------------------------

/** Latest conversations: a header with the unread count and a compose icon, then as many rows as fit. */
class InboxWidget : GlanceAppWidget() {
    override val sizeMode = SizeMode.Exact

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        val state = loadWidgetState(context, context.configOf(id), WIDGET_MAX_ROWS)
        provideContent { InboxContent(state) }
    }
}

/** Rows that fit under the header in [height]. */
internal fun rowsFor(height: Dp): Int = ((height - HEADER_HEIGHT) / ROW_HEIGHT).toInt().coerceIn(1, WIDGET_MAX_ROWS)

@Composable
private fun InboxContent(state: WidgetState) {
    val context = LocalContext.current
    if (state !is WidgetState.Ready) return SignedOut(context)
    val rows = state.rows.take(rowsFor(LocalSize.current.height))
    Shell(context.openInbox()) {
        Column(GlanceModifier.fillMaxSize()) {
            Row(
                GlanceModifier.fillMaxWidth().height(HEADER_HEIGHT).padding(start = 14.dp, end = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Label("Inbox", 15, WidgetColors.ink, bold = true)
                if (state.unread > 0) {
                    Spacer(GlanceModifier.width(8.dp))
                    Label("${state.unread} unread", 12, WidgetColors.accent)
                }
                Spacer(GlanceModifier.defaultWeight())
                Box(
                    GlanceModifier.size(36.dp).clickable(context.compose()),
                    contentAlignment = Alignment.Center,
                ) {
                    Image(
                        ImageProvider(R.drawable.ic_widget_compose),
                        contentDescription = "New message",
                        modifier = GlanceModifier.size(20.dp),
                        colorFilter = androidx.glance.ColorFilter.tint(WidgetColors.accent),
                    )
                }
            }
            if (rows.isEmpty()) {
                Box(GlanceModifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Label("Nothing to read. Inbox zero.", 13, WidgetColors.inkMuted)
                }
            } else {
                rows.forEach { r -> InboxRow(context, r, state.hidden) }
            }
        }
    }
}

@Composable
private fun InboxRow(context: Context, r: WidgetRow, hidden: Boolean) {
    Row(
        GlanceModifier.fillMaxWidth().height(ROW_HEIGHT).padding(horizontal = 12.dp).clickable(context.openThread(r.threadId)),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(GlanceModifier.size(28.dp).background(WidgetColors.accentSoft).cornerRadius(14.dp), contentAlignment = Alignment.Center) {
            Label(r.initials, 11, WidgetColors.accent, bold = true)
        }
        Spacer(GlanceModifier.width(10.dp))
        Column(GlanceModifier.defaultWeight()) {
            if (hidden) {
                Label(if (r.unread) "New conversation" else "Conversation", 13, WidgetColors.ink, bold = r.unread)
            } else {
                Label(r.sender, 13, WidgetColors.ink, bold = r.unread)
                Label(r.subject, 12, WidgetColors.inkMuted)
            }
        }
        Spacer(GlanceModifier.width(8.dp))
        Label(r.time, 11, WidgetColors.inkSubtle)
        if (r.unread) {
            Spacer(GlanceModifier.width(6.dp))
            Box(GlanceModifier.size(8.dp).background(WidgetColors.accent).cornerRadius(4.dp)) {}
        }
    }
}

// ---- Unread count ----------------------------------------------------------------------------

/** The number of unread conversations, big; a tap opens the inbox. */
class UnreadWidget : GlanceAppWidget() {
    override val sizeMode = SizeMode.Single

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        val state = loadWidgetState(context, context.configOf(id).copy(unreadOnly = false), 0)
        provideContent {
            val ctx = LocalContext.current
            if (state !is WidgetState.Ready) {
                SignedOut(ctx)
            } else {
                Shell(ctx.openInbox()) {
                    Column(GlanceModifier.fillMaxSize().padding(8.dp), verticalAlignment = Alignment.CenterVertically, horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(
                            if (state.unread > 99) "99+" else state.unread.toString(),
                            maxLines = 1,
                            style = TextStyle(color = if (state.unread > 0) WidgetColors.accent else WidgetColors.inkMuted, fontSize = 28.sp, fontWeight = FontWeight.Bold),
                        )
                        Label("unread", 11, WidgetColors.inkMuted)
                    }
                }
            }
        }
    }
}

// ---- Quick compose ---------------------------------------------------------------------------

/** One tap opens a new message from the default identity. */
class ComposeWidget : GlanceAppWidget() {
    override val sizeMode = SizeMode.Single

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        provideContent {
            val ctx = LocalContext.current
            Box(
                GlanceModifier.fillMaxSize().background(WidgetColors.accent).cornerRadius(RADIUS).clickable(ctx.compose()),
                contentAlignment = Alignment.Center,
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Image(
                        ImageProvider(R.drawable.ic_widget_compose),
                        contentDescription = null,
                        modifier = GlanceModifier.size(20.dp),
                        colorFilter = androidx.glance.ColorFilter.tint(WidgetColors.onAccent),
                    )
                    Spacer(GlanceModifier.width(8.dp))
                    Label("Compose", 14, WidgetColors.onAccent, bold = true)
                }
            }
        }
    }
}

// ---- Receivers -------------------------------------------------------------------------------

class InboxWidgetReceiver : ConfiguredReceiver() {
    override val glanceAppWidget: GlanceAppWidget = InboxWidget()
}

class UnreadWidgetReceiver : ConfiguredReceiver() {
    override val glanceAppWidget: GlanceAppWidget = UnreadWidget()
}

class ComposeWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = ComposeWidget()
}

/** A receiver whose widgets have choices: they are forgotten when the widget is removed. */
abstract class ConfiguredReceiver : GlanceAppWidgetReceiver() {
    override fun onDeleted(context: Context, appWidgetIds: IntArray) {
        super.onDeleted(context, appWidgetIds)
        WidgetConfigStore(context).remove(appWidgetIds)
    }
}

/** True when [id] belongs to the Inbox widget (only that one offers a mailbox choice). */
internal fun isInboxWidget(context: Context, id: Int): Boolean =
    AppWidgetManager.getInstance(context).getAppWidgetInfo(id)?.provider ==
        ComponentName(context, InboxWidgetReceiver::class.java)
