package app.ledgera.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CornerSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.resources.Res
import app.ledgera.resources.ic_expand
import org.jetbrains.compose.resources.painterResource

private val Round = RoundedCornerShape(percent = 50)
private val Inner = CornerSize(4.dp)
private val LeadingShape = Round.copy(topEnd = Inner, bottomEnd = Inner)
private val TrailingShape = Round.copy(topStart = Inner, bottomStart = Inner)

/** Does [main] at once; the arrow beside it offers the other [choices]. */
@Composable
internal fun SplitButton(
    main: String,
    onMain: () -> Unit,
    choices: List<PageAction>,
    /** What the arrow is for, said aloud. */
    choicesLabel: String,
    enabled: Boolean,
) {
    var open by remember { mutableStateOf(false) }
    Row(horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically) {
        FilledTonalButton(onClick = onMain, enabled = enabled, shape = LeadingShape) { LText(main) }
        Box {
            FilledTonalButton(
                onClick = { open = true },
                enabled = enabled,
                shape = TrailingShape,
                contentPadding = PaddingValues(0.dp),
                modifier = Modifier.width(48.dp),
            ) {
                Icon(
                    painterResource(Res.drawable.ic_expand),
                    contentDescription = LocalAppLocalization.current.text(choicesLabel),
                    Modifier.size(22.dp).rotate(if (open) 180f else 0f),
                )
            }
            DropdownMenu(expanded = open && enabled, onDismissRequest = { open = false }) {
                PageActionItems(choices, onClose = { open = false })
            }
        }
    }
}
