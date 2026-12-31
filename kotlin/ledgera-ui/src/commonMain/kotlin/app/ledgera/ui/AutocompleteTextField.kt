package app.ledgera.ui

import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.selection.selectable
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.LText

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.clickable
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.PopupProperties
import app.ledgera.shortcuts.DialogShortcutMarker
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.shortcutOverlay
import app.ledgera.shortcuts.shortcutTextInput
import app.ledgera.theme.Ledgera

@Composable
fun AutocompleteTextField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    suggestions: List<String>,
    modifier: Modifier = Modifier,
    textFieldModifier: Modifier = Modifier,
    menuWidth: Dp? = null,
    maxSuggestions: Int = 6,
    showSuggestionsOnBlank: Boolean = true,
    enabled: Boolean = true,
) {
    var expanded by remember { mutableStateOf(false) }
    var focused by remember { mutableStateOf(false) }
    var selectedIndex by remember { mutableStateOf(-1) }
    // Keep the caret/selection locally; when the text is replaced from outside (a picked
    // suggestion, a reset) the caret moves to the end instead of staying mid-word.
    var fieldValue by remember { mutableStateOf(TextFieldValue(value, TextRange(value.length))) }
    val shownValue = if (fieldValue.text == value) fieldValue else TextFieldValue(value, TextRange(value.length))
    val filteredSuggestions = remember(value, suggestions, maxSuggestions, showSuggestionsOnBlank) {
        autocompleteSuggestions(value, suggestions, maxSuggestions, showSuggestionsOnBlank)
    }
    LaunchedEffect(suggestions, maxSuggestions, showSuggestionsOnBlank, focused) {
        expanded = focused && filteredSuggestions.isNotEmpty()
    }
    LaunchedEffect(value, filteredSuggestions) {
        selectedIndex = -1
    }
    Box(modifier = modifier.shortcutOverlay(expanded && filteredSuggestions.isNotEmpty())) {
        OutlinedTextField(
            modifier = Modifier
                .fillMaxWidth()
                .then(textFieldModifier)
                .shortcutTextInput()
                .onFocusChanged { state ->
                    focused = state.isFocused
                }
                .onPreviewKeyEvent { event ->
                    if (event.type != KeyEventType.KeyDown) {
                        false
                    } else {
                        when (event.key) {
                            Key.Escape -> {
                                if (!expanded) return@onPreviewKeyEvent false
                                expanded = false
                                true
                            }
                            Key.DirectionDown -> if (expanded && filteredSuggestions.isNotEmpty()) {
                                selectedIndex = (selectedIndex + 1).coerceAtMost(filteredSuggestions.lastIndex)
                                true
                            } else false
                            Key.DirectionUp -> if (expanded && filteredSuggestions.isNotEmpty()) {
                                selectedIndex = if (selectedIndex <= 0) -1 else selectedIndex - 1
                                true
                            } else false
                            Key.Enter -> {
                                val choice = if (expanded) enterSuggestion(selectedIndex, filteredSuggestions) else null
                                expanded = false
                                if (choice != null) {
                                    onValueChange(choice)
                                    selectedIndex = -1
                                    true
                                } else {
                                    false // keep what was typed; Enter goes on to the form
                                }
                            }
                            else -> false
                        }
                    }
                },
            value = shownValue,
            onValueChange = {
                fieldValue = it
                onValueChange(it.text.lineSafe())
                expanded = true
            },
            label = { LText(label) },
            singleLine = true,
            enabled = enabled,
        )
        SuggestionMenu(
            expanded = expanded && filteredSuggestions.isNotEmpty(),
            suggestions = filteredSuggestions,
            menuWidth = menuWidth,
            onDismiss = { expanded = false },
            onSuggestionSelected = { suggestion ->
                onValueChange(suggestion)
                selectedIndex = -1
                expanded = false
            },
            selectedIndex = selectedIndex,
        )
    }
}

@Composable
fun TagAutocompleteField(
    value: String,
    onValueChange: (String) -> Unit,
    suggestions: List<String>,
    modifier: Modifier = Modifier,
    menuWidth: Dp? = null,
    maxSuggestions: Int = 6,
    tagColors: Map<String, String> = emptyMap(),
    chosenColors: Map<String, String> = emptyMap(),
    palette: List<String> = emptyList(),
    onTagColorChanged: (String, String) -> Unit = { _, _ -> },
) {
    var expanded by remember { mutableStateOf(false) }
    var selectedIndex by remember { mutableStateOf(-1) }
    var fieldValue by remember { mutableStateOf(TextFieldValue(value, TextRange(value.length))) }
    val shownValue = if (fieldValue.text == value) fieldValue else TextFieldValue(value, TextRange(value.length))
    val token = currentTagToken(value)
    val filteredSuggestions = remember(token, suggestions) {
        autocompleteSuggestions(token, suggestions, maxSuggestions, showSuggestionsOnBlank = true)
    }
    var showColorPicker by remember { mutableStateOf(false) }
    val currentTag = tagForColor(value)
    val canColor = currentTag.isNotEmpty() && palette.isNotEmpty()
    val takenColors = takenTagColors(value, tagColors, chosenColors)
    val currentColor = chosenColors[currentTag]
        ?: tagColors[currentTag]
        ?: palette.firstOrNull { color -> color !in takenColors && color.isNotEmpty() }
        ?: ""
    LaunchedEffect(token, filteredSuggestions) {
        selectedIndex = -1
    }
    Box(modifier = modifier.shortcutOverlay(expanded && filteredSuggestions.isNotEmpty())) {
        OutlinedTextField(
            modifier = Modifier
                .fillMaxWidth()
                .shortcutTextInput()
                .onFocusChanged { state ->
                    expanded = state.isFocused && filteredSuggestions.isNotEmpty()
                }
                .onPreviewKeyEvent { event ->
                    if (event.type != KeyEventType.KeyDown) {
                        false
                    } else {
                        when (event.key) {
                            Key.Escape -> {
                                if (!expanded) return@onPreviewKeyEvent false
                                expanded = false
                                true
                            }
                            Key.DirectionDown -> if (expanded && filteredSuggestions.isNotEmpty()) {
                                selectedIndex = (selectedIndex + 1).coerceAtMost(filteredSuggestions.lastIndex)
                                true
                            } else false
                            Key.DirectionUp -> if (expanded && filteredSuggestions.isNotEmpty()) {
                                selectedIndex = if (selectedIndex <= 0) -1 else selectedIndex - 1
                                true
                            } else false
                            Key.Enter -> {
                                val choice = if (expanded) enterSuggestion(selectedIndex, filteredSuggestions) else null
                                expanded = false
                                if (choice != null) {
                                    onValueChange(replaceCurrentTagTokenForAutocomplete(value, choice))
                                    selectedIndex = -1
                                    true
                                } else {
                                    false // keep what was typed; Enter goes on to the form
                                }
                            }
                            else -> false
                        }
                    }
                },
            value = shownValue,
            onValueChange = {
                fieldValue = it
                onValueChange(it.text.lineSafe())
                expanded = true
            },
            label = { LText("Tags, comma-separated") },
            singleLine = true,
            trailingIcon = { Box(Modifier.size(40.dp)) },
        )
        val colorButton = LocalAppLocalization.current.text("Tag color")
        Button(
            modifier = Modifier
                .align(Alignment.CenterEnd)
                .padding(end = 8.dp)
                .size(32.dp)
                .semantics { contentDescription = colorButton },
            onClick = {
                expanded = false
                selectedIndex = -1
                showColorPicker = true
            },
            enabled = canColor,
            contentPadding = androidx.compose.foundation.layout.PaddingValues(0.dp),
            shape = CircleShape,
        ) {
            Box(
                Modifier
                    .size(24.dp)
                    // Without a tag there is nothing to color, and the button does not look as if there were.
                    .background(currentColor.takeIf { canColor }?.toComposeTagColor() ?: Color.Transparent, CircleShape)
                    .border(1.dp, if (canColor) MaterialTheme.colorScheme.outline else MaterialTheme.colorScheme.outlineVariant, CircleShape),
            )
        }
        SuggestionMenu(
            expanded = expanded && filteredSuggestions.isNotEmpty(),
            suggestions = filteredSuggestions,
            menuWidth = menuWidth,
            onDismiss = { expanded = false },
            onSuggestionSelected = { suggestion ->
                onValueChange(replaceCurrentTagTokenForAutocomplete(value, suggestion))
                selectedIndex = -1
                expanded = false
            },
            selectedIndex = selectedIndex,
        )
    }
    if (showColorPicker) {
        TagColorPickerDialog(
            currentColor = currentColor,
            palette = palette,
            takenColors = takenColors,
            onColorSelected = { color ->
                onTagColorChanged(currentTag, color)
                showColorPicker = false
            },
            onDismiss = { showColorPicker = false },
        )
    }
}

@Composable
private fun TagColorPickerDialog(
    currentColor: String,
    palette: List<String>,
    takenColors: Map<String, List<String>>,
    onColorSelected: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    DialogShortcutMarker()
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { LText("Tag color") },
        text = {
            val choices = tagColorChoices(palette, takenColors.keys)
            LazyVerticalGrid(
                columns = GridCells.Fixed(3),
                modifier = Modifier
                    .heightIn(max = 400.dp)
                    .fillMaxWidth()
                    .formKeyboardNavigation(onDismiss),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                items(choices.free) { color ->
                    TagColorChoice(color, palette, color == currentColor, emptyList()) { onColorSelected(color) }
                }
                if (choices.taken.isNotEmpty()) {
                    item(span = { GridItemSpan(maxLineSpan) }) { Caption("Other tags already have these") }
                    items(choices.taken) { color ->
                        TagColorChoice(color, palette, color == currentColor, takenColors.getValue(color)) { onColorSelected(color) }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { LText("Cancel") } },
    )
}

/** A color of the palette, or none, with the names of the other tags that have it. */
@Composable
private fun TagColorChoice(
    color: String,
    palette: List<String>,
    selected: Boolean,
    tags: List<String>,
    onClick: () -> Unit,
) {
    val name = LocalAppLocalization.current.text(
        if (color.isEmpty()) "No color" else "Color ${palette.indexOf(color) + 1} of ${palette.size}",
    )
    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Box(
            modifier = Modifier
                .size(56.dp)
                .background(color.toComposeTagColor() ?: MaterialTheme.colorScheme.surfaceVariant, CircleShape)
                .border(
                    width = if (selected) 3.dp else 1.dp,
                    color = if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outline,
                    shape = CircleShape,
                )
                .clip(CircleShape)
                .selectable(selected, role = Role.RadioButton, onClick = onClick)
                .semantics { contentDescription = (listOf(name) + tags).joinToString() },
            contentAlignment = Alignment.Center,
        ) {
            if (color.isEmpty()) {
                LText("×", Modifier.clearAndSetSemantics {}, style = MaterialTheme.typography.headlineMedium)
            }
        }
        if (tags.isNotEmpty()) {
            Row(Modifier.clearAndSetSemantics {}) {
                TagNameText(tags.first(), Modifier.weight(1f, fill = false))
                if (tags.size > 1) TagNameText(" +${tags.size - 1}")
            }
        }
    }
}

@Composable
private fun TagNameText(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        modifier,
        color = Ledgera.colors.muted,
        style = MaterialTheme.typography.bodySmall,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

internal class TagColorChoices(val free: List<String>, val taken: List<String>)

/**
 * The colors no other tag has, with "no color" (an empty string) after them, and the taken ones.
 * New tags get their colors in palette order, so in palette order a ledger with many tags
 * would open the window on nothing but taken colors.
 */
internal fun tagColorChoices(palette: List<String>, taken: Set<String>): TagColorChoices {
    val (repeats, free) = palette.partition { it in taken }
    return TagColorChoices(free + "", repeats)
}

@Composable
private fun SuggestionMenu(
    expanded: Boolean,
    suggestions: List<String>,
    menuWidth: Dp?,
    onDismiss: () -> Unit,
    onSuggestionSelected: (String) -> Unit,
    selectedIndex: Int,
) {
    DropdownMenu(
        expanded = expanded,
        onDismissRequest = onDismiss,
        modifier = if (menuWidth == null) Modifier else Modifier.width(menuWidth),
            // Keep keyboard focus in the text field while the suggestions are open.
            properties = PopupProperties(focusable = false),
    ) {
        suggestions.forEachIndexed { index, suggestion ->
            DropdownMenuItem(
                text = {
                    Text(
                        suggestion,
                        color = if (index == selectedIndex) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                    )
                },
                onClick = { onSuggestionSelected(suggestion) },
            )
        }
    }
}

internal fun autocompleteSuggestions(
    value: String,
    suggestions: List<String>,
    maxSuggestions: Int,
    showSuggestionsOnBlank: Boolean,
): List<String> {
    val query = value.trim()
    if (query.isEmpty() && !showSuggestionsOnBlank) {
        return emptyList()
    }
    return suggestions
        .asSequence()
        .map(String::trim)
        .filter(String::isNotEmpty)
        .distinctBy(String::lowercase)
        .filter { suggestion ->
            query.isEmpty() || suggestion.contains(query, ignoreCase = true)
        }
        .take(maxSuggestions.coerceAtLeast(1))
        .toList()
}

private fun currentTagToken(value: String): String =
    value.substringAfterLast(',').trim()

/** The last tag typed, also after the comma that follows it. */
internal fun tagForColor(value: String): String = typedTags(value).lastOrNull().orEmpty()

private fun typedTags(value: String): List<String> =
    value.split(',').map { it.trim().removePrefix("#").lowercase() }.filter(String::isNotEmpty)

/**
 * The colors that tags other than the last one of [value] have, with the names of those tags. A color
 * [chosen] in the form for a tag still typed in it stands in place of the [saved] one.
 */
internal fun takenTagColors(value: String, saved: Map<String, String>, chosen: Map<String, String>): Map<String, List<String>> {
    val tag = tagForColor(value)
    val typed = typedTags(value)
    return (saved + chosen.filterKeys { it in typed })
        .filter { (name, color) -> name != tag && color.isNotEmpty() }
        .entries
        .groupBy({ it.value }, { it.key })
        .mapValues { (_, names) -> names.sorted() }
}

internal fun replaceCurrentTagTokenForAutocomplete(value: String, suggestion: String): String {
    val separatorIndex = value.lastIndexOf(',')
    return if (separatorIndex < 0) {
        suggestion
    } else {
        "${value.substring(0, separatorIndex).trimEnd()}, $suggestion"
    }
}

private fun String.lineSafe(): String = replace("\r", " ").replace("\n", " ")

/**
 * The suggestion Enter accepts: only one the user highlighted with the arrow keys.
 * With nothing highlighted Enter keeps the typed text, so "Food" never turns into
 * the first match "Seafood".
 */
internal fun enterSuggestion(selectedIndex: Int, suggestions: List<String>): String? =
    suggestions.getOrNull(selectedIndex)
