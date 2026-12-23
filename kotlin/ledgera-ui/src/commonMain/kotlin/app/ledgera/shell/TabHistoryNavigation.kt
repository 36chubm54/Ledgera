package app.ledgera.shell

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.PlainTooltip
import androidx.compose.material3.Text
import androidx.compose.material3.TooltipAnchorPosition
import androidx.compose.material3.TooltipBox
import androidx.compose.material3.TooltipDefaults
import androidx.compose.material3.rememberTooltipState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.isBackPressed
import androidx.compose.ui.input.pointer.isForwardPressed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.resources.Res
import app.ledgera.resources.ic_arrow_back
import app.ledgera.resources.ic_arrow_forward
import org.jetbrains.compose.resources.DrawableResource
import org.jetbrains.compose.resources.painterResource

/** The visible Back and Forward arrows above the tab list. */
@Composable
internal fun TabHistoryButtons(
    canGoBack: Boolean,
    canGoForward: Boolean,
    onBack: () -> Unit,
    onForward: () -> Unit,
) {
    Row(
        Modifier.fillMaxWidth().padding(bottom = 8.dp),
        horizontalArrangement = Arrangement.Center,
    ) {
        TabHistoryButton(Res.drawable.ic_arrow_back, "Back to the previous tab", canGoBack, onBack)
        TabHistoryButton(Res.drawable.ic_arrow_forward, "Forward to the next tab", canGoForward, onForward)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TabHistoryButton(icon: DrawableResource, label: String, enabled: Boolean, onClick: () -> Unit) {
    val text = LocalAppLocalization.current.text(label)
    TooltipBox(
        positionProvider = TooltipDefaults.rememberTooltipPositionProvider(TooltipAnchorPosition.Below),
        tooltip = { PlainTooltip { Text(text) } },
        state = rememberTooltipState(),
    ) {
        IconButton(onClick = onClick, enabled = enabled, modifier = Modifier.size(40.dp)) {
            Icon(painterResource(icon), contentDescription = text, modifier = Modifier.size(20.dp))
        }
    }
}

/**
 * Side buttons of the mouse walk the tab history. The press is read in the initial pass, so it
 * works over any control, and it is consumed so the control below does not react to it.
 */
internal fun Modifier.tabHistoryMouseButtons(
    enabled: Boolean,
    onBack: () -> Unit,
    onForward: () -> Unit,
): Modifier = composed {
    val currentEnabled by rememberUpdatedState(enabled)
    val currentOnBack by rememberUpdatedState(onBack)
    val currentOnForward by rememberUpdatedState(onForward)
    pointerInput(Unit) {
        awaitPointerEventScope {
            var backHeld = false
            var forwardHeld = false
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                val back = event.buttons.isBackPressed
                val forward = event.buttons.isForwardPressed
                if (event.type == PointerEventType.Press && currentEnabled) {
                    val action = when {
                        back && !backHeld -> currentOnBack
                        forward && !forwardHeld -> currentOnForward
                        else -> null
                    }
                    if (action != null) {
                        event.changes.forEach { it.consume() }
                        action()
                    }
                }
                backHeld = back
                forwardHeld = forward
            }
        }
    }
}
