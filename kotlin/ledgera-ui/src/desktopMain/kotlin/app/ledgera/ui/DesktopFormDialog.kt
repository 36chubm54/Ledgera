package app.ledgera.ui

import androidx.compose.runtime.Composable
import androidx.compose.ui.window.DialogProperties

internal actual fun DialogProperties.fullScreen(): DialogProperties =
    DialogProperties(dismissOnClickOutside = dismissOnClickOutside, usePlatformDefaultWidth = false)

internal actual fun chosenFileLabel(path: String): String = path

@Composable
internal actual fun ContrastingSystemBars() = Unit
