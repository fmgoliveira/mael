package app.mael.ui.login

import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.mael.data.auth.AuthRepository
import app.mael.data.auth.LoginResult
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Progress of a sign-in attempt. */
data class LoginStatus(val busy: Boolean = false, val error: String? = null, val signedIn: Boolean = false)

class LoginViewModel(private val auth: AuthRepository) : ViewModel() {
    val serverUrl = TextFieldState()
    val email = TextFieldState()
    val password = TextFieldState()
    val totp = TextFieldState()

    private val _status = MutableStateFlow(LoginStatus())
    val status: StateFlow<LoginStatus> = _status

    /** All fields are filled and the code has six digits. */
    fun canSubmit(): Boolean = !_status.value.busy && serverUrl.text.isNotBlank() && email.text.isNotBlank() &&
        password.text.isNotEmpty() && totp.text.length == 6

    fun clearError() = _status.update { it.copy(error = null) }

    fun submit() {
        if (!canSubmit()) return
        _status.update { it.copy(busy = true, error = null) }
        val args = listOf(serverUrl, email, password, totp).map { it.text.toString() }
        viewModelScope.launch {
            val result = auth.login(args[0], args[1], args[2], args[3])
            totp.clearText()
            if (result == LoginResult.Success) password.clearText()
            _status.update {
                it.copy(busy = false, signedIn = result == LoginResult.Success, error = loginErrorText(result))
            }
        }
    }
}

/** Plain, short copy for a failed sign-in. */
fun loginErrorText(result: LoginResult): String? = when (result) {
    LoginResult.Success -> null
    LoginResult.InvalidServerUrl -> "That server address does not look right."
    is LoginResult.Unreachable -> "Can't reach the server. ${result.reason}"
    is LoginResult.Rejected -> when (result.code) {
        "invalid_credentials" -> "Email, password or code is wrong."
        "rate_limited" -> result.retryAfterSeconds
            ?.let { "Too many attempts. Try again in $it seconds." }
            ?: "Too many attempts. Try again soon."
        else -> result.message
    }
}
