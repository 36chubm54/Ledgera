package app.ledgera.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MenuDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties

/**
 * The suggestions under a text field. An on-screen keyboard is open all the while, so they take the
 * room between the field and the keyboard, or that over the field, and scroll in it.
 */
@Composable
internal fun SuggestionMenu(
    expanded: Boolean,
    suggestions: List<String>,
    menuWidth: Dp?,
    onDismiss: () -> Unit,
    onSuggestionSelected: (String) -> Unit,
    selectedIndex: Int,
) {
    if (!expanded) return
    val free = rememberKeyboardFreeHeight()
    val density = LocalDensity.current
    var room by remember { mutableStateOf<IntSize?>(null) }
    val position = remember(free, density, menuWidth) {
        val enough = with(density) { ENOUGH_ROOM.roundToPx() }
        val margin = with(density) { MARGIN.roundToPx() }
        object : PopupPositionProvider {
            override fun calculatePosition(
                anchorBounds: IntRect,
                windowSize: IntSize,
                layoutDirection: LayoutDirection,
                popupContentSize: IntSize,
            ): IntOffset {
                val height = free(windowSize.height)
                val place = suggestionPlace(anchorBounds, height.first + margin, height.last - margin, enough)
                // One that would stick out of the window keeps to its field.
                val fits = anchorBounds.left + with(density) { (menuWidth ?: 0.dp).roundToPx() } <= windowSize.width
                room = IntSize(if (fits) windowSize.width else anchorBounds.width, place.room)
                val start = if (layoutDirection == LayoutDirection.Ltr) anchorBounds.left else anchorBounds.right - popupContentSize.width
                return IntOffset(
                    start.coerceIn(0, (windowSize.width - popupContentSize.width).coerceAtLeast(0)),
                    if (place.below) anchorBounds.bottom else anchorBounds.top - popupContentSize.height,
                )
            }
        }
    }
    Popup(
        popupPositionProvider = position,
        onDismissRequest = onDismiss,
        // Keep keyboard focus in the text field while the suggestions are open.
        properties = PopupProperties(focusable = false),
    ) {
        Surface(
            modifier = room?.let { with(density) { Modifier.sizeIn(maxWidth = it.width.toDp(), maxHeight = it.height.toDp()) } } ?: Modifier,
            shape = MenuDefaults.shape,
            color = MenuDefaults.containerColor,
            tonalElevation = MenuDefaults.TonalElevation,
            shadowElevation = MenuDefaults.ShadowElevation,
            // On black neither the shadow nor the colour sets it apart from the form.
            border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
        ) {
            Column(
                Modifier.verticalScroll(rememberScrollState()).padding(vertical = 8.dp)
                    .then(if (menuWidth == null) Modifier.width(IntrinsicSize.Max) else Modifier.width(menuWidth)),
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
    }
}

/** From where to where the window is free of the system bars and an open keyboard. Takes the height of the window, all in pixels. */
@Composable
internal expect fun rememberKeyboardFreeHeight(): (Int) -> IntRange

internal data class SuggestionPlace(val below: Boolean, val room: Int)

/**
 * The side of [field] the suggestions open to and the height they have there, between [top] and
 * [bottom]. It does not depend on how many there are, so they stay on their side while the person types.
 */
internal fun suggestionPlace(field: IntRect, top: Int, bottom: Int, enough: Int): SuggestionPlace {
    val under = (bottom - field.bottom).coerceAtLeast(0)
    val over = (field.top - top).coerceAtLeast(0)
    return if (under >= enough || under >= over) SuggestionPlace(true, under) else SuggestionPlace(false, over)
}

/** Three suggestions: under the field they hide nothing that is filled in already. */
private val ENOUGH_ROOM = 160.dp
private val MARGIN = 4.dp
