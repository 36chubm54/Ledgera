package app.ledgera.operations

import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.withFrameNanos
import app.ledgera.shell.PlaceScroll

/**
 * Brings the row a link or Back leads to into the middle of [list], then tells [onShown].
 * [target] is its id, null when there is nowhere to go; [indexOf] is below zero for a row the list has not got.
 */
@Composable
internal fun ScrollToRow(
    target: Long?,
    list: LazyListState,
    scroll: PlaceScroll,
    indexOf: (Long) -> Int,
    onShown: () -> Unit,
) = LaunchedEffect(target) {
    val index = target?.let(indexOf) ?: -1
    if (index < 0) return@LaunchedEffect
    // Let the list lay out the reloaded rows before measuring where the row is.
    withFrameNanos { }
    scroll.awaitRestored()
    interruptibleScroll { list.revealCentered(index) }
    onShown()
}
