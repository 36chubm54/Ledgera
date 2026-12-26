package app.ledgera.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf

/** The open profile is in the archive: the engine refuses every change, so nothing offers one. */
val LocalViewOnly = staticCompositionLocalOf { false }

/** For the buttons that change the ledger. */
@Composable
inline fun WhenEditable(content: @Composable () -> Unit) {
    if (!LocalViewOnly.current) content()
}
