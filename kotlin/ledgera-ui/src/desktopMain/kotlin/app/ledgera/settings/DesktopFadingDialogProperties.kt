package app.ledgera.settings

import androidx.compose.ui.window.DialogProperties

private val defaultScrim = DialogProperties().scrimColor

internal actual fun fadingDialogProperties(visibility: Float): DialogProperties =
    DialogProperties(scrimColor = defaultScrim.copy(alpha = defaultScrim.alpha * visibility))
