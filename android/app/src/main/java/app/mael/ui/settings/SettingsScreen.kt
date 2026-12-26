package app.mael.ui.settings

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.mael.AppContainer
import app.mael.BuildConfig
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.Icon
import app.mael.ui.components.IconButton
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.PageTitle
import app.mael.ui.components.SectionLabel
import app.mael.ui.components.SettingsCard
import app.mael.ui.components.SettingsRow
import app.mael.ui.theme.MaelDuration
import app.mael.ui.theme.MaelEasing
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.launch

/** The settings pages, in the web's order (web `Settings.svelte` sections), plus the phone's own. */
enum class SettingsPage(val label: String, val icon: ImageVector, val hint: String) {
    Accounts("Accounts", MaelIcons.Mail, "Connect, rename, colour and order your mailboxes"),
    Addresses("Addresses", MaelIcons.User, "The addresses you send from"),
    Signatures("Signatures", MaelIcons.Pencil, "Shared by all your devices"),
    Templates("Templates", MaelIcons.File, "Ready-made messages"),
    Shared("Shared files", MaelIcons.Link, "Download links for large attachments"),
    Rules("Rules", MaelIcons.Layers, "Sort incoming mail automatically"),
    Cleanup("Newsletter cleanup", MaelIcons.Newspaper, "Unsubscribe and clear out mailing lists"),
    Sending("Sending & screening", MaelIcons.Shield, "Undo send, Gatekeeper, blocked senders"),
    Appearance("Appearance", MaelIcons.Sliders, "Theme, density, Smart Inbox, reading"),
    Swipes("Swipe actions", MaelIcons.Rows, "What a swipe on a conversation does"),
    Notifications("Notifications", MaelIcons.Bell, "What notifies, VIPs, quiet hours"),
    Calendar("Calendar", MaelIcons.Calendar, "Working hours for the free times you share"),
    Devices("Devices", MaelIcons.Smartphone, "Where you are signed in"),
    Health("Server health", MaelIcons.CheckCircle, "Sync status, errors, quotas and push delivery"),
}

/**
 * Settings (web `Settings.svelte`), adapted to a phone: the section list is a page of its own and each
 * section opens over it; Back returns to the list, then to the mail.
 */
@Composable
fun SettingsScreen(container: AppContainer, onBack: () -> Unit, start: SettingsPage? = null) {
    var page by rememberSaveable { mutableStateOf(start) }
    BackHandler(enabled = page != null) { page = null }
    val reduced = MaelTheme.reducedMotion
    AnimatedContent(
        targetState = page,
        transitionSpec = {
            val forward = targetState != null
            val d = if (reduced) 0 else MaelDuration.durBase
            (slideInHorizontally(tween(d, easing = MaelEasing.easeOut)) { w -> if (forward) w / 5 else -w / 5 } + fadeIn(tween(d))) togetherWith
                (slideOutHorizontally(tween(d, easing = MaelEasing.easeOut)) { w -> if (forward) -w / 5 else w / 5 } + fadeOut(tween(d)))
        },
        label = "settings",
    ) { current ->
        when (current) {
            null -> Hub(container, onBack = onBack, onOpen = { page = it })
            SettingsPage.Accounts -> AccountsPage(container) { page = null }
            SettingsPage.Addresses -> AddressesPage(container) { page = null }
            SettingsPage.Signatures -> SignaturesPage(container) { page = null }
            SettingsPage.Templates -> TemplatesPage(container) { page = null }
            SettingsPage.Shared -> SharedFilesPage(container) { page = null }
            SettingsPage.Rules -> RulesPage(container) { page = null }
            SettingsPage.Cleanup -> CleanupPage(container) { page = null }
            SettingsPage.Sending -> SendingPage(container) { page = null }
            SettingsPage.Appearance -> AppearancePage(container) { page = null }
            SettingsPage.Swipes -> SwipesPage(container) { page = null }
            SettingsPage.Notifications -> NotificationsPage(container) { page = null }
            SettingsPage.Calendar -> CalendarPage(container) { page = null }
            SettingsPage.Devices -> DevicesPage(container) { page = null }
            SettingsPage.Health -> HealthPage(container) { page = null }
        }
    }
}

@Composable
private fun Hub(container: AppContainer, onBack: () -> Unit, onOpen: (SettingsPage) -> Unit) {
    val session by container.auth.session.collectAsStateWithLifecycle(initialValue = null)
    val scope = rememberCoroutineScope()
    val attention by container.attention.collectAsStateWithLifecycle()
    var confirmSignOut by rememberSaveable { mutableStateOf(false) }
    SettingsScaffold(title = "Settings", back = "Back to mail", onBack = onBack) {
        SettingsCard {
            SettingsPage.entries.forEachIndexed { i, p ->
                SettingsRow(
                    name = p.label,
                    hint = p.hint,
                    first = i == 0,
                    onClick = { onOpen(p) },
                    lead = { Icon(p.icon, size = 18.dp, tint = MaelTheme.colors.inkMuted) },
                ) {
                    if (p == SettingsPage.Health) AttentionDot(attention, Modifier.padding(end = MaelSpacing.space2))
                    Icon(MaelIcons.ChevronRight, size = 16.dp, tint = MaelTheme.colors.inkSubtle)
                }
            }
        }
        SectionLabel("Signed in")
        SettingsCard {
            SettingsRow(name = session?.email ?: "", hint = session?.serverUrl, first = true)
            SettingsRow(name = "Sign out", hint = "This phone forgets your session and its copy of your mail.") {
                Button(
                    if (confirmSignOut) "Sign out now" else "Sign out",
                    onClick = {
                        if (confirmSignOut) scope.launch { container.auth.logout() } else confirmSignOut = true
                    },
                    variant = ButtonVariant.Danger,
                    icon = MaelIcons.LogOut,
                )
            }
        }
        SectionLabel("About")
        SettingsCard {
            SettingsRow(name = "Mael for Android", hint = "Version ${BuildConfig.VERSION_NAME}", first = true)
        }
    }
}

/**
 * A settings page: a 52dp bar with Back, then the title and hint (web `.s-title`, `.s-hint`) and the
 * cards, scrolling under the status bar and above the navigation bar, at most 640dp wide.
 */
@Composable
internal fun SettingsScaffold(
    title: String,
    onBack: () -> Unit,
    hint: String? = null,
    back: String = "Back to settings",
    action: (@Composable () -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        Row(Modifier.fillMaxWidth().height(52.dp).padding(horizontal = MaelSpacing.space2), verticalAlignment = Alignment.CenterVertically) {
            IconButton(MaelIcons.ChevronLeft, back, onClick = onBack)
            Box(Modifier.weight(1f))
            action?.invoke()
        }
        Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), contentAlignment = Alignment.TopCenter) {
            Column(
                Modifier.widthIn(max = 640.dp).fillMaxWidth().padding(horizontal = MaelSpacing.space4).padding(bottom = MaelSpacing.space12).navigationBarsPadding(),
                verticalArrangement = Arrangement.spacedBy(0.dp),
            ) {
                PageTitle(title, hint = hint, modifier = Modifier.semantics { heading() })
                content()
            }
        }
    }
}

/** A short error line under a page's title (web `.field-error`). */
@Composable
internal fun ErrorText(text: String?) {
    if (text.isNullOrBlank()) return
    Text(text, style = MaelTheme.type.label, color = MaelTheme.colors.danger, modifier = Modifier.padding(vertical = MaelSpacing.space2))
}

/** A row of buttons at the end of a form or a list (web `.actions`). */
@Composable
internal fun Actions(content: @Composable () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(top = MaelSpacing.space3),
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2, Alignment.End),
        verticalAlignment = Alignment.CenterVertically,
    ) { content() }
}
