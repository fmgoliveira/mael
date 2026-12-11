package app.mael.ui.thread

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import app.mael.data.proto.Message
import app.mael.ui.theme.MaelSpacing

/**
 * The conversation's scrolling list: [head], then one [card] per message. [onDock] says whether the dock
 * should show (hidden while reading down, back on the way up or at the end).
 *
 * It stays a lazy list, so only the cards on screen are laid out and drawn: with every open body composed
 * (a plain scrolling column) each frame moved and redrew every WebView, which measured several times slower.
 * The cost of laziness, a WebView rebuilt each time its card came back, is removed by [ReaderPool].
 */
@Composable
internal fun ConversationList(
    messages: List<Message>,
    onDock: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    head: @Composable () -> Unit,
    tail: @Composable () -> Unit = {},
    card: @Composable (Int, Message) -> Unit,
) {
    val list = rememberLazyListState()
    val dock = rememberUpdatedState(onDock)
    LaunchedEffect(list) {
        var last = 0 to 0
        snapshotFlow { list.firstVisibleItemIndex to list.firstVisibleItemScrollOffset }.collect { now ->
            val down = now.first > last.first || (now.first == last.first && now.second > last.second + 8)
            val up = now.first < last.first || (now.first == last.first && now.second < last.second - 8)
            if (down) dock.value(false)
            if (up || !list.canScrollForward) dock.value(true)
            if (down || up) last = now
        }
    }
    ProvideReaderPool {
    LazyColumn(
        state = list,
        contentPadding = PaddingValues(start = MaelSpacing.space3, end = MaelSpacing.space3, top = MaelSpacing.space2, bottom = 120.dp),
        verticalArrangement = Arrangement.spacedBy(MaelSpacing.space2),
        modifier = modifier.fillMaxSize().testTag("conversation"),
    ) {
        item(key = "head") { head() }
        itemsIndexed(messages, key = { _, m -> m.id }) { i, m -> card(i, m) }
        item(key = "tail") { tail() }
    }
    }
}
