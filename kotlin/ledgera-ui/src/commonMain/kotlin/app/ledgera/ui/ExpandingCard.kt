package app.ledgera.ui

import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import app.ledgera.operations.flashedColor
import app.ledgera.theme.LedgeraMotion

/** Opening and closing take the same time: when one card closes for another, the list under them moves once. */
private fun <T> expanding(): FiniteAnimationSpec<T> = tween(LedgeraMotion.PLACE_MILLIS, easing = LedgeraMotion.easing)

/**
 * A row of a list that opens [details] under itself. They stand on the plain surface, only the
 * [header] is marked. While the card closes, [details] is still drawn.
 */
@Composable
internal fun ExpandingCard(
    open: Boolean,
    marked: Boolean,
    flash: Float,
    onClick: () -> Unit,
    details: @Composable () -> Unit,
    header: @Composable () -> Unit,
) {
    val color by animateColorAsState(
        if (marked) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surface,
        expanding(),
    )
    Card(Modifier.fillMaxWidth(), colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface)) {
        Box(Modifier.fillMaxWidth().background(flashedColor(color, flash)).clickable(onClick = onClick)) { header() }
        AnimatedVisibility(
            open,
            enter = expandVertically(expanding(), Alignment.Top) + fadeIn(expanding()),
            exit = shrinkVertically(expanding(), Alignment.Top) + fadeOut(expanding()),
        ) {
            // A payment added or deleted moves the rows below it as softly.
            Box(Modifier.fillMaxWidth().then(if (open) Modifier else Untouchable).animateContentSize(expanding())) { details() }
        }
    }
}

/** The buttons of a card that closes would act on the one that opens. */
private val Untouchable = Modifier.pointerInput(Unit) {
    awaitPointerEventScope {
        while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() }
    }
}

/** Keeps the row at [index] in view while it opens: whole, or from its start when it is taller than the list. */
internal suspend fun LazyListState.followExpanding(index: Int) {
    if (index < 0) return
    fun above(): Int? = layoutInfo.visibleItemsInfo.firstOrNull { it.index == index }?.let { it.offset - layoutInfo.viewportStartOffset }
    val hidden = above() ?: return animateScrollToItem(index)
    if (hidden < 0) animateScrollBy(hidden.toFloat())
    scroll {
        val start = withFrameNanos { it }
        do {
            val now = withFrameNanos { it }
            val row = layoutInfo.visibleItemsInfo.firstOrNull { it.index == index } ?: break
            val below = row.offset + row.size - (layoutInfo.viewportEndOffset - layoutInfo.afterContentPadding)
            if (below > 0) scrollBy(minOf(below, above() ?: 0).toFloat())
        } while (now - start < (LedgeraMotion.PLACE_MILLIS + SETTLE_MILLIS) * 1_000_000L)
    }
}

/** The card starts to open a frame or two after the click. */
private const val SETTLE_MILLIS = 60
