package app.ledgera.shortcuts

import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.utf16CodePoint
import java.awt.event.KeyEvent as AwtKeyEvent

internal actual fun KeyEvent.toShortcutKey(): ShortcutKey? {
    val awtEvent = nativeKeyEvent as? AwtKeyEvent
    val character = awtEvent?.keyChar ?: utf16CodePoint.takeIf { it != 0 }?.toChar()
    return layoutShortcutKey(awtEvent?.keyCode, character)
        ?: toComposeShortcutKey()
}

internal fun layoutShortcutKey(keyCode: Int?, character: Char?): ShortcutKey? =
    characterShortcutKey(character) ?: nativeShortcutKey(keyCode)

internal fun nativeShortcutKey(keyCode: Int?): ShortcutKey? = when (keyCode) {
    AwtKeyEvent.VK_F1 -> ShortcutKey.F1
    AwtKeyEvent.VK_F2 -> ShortcutKey.F2
    AwtKeyEvent.VK_F5 -> ShortcutKey.F5
    AwtKeyEvent.VK_SLASH -> ShortcutKey.QUESTION
    AwtKeyEvent.VK_1, AwtKeyEvent.VK_NUMPAD1 -> ShortcutKey.DIGIT1
    AwtKeyEvent.VK_2, AwtKeyEvent.VK_NUMPAD2 -> ShortcutKey.DIGIT2
    AwtKeyEvent.VK_3, AwtKeyEvent.VK_NUMPAD3 -> ShortcutKey.DIGIT3
    AwtKeyEvent.VK_4, AwtKeyEvent.VK_NUMPAD4 -> ShortcutKey.DIGIT4
    AwtKeyEvent.VK_5, AwtKeyEvent.VK_NUMPAD5 -> ShortcutKey.DIGIT5
    AwtKeyEvent.VK_6, AwtKeyEvent.VK_NUMPAD6 -> ShortcutKey.DIGIT6
    AwtKeyEvent.VK_7, AwtKeyEvent.VK_NUMPAD7 -> ShortcutKey.DIGIT7
    AwtKeyEvent.VK_8, AwtKeyEvent.VK_NUMPAD8 -> ShortcutKey.DIGIT8
    AwtKeyEvent.VK_9, AwtKeyEvent.VK_NUMPAD9 -> ShortcutKey.DIGIT9
    AwtKeyEvent.VK_ENTER -> ShortcutKey.ENTER
    AwtKeyEvent.VK_ESCAPE -> ShortcutKey.ESCAPE
    AwtKeyEvent.VK_DELETE -> ShortcutKey.DELETE
    AwtKeyEvent.VK_HOME -> ShortcutKey.HOME
    AwtKeyEvent.VK_END -> ShortcutKey.END
    AwtKeyEvent.VK_UP -> ShortcutKey.UP
    AwtKeyEvent.VK_DOWN -> ShortcutKey.DOWN
    AwtKeyEvent.VK_LEFT -> ShortcutKey.LEFT
    AwtKeyEvent.VK_RIGHT -> ShortcutKey.RIGHT
    AwtKeyEvent.VK_I -> ShortcutKey.I
    AwtKeyEvent.VK_E -> ShortcutKey.E
    AwtKeyEvent.VK_G -> ShortcutKey.G
    AwtKeyEvent.VK_R -> ShortcutKey.R
    AwtKeyEvent.VK_T -> ShortcutKey.T
    AwtKeyEvent.VK_P -> ShortcutKey.P
    AwtKeyEvent.VK_W -> ShortcutKey.W
    AwtKeyEvent.VK_C -> ShortcutKey.C
    AwtKeyEvent.VK_X -> ShortcutKey.X
    AwtKeyEvent.VK_D -> ShortcutKey.D
    AwtKeyEvent.VK_L -> ShortcutKey.L
    else -> null
}

internal actual val TabsHaveCtrlStrokes: Boolean = false
