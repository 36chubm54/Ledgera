package app.ledgera.settings

import androidx.compose.ui.window.DialogProperties

/** A dialog that fades with its scrim, as far as the platform lets the scrim be set. */
internal expect fun fadingDialogProperties(visibility: Float): DialogProperties
