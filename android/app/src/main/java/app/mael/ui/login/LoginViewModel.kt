package app.mael.ui.login

import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.mael.data.auth.AuthRepository
import app.mael.data.auth.LoginResult
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** The sign-in steps, as on the web: the server address, then email and password, then the code. */
enum class LoginStep { Server, Password, Code }

/** Progress of a sign-in attempt. */
data class LoginStatus(
    val step: LoginStep = LoginStep.Server,
    /** The checked server address (normalized), once the server step is done. */
    val server: String? = null,
    val busy: Boolean = false,
    val error: String? = null,
    val signedIn: Boolean = false,
)

/**
 * Sign-in in three steps (web `Login.svelte`). [lastServer] is the server this device used before; when
 * there is one the flow starts at the password step. [saveServer] remembers a server that answered.
 */
class LoginViewModel(
    private val auth: AuthRepository,
    lastServer: String? = null,
    private val saveServer: suspend (String) -> Unit = {},
) : ViewModel() {
    val serverUrl = TextFieldState(lastServer.orEmpty())
    val email = TextFieldState()
    val password = TextFieldState()
    val totp = TextFieldState()

    private val _status = MutableStateFlow(
        if (lastServer != null) LoginStatus(step = LoginStep.Password, server = lastServer) else LoginStatus(),
    )
    val status: StateFlow<LoginStatus> = _status

    fun clearError() = _status.update { it.copy(error = null) }

    /** Checks the server address and moves on to the password step. */
    fun useServer() {
        val s = _status.value
        if (s.busy || s.step != LoginStep.Server || serverUrl.text.isBlank()) return
        _status.update { it.copy(busy = true, error = null) }
        viewModelScope.launch {
            val base = auth.checkServer(serverUrl.text.toString())?.toString()
            if (base == null) {
                _status.update { it.copy(busy = false, error = NO_SERVER) }
                return@launch
            }
            serverUrl.setTextAndPlaceCursorAtEnd(base)
            saveServer(base)
            _status.update { it.copy(busy = false, step = LoginStep.Password, server = base) }
        }
    }

    /** Back to the server step to use another server. */
    fun changeServer() = _status.update { it.copy(step = LoginStep.Server, error = null) }

    /** Email and password are filled: ask for the code. */
    fun next() {
        if (_status.value.step != LoginStep.Password || email.text.isBlank() || password.text.isEmpty()) return
        _status.update { it.copy(step = LoginStep.Code, error = null) }
    }

    /** Back from the code step to email and password. */
    fun back() {
        totp.clearText()
        _status.update { it.copy(step = LoginStep.Password, error = null) }
    }

    /** All fields are filled and the code has six digits. */
    fun canSubmit(): Boolean = !_status.value.busy && _status.value.step == LoginStep.Code &&
        email.text.isNotBlank() && password.text.isNotEmpty() && totp.text.length == 6

    fun submit() {
        if (!canSubmit()) return
        val server = _status.value.server ?: return
        _status.update { it.copy(busy = true, error = null) }
        val args = listOf(email, password, totp).map { it.text.toString() }
        viewModelScope.launch {
            val result = auth.login(server, args[0], args[1], args[2])
            totp.clearText()
            if (result == LoginResult.Success) password.clearText()
            _status.update {
                it.copy(busy = false, signedIn = result == LoginResult.Success, error = loginErrorText(result))
            }
        }
    }

    private companion object {
        const val NO_SERVER = "No Mael server answered at that address. Check it and your connection."
    }
}

/** Plain, short copy for a failed sign-in. */
fun loginErrorText(result: LoginResult): String? = when (result) {
    LoginResult.Success -> null
    LoginResult.InvalidServerUrl -> "That does not look like a server address. Try https://mail.example.com."
    is LoginResult.Unreachable -> "Can't reach the server. ${result.reason}"
    is LoginResult.Rejected -> when (result.code) {
        "invalid_credentials" -> "Email, password or code is wrong."
        "rate_limited" -> result.retryAfterSeconds
            ?.let { "Too many attempts. Try again in $it seconds." }
            ?: "Too many attempts. Try again soon."
        else -> result.message
    }
}
