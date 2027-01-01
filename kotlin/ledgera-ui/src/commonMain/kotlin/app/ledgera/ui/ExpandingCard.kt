package app.ledgera.ui

import org.jetbrains.compose.resources.painterResource
import app.ledgera.resources.ic_expand
import app.ledgera.resources.Res
import androidx.compose.ui.unit.dp
import androidx.compose.ui.node.Ref
import androidx.compose.ui.draw.rotate
import androidx.compose.runtime.remember
import androidx.compose.material3.Icon
import androidx.compose.foundation.layout.size
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.FastOutSlowInEasing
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
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import app.ledgera.operations.flashedColor
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraMotion

/**
 * Opening and closing take the same time: when one card closes for another, the list under them moves once.
 * It sets off gently: with [LedgeraMotion.easing] the first frame covers two thirds of the way, and a tall
 * panel looks as if it jumped.
 */
internal fun <T> expanding(): FiniteAnimationSpec<T> = tween(LedgeraMotion.PLACE_MILLIS, easing = FastOutSlowInEasing)

/**
 * A row of a list that opens [details] under itself. They stand on the plain row, only the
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
        if (marked) Ledgera.colors.rowMarked else Ledgera.colors.row,
        expanding(),
    )
    Card(Modifier.fillMaxWidth(), colors = CardDefaults.cardColors(containerColor = Ledgera.colors.row)) {
        Box(Modifier.fillMaxWidth().background(flashedColor(color, flash)).clickable(onClick = onClick)) { header() }
        Expanding(open, Modifier.fillMaxWidth(), content = details)
    }
}

/**
 * [content] opens under what stands above it and closes back. In a column with spacing its gap belongs
 * inside of [content], or the column would still move at once. While it closes, [content] is still drawn.
 * Where [content] has places of its own that open, [followsContent] is false: following them, this one
 * would lag behind and cut them off.
 */
@Composable
internal fun Expanding(
    open: Boolean,
    modifier: Modifier = Modifier,
    followsContent: Boolean = true,
    content: @Composable () -> Unit,
) {
    AnimatedVisibility(
        open,
        enter = expandVertically(expanding(), Alignment.Top) + fadeIn(expanding()),
        exit = shrinkVertically(expanding(), Alignment.Top) + fadeOut(expanding()),
    ) {
        // What changes inside of it, such as a payment added to a card, moves the rows below as softly.
        val follow = if (followsContent) Modifier.animateContentSize(expanding()) else Modifier
        Box(modifier.then(if (open) Modifier else Untouchable).then(follow)) { content() }
    }
}

/** [Expanding] while there is a [value]; the last one is still drawn while it closes. */
@Composable
internal fun <T : Any> ExpandingWith(value: T?, modifier: Modifier = Modifier, content: @Composable (T) -> Unit) {
    val last = remember { Ref<T>() }
    if (value != null) last.value = value
    Expanding(value != null, modifier) { last.value?.let { content(it) } }
}

/** Points down at what is open and to the side at what is closed. */
@Composable
internal fun ExpandArrow(open: Boolean, modifier: Modifier = Modifier) {
    val turn by animateFloatAsState(if (open) 0f else -90f, expanding())
    Icon(painterResource(Res.drawable.ic_expand), contentDescription = null, modifier.size(20.dp).rotate(turn))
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
