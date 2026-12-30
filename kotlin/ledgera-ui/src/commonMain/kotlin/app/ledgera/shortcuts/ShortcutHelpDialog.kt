package app.ledgera.shortcuts

import app.ledgera.localization.LText

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

@Composable
fun ShortcutHelpDialog(
    registry: ShortcutRegistry,
    context: ShortcutContext,
    onDismiss: () -> Unit,
) {
    DialogShortcutMarker()
    val initialFocus = rememberInitialFocusRequester()
    val rows = registry.activeHelpRows(context)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { LText("Keyboard shortcuts") },
        text = {
            Column(Modifier.formKeyboardNavigation(onDismiss, onDismiss), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LText("Global", style = MaterialTheme.typography.titleMedium)
                ShortcutRows(rows.filter { it.scope == ShortcutScope.GLOBAL })
                LText(context.section.label, style = MaterialTheme.typography.titleMedium)
                ShortcutRows(rows.filter { it.section == context.section })
            }
        },
        confirmButton = { TextButton(onClick = onDismiss, modifier = Modifier.focusOnOpen(initialFocus)) { LText("Close") } },
    )
}

@Composable
private fun ShortcutRows(rows: List<ShortcutBinding>) {
    LazyColumn(
        modifier = Modifier.fillMaxWidth().heightIn(max = 420.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(rows.filterNot { it.second }, key = { "${it.id}-${it.stroke}" }) { binding ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                val strokes = listOf(binding) + rows.filter { it.second && it.label == binding.label }
                Text(strokes.joinToString("\n") { it.stroke.display() }, modifier = Modifier.weight(0.35f))
                LText(binding.label, modifier = Modifier.weight(0.65f))
            }
        }
    }
}

private fun ShortcutStroke.display(): String {
    val modifiers = buildList {
        if (ctrl) add("Ctrl")
        if (alt) add("Alt")
        if (shift) add("Shift")
        if (meta) add("Meta")
    }
    val keyName = when (key) {
        ShortcutKey.QUESTION -> "?"
        ShortcutKey.LEFT_BRACKET -> "["
        ShortcutKey.RIGHT_BRACKET -> "]"
        ShortcutKey.DIGIT1 -> "1"
        ShortcutKey.DIGIT2 -> "2"
        ShortcutKey.DIGIT3 -> "3"
        ShortcutKey.DIGIT4 -> "4"
        ShortcutKey.DIGIT5 -> "5"
        ShortcutKey.DIGIT6 -> "6"
        ShortcutKey.DIGIT7 -> "7"
        ShortcutKey.DIGIT8 -> "8"
        ShortcutKey.DIGIT9 -> "9"
        else -> key.name
    }
    return (modifiers + keyName).joinToString("+")
}
