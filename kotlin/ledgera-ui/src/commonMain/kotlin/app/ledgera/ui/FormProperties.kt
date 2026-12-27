package app.ledgera.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.window.DialogProperties

/**
 * For a dialog the person types in: once [input] is not what the dialog opened with, a click
 * beside it no longer closes it and what was typed stays. Cancel and Escape close it as before.
 */
@Composable
internal fun formProperties(vararg input: Any?): DialogProperties {
    val now = input.asList()
    val opened = remember { now }
    return DialogProperties(dismissOnClickOutside = now == opened)
}
