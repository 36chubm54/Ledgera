package app.ledgera.shortcuts

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged

class ShortcutFocusTracker {
    private val focusedOwners = mutableStateMapOf<Any, ShortcutInputKind>()
    private val overlayOwners = mutableStateMapOf<Any, Boolean>()

    val inputKind: ShortcutInputKind
        get() = when {
            focusedOwners.values.any { it == ShortcutInputKind.DATE } -> ShortcutInputKind.DATE
            focusedOwners.values.any { it == ShortcutInputKind.TEXT } -> ShortcutInputKind.TEXT
            focusedOwners.values.any { it == ShortcutInputKind.LINK } -> ShortcutInputKind.LINK
            else -> ShortcutInputKind.NONE
        }

    fun update(owner: Any, kind: ShortcutInputKind, focused: Boolean) {
        if (!focused || kind == ShortcutInputKind.NONE) {
            focusedOwners.remove(owner)
        } else {
            focusedOwners[owner] = kind
        }
    }

    fun clear(owner: Any) {
        focusedOwners.remove(owner)
    }

    fun clearAll() {
        focusedOwners.clear()
        overlayOwners.clear()
    }

    val hasOpenOverlay: Boolean
        get() = overlayOwners.values.any { it }

    fun updateOverlay(owner: Any, open: Boolean) {
        if (open) overlayOwners[owner] = true else overlayOwners.remove(owner)
    }
}

val LocalShortcutFocusTracker = compositionLocalOf<ShortcutFocusTracker> {
    error("ShortcutFocusTracker is not provided")
}

@Composable
fun Modifier.shortcutInput(kind: ShortcutInputKind): Modifier {
    val tracker = LocalShortcutFocusTracker.current
    val owner = remember { Any() }
    DisposableEffect(owner, tracker) {
        onDispose { tracker.clear(owner) }
    }
    return onFocusChanged { state ->
        tracker.update(owner, kind, state.isFocused)
    }
}

@Composable
fun Modifier.shortcutTextInput(): Modifier = shortcutInput(ShortcutInputKind.TEXT)

@Composable
fun Modifier.shortcutDateInput(): Modifier = shortcutInput(ShortcutInputKind.DATE)

@Composable
fun Modifier.shortcutOverlay(open: Boolean): Modifier {
    val tracker = LocalShortcutFocusTracker.current
    val owner = remember { Any() }
    androidx.compose.runtime.LaunchedEffect(open) {
        tracker.updateOverlay(owner, open)
    }
    DisposableEffect(owner, tracker) {
        onDispose { tracker.updateOverlay(owner, false) }
    }
    return this
}
