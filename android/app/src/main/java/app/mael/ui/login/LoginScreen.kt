package app.mael.ui.login

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.maxLengthTrim
import androidx.compose.foundation.text.input.then
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.mael.AppContainer
import app.mael.ui.components.MaelSecureField
import app.mael.ui.components.MaelTextField
import app.mael.ui.components.PrimaryButton
import app.mael.ui.theme.MaelSize
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.flow.drop

@Composable
fun LoginScreen(container: AppContainer, onSignedIn: () -> Unit) {
    val vm: LoginViewModel = viewModel { LoginViewModel(container.auth) }
    val status by vm.status.collectAsStateWithLifecycle()
    LaunchedEffect(status.signedIn) { if (status.signedIn) onSignedIn() }
    // Typing clears a shown error.
    LaunchedEffect(vm) {
        snapshotFlow { listOf(vm.serverUrl.text, vm.email.text, vm.password.text, vm.totp.text).joinToString("\u0000") }
            .drop(1)
            .collect { vm.clearError() }
    }
    val canSubmit by remember { derivedStateOf { vm.canSubmit() } }
    LoginForm(vm, status, canSubmit = canSubmit && !status.busy, onSubmit = vm::submit)
}

/** Digits only, at most six: the authenticator code. */
private val SixDigits = InputTransformation.maxLengthTrim(6).then {
    if (!asCharSequence().all(Char::isDigit)) revertAllChanges()
}

@Composable
private fun LoginForm(vm: LoginViewModel, status: LoginStatus, canSubmit: Boolean, onSubmit: () -> Unit) {
    val colors = MaelTheme.colors
    Box(
        Modifier.fillMaxSize().background(colors.bg).safeDrawingPadding().imePadding(),
        contentAlignment = Alignment.TopCenter,
    ) {
        Column(
            Modifier
                .widthIn(max = MaelSize.sizeList)
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = MaelSpacing.space6, vertical = MaelSpacing.space12),
            verticalArrangement = Arrangement.spacedBy(MaelSpacing.space4),
        ) {
            Text("Mael", style = MaelTheme.type.display, color = colors.ink)
            Text("Sign in to your Mael server.", style = MaelTheme.type.body, color = colors.inkMuted)
            Spacer(Modifier.height(MaelSpacing.space2))
            MaelTextField(
                state = vm.serverUrl,
                label = "Server",
                placeholder = "mail.example.com",
                enabled = !status.busy,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Next, autoCorrectEnabled = false),
            )
            MaelTextField(
                state = vm.email,
                label = "Email",
                enabled = !status.busy,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next, autoCorrectEnabled = false),
            )
            MaelSecureField(
                state = vm.password,
                label = "Password",
                enabled = !status.busy,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Next),
            )
            MaelTextField(
                state = vm.totp,
                label = "Authenticator code",
                placeholder = "123456",
                enabled = !status.busy,
                inputTransformation = SixDigits,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword, imeAction = ImeAction.Done),
                onKeyboardAction = { onSubmit() },
            )
            status.error?.let {
                Text(
                    it,
                    style = MaelTheme.type.label,
                    color = colors.danger,
                    modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
            PrimaryButton(
                text = "Sign in",
                onClick = onSubmit,
                enabled = canSubmit,
                loading = status.busy,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}
