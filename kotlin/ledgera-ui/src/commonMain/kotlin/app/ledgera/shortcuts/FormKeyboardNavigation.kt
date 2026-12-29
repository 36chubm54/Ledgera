package app.ledgera.shortcuts

import app.ledgera.theme.LocalFullScreenForms
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.Stable
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.layout.onPlaced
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
import kotlinx.coroutines.flow.first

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
            // A focused link opens on Enter; the form does not take the key from it.
            val onLink = focusTracker.inputKind == ShortcutInputKind.LINK
            when {
                plain && !onLink && (event.key == Key.Enter || event.key == Key.NumPadEnter) -> {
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
    val initialFocus = rememberInitialFocusRequester()
    return focusOnOpen(initialFocus)
        .focusable()
        .formKeyboardNavigation(onCancel, onConfirm)
}

/**
 * The field a dialog or form focuses when it opens. Attach it with [focusOnOpen]; the request
 * waits until that field is placed.
 */
@Stable
class InitialFocusRequester internal constructor() {
    val requester = FocusRequester()
    internal var placed by mutableStateOf(false)
}

/** Marks the field that [rememberInitialFocusRequester] focuses once it is on screen. */
fun Modifier.focusOnOpen(target: InitialFocusRequester): Modifier =
    focusRequester(target.requester).onPlaced { target.placed = true }

@Composable
fun rememberInitialFocusRequester(): InitialFocusRequester {
    val target = remember { InitialFocusRequester() }
    // On a phone the focus brings up the keyboard over half of a form nobody has read yet.
    val phone = LocalFullScreenForms.current
    LaunchedEffect(target) {
        if (phone) return@LaunchedEffect
        // Since Compose 1.8, requestFocus() on a requester that no Modifier.focusRequester has
        // attached yet no longer throws: it prints "FocusRequester is not initialized" to stdout.
        // A dialog composes its content in its own window a frame or more after the caller, so
        // wait until the target is placed instead of polling it.
        snapshotFlow { target.placed }.first { it }
        repeat(40) { attempt ->
            withFrameNanos { }
            val focused = runCatching { target.requester.requestFocus() }.getOrDefault(false)
            if (focused) {
                withFrameNanos { }
                runCatching { target.requester.requestFocus() }
                return@LaunchedEffect
            }
            if (attempt >= 5) delay(50)
        }
    }
    return target
}
