package app.ledgera.shortcuts

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type

@Composable
fun Modifier.formKeyboardNavigation(
    onCancel: () -> Unit,
    onConfirm: (() -> Unit)? = null,
): Modifier {
    val focusManager = LocalFocusManager.current
    return onKeyEvent { event ->
        if (event.type != KeyEventType.KeyDown) return@onKeyEvent false
        when {
            event.key == Key.Escape -> {
                onCancel()
                true
            }
            event.key == Key.Enter && event.isCtrlPressed && onConfirm != null -> {
                onConfirm()
                true
            }
            event.key == Key.DirectionUp -> focusManager.moveFocus(FocusDirection.Up)
            event.key == Key.DirectionDown -> focusManager.moveFocus(FocusDirection.Down)
            event.key == Key.DirectionLeft -> focusManager.moveFocus(FocusDirection.Left)
            event.key == Key.DirectionRight -> focusManager.moveFocus(FocusDirection.Right)
            else -> false
        }
    }
}
