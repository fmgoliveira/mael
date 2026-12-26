package app.mael.ui.thread

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.maxLengthTrim
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.mael.ui.components.Icon
import app.mael.ui.components.MaelIcons
import app.mael.ui.components.TextField
import app.mael.ui.components.TouchTarget
import app.mael.ui.theme.MaelRadius
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.drop

/** Longest private note the server keeps. Keep in step with `MAX_NOTE_CHARS` in mael-store. */
const val MAX_NOTE_CHARS = 10_000

/** The first non-empty line of [note], cut to [max] characters, for the collapsed card. */
fun notePreview(note: String?, max: Int = 80): String {
    val line = note.orEmpty().lineSequence().map { it.trim() }.firstOrNull { it.isNotEmpty() }.orEmpty()
    return if (line.length > max) line.take(max - 1) + "…" else line
}

/** True when saving [text] would change what is stored (surrounding whitespace is ignored). */
fun noteChanged(saved: String?, text: String): Boolean = saved.orEmpty().trim() != text.trim()

/**
 * The private note of a conversation: a collapsible card on the snooze tint. Typing saves by itself
 * after 600 ms (queued like any op, so it works offline) and again when the card loses focus or the
 * conversation closes. A note edited on another device shows up unless this one is being typed in.
 */
@OptIn(FlowPreview::class)
@Composable
internal fun NoteCard(
    threadId: String,
    note: String?,
    onSave: (String) -> Unit,
    modifier: Modifier = Modifier,
    /** True when the card was just added by "Add private note": open and take focus. */
    autoFocus: Boolean = false,
    /** The note was left empty, so the card can go away again. */
    onEmpty: () -> Unit = {},
) {
    val colors = MaelTheme.colors
    var open by rememberSaveable(threadId) { mutableStateOf(true) }
    val focusRequester = remember { FocusRequester() }
    LaunchedEffect(autoFocus) { if (autoFocus) { open = true; withFrameNanos { }; runCatching { focusRequester.requestFocus() } } }
    val text = rememberTextFieldState(note.orEmpty())
    var focused by remember { mutableStateOf(false) }
    var sent by remember(threadId) { mutableStateOf(note) }
    val save by rememberUpdatedState { value: String ->
        if (noteChanged(sent, value)) {
            sent = value.trim().ifEmpty { null }
            onSave(value)
        }
    }

    // Another device edited it: show that, unless this one is being typed in.
    LaunchedEffect(note) {
        if (!focused && noteChanged(note, text.text.toString())) {
            text.setTextAndPlaceCursorAtEnd(note.orEmpty())
            sent = note
        }
    }
    LaunchedEffect(text) {
        snapshotFlow { text.text.toString() }.drop(1).debounce(600).collect { save(it) }
    }
    // Closing the conversation never loses a half-typed note.
    DisposableEffect(threadId) { onDispose { save(text.text.toString()) } }

    Column(
        modifier
            .fillMaxWidth()
            .padding(vertical = MaelSpacing.space2)
            .clip(RoundedCornerShape(MaelRadius.radiusLg))
            .background(colors.snoozeSoft)
            .border(1.dp, colors.line, RoundedCornerShape(MaelRadius.radiusLg)),
    ) {
        Row(
            Modifier
                .fillMaxWidth()
                .defaultMinSize(minHeight = TouchTarget)
                .clickable(role = Role.Button, onClickLabel = if (open) "Collapse private note" else "Open private note") { open = !open }
                .semantics { stateDescription = if (open) "Expanded" else "Collapsed" }
                .padding(horizontal = MaelSpacing.space3),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
        ) {
            Icon(MaelIcons.Lock, size = 14.dp, tint = colors.inkMuted)
            Text("Private note", style = MaelTheme.type.label, color = colors.ink)
            if (!open) {
                Text(
                    notePreview(text.text.toString()).ifEmpty { "Add a note. Only you see it." },
                    style = MaelTheme.type.body,
                    color = colors.inkMuted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
            } else {
                Spacer(Modifier.weight(1f))
            }
            Icon(if (open) MaelIcons.ChevronUp else MaelIcons.ChevronDown, size = 14.dp, tint = colors.inkMuted)
        }
        if (open) {
            TextField(
                state = text,
                label = null,
                placeholder = "Only you see this. It never leaves your server and is not sent to anyone.",
                singleLine = false,
                inputTransformation = InputTransformation.maxLengthTrim(MAX_NOTE_CHARS),
                modifier = Modifier
                    .padding(start = MaelSpacing.space3, end = MaelSpacing.space3, bottom = MaelSpacing.space3)
                    .semantics { contentDescription = "Private note" }
                    .focusRequester(focusRequester)
                    .onFocusChanged {
                        if (focused && !it.hasFocus) {
                            save(text.text.toString())
                            if (text.text.isBlank()) onEmpty()
                        }
                        focused = it.hasFocus
                    },
                minHeight = 88.dp,
            )
        }
    }
}
