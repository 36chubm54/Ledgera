package app.ledgera.ui

import android.app.Activity
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.luminance
import app.ledgera.theme.LedgeraSpacing
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat

internal actual fun DialogProperties.fullScreen(): DialogProperties = DialogProperties(
    dismissOnClickOutside = dismissOnClickOutside,
    usePlatformDefaultWidth = false,
    decorFitsSystemWindows = false,
)

// By itself the window of a dialog only moves over the keyboard, and the end of a long form stays under it.
internal actual fun DialogProperties.aboveKeyboard(): DialogProperties = fullScreen()

@Composable
internal actual fun Modifier.aboveKeyboard(): Modifier =
    fillMaxHeight().windowInsetsPadding(WindowInsets.safeDrawing).padding(horizontal = LedgeraSpacing.lg, vertical = LedgeraSpacing.sm).wrapContentHeight()

internal actual fun chosenFileLabel(path: String): String = path.substringAfterLast('/')

@Composable
internal actual fun ContrastingSystemBars() {
    val view = LocalView.current
    val window = (view.parent as? DialogWindowProvider)?.window ?: (view.context as? Activity)?.window ?: return
    val light = MaterialTheme.colorScheme.surface.luminance() > 0.5f
    SideEffect {
        WindowCompat.getInsetsController(window, view).run {
            isAppearanceLightStatusBars = light
            isAppearanceLightNavigationBars = light
        }
    }
}
