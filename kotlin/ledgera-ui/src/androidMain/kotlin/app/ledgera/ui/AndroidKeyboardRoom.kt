package app.ledgera.ui

import android.graphics.Rect
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imeAnimationTarget
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView

/**
 * A window over the whole screen keeps its size and learns of the keyboard from the insets, that of a
 * dialog moves and learns of it from the visible frame. The keyboard counts from the start of its way up.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal actual fun rememberKeyboardFreeHeight(): (Int) -> IntRange {
    val view = LocalView.current
    val density = LocalDensity.current
    val keyboard = maxOf(WindowInsets.ime.getBottom(density), WindowInsets.imeAnimationTarget.getBottom(density))
    return remember(view, keyboard) {
        { _ ->
            val root = view.rootView
            val frame = Rect().also(view::getWindowVisibleDisplayFrame)
            val onScreen = IntArray(2).also(root::getLocationOnScreen)
            val bottom = if (keyboard > 0) root.height - keyboard else Int.MAX_VALUE
            frame.top - onScreen[1]..minOf(frame.bottom - onScreen[1], bottom)
        }
    }
}
