package app.mael.ui.login

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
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
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.mael.AppContainer
import app.mael.ui.components.Banner
import app.mael.ui.components.BannerTone
import app.mael.ui.components.Brand
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.SecureField
import app.mael.ui.components.TextField
import app.mael.ui.components.popSurface
import app.mael.ui.theme.MaelDuration
import app.mael.ui.theme.MaelEasing
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first

/** Sign-in (web `Login.svelte`): a raised card on the canvas with the brand, then server, password and code steps. */
@Composable
fun LoginScreen(container: AppContainer, onSignedIn: () -> Unit) {
    // The last server decides the first step, so read it before the view model exists.
    val last by produceState<Result<String?>?>(null) { value = Result.success(container.prefs.prefs.first().lastServer) }
    val lastServer = last ?: return
    val vm: LoginViewModel = viewModel {
        LoginViewModel(container.auth, lastServer.getOrNull(), container.prefs::setLastServer)
    }
    val status by vm.status.collectAsStateWithLifecycle()
    LaunchedEffect(status.signedIn) { if (status.signedIn) onSignedIn() }
    // Typing clears a shown error.
    LaunchedEffect(vm) {
        snapshotFlow { listOf(vm.serverUrl.text, vm.email.text, vm.password.text, vm.totp.text).joinToString("\u0000") }
            .drop(1)
            .collect { vm.clearError() }
    }
    LoginForm(vm, status)
}

/** Digits only, at most six: the authenticator code. */
/** The code digits: large, spaced and centred in the field (web `.code`). */
@Composable
internal fun codeTextStyle() = MaelTheme.type.body.copy(fontSize = 22.sp, lineHeight = 28.sp, letterSpacing = 0.4.em, textAlign = TextAlign.Center)

private val SixDigits = InputTransformation.maxLengthTrim(6).then {
    if (!asCharSequence().all(Char::isDigit)) revertAllChanges()
}

@Composable
internal fun LoginForm(vm: LoginViewModel, status: LoginStatus) {
    val colors = MaelTheme.colors
    val reduced = MaelTheme.reducedMotion
    Box(Modifier.fillMaxSize().safeDrawingPadding().imePadding(), contentAlignment = Alignment.Center) {
        Column(
            Modifier
                .verticalScroll(rememberScrollState())
                .padding(MaelSpacing.space6)
                .widthIn(max = 380.dp)
                .fillMaxWidth()
                .popSurface(colors)
                .padding(MaelSpacing.space6),
        ) {
            Brand(height = 40.dp, modifier = Modifier.padding(bottom = MaelSpacing.space1))
            AnimatedContent(
                targetState = status.step,
                transitionSpec = {
                    if (reduced) {
                        fadeIn(tween(0)) togetherWith fadeOut(tween(0))
                    } else {
                        (fadeIn(tween(MaelDuration.durSlow, easing = MaelEasing.easeOut)) +
                            slideInVertically(tween(MaelDuration.durSlow, easing = MaelEasing.easeOut)) { 6 }) togetherWith
                            fadeOut(tween(MaelDuration.durFast))
                    }
                },
                label = "login-step",
            ) { step ->
                Column(verticalArrangement = Arrangement.spacedBy(MaelSpacing.space4)) {
                    Text(
                        when (step) {
                            LoginStep.Server -> "Where is your Mael server?"
                            LoginStep.Password -> "Sign in to your mail."
                            LoginStep.Code -> "Enter the 6-digit code from your authenticator app."
                        },
                        style = MaelTheme.type.body,
                        color = colors.inkMuted,
                        modifier = Modifier.padding(bottom = MaelSpacing.space2),
                    )
                    when (step) {
                        LoginStep.Server -> ServerStep(vm, status)
                        LoginStep.Password -> PasswordStep(vm, status)
                        LoginStep.Code -> CodeStep(vm, status)
                    }
                }
            }
        }
    }
}

@Composable
private fun ErrorLine(status: LoginStatus) {
    status.error?.let {
        Banner(it, tone = BannerTone.Danger, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
    }
}

@Composable
private fun ServerStep(vm: LoginViewModel, status: LoginStatus) {
    TextField(
        state = vm.serverUrl,
        label = "Server address",
        placeholder = "mail.example.com",
        enabled = !status.busy,
        error = status.error != null,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go, autoCorrectEnabled = false),
        onKeyboardAction = { vm.useServer() },
    )
    ErrorLine(status)
    Button(
        text = if (status.busy) "Checking…" else "Continue",
        onClick = vm::useServer,
        variant = ButtonVariant.Primary,
        enabled = !status.busy,
        modifier = Modifier.fillMaxWidth(),
    )
}

@Composable
private fun PasswordStep(vm: LoginViewModel, status: LoginStatus) {
    TextField(
        state = vm.email,
        label = "Email",
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next, autoCorrectEnabled = false),
    )
    SecureField(
        state = vm.password,
        label = "Password",
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Go),
        onKeyboardAction = { vm.next() },
    )
    ErrorLine(status)
    Button("Continue", onClick = vm::next, variant = ButtonVariant.Primary, modifier = Modifier.fillMaxWidth())
    val host = status.server.orEmpty().removePrefix("https://").removePrefix("http://").trimEnd('/')
    Button("Change server ($host)", onClick = vm::changeServer, variant = ButtonVariant.Ghost, modifier = Modifier.fillMaxWidth())
}

@Composable
private fun CodeStep(vm: LoginViewModel, status: LoginStatus) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    val six by remember { derivedStateOf { vm.totp.text.length == 6 } }
    // Six digits sign in straight away, as on the web.
    LaunchedEffect(six) { if (six) vm.submit() }
    TextField(
        state = vm.totp,
        label = "Authenticator code",
        placeholder = "000000",
        enabled = !status.busy,
        error = status.error != null,
        inputTransformation = SixDigits,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword, imeAction = ImeAction.Done),
        onKeyboardAction = { vm.submit() },
        textStyle = codeTextStyle(),
        minHeight = 48.dp,
        modifier = Modifier.focusRequester(focus),
    )
    ErrorLine(status)
    Button(
        text = if (status.busy) "Signing in…" else "Sign in",
        onClick = vm::submit,
        variant = ButtonVariant.Primary,
        enabled = !status.busy && six,
        loading = status.busy,
        modifier = Modifier.fillMaxWidth(),
    )
    Button("Back", onClick = vm::back, variant = ButtonVariant.Ghost, icon = MaelIcons.ChevronLeft, modifier = Modifier.fillMaxWidth())
}
