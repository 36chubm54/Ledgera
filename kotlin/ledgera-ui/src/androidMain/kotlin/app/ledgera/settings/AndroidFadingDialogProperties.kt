package app.ledgera.settings

import androidx.compose.ui.window.DialogProperties

/** The system draws the scrim here and offers no way to fade it. */
internal actual fun fadingDialogProperties(visibility: Float): DialogProperties = DialogProperties()
