package app.mael.data.auth

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/** Where the [Session] lives between launches. */
interface SessionStore {
    /** The current session, or null when signed out. */
    val session: Flow<Session?>

    /** Reads the current session once. */
    suspend fun load(): Session?

    /** Replaces the stored session. */
    suspend fun save(session: Session)

    /** Forgets the session (sign out). */
    suspend fun clear()
}

/** A [SessionStore] in memory, for tests and previews. */
class InMemorySessionStore(initial: Session? = null) : SessionStore {
    private val state = MutableStateFlow(initial)
    override val session: StateFlow<Session?> = state
    override suspend fun load(): Session? = state.value
    override suspend fun save(session: Session) {
        state.value = session
    }

    override suspend fun clear() {
        state.value = null
    }
}
