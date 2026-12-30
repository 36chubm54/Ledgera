package app.ledgera.ui

import androidx.compose.ui.unit.dp
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.draw.drawBehind
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PlainTooltip
import androidx.compose.material3.Text
import androidx.compose.material3.TooltipAnchorPosition
import androidx.compose.material3.TooltipBox
import androidx.compose.material3.TooltipDefaults
import androidx.compose.material3.rememberTooltipState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerIcon
import androidx.compose.ui.input.pointer.pointerHoverIcon
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextDecoration
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.model.OperationFilter
import app.ledgera.shortcuts.ShortcutInputKind
import app.ledgera.shortcuts.shortcutInput

/** What a figure that opens its records is called, in a tooltip and on a button. */
internal const val SHOW_OPERATIONS = "Show operations"

/**
 * An amount that opens the records it adds up. Without a [filter] it is plain text: a zero or an
 * average has no list to show. The link is only as wide as the text, wherever [alignment] puts it.
 */
@Composable
fun FigureText(
    text: String,
    filter: OperationFilter?,
    onOpen: (OperationFilter) -> Unit,
    modifier: Modifier = Modifier,
    color: Color = Color.Unspecified,
    style: TextStyle = LocalTextStyle.current,
    alignment: Alignment = Alignment.CenterStart,
    /** Off for words with a figure in them, which may take several lines. */
    oneLine: Boolean = true,
) {
    Box(modifier, contentAlignment = alignment) {
        if (filter == null) {
            Text(text, if (oneLine) Modifier.shrinkToFit() else Modifier, color = color, style = style, softWrap = !oneLine)
        } else {
            LinkText(text, SHOW_OPERATIONS, onClick = { onOpen(filter) }, color = color, style = style, oneLine = oneLine)
        }
    }
}

/** Text that opens another place of the ledger. When it does not say which, [hint] does in a tooltip. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LinkText(
    text: String,
    hint: String? = null,
    onClick: () -> Unit,
    color: Color = MaterialTheme.colorScheme.primary,
    style: TextStyle = MaterialTheme.typography.bodySmall,
    oneLine: Boolean = false,
) {
    val label = hint?.let { LocalAppLocalization.current.text(it) }
    val interaction = remember { MutableInteractionSource() }
    val hovered by interaction.collectIsHoveredAsState()
    val focused by interaction.collectIsFocusedAsState()
    // Without a mouse nothing shows on the way to the text, so it is marked from the start.
    val mark = if (LocalTouchHints.current == null) Modifier else Modifier.dashedUnderline(MaterialTheme.colorScheme.primary)
    TooltipBox(
        positionProvider = TooltipDefaults.rememberTooltipPositionProvider(TooltipAnchorPosition.Above),
        tooltip = { label?.let { PlainTooltip { Text(it) } } },
        state = rememberTooltipState(),
        enableUserInput = label != null,
    ) {
        Text(
            text,
            modifier = (if (oneLine) Modifier.shrinkToFit() else Modifier)
                .pointerHoverIcon(PointerIcon.Hand)
                // While it has the focus, Enter opens it instead of running a tab's shortcut.
                .shortcutInput(ShortcutInputKind.LINK)
                .clickable(interaction, indication = null, onClickLabel = label, role = Role.Button, onClick = onClick)
                .then(mark),
            color = color,
            style = style,
            softWrap = !oneLine,
            textDecoration = if (hovered || focused) TextDecoration.Underline else null,
        )
    }
}

private fun Modifier.dashedUnderline(color: Color) = drawBehind {
    val dash = 3.dp.toPx()
    drawLine(
        color,
        Offset(0f, size.height),
        Offset(size.width, size.height),
        strokeWidth = 1.dp.toPx(),
        pathEffect = PathEffect.dashPathEffect(floatArrayOf(dash, dash)),
    )
}
