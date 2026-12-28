package app.ledgera.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LText
import app.ledgera.shortcuts.DialogShortcutMarker
import app.ledgera.theme.LedgeraSpacing

/** Shows the technical text of an error; null outside [ErrorDetailsHost]. */
internal val LocalErrorDetails = staticCompositionLocalOf<((String) -> Unit)?> { null }

/** Holds the open details above [content]: an error may leave the screen while its text is being read. */
@Composable
fun ErrorDetailsHost(content: @Composable () -> Unit) {
    var details by remember { mutableStateOf<String?>(null) }
    val open = remember { { text: String -> details = text } }
    CompositionLocalProvider(LocalErrorDetails provides open, content = content)
    details?.let { ErrorDetailsDialog(it) { details = null } }
}

/** Opens the technical text of an error next to its localized reason. */
@Composable
fun ErrorDetailsButton(details: String) {
    val open = LocalErrorDetails.current ?: return
    TextButton(onClick = { open(details) }, contentPadding = PaddingValues(horizontal = 0.dp)) { LText("Details") }
}

/** The technical text as it is, to copy and send. It may hold amounts and names, so nothing else gets it. */
@Suppress("DEPRECATION") // LocalClipboard has no common way to make a text entry.
@Composable
private fun ErrorDetailsDialog(details: String, onDismiss: () -> Unit) {
    DialogShortcutMarker()
    val clipboard = LocalClipboardManager.current
    var copied by remember(details) { mutableStateOf(false) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { LText("Error details") },
        text = {
            Column(Modifier.dialogWidth(), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
                LText(
                    "This text helps to find the cause. Check it before sending: it may contain amounts and names from the ledger. Ledgera does not save it anywhere.",
                )
                Surface(
                    Modifier.fillMaxWidth(),
                    color = MaterialTheme.colorScheme.surfaceVariant,
                    shape = MaterialTheme.shapes.small,
                ) {
                    SelectionContainer(Modifier.heightIn(max = 240.dp).verticalScroll(rememberScrollState())) {
                        Text(
                            details,
                            Modifier.padding(LedgeraSpacing.md),
                            style = MaterialTheme.typography.bodySmall,
                            fontFamily = FontFamily.Monospace,
                        )
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = {
                clipboard.setText(AnnotatedString(details))
                copied = true
            }) { LText(if (copied) "Copied" else "Copy") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { LText("Close") } },
    )
}
