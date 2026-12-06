package app.mael.ui.components

import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.KeyboardActionHandler
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import app.mael.ui.theme.MaelTheme

// Old names kept while the screens move to the web components one by one (redesign stages 2–6).

@Composable
fun MaelTextField(
    state: TextFieldState,
    label: String,
    modifier: Modifier = Modifier,
    placeholder: String? = null,
    enabled: Boolean = true,
    singleLine: Boolean = true,
    inputTransformation: InputTransformation? = null,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    onKeyboardAction: KeyboardActionHandler? = null,
) = TextField(state, label, modifier, placeholder, enabled, singleLine, false, inputTransformation, keyboardOptions, onKeyboardAction)

@Composable
fun MaelSecureField(
    state: TextFieldState,
    label: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    keyboardOptions: KeyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
    onKeyboardAction: KeyboardActionHandler? = null,
) = SecureField(state, label, modifier, enabled, keyboardOptions, onKeyboardAction)

@Composable
fun PrimaryButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, loading: Boolean = false) =
    Button(text, onClick, modifier, variant = ButtonVariant.Primary, enabled = enabled, loading = loading)

@Composable
fun GhostButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    danger: Boolean = false,
    content: (@Composable RowScope.() -> Unit)? = null,
) = Button(onClick = onClick, modifier = modifier, variant = if (danger) ButtonVariant.Danger else ButtonVariant.Ghost) {
    if (content != null) content() else Text(text, style = MaelTheme.type.label)
}

