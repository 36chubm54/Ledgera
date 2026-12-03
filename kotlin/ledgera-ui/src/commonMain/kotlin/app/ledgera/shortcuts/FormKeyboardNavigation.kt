package app.ledgera.shortcuts

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.foundation.focusable
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isAltPressed
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isMetaPressed
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import kotlinx.coroutines.delay

@Composable
fun Modifier.formKeyboardNavigation(
    onCancel: () -> Unit,
    onConfirm: (() -> Unit)? = null,
    onDelete: (() -> Unit)? = null,
): Modifier {
    val focusManager = LocalFocusManager.current
    val focusTracker = LocalShortcutFocusTracker.current
    val controller = LocalShortcutController.current
    var formHasFocus by remember { mutableStateOf(false) }
    val latestOnCancel by rememberUpdatedState(onCancel)
    val latestOnConfirm by rememberUpdatedState(onConfirm)
    val handlerOwner = remember { Any() }

    DisposableEffect(controller, handlerOwner) {
        controller.pushModalKeyHandler(handlerOwner) { stroke ->
            when {
                stroke.ctrl || stroke.alt || stroke.shift || stroke.meta -> false
                stroke.key == ShortcutKey.ESCAPE -> {
                    latestOnCancel()
                    true
                }
                stroke.key == ShortcutKey.ENTER -> {
                    (latestOnConfirm ?: latestOnCancel)()
                    true
                }
                else -> false
            }
        }
        onDispose { controller.popModalKeyHandler(handlerOwner) }
    }

    fun moveFocusInsideForm(direction: FocusDirection): Boolean {
        val hadFocus = formHasFocus
        focusManager.moveFocus(direction)
        if (!hadFocus || formHasFocus) return true
        focusManager.moveFocus(direction.opposite())
        return true
    }

    return onFocusChanged { formHasFocus = it.hasFocus }
        .onPreviewKeyEvent { event ->
            if (event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
            if (focusTracker.hasOpenOverlay) return@onPreviewKeyEvent false
            val plain = event.isPlainKey()
            when {
                plain && (event.key == Key.Enter || event.key == Key.NumPadEnter) -> {
                    (onConfirm ?: onCancel)()
                    true
                }
                plain && event.key == Key.Escape -> {
                    onCancel()
                    true
                }
                event.key == Key.DirectionUp -> moveFocusInsideForm(FocusDirection.Up)
                event.key == Key.DirectionDown -> moveFocusInsideForm(FocusDirection.Down)
                else -> false
            }
        }.onKeyEvent { event ->
            if (event.type != KeyEventType.KeyDown) return@onKeyEvent false
            if (focusTracker.hasOpenOverlay) return@onKeyEvent false
            val plain = event.isPlainKey()
            val inputIdle = focusTracker.inputKind == ShortcutInputKind.NONE
            when {
                plain && event.key == Key.Escape -> {
                    onCancel()
                    true
                }
                plain && (event.key == Key.Enter || event.key == Key.NumPadEnter) -> {
                    (onConfirm ?: onCancel)()
                    true
                }
                plain && inputIdle && event.key == Key.Delete && onDelete != null -> {
                    onDelete()
                    true
                }
                event.key == Key.DirectionUp -> moveFocusInsideForm(FocusDirection.Up)
                event.key == Key.DirectionDown -> moveFocusInsideForm(FocusDirection.Down)
                inputIdle && event.key == Key.DirectionLeft -> moveFocusInsideForm(FocusDirection.Left)
                inputIdle && event.key == Key.DirectionRight -> moveFocusInsideForm(FocusDirection.Right)
                else -> false
            }
        }
}

/**
 * `Ctrl+Enter` and `Alt+Enter` belong to shortcut bindings, not to dialog confirmation. Treating
 * every Enter as a confirm makes a modified chord submit or cancel the dialog before a field or the
 * shortcut resolver sees it.
 */
private fun androidx.compose.ui.input.key.KeyEvent.isPlainKey(): Boolean =
    !isCtrlPressed && !isAltPressed && !isShiftPressed && !isMetaPressed

private fun FocusDirection.opposite(): FocusDirection = when (this) {
    FocusDirection.Up -> FocusDirection.Down
    FocusDirection.Down -> FocusDirection.Up
    FocusDirection.Left -> FocusDirection.Right
    FocusDirection.Right -> FocusDirection.Left
    FocusDirection.Next -> FocusDirection.Previous
    FocusDirection.Previous -> FocusDirection.Next
    else -> this
}

@Composable
fun Modifier.confirmationKeyboardNavigation(
    onCancel: () -> Unit,
    onConfirm: () -> Unit,
): Modifier {
    val focusRequester = rememberInitialFocusRequester()
    return focusRequester(focusRequester)
        .focusable()
        .formKeyboardNavigation(onCancel, onConfirm)
}

@Composable
fun rememberInitialFocusRequester(): FocusRequester {
    val requester = remember { FocusRequester() }
    LaunchedEffect(requester) {
        repeat(40) { attempt ->
            androidx.compose.runtime.withFrameNanos { }
            val focused = runCatching { requester.requestFocus() }.getOrDefault(false)
            if (focused) {
                androidx.compose.runtime.withFrameNanos { }
                runCatching { requester.requestFocus() }
                return@LaunchedEffect
            }
            if (attempt >= 5) delay(50)
        }
    }
    return requester
}
