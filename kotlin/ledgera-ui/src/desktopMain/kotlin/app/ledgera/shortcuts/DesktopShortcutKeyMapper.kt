package app.ledgera.shortcuts

import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.key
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

internal fun characterShortcutKey(character: Char?): ShortcutKey? = when (character?.lowercaseChar()) {
    '?' -> ShortcutKey.QUESTION
    'ш' -> ShortcutKey.I
    'у' -> ShortcutKey.E
    'п' -> ShortcutKey.G
    'к' -> ShortcutKey.R
    'е' -> ShortcutKey.T
    'з' -> ShortcutKey.P
    'ц' -> ShortcutKey.W
    'с' -> ShortcutKey.C
    'ч' -> ShortcutKey.X
    'в' -> ShortcutKey.D
    'д' -> ShortcutKey.L
    else -> null
}

private fun KeyEvent.toComposeShortcutKey(): ShortcutKey? = when (key) {
    Key.F1 -> ShortcutKey.F1
    Key.F2 -> ShortcutKey.F2
    Key.F5 -> ShortcutKey.F5
    Key.Slash -> ShortcutKey.QUESTION
    Key.One -> ShortcutKey.DIGIT1
    Key.Two -> ShortcutKey.DIGIT2
    Key.Three -> ShortcutKey.DIGIT3
    Key.Four -> ShortcutKey.DIGIT4
    Key.Five -> ShortcutKey.DIGIT5
    Key.Six -> ShortcutKey.DIGIT6
    Key.Seven -> ShortcutKey.DIGIT7
    Key.Eight -> ShortcutKey.DIGIT8
    Key.Nine -> ShortcutKey.DIGIT9
    Key.Enter -> ShortcutKey.ENTER
    Key.NumPadEnter -> ShortcutKey.ENTER
    Key.Escape -> ShortcutKey.ESCAPE
    Key.Delete -> ShortcutKey.DELETE
    Key.MoveHome -> ShortcutKey.HOME
    Key.MoveEnd -> ShortcutKey.END
    Key.DirectionUp -> ShortcutKey.UP
    Key.DirectionDown -> ShortcutKey.DOWN
    Key.DirectionLeft -> ShortcutKey.LEFT
    Key.DirectionRight -> ShortcutKey.RIGHT
    Key.I -> ShortcutKey.I
    Key.E -> ShortcutKey.E
    Key.G -> ShortcutKey.G
    Key.R -> ShortcutKey.R
    Key.T -> ShortcutKey.T
    Key.P -> ShortcutKey.P
    Key.W -> ShortcutKey.W
    Key.C -> ShortcutKey.C
    Key.X -> ShortcutKey.X
    Key.D -> ShortcutKey.D
    Key.L -> ShortcutKey.L
    else -> null
}
