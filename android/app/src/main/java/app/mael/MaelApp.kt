package app.mael

import android.app.Application
import android.os.Build
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import app.mael.data.auth.AuthInterceptor
import app.mael.data.avatars.AvatarAnswer
import app.mael.data.avatars.AvatarLoader
import app.mael.data.avatars.decodeAvatar
import app.mael.data.net.ApiException
import androidx.compose.ui.graphics.ImageBitmap
import java.io.File
import java.net.URLEncoder
import app.mael.data.auth.AuthRepository
import app.mael.data.auth.KeystoreSessionStore
import app.mael.data.db.MaelDatabase
import app.mael.data.proto.CalendarState
import app.mael.data.db.RoomMailCache
import app.mael.data.mail.Actions
import app.mael.data.mail.Toast
import app.mael.data.mail.MailRepository
import app.mael.data.net.ApiClient
import app.mael.data.net.normalizeServerUrl
import app.mael.data.settings.PrefsRepository
import app.mael.data.settings.SettingsRepository
import app.mael.data.sync.OpQueue
import app.mael.data.sync.SyncEngine
import app.mael.data.sync.SyncWorker
import app.mael.push.Notifier
import app.mael.push.PushManager
import app.mael.ui.search.RecentSearches
import app.mael.widget.WidgetUpdater
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import app.mael.data.proto.AttentionLevel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient

/** Process-wide objects, built once (manual dependency injection). */
class AppContainer(private val app: Application) {
    /** The application context, for code that needs one (widgets). */
    val appContext: android.content.Context get() = app

    /** Lives as long as the process. */
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /** Plain client for the `auth/` calls. */
    val baseHttp: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .pingInterval(30, TimeUnit.SECONDS)
        .build()

    val auth = AuthRepository(
        store = KeystoreSessionStore(app),
        http = baseHttp,
        deviceName = deviceName(),
    )

    /** Client for authenticated API calls: bearer token plus refresh-and-retry on 401. */
    val apiHttp: OkHttpClient = AuthInterceptor(auth).let { interceptor ->
        baseHttp.newBuilder().addInterceptor(interceptor).authenticator(interceptor).build()
    }

    val api = ApiClient(apiHttp) { auth.session.first()?.serverUrl?.let(::normalizeServerUrl) }

    val database: MaelDatabase by lazy { MaelDatabase.open(app) }
    val cache by lazy { RoomMailCache(database) }

    val engine: SyncEngine by lazy {
        SyncEngine(
            api = api,
            cache = cache,
            scope = scope,
            accessToken = { auth.accessToken() },
            onRevoked = { auth.logout() },
            onPage = {
                mail.refreshDrafts()
                // Home-screen widgets follow the cache (debounced to one redraw per 15 s).
                WidgetUpdater.request(app)
            },
        )
    }

    val queue: OpQueue by lazy {
        OpQueue(
            api = api,
            cache = cache,
            scope = scope,
            catchUp = { engine.syncNow() },
            onOffline = { SyncWorker.scheduleWhenOnline(app) },
        )
    }

    val mail: MailRepository by lazy { MailRepository(cache, api, queue, scope) }
    val actions: Actions by lazy { Actions(mail) }
    val settingsApi: SettingsRepository by lazy { SettingsRepository(api) { engine.syncNow() } }
    val prefs: PrefsRepository by lazy { PrefsRepository(app) }
    val recentSearches: RecentSearches by lazy { RecentSearches(app) }

    /** Senders' pictures (`GET avatars?email=`), cached in memory and in `cache/avatars`. */
    val avatars: AvatarLoader<ImageBitmap> by lazy {
        AvatarLoader(
            dir = File(app.cacheDir, "avatars"),
            fetch = { email ->
                try {
                    val (bytes, type) = api.bytes("avatars?email=" + URLEncoder.encode(email, "UTF-8"))
                    if (type?.startsWith("image/") == true) AvatarAnswer.Photo(bytes) else AvatarAnswer.None
                } catch (e: ApiException) {
                    // "None" is an answer; server trouble is asked again later.
                    if (e.transient) AvatarAnswer.Failed else AvatarAnswer.None
                } catch (e: java.io.IOException) {
                    AvatarAnswer.Failed
                }
            },
            decode = ::decodeAvatar,
        )
    }

    val notifier: Notifier by lazy { Notifier(app) }
    val push: PushManager by lazy { PushManager(app, auth, api, mail, notifier, scope) { prefs.prefs.first().notifyActions } }

    /** A toast raised on a screen that closes at once (thread view, composer); the inbox shows it. */
    val pendingToast = MutableStateFlow<Toast?>(null)

    /** Worst level of the server's health summary; drives the dot beside Settings. */
    val attention = MutableStateFlow(AttentionLevel.Ok)

    /** Asks the server for its health summary. Failures keep the last level (offline is not an alarm). */
    private fun refreshAttention() {
        scope.launch {
            runCatching { settingsApi.status() }.onSuccess { attention.value = it.attention.level }
        }
    }

    /** Whether at least one account shares its calendar: the Agenda entry and "Insert availability" need it. */
    val calendarEnabled = MutableStateFlow(false)

    /** Accounts whose calendar still has to be enabled by reconnecting them (account ids). */
    val calendarNeedsReconnect = MutableStateFlow<Set<String>>(emptySet())

    /** Asks the server which calendars are readable. Failures keep the last answer. */
    fun refreshCalendar() {
        scope.launch {
            runCatching { settingsApi.agendaStatus() }.onSuccess { s ->
                calendarEnabled.value = s.anyEnabled
                calendarNeedsReconnect.value = s.accounts.filter { it.state == CalendarState.NeedsReconnect }.map { it.accountId }.toSet()
            }
        }
    }

    @Volatile private var foreground = false

    @Volatile private var signedIn = false

    /** Follows the session: a new device starts from an empty cache; sign-out wipes it. */
    fun start() {
        scope.launch {
            auth.session.map { it?.deviceId }.distinctUntilChanged().collect { deviceId ->
                if (deviceId == null) {
                    signedIn = false
                    notifier.cancelAll()
                    engine.stop()
                    SyncWorker.cancelAll(app)
                    cache.clearAll()
                    avatars.clear()
                    // Widgets drop their mail at once and offer "Sign in to Mael".
                    WidgetUpdater.request(app)
                } else {
                    if (cache.meta(OWNER) != deviceId) {
                        cache.clearAll()
                        avatars.clear()
                        cache.putMeta(OWNER, deviceId)
                    }
                    signedIn = true
                    SyncWorker.schedulePeriodic(app)
                    WidgetUpdater.scheduleFallback(app)
                    queue.init()
                    if (foreground) engine.start()
                    push.onSignedIn()
                    refreshAttention()
                    refreshCalendar()
                    engine.syncNow()
                    queue.settleSent()
                }
            }
        }
        ProcessLifecycleOwner.get().lifecycle.addObserver(object : DefaultLifecycleObserver {
            override fun onStart(owner: LifecycleOwner) {
                foreground = true
                if (signedIn) {
                    engine.start()
                    queue.retryNow()
                    refreshAttention()
                    refreshCalendar()
                    // Each return to the app re-sends the push token: cheap, and heals a lost registration.
                    push.onSignedIn()
                }
            }

            override fun onStop(owner: LifecycleOwner) {
                foreground = false
                engine.stop()
            }
        })
    }

    private fun deviceName(): String {
        val maker = Build.MANUFACTURER.replaceFirstChar(Char::uppercase)
        val model = Build.MODEL
        return if (model.startsWith(maker, ignoreCase = true)) model else "$maker $model"
    }

    private companion object {
        const val OWNER = "device_id"
    }
}

class MaelApp : Application() {
    lateinit var container: AppContainer
        private set

    override fun onCreate() {
        super.onCreate()
        container = AppContainer(this).also { it.start() }
    }
}
