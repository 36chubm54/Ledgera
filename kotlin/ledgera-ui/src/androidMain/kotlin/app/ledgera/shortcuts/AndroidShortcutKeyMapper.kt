package app.ledgera.shortcuts

import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.utf16CodePoint

/** For a keyboard connected to the phone or tablet. */
internal actual fun KeyEvent.toShortcutKey(): ShortcutKey? =
    characterShortcutKey(utf16CodePoint.takeIf { it != 0 }?.toChar()) ?: toComposeShortcutKey()

internal actual val TabsHaveCtrlStrokes: Boolean = true
