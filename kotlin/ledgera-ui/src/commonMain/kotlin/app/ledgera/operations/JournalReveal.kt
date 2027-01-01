package app.ledgera.operations

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.layout.LayoutCoordinates
import app.ledgera.theme.LedgeraMotion
import kotlin.coroutines.cancellation.CancellationException
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive

/**
 * A row saved from a dialog, to bring into view and flash once. [seq] changes on every save,
 * so saving the same row twice flashes it twice.
 */
data class RowHighlight<out K : Any>(val key: K, val seq: Long)

/** The row just created in a dialog, until the reloaded list has it and can flash it. */
internal class CreatedRow<K : Any> {
    private var key: K? = null
    private var seq = 0L

    fun remember(created: K) {
        key = created
    }

    /** The flash for the created row, once; null when nothing was created or it is not [listed]. */
    fun take(listed: (K) -> Boolean): RowHighlight<K>? {
        val created = key
        key = null
        return created?.takeIf(listed)?.let { RowHighlight(it, ++seq) }
    }
}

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

/**
 * Scrolls a page whose journal starts with the item at [index], its heading, until the heading is at
 * the top. Does nothing when everything from the heading to the last row is on screen already.
 */
internal suspend fun LazyListState.revealFrom(index: Int) {
    val info = layoutInfo
    val heading = info.visibleItemsInfo.firstOrNull { it.index == index }
    val last = info.visibleItemsInfo.lastOrNull()?.takeIf { it.index == info.totalItemsCount - 1 }
    val whole = heading != null && last != null && heading.offset >= info.viewportStartOffset &&
        last.offset + last.size <= info.viewportEndOffset
    if (!whole) animateScrollToItem(index)
}

/** The same for a [row] of a [page] that scrolls as a whole. */
internal suspend fun ScrollState.revealCentered(page: LayoutCoordinates, row: LayoutCoordinates) {
    if (!page.isAttached || !row.isAttached) return
    val bounds = page.localBoundingBoxOf(row, clipBounds = false)
    if (bounds.top >= 0f && bounds.bottom <= page.size.height) return
    animateScrollTo((value + bounds.top - (page.size.height - bounds.height) / 2).roundToInt())
}

/**
 * A list keeps its place by the row at the top of the screen, so a row that arrives above it, from
 * another device for one, would stay out of sight. A list that stands at its very top stays there
 * when its first row, [first], changes; one scrolled down keeps its place.
 */
@Composable
internal fun StayAtTop(list: LazyListState, first: Any?) {
    val shown = remember(list) { arrayOf(first) }
    // Before the list is laid out with the new rows.
    SideEffect {
        if (shown[0] == first) return@SideEffect
        shown[0] = first
        if (list.firstVisibleItemIndex == 0 && list.firstVisibleItemScrollOffset == 0 && !list.isScrollInProgress) {
            list.requestScrollToItem(0)
        }
    }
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

/** Which row of a list flashes now, and how strongly. */
internal class RowFlash<K : Any> {
    private val strength = Animatable(0f)
    private var key by mutableStateOf<K?>(null)

    /** 0..1 for the row [key]. */
    fun of(key: K): Float = if (key == this.key) strength.value else 0f

    suspend fun play(key: K, reveal: suspend (K) -> Unit) {
        this.key = null
        // Let the list lay out the reloaded rows before measuring where the row is.
        withFrameNanos { }
        reveal(key)
        strength.snapTo(0f)
        this.key = key
        strength.playJournalFlash()
        this.key = null
    }
}

/**
 * Brings a saved row into view with [reveal] and flashes it. [highlight] is taken over at once
 * ([onTaken] clears it in the view model), so returning to the tab does not flash the row again.
 */
@Composable
internal fun <K : Any> rememberRowFlash(
    highlight: RowHighlight<K>?,
    onTaken: (RowHighlight<K>) -> Unit,
    reveal: suspend (K) -> Unit,
): RowFlash<K> {
    val flash = remember { RowFlash<K>() }
    var active by remember { mutableStateOf<RowHighlight<K>?>(null) }
    LaunchedEffect(highlight) {
        if (highlight != null) {
            active = highlight
            onTaken(highlight)
        }
    }
    val currentReveal by rememberUpdatedState(reveal)
    LaunchedEffect(active) {
        active?.let { taken -> flash.play(taken.key) { key -> currentReveal(key) } }
    }
    return flash
}

/** The background of a row under a flash of the given strength ([RowFlash.of]). */
@Composable
internal fun flashedColor(background: Color, flash: Float): Color =
    if (flash > 0f) {
        MaterialTheme.colorScheme.primary.copy(alpha = JOURNAL_FLASH_ALPHA * flash).compositeOver(background)
    } else {
        background
    }
