package app.mael.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.KeyboardActionHandler
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.TextObfuscationMode
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.OutlinedSecureTextField
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/** Android touch target (48dp); equals the `space-12` token. */
val TouchTarget = MaelSpacing.space12

/** Colours of a design-system input: `bg-inset` fill, no outline at rest, `accent` border on focus. */
@Composable
private fun fieldColors() = MaelTheme.colors.let { colors ->
    OutlinedTextFieldDefaults.colors(
        focusedContainerColor = colors.bgInset,
        unfocusedContainerColor = colors.bgInset,
        disabledContainerColor = colors.bgInset,
        errorContainerColor = colors.bgInset,
        focusedBorderColor = colors.accent,
        unfocusedBorderColor = colors.bgInset,
        disabledBorderColor = colors.bgInset,
        errorBorderColor = colors.danger,
        focusedLabelColor = colors.accentInk,
        unfocusedLabelColor = colors.inkMuted,
        cursorColor = colors.accent,
        focusedTextColor = colors.ink,
        unfocusedTextColor = colors.ink,
    )
}

/** Text input per the design system, label inside the field. */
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
) {
    OutlinedTextField(
        state = state,
        modifier = modifier.fillMaxWidth().defaultMinSize(minHeight = TouchTarget),
        label = { Text(label) },
        placeholder = placeholder?.let { { Text(it, color = MaelTheme.colors.inkSubtle) } },
        enabled = enabled,
        lineLimits = if (singleLine) TextFieldLineLimits.SingleLine else TextFieldLineLimits.Default,
        inputTransformation = inputTransformation,
        keyboardOptions = keyboardOptions,
        onKeyboardAction = onKeyboardAction,
        textStyle = MaelTheme.type.body,
        shape = RoundedCornerShape(MaelRadius.radiusMd),
        colors = fieldColors(),
    )
}

/** Password input: masked, with a Show/Hide toggle. */
@Composable
fun MaelSecureField(
    state: TextFieldState,
    label: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    keyboardOptions: KeyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
    onKeyboardAction: KeyboardActionHandler? = null,
) {
    var visible by rememberSaveable { mutableStateOf(false) }
    OutlinedSecureTextField(
        state = state,
        modifier = modifier.fillMaxWidth().defaultMinSize(minHeight = TouchTarget),
        label = { Text(label) },
        enabled = enabled,
        textObfuscationMode = if (visible) TextObfuscationMode.Visible else TextObfuscationMode.RevealLastTyped,
        keyboardOptions = keyboardOptions,
        onKeyboardAction = onKeyboardAction,
        textStyle = MaelTheme.type.body,
        shape = RoundedCornerShape(MaelRadius.radiusMd),
        colors = fieldColors(),
        trailingIcon = {
            GhostButton(text = if (visible) "Hide" else "Show", onClick = { visible = !visible })
        },
    )
}

/** Primary button (`accent` fill), 48dp tall. At most one per screen. */
@Composable
fun PrimaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    loading: Boolean = false,
) {
    Button(
        onClick = onClick,
        enabled = enabled && !loading,
        modifier = modifier.defaultMinSize(minHeight = TouchTarget),
        shape = RoundedCornerShape(MaelRadius.radiusMd),
        colors = ButtonDefaults.buttonColors(
            containerColor = MaelTheme.colors.accent,
            contentColor = MaelTheme.colors.onAccent,
        ),
    ) {
        if (loading) {
            CircularProgressIndicator(
                modifier = Modifier.size(MaelSpacing.space5),
                color = MaelTheme.colors.onAccent,
                strokeWidth = MaelSpacing.space1 / 2,
            )
        } else {
            Text(text, style = MaelTheme.type.bodyStrong)
        }
    }
}

/** Ghost button: text only, for secondary actions. */
@Composable
fun GhostButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    danger: Boolean = false,
    content: (@Composable RowScope.() -> Unit)? = null,
) {
    TextButton(
        onClick = onClick,
        modifier = modifier.defaultMinSize(minHeight = TouchTarget),
        shape = RoundedCornerShape(MaelRadius.radiusMd),
        colors = ButtonDefaults.textButtonColors(
            contentColor = if (danger) MaelTheme.colors.danger else MaelTheme.colors.accentInk,
        ),
    ) {
        if (content != null) content() else Text(text, style = MaelTheme.type.label)
    }
}

/** Vertical rhythm used by forms. */
val FormSpacing = Arrangement.spacedBy(MaelSpacing.space4)
