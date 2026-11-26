package app.ledgera.shortcuts

import androidx.compose.ui.input.key.KeyEvent

class ShortcutRuntime {
    var previewKeyHandler: ((KeyEvent) -> Boolean)? = null

    fun previewKeyEvent(event: KeyEvent): Boolean =
        previewKeyHandler?.invoke(event) == true
}
