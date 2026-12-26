package app.mael.ui.nav

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.SharedTransitionLayout
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavBackStackEntry
import androidx.navigation.NavGraphBuilder
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.NavDestination.Companion.hasRoute
import androidx.navigation.toRoute
import app.mael.AppContainer
import app.mael.ui.composer.ComposerScreen
import app.mael.ui.inbox.InboxScreen
import app.mael.ui.login.LoginScreen
import app.mael.ui.search.ScheduledScreen
import app.mael.ui.search.SearchScreen
import app.mael.ui.settings.SettingsScreen
import app.mael.ui.theme.MaelTheme
import app.mael.ui.thread.ThreadScreen
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map

/** Root navigation: login → inbox → thread → composer, plus settings. */
@OptIn(ExperimentalSharedTransitionApi::class)
@Composable
fun MaelNavHost(container: AppContainer, links: MutableStateFlow<Any?> = MutableStateFlow(null)) {
    // Decide the first screen from the stored session before drawing anything.
    val initial by produceState<Boolean?>(null) { value = container.auth.session.first() != null }
    val signedIn = initial
    if (signedIn == null) {
        Box(Modifier.fillMaxSize().background(MaelTheme.colors.bg))
        return
    }
    val nav = rememberNavController()
    val signedInNow by remember { container.auth.session.map { it != null } }
        .collectAsStateWithLifecycle(initialValue = signedIn)

    // Signed out elsewhere (logout, refused refresh): go back to login and drop the back stack.
    LaunchedEffect(signedInNow) {
        if (!signedInNow && nav.currentDestination?.hasRoute(Routes.Login::class) == false) {
            nav.navigate(Routes.Login) { popUpTo(0) { inclusive = true } }
        }
    }

    // A notification or another app asked for a screen: open it once signed in.
    LaunchedEffect(signedInNow) {
        if (!signedInNow) return@LaunchedEffect
        links.filterNotNull().collect { route ->
            links.value = null
            nav.navigate(route)
        }
    }

    SharedTransitionLayout {
        CompositionLocalProvider(LocalSharedTransition provides this) {
            NavHost(navController = nav, startDestination = if (signedIn) Routes.Inbox else Routes.Login) {
                screen<Routes.Login> {
                    LoginScreen(
                        container = container,
                        onSignedIn = { nav.navigate(Routes.Inbox) { popUpTo(Routes.Login) { inclusive = true } } },
                    )
                }
                screen<Routes.Inbox> {
                    InboxScreen(
                        container = container,
                        onOpenThread = { SharedThreadTarget.id = it; nav.navigate(Routes.Thread(it)) },
                        onCompose = { nav.navigate(Routes.Composer()) },
                        onEditDraft = { nav.navigate(Routes.Composer(mode = "draft", draftId = it)) },
                        onSettings = { nav.navigate(Routes.Settings) },
                        onSearch = { nav.navigate(Routes.Search()) },
                        onOpenView = { v -> nav.navigate(Routes.Search(v.filter, v.name, v.sort.name, v.groupBy.name)) },
                        onScheduled = { nav.navigate(Routes.Scheduled) },
                        onAgenda = { nav.navigate(Routes.Agenda) },
                    )
                }
                screen<Routes.Search> { entry ->
                    SearchScreen(
                        container = container,
                        initial = entry.toRoute<Routes.Search>().q,
                        title = entry.toRoute<Routes.Search>().title,
                        sort = entry.toRoute<Routes.Search>().sort,
                        group = entry.toRoute<Routes.Search>().group,
                        onBack = { nav.popBackStack() },
                        onOpenThread = { SharedThreadTarget.id = it; nav.navigate(Routes.Thread(it)) },
                    )
                }
                screen<Routes.Scheduled> {
                    ScheduledScreen(
                        container = container,
                        onBack = { nav.popBackStack() },
                        onEdit = { draftId -> nav.navigate(Routes.Composer(mode = "draft", draftId = draftId)) },
                    )
                }
                screen<Routes.Thread> { entry ->
                    ThreadScreen(
                        container = container,
                        threadId = entry.toRoute<Routes.Thread>().threadId,
                        onBack = { nav.popBackStack() },
                        onCompose = { nav.navigate(it) },
                    )
                }
                screen<Routes.Composer> { entry ->
                    ComposerScreen(
                        container = container,
                        route = entry.toRoute(),
                        onClose = { nav.popBackStack() },
                        onOpenSettings = { nav.navigate(Routes.Settings) },
                    )
                }
                screen<Routes.Agenda> {
                    app.mael.ui.agenda.AgendaScreen(container = container, onBack = { nav.popBackStack() })
                }
                screen<Routes.Settings> {
                    SettingsScreen(container = container, onBack = { nav.popBackStack() })
                }
            }
        }
    }
}

/** A destination whose content can take part in shared transitions (see [sharedThread]). */
private inline fun <reified T : Any> NavGraphBuilder.screen(
    crossinline content: @Composable (NavBackStackEntry) -> Unit,
) = composable<T> { entry ->
    CompositionLocalProvider(LocalNavAnimation provides this) { content(entry) }
}
