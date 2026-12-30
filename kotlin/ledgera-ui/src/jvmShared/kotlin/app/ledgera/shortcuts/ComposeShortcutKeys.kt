package app.ledgera.shortcuts

import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.key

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

internal fun KeyEvent.toComposeShortcutKey(): ShortcutKey? = when (key) {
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
    Key.LeftBracket -> ShortcutKey.LEFT_BRACKET
    Key.RightBracket -> ShortcutKey.RIGHT_BRACKET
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
