package app.ledgera.ui

import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.ScrollState
import app.ledgera.theme.LocalPhoneLayout
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.pointerInput

/**
 * Present where a finger is the pointer: what the desktop shows under the mouse opens by a tap, and
 * what can be tapped says so. [sparklineOpened] ends the explanation of the wallet charts for good.
 */
class TouchHints(sparklineOpened: Boolean, private val onSparklineOpened: () -> Unit) {
    var sparklineOpened by mutableStateOf(sparklineOpened)
        private set

    fun openedSparkline() {
        if (sparklineOpened) return
        sparklineOpened = true
        onSparklineOpened()
    }
}

/** Null on the desktop. */
val LocalTouchHints = staticCompositionLocalOf<TouchHints?> { null }

/** Where the chart is pointed at: under the mouse, null once it leaves, or at the last tap of a finger. */
@Composable
internal fun Modifier.chartPointer(key: Any?, onPoint: (at: Offset?, width: Int, height: Int) -> Unit): Modifier {
    val touch = LocalTouchHints.current != null
    return pointerInput(key, touch) {
        if (touch) {
            detectTapGestures { onPoint(it, size.width, size.height) }
        } else {
            awaitPointerEventScope {
                while (true) {
                    val event = awaitPointerEvent()
                    val at = event.changes.firstOrNull()?.position.takeIf { event.type != PointerEventType.Exit }
                    onPoint(at, size.width, size.height)
                }
            }
        }
    }
}

/** A phone shows a part of a chart: the latest one, which is what a person looks for. */
@Composable
internal fun rememberChartScrollState(): ScrollState = rememberScrollState(if (LocalPhoneLayout.current) Int.MAX_VALUE else 0)
