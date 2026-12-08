package app.mael.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicSecureTextField
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.KeyboardActionHandler
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.TextObfuscationMode
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import app.mael.ui.theme.MaelColorsLight
import app.mael.ui.theme.MaelDuration
import app.mael.ui.theme.MaelEasing
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/** Height of inputs on Android (the web's 32px control grown to a touch target). */
val FieldHeight = 44.dp

/**
 * The input frame of web `.input` / `.field input`: a `hover-fill` well with no outline at rest; on focus
 * the `bg` fill, an `accent` border and a 3px `accent-soft` ring.
 */
@Composable
private fun Modifier.fieldFrame(focused: Boolean, error: Boolean): Modifier {
    val colors = MaelTheme.colors
    val shape = RoundedCornerShape(MaelRadius.radiusMd)
    val spec = tween<Color>(MaelDuration.durInstant, easing = MaelEasing.easeOut)
    val fill by animateColorAsState(if (focused) colors.bg else colors.hoverFill, spec, label = "fill")
    val border by animateColorAsState(
        when {
            error -> colors.danger
            focused -> colors.accent
            else -> Color.Transparent
        },
        spec,
        label = "border",
    )
    val ring by animateColorAsState(if (focused) colors.accentSoft else Color.Transparent, spec, label = "ring")
    return this
        .border(3.dp, ring, RoundedCornerShape(MaelRadius.radiusMd + 3.dp))
        .padding(3.dp)
        .clip(shape)
        .background(fill, shape)
        .border(1.dp, border, shape)
}

/** A field label (web `.field > span`: 13/18 500, `ink-muted`). */
@Composable
fun FieldLabel(text: String, modifier: Modifier = Modifier) {
    Text(text, style = MaelTheme.type.label, color = MaelTheme.colors.inkMuted, modifier = modifier)
}

/** Label above, input below, like web `.field`. */
@Composable
fun Field(label: String?, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1)) {
        if (label != null) FieldLabel(label, Modifier.padding(start = 3.dp))
        content()
    }
}

/** Text input in the design-system style ([label] above it). */
@Composable
fun TextField(
    state: TextFieldState,
    label: String?,
    modifier: Modifier = Modifier,
    placeholder: String? = null,
    enabled: Boolean = true,
    singleLine: Boolean = true,
    error: Boolean = false,
    inputTransformation: InputTransformation? = null,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    onKeyboardAction: KeyboardActionHandler? = null,
    trailing: (@Composable RowScope.() -> Unit)? = null,
    textStyle: TextStyle = MaelTheme.type.body,
    minHeight: Dp = FieldHeight - 6.dp,
) {
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val colors = MaelTheme.colors
    Field(label, modifier) {
        BasicTextField(
            state = state,
            enabled = enabled,
            interactionSource = source,
            lineLimits = if (singleLine) TextFieldLineLimits.SingleLine else TextFieldLineLimits.Default,
            inputTransformation = inputTransformation,
            keyboardOptions = keyboardOptions,
            onKeyboardAction = onKeyboardAction,
            textStyle = textStyle.copy(color = colors.ink),
            cursorBrush = SolidColor(colors.accent),
            modifier = Modifier.fillMaxWidth().semantics { if (label != null) contentDescription = label },
            decorator = { inner ->
                Row(
                    Modifier.fieldFrame(focused, error).fillMaxWidth().defaultMinSize(minHeight = minHeight)
                        .padding(start = MaelSpacing.space3, end = if (trailing != null) MaelSpacing.space1 else MaelSpacing.space3),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    // Centred text needs the inner field centred too: it is only as wide as its text.
                    Box(
                        Modifier.weight(1f).padding(vertical = MaelSpacing.space2),
                        contentAlignment = if (textStyle.textAlign == TextAlign.Center) Alignment.Center else Alignment.TopStart,
                    ) {
                        if (placeholder != null && state.text.isEmpty()) {
                            Text(placeholder, style = textStyle, color = colors.inkSubtle, maxLines = 1, modifier = Modifier.fillMaxWidth())
                        }
                        inner()
                    }
                    trailing?.invoke(this)
                }
            },
        )
    }
}

/** Password input: masked, with a Show/Hide button. */
@Composable
fun SecureField(
    state: TextFieldState,
    label: String?,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    keyboardOptions: KeyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
    onKeyboardAction: KeyboardActionHandler? = null,
) {
    var visible by rememberSaveable { mutableStateOf(false) }
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val colors = MaelTheme.colors
    Field(label, modifier) {
        BasicSecureTextField(
            state = state,
            enabled = enabled,
            interactionSource = source,
            textObfuscationMode = if (visible) TextObfuscationMode.Visible else TextObfuscationMode.RevealLastTyped,
            keyboardOptions = keyboardOptions,
            onKeyboardAction = onKeyboardAction,
            textStyle = MaelTheme.type.body.copy(color = colors.ink),
            cursorBrush = SolidColor(colors.accent),
            modifier = Modifier.fillMaxWidth().semantics { if (label != null) contentDescription = label },
            decorator = { inner ->
                Row(
                    Modifier.fieldFrame(focused, false).fillMaxWidth().height(FieldHeight - 6.dp).padding(start = MaelSpacing.space3),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(Modifier.weight(1f)) { inner() }
                    Button(
                        text = if (visible) "Hide" else "Show",
                        onClick = { visible = !visible },
                        variant = ButtonVariant.Ghost,
                        size = ButtonSize.Sm,
                    )
                }
            },
        )
    }
}

/**
 * Segmented control (web `.seg`): a `hover-fill` track; the chosen option sits on an `active-fill` thumb
 * with `shadow-sm` that slides between options.
 */
@Composable
fun <T> Seg(
    options: List<Pair<T, String>>,
    selected: T,
    onSelect: (T) -> Unit,
    label: String,
    modifier: Modifier = Modifier,
) {
    val colors = MaelTheme.colors
    Row(
        modifier
            .semantics { contentDescription = label }
            .selectableGroup()
            // The track is drawn 42dp tall inside a 44dp row, so each option can be a full touch target.
            .drawBehind {
                val inset = 1.dp.toPx()
                drawRoundRect(
                    colors.hoverFill,
                    topLeft = androidx.compose.ui.geometry.Offset(0f, inset),
                    size = androidx.compose.ui.geometry.Size(size.width, size.height - 2 * inset),
                    cornerRadius = androidx.compose.ui.geometry.CornerRadius(MaelRadius.radiusMd.toPx()),
                )
            }
            .padding(horizontal = 3.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        for ((value, text) in options) {
            val on = value == selected
            val thumb = RoundedCornerShape(MaelRadius.radiusSm)
            val fill by animateColorAsState(if (on) colors.activeFill else Color.Transparent, tween(MaelDuration.durFast, easing = MaelEasing.easeOut), label = "seg")
            val ink by animateColorAsState(if (on) colors.ink else colors.inkMuted, tween(MaelDuration.durFast, easing = MaelEasing.easeOut), label = "segInk")
            Box(
                Modifier
                    .defaultMinSize(minWidth = TouchTarget, minHeight = TouchTarget)
                    .selectable(on, role = Role.RadioButton, interactionSource = null, indication = null, onClick = { onSelect(value) }),
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    Modifier
                        .padding(vertical = 4.dp)
                        .then(if (on) Modifier.maelShadow(colors.shadowSm, thumb) else Modifier)
                        .clip(thumb)
                        .background(fill, thumb)
                        .defaultMinSize(minWidth = TouchTarget - 6.dp, minHeight = 36.dp)
                        .padding(horizontal = MaelSpacing.space3),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(text, style = MaelTheme.type.label, color = ink, maxLines = 1)
                }
            }
        }
    }
}

/**
 * Pill tabs (web `SmartInboxTabs`): borderless pills, `accent-soft` fill and `accent-ink` text when
 * active; an optional count after the name.
 */
@Composable
fun <T> Tabs(
    tabs: List<Triple<T, String, Int?>>,
    selected: T,
    onSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(horizontal = MaelSpacing.space4),
) {
    val colors = MaelTheme.colors
    Row(
        modifier.horizontalScroll(rememberScrollState()).selectableGroup().padding(contentPadding),
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
    ) {
        for ((value, name, count) in tabs) {
            val on = value == selected
            val shape = RoundedCornerShape(MaelRadius.radiusPill)
            val fill by animateColorAsState(if (on) colors.accentSoft else Color.Transparent, tween(MaelDuration.durFast, easing = MaelEasing.easeOut), label = "tab")
            val ink by animateColorAsState(if (on) colors.accentInk else colors.inkMuted, tween(MaelDuration.durFast, easing = MaelEasing.easeOut), label = "tabInk")
            Row(
                Modifier
                    .defaultMinSize(minHeight = TouchTarget)
                    .selectable(on, role = Role.Tab, interactionSource = null, indication = null, onClick = { onSelect(value) }),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(
                    Modifier.clip(shape).background(fill, shape).height(32.dp).padding(horizontal = MaelSpacing.space3),
                    horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(name, style = MaelTheme.type.label, color = ink, maxLines = 1)
                    if (count != null && count > 0) {
                        Text(count.toString(), style = MaelTheme.type.caption, color = colors.accentInk.copy(alpha = 0.85f))
                    }
                }
            }
        }
    }
}

/**
 * Switch (no native control): a pill track, `accent` when on and `line-strong` when off, with a white (light `bg`)
 * knob that slides (`dur-fast`, `ease-out`). Pass [label] for the accessible name.
 */
@Composable
fun Toggle(checked: Boolean, onChange: (Boolean) -> Unit, label: String, modifier: Modifier = Modifier, enabled: Boolean = true) {
    val colors = MaelTheme.colors
    val spec = tween<androidx.compose.ui.unit.Dp>(MaelDuration.durFast, easing = MaelEasing.easeOut)
    val knob by animateDpAsState(if (checked) 18.dp else 2.dp, spec, label = "knob")
    val track by animateColorAsState(if (checked) colors.accent else colors.lineStrong, tween(MaelDuration.durFast, easing = MaelEasing.easeOut), label = "track")
    Box(
        modifier
            .size(TouchTarget)
            .semantics { contentDescription = label }
            .toggleable(checked, enabled = enabled, role = Role.Switch, interactionSource = null, indication = null, onValueChange = onChange),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier
                .size(width = 38.dp, height = 22.dp)
                .clip(CircleShape)
                .background(if (enabled) track else track.copy(alpha = 0.5f), CircleShape),
        ) {
            Box(
                Modifier
                    .offset { IntOffset(knob.roundToPx(), 2.dp.roundToPx()) }
                    .size(18.dp)
                    .maelShadow(colors.shadowSm, CircleShape)
                    .background(MaelColorsLight.bg, CircleShape),
            )
        }
    }
}

/** Notion-style chip (web `LabelChip`): 12/16 500 on a label colour pair, `radius-xs`. */
@Composable
fun LabelChip(text: String, bg: Color, ink: Color, modifier: Modifier = Modifier) {
    Text(
        text,
        style = MaelTheme.type.caption.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Medium),
        color = ink,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier
            .background(bg, RoundedCornerShape(MaelRadius.radiusXs))
            .padding(horizontal = 6.dp, vertical = 1.dp),
    )
}

/**
 * A row you can tap (menus, lists of choices): 44dp minimum, `hover-fill` when pressed, `radius-md`.
 */
@Composable
fun MenuItem(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: androidx.compose.ui.graphics.vector.ImageVector? = null,
    selected: Boolean = false,
    danger: Boolean = false,
    trailing: (@Composable () -> Unit)? = null,
) {
    val colors = MaelTheme.colors
    val shape = RoundedCornerShape(MaelRadius.radiusMd)
    Row(
        modifier
            .fillMaxWidth()
            .clip(shape)
            .clickable(onClick = onClick)
            .defaultMinSize(minHeight = TouchTarget)
            .padding(horizontal = MaelSpacing.space3),
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val ink = when {
            danger -> colors.danger
            selected -> colors.accentInk
            else -> colors.ink
        }
        if (icon != null) Icon(icon, size = 18.dp, tint = if (danger) colors.danger else if (selected) colors.accentInk else colors.inkSubtle)
        Text(text, style = MaelTheme.type.body, color = ink, modifier = Modifier.weight(1f))
        if (trailing != null) trailing() else if (selected) Icon(MaelIcons.Check, size = 16.dp, tint = colors.accentInk)
    }
}

/** Fixed space used between stacked controls in forms. */
val FormSpacing = Arrangement.spacedBy(MaelSpacing.space4)
