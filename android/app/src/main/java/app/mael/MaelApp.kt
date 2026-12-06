package app.mael

import android.app.Application
import android.os.Build
import app.mael.data.auth.AuthInterceptor
import app.mael.data.auth.AuthRepository
import app.mael.data.auth.KeystoreSessionStore
import java.util.concurrent.TimeUnit
import okhttp3.OkHttpClient

/** Process-wide objects, built once (manual dependency injection). */
class AppContainer(app: Application) {
    /** Plain client for the `auth/` calls. */
    val baseHttp: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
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

    private fun deviceName(): String {
        val maker = Build.MANUFACTURER.replaceFirstChar(Char::uppercase)
        val model = Build.MODEL
        return if (model.startsWith(maker, ignoreCase = true)) model else "$maker $model"
    }
}

class MaelApp : Application() {
    lateinit var container: AppContainer
        private set

    override fun onCreate() {
        super.onCreate()
        container = AppContainer(this)
    }
}
