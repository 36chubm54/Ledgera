package app.ledgera.shell

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedContentScope
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.SeekableTransitionState
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.rememberTransition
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import app.ledgera.theme.LedgeraMotion
import app.ledgera.theme.LocalPhoneLayout
import kotlin.math.abs
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/**
 * The person asked the system for less motion. Android already takes every duration down to zero by
 * itself; the desktop has to be asked.
 */
val LocalReducedMotion = staticCompositionLocalOf { false }

/** How far a screen moves on the desktop, where crossing a wide window would only tire the eyes. */
private val DesktopShift = 32.dp

/** Which of the places is shown, and how far it is on the way to the next one. */
@Stable
internal class PlaceTransitionState<T>(place: T) {
    val seek = SeekableTransitionState(place)

    /** The finger chose the next place, so it comes from its side in the row, whatever [PlaceTransition] says. */
    var row: List<T>? by mutableStateOf(null)

    /** Where between the places of [all] the screen stands: 1.25 is a quarter of the way from the second to the third. */
    fun position(all: List<T>): Float {
        val to = all.indexOf(seek.targetState)
        val from = all.indexOf(seek.currentState)
        return if (from < 0 || to < 0) maxOf(from, to).toFloat() else from + (to - from) * seek.fraction
    }
}

@Composable
internal fun <T> rememberPlaceTransitionState(place: T): PlaceTransitionState<T> = remember { PlaceTransitionState(place) }

/**
 * [content] of [place], where the next one comes from the side it lies on: from the right when
 * [forward] says that it is further, from the left on the way back.
 */
@Composable
internal fun <T> PlaceTransition(
    place: T,
    forward: (from: T, to: T) -> Boolean,
    modifier: Modifier = Modifier,
    state: PlaceTransitionState<T> = rememberPlaceTransitionState(place),
    content: @Composable AnimatedContentScope.(T) -> Unit,
) {
    val reduced = LocalReducedMotion.current
    val phone = LocalPhoneLayout.current
    val shift = with(LocalDensity.current) { DesktopShift.roundToPx() }
    LaunchedEffect(place, reduced) {
        if (reduced) state.seek.snapTo(place) else state.seek.animateTo(place, tween(LedgeraMotion.PLACE_MILLIS, easing = LedgeraMotion.easing))
        state.row = null
    }
    rememberTransition(state.seek, label = "place").AnimatedContent(
        modifier = modifier,
        transitionSpec = {
            val row = state.row
            val further = if (row != null) row.indexOf(targetState) > row.indexOf(initialState) else forward(initialState, targetState)
            slide(further, whole = phone, shift)
        },
        content = content,
    )
}

/**
 * The length of the way, not its time: that is given to the whole transition. Positions on it are
 * whole milliseconds, so a short one would follow the finger in steps of several pixels.
 */
private const val WAY_MILLIS = 10_000

/** Even all the way: the pace comes from the finger, or from the animation that moves the whole transition. */
private fun slide(forward: Boolean, whole: Boolean, shift: Int): ContentTransform {
    val side = if (forward) 1 else -1
    val move = tween<IntOffset>(WAY_MILLIS, easing = LinearEasing)
    val distance = { width: Int -> side * if (whole) width else shift }
    val enter = slideInHorizontally(move) { distance(it) }
    val exit = slideOutHorizontally(move) { -distance(it) }
    if (whole) return ContentTransform(enter, exit, sizeTransform = null)
    return ContentTransform(
        enter + fadeIn(tween(WAY_MILLIS, easing = LinearEasing)),
        exit + fadeOut(tween(WAY_MILLIS / 2, easing = LinearEasing)),
        sizeTransform = null,
    )
}

/** What a swipe over [all] opens from [current]: the neighbour on that side, or null at the end of the row. */
internal fun <T> neighbour(all: List<T>, current: T, next: Boolean): T? {
    val index = all.indexOf(current)
    return if (index < 0) null else all.getOrNull(if (next) index + 1 else index - 1)
}

private val SwipeSpeed = 400.dp

/** The part of the width past which a slow swipe opens the next place. */
private const val SWIPE_PART = 0.35f

/**
 * Draws the neighbour of [current] in [all] in under the finger and opens it when the finger goes
 * far or fast enough; what scrolls sideways by itself keeps the finger.
 */
@Composable
internal fun <T> Modifier.swipeBetween(
    all: List<T>,
    current: T,
    state: PlaceTransitionState<T>,
    onOpen: (T) -> Unit,
): Modifier {
    val scope = rememberCoroutineScope()
    val open by rememberUpdatedState(onOpen)
    val reduced = LocalReducedMotion.current
    val speed = with(LocalDensity.current) { SwipeSpeed.toPx() }
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val swipe = remember(state) { Swipe() }
    return onSizeChanged { swipe.width = it.width }.draggable(
        rememberDraggableState { delta ->
            swipe.dragged += delta
            if (reduced || swipe.width == 0) return@rememberDraggableState
            val next = neighbour(all, current, next = swipe.dragged < 0f)
            val part = (abs(swipe.dragged) / swipe.width).coerceAtMost(1f)
            swipe.follow?.cancel()
            swipe.follow = scope.launch {
                state.row = all
                // The last turn may still be moving, and past the start the finger draws in the other neighbour.
                val onTheWay = state.seek.targetState == current || state.seek.targetState == next
                if (state.seek.currentState != current || !onTheWay) state.seek.snapTo(current)
                if (next == null) state.seek.snapTo(current) else state.seek.seekTo(part, next)
            }
        },
        Orientation.Horizontal,
        enabled = current in all,
        reverseDirection = rtl,
        onDragStarted = { swipe.dragged = 0f },
        onDragStopped = { velocity ->
            swipe.follow?.cancel()
            val far = swipe.width * SWIPE_PART
            val dragged = swipe.dragged
            val next = when {
                dragged < 0f && (velocity <= -speed || (dragged <= -far && velocity < speed)) -> neighbour(all, current, next = true)
                dragged > 0f && (velocity >= speed || (dragged >= far && velocity > -speed)) -> neighbour(all, current, next = false)
                else -> null
            }
            if (next != null) {
                open(next)
            } else {
                scope.launch {
                    if (state.seek.targetState != current) {
                        animate(state.seek.fraction, 0f, animationSpec = LedgeraMotion.feedback()) { part, _ ->
                            scope.launch { if (part > 0f) state.seek.seekTo(part) }
                        }
                        state.seek.snapTo(current)
                    }
                    state.row = null
                }
            }
        },
    )
}

/** A swipe under way. */
private class Swipe {
    var width = 0
    var dragged = 0f
    var follow: Job? = null
}
