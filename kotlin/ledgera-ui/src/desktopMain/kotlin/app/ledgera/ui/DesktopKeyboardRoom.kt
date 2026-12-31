package app.ledgera.ui

import androidx.compose.runtime.Composable

/** There is no on-screen keyboard over the window. */
@Composable
internal actual fun rememberKeyboardFreeHeight(): (Int) -> IntRange = { 0..it }
