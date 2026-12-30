package app.ledgera.shell

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedContentScope
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import app.ledgera.theme.LedgeraMotion
import app.ledgera.theme.LocalPhoneLayout

/**
 * The person asked the system for less motion. Android already takes every duration down to zero by
 * itself; the desktop has to be asked.
 */
val LocalReducedMotion = staticCompositionLocalOf { false }

/** How far a screen moves on the desktop, where crossing a wide window would only tire the eyes. */
private val DesktopShift = 32.dp

/**
 * [content] of [place], where the next one comes from the side it lies on: from the right when
 * [forward] says that it is further, from the left on the way back.
 */
@Composable
internal fun <T> PlaceTransition(
    place: T,
    forward: (from: T, to: T) -> Boolean,
    modifier: Modifier = Modifier,
    content: @Composable AnimatedContentScope.(T) -> Unit,
) {
    val reduced = LocalReducedMotion.current
    val phone = LocalPhoneLayout.current
    val shift = with(LocalDensity.current) { DesktopShift.roundToPx() }
    AnimatedContent(
        targetState = place,
        modifier = modifier,
        transitionSpec = {
            when {
                reduced -> ContentTransform(EnterTransition.None, ExitTransition.None, sizeTransform = null)
                else -> slide(forward(initialState, targetState), whole = phone, shift)
            }
        },
        label = "place",
        content = content,
    )
}

private fun slide(forward: Boolean, whole: Boolean, shift: Int): ContentTransform {
    val side = if (forward) 1 else -1
    val move = tween<IntOffset>(LedgeraMotion.PLACE_MILLIS, easing = LedgeraMotion.easing)
    val distance = { width: Int -> side * if (whole) width else shift }
    val enter = slideInHorizontally(move) { distance(it) }
    val exit = slideOutHorizontally(move) { -distance(it) }
    if (whole) return ContentTransform(enter, exit, sizeTransform = null)
    return ContentTransform(
        enter + fadeIn(tween(LedgeraMotion.PLACE_MILLIS)),
        exit + fadeOut(tween(LedgeraMotion.PLACE_MILLIS / 2)),
        sizeTransform = null,
    )
}

/** What a swipe over [all] opens from [current]: the neighbour on that side, or null at the end of the row. */
internal fun <T> neighbour(all: List<T>, current: T, next: Boolean): T? {
    val index = all.indexOf(current)
    return if (index < 0) null else all.getOrNull(if (next) index + 1 else index - 1)
}

private val SwipeDistance = 72.dp
private val SwipeSpeed = 400.dp

/** Opens the neighbour of [current] in [all] by a swipe; what scrolls sideways by itself keeps the finger. */
@Composable
internal fun <T> Modifier.swipeBetween(all: List<T>, current: T, onOpen: (T) -> Unit): Modifier {
    var dragged by remember { mutableFloatStateOf(0f) }
    val open by rememberUpdatedState(onOpen)
    val density = LocalDensity.current
    val distance = with(density) { SwipeDistance.toPx() }
    val speed = with(density) { SwipeSpeed.toPx() }
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    return draggable(
        rememberDraggableState { dragged += it },
        Orientation.Horizontal,
        enabled = current in all,
        reverseDirection = rtl,
        onDragStarted = { dragged = 0f },
        onDragStopped = { velocity ->
            val next = when {
                dragged <= -distance || (velocity <= -speed && dragged < 0f) -> true
                dragged >= distance || (velocity >= speed && dragged > 0f) -> false
                else -> return@draggable
            }
            neighbour(all, current, next)?.let(open)
        },
    )
}
