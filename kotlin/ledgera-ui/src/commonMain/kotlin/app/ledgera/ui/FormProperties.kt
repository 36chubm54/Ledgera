package app.ledgera.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.window.DialogProperties

/** For an edit form that follows its entry (see [OpenForm]): what another device changed is not typed here. */
internal fun openFormProperties(touched: Boolean): DialogProperties =
    DialogProperties(dismissOnClickOutside = !touched)

/**
 * For a dialog the person types in: once [input] is not what the dialog opened with, a click
 * beside it no longer closes it and what was typed stays. Cancel and Escape close it as before.
 */
@Composable
internal fun formProperties(vararg input: Any?): DialogProperties {
    // A hash: Android keeps it while the app is out of memory, and an input may be a password.
    val now = input.asList().toString().hashCode()
    val opened = rememberSaveable { now }
    return DialogProperties(dismissOnClickOutside = now == opened)
}
