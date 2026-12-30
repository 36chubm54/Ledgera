package app.ledgera.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LText
import app.ledgera.localization.RegionOption
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.SheetHandle
import kotlinx.coroutines.launch

internal fun regionsMatching(options: List<RegionOption>, query: String): List<RegionOption> {
    val asked = query.trim()
    return options.filter { it.code.contains(asked, ignoreCase = true) || it.displayName.contains(asked, ignoreCase = true) }
}

/** The regions of a phone, from the bottom of the screen: a menu would lie under the keyboard of its search. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun RegionSheet(options: List<RegionOption>, selected: String, onChosen: (String) -> Unit, onClosed: () -> Unit) {
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    val close = { scope.launch { sheet.hide() }.invokeOnCompletion { onClosed() } }
    var query by remember { mutableStateOf("") }
    val shown = remember(options, query) { regionsMatching(options, query) }
    ModalBottomSheet(onDismissRequest = onClosed, sheetState = sheet, dragHandle = null) {
        SheetHandle(Modifier.align(Alignment.CenterHorizontally))
        Row(
            Modifier.fillMaxWidth().padding(start = LedgeraSpacing.page, end = LedgeraSpacing.sm),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            LText("Regional format", Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.titleMedium)
            TextButton(onClick = { close() }) { LText("Cancel") }
        }
        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            label = { LText("Search by code or country") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().padding(horizontal = LedgeraSpacing.md),
        )
        LazyColumn(Modifier.imePadding().padding(LedgeraSpacing.sm)) {
            if (shown.isEmpty()) item { LText("No matching regions", Modifier.padding(LedgeraSpacing.md)) }
            items(shown, key = { it.code }) { option ->
                val chosen = option.code == selected
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clip(MaterialTheme.shapes.medium)
                        .background(if (chosen) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent)
                        .selectable(chosen, role = Role.RadioButton) {
                            onChosen(option.code)
                            close()
                        }
                        .heightIn(min = 48.dp)
                        .padding(horizontal = LedgeraSpacing.md, vertical = LedgeraSpacing.xs),
                    verticalAlignment = Alignment.CenterVertically,
                ) { Text("${option.code} · ${option.displayName}") }
            }
        }
    }
}
