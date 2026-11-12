package app.ledgera.shortcuts

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type

@Composable
fun Modifier.formKeyboardNavigation(
    onCancel: () -> Unit,
    onConfirm: (() -> Unit)? = null,
    onDelete: (() -> Unit)? = null,
): Modifier {
    val focusManager = LocalFocusManager.current
    return onPreviewKeyEvent { event ->
        if (event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
        if (event.key == Key.Enter && event.isCtrlPressed && onConfirm != null) {
            onConfirm()
            true
        } else {
            false
        }
    }.onKeyEvent { event ->
        if (event.type != KeyEventType.KeyDown) return@onKeyEvent false
        when {
            event.key == Key.Escape -> {
                onCancel()
                true
            }
            event.key == Key.Enter && onConfirm != null -> {
                onConfirm()
                true
            }
            event.key == Key.Delete && onDelete != null -> {
                onDelete()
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

@Composable
fun rememberInitialFocusRequester(): FocusRequester {
    val requester = remember { FocusRequester() }
    LaunchedEffect(requester) {
        requester.requestFocus()
    }
    return requester
}
