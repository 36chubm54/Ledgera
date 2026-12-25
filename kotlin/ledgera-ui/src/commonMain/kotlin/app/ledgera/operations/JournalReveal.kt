package app.ledgera.operations

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.animation.core.tween
import androidx.compose.foundation.lazy.LazyListState
import app.ledgera.theme.LedgeraMotion
import kotlin.coroutines.cancellation.CancellationException
import kotlin.math.abs
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive

/** Rows the journal scrolls smoothly; a saved row further away is first jumped closer. */
internal const val JOURNAL_SMOOTH_SCROLL_ROWS = 30

/** Rows left to scroll smoothly after the jump towards a far row. */
internal const val JOURNAL_JUMP_LEAD_ROWS = 8

internal const val JOURNAL_FLASH_IN_MILLIS = 150
internal const val JOURNAL_FLASH_HOLD_MILLIS = 500
internal const val JOURNAL_FLASH_OUT_MILLIS = 1200

/** Opacity of the theme's primary colour over a row at the peak of the flash. */
internal const val JOURNAL_FLASH_ALPHA = 0.2f

/**
 * The row to jump to instantly before scrolling smoothly to [targetIndex], or null when the
 * target is near enough to scroll the whole way. The jump stops [JOURNAL_JUMP_LEAD_ROWS]
 * short of the target, on the side the list is coming from.
 */
internal fun journalJumpIndex(targetIndex: Int, firstVisibleIndex: Int): Int? {
    if (abs(targetIndex - firstVisibleIndex) <= JOURNAL_SMOOTH_SCROLL_ROWS) return null
    return if (targetIndex > firstVisibleIndex) {
        (targetIndex - JOURNAL_JUMP_LEAD_ROWS).coerceAtLeast(0)
    } else {
        targetIndex + JOURNAL_JUMP_LEAD_ROWS
    }
}

/**
 * Scrolls the row at [index] to the middle of the list, unless it is already fully on
 * screen. A far row is reached by a jump and then a short smooth scroll.
 */
internal suspend fun LazyListState.revealCentered(index: Int) {
    val info = layoutInfo
    val viewportStart = info.viewportStartOffset
    val viewportEnd = info.viewportEndOffset
    val shown = info.visibleItemsInfo.firstOrNull { it.index == index }
    if (shown != null && shown.offset >= viewportStart && shown.offset + shown.size <= viewportEnd) return
    val itemSize = shown?.size
        ?: info.visibleItemsInfo.takeIf { it.isNotEmpty() }?.let { items -> items.sumOf { it.size } / items.size }
        ?: 0
    // A negative offset leaves room above the row, which puts it in the middle.
    val centerOffset = -((viewportEnd - viewportStart - itemSize) / 2).coerceAtLeast(0)
    journalJumpIndex(index, firstVisibleItemIndex)?.let { jumpIndex ->
        scrollToItem(jumpIndex.coerceAtMost((info.totalItemsCount - 1).coerceAtLeast(0)))
    }
    animateScrollToItem(index, centerOffset)
}

/** Fades the flash in, holds it and fades it out: one flash of a saved row. */
internal suspend fun Animatable<Float, AnimationVector1D>.playJournalFlash() {
    snapTo(0f)
    animateTo(1f, tween(JOURNAL_FLASH_IN_MILLIS, easing = LedgeraMotion.easing))
    delay(JOURNAL_FLASH_HOLD_MILLIS.toLong())
    animateTo(0f, tween(JOURNAL_FLASH_OUT_MILLIS, easing = LedgeraMotion.easing))
}

/**
 * Runs a programmatic scroll that the user may interrupt by scrolling themselves: the
 * interruption cancels only the scroll, and what follows it (the flash) still runs.
 */
internal suspend fun interruptibleScroll(scroll: suspend () -> Unit) {
    try {
        scroll()
    } catch (interrupted: CancellationException) {
        if (!currentCoroutineContext().isActive) throw interrupted
    }
}
