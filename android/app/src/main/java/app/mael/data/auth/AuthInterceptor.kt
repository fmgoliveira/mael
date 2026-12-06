package app.mael.data.auth

import kotlinx.coroutines.runBlocking
import okhttp3.Authenticator
import okhttp3.Interceptor
import okhttp3.Request
import okhttp3.Response
import okhttp3.Route

/**
 * Adds the bearer token to API calls and, on a 401, refreshes once and retries.
 * Used by the API client for everything except the `auth/` calls themselves.
 */
class AuthInterceptor(private val auth: AuthRepository) : Interceptor, Authenticator {
    override fun intercept(chain: Interceptor.Chain): Response {
        val token = runBlocking { auth.accessToken() }
        val request = chain.request().newBuilder().apply {
            if (token != null) header("Authorization", "Bearer $token")
        }.build()
        return chain.proceed(request)
    }

    override fun authenticate(route: Route?, response: Response): Request? {
        if (response.priorResponse != null) return null // already retried once
        val used = response.request.header("Authorization")?.removePrefix("Bearer ")
        val fresh = runBlocking { runCatching { auth.refresh(used) }.getOrNull() } ?: return null
        return response.request.newBuilder().header("Authorization", "Bearer $fresh").build()
    }
}
