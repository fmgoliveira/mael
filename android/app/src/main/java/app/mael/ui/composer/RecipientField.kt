package app.mael.ui.composer

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.mael.ui.components.Icon
import app.mael.ui.components.MaelIcons
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

private val SEPARATORS = charArrayOf(',', ';', '\n')

/** Finished recipients (each ended by a separator) and the address still being typed. */
fun splitRecipients(text: String): Pair<List<String>, String> {
    val cut = text.lastIndexOfAny(SEPARATORS)
    if (cut < 0) return emptyList<String>() to text
    val done = text.substring(0, cut + 1).split(*SEPARATORS).map { it.trim() }.filter { it.isNotEmpty() }
    return done to text.substring(cut + 1).trimStart()
}

/** The field text for [done] recipients and the [typed] rest (the inverse of [splitRecipients]). */
fun joinRecipients(done: List<String>, typed: String): String = done.joinToString("") { "$it, " } + typed

/** What a recipient chip says: the name, else the address; text that is no address is shown as typed. */
fun recipientLabel(token: String): String = parseAddresses(token).first.firstOrNull()?.display ?: token

/** True when [token] is exactly one address. */
fun isRecipient(token: String): Boolean = parseAddresses(token).let { (good, bad) -> good.size == 1 && bad.isEmpty() }

/**
 * A recipient field (web `RecipientField`): finished addresses are chips you can tap to remove, and the
 * address being typed sits after them. [state] keeps the whole text, so the composer still reads it as before.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun RecipientField(label: String, state: TextFieldState, modifier: Modifier, onFocus: (Boolean) -> Unit = {}) {
    val colors = MaelTheme.colors
    val typed = remember { TextFieldState(splitRecipients(state.text.toString()).second) }
    // The whole text changed elsewhere (a suggestion, a loaded draft): the field shows what is left to type.
    LaunchedEffect(state) {
        snapshotFlow { state.text.toString() }.collect { full ->
            val tail = splitRecipients(full).second
            if (typed.text.toString() != tail) typed.setTextAndPlaceCursorAtEnd(tail)
        }
    }
    // Typing: a separator finishes the address, which becomes a chip.
    LaunchedEffect(state) {
        snapshotFlow { typed.text.toString() }.collect { t ->
            val done = splitRecipients(state.text.toString()).first
            val next = if (t.any { it in SEPARATORS }) splitRecipients(t).let { (more, rest) -> joinRecipients(done + more, rest) } else joinRecipients(done, t)
            if (state.text.toString() != next) state.setTextAndPlaceCursorAtEnd(next)
        }
    }
    val (done, rest) = splitRecipients(state.text.toString())
    val style = MaelTheme.type.body.copy(color = colors.ink)
    FlowRow(
        modifier.padding(vertical = MaelSpacing.space2),
        horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
        verticalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        done.forEachIndexed { i, token ->
            val ok = isRecipient(token)
            val shape = RoundedCornerShape(MaelRadius.radiusMd)
            Row(
                Modifier
                    .defaultMinSize(minHeight = 28.dp)
                    .clip(shape)
                    .background(if (ok) colors.activeFill else colors.danger.copy(alpha = 0.14f), shape)
                    .clickable(onClickLabel = "Remove") {
                        state.setTextAndPlaceCursorAtEnd(joinRecipients(done.filterIndexed { j, _ -> j != i }, rest))
                    }
                    .semantics { contentDescription = "${recipientLabel(token)}. Tap to remove." }
                    .padding(start = MaelSpacing.space3, end = MaelSpacing.space2),
                horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space1),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(recipientLabel(token), style = MaelTheme.type.label, color = if (ok) colors.ink else colors.danger, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 220.dp))
                Icon(MaelIcons.X, size = 12.dp, tint = colors.inkSubtle)
            }
        }
        BasicTextField(
            state = typed,
            textStyle = style,
            cursorBrush = SolidColor(colors.accent),
            lineLimits = TextFieldLineLimits.SingleLine,
            keyboardOptions = KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.Email),
            // Fills what is left of the last line, so it joins the chips instead of starting a line of its own.
            modifier = Modifier
                .weight(1f, fill = true)
                .widthIn(min = 96.dp)
                .defaultMinSize(minHeight = 32.dp)
                .onFocusChanged { f ->
                    onFocus(f.isFocused)
                    // Leaving the field finishes a complete address.
                    val t = typed.text.toString().trim()
                    if (!f.isFocused && t.isNotEmpty() && isRecipient(t)) {
                        state.setTextAndPlaceCursorAtEnd(joinRecipients(splitRecipients(state.text.toString()).first + t, ""))
                    }
                }
                .semantics { contentDescription = label },
            decorator = { inner -> Row(Modifier.defaultMinSize(minHeight = 32.dp), verticalAlignment = Alignment.CenterVertically) { inner() } },
        )
    }
}
