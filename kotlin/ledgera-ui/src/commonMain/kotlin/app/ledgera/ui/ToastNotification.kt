package app.ledgera.ui

import androidx.compose.ui.unit.Dp
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import app.ledgera.theme.LedgeraMotion
import app.ledgera.theme.LedgeraSpacing
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupProperties
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import kotlinx.coroutines.delay

private const val TOAST_MILLIS = 3_500L

private val ToastMargin = 24.dp

/** Long enough to read the reason and reach the button. */
private const val TOAST_WITH_DETAILS_MILLIS = 10_000L

@Composable
fun ToastHost(
    message: String?,
    isError: Boolean,
    modifier: Modifier = Modifier,
    /** The height of a bar at the bottom that the message must not cover. */
    bottomBar: Dp = 0.dp,
    onDismiss: () -> Unit,
    content: @Composable BoxScope.() -> Unit,
) {
    Box(modifier = modifier) {
        content()
        val openDetails = LocalErrorDetails.current
        message?.takeIf { it.isNotBlank() }?.let { text ->
            val details = if (isError) LocalAppLocalization.current.errorDetails(text) else null
            var visible by remember(text) { mutableStateOf(false) }
            LaunchedEffect(text) {
                visible = true
                delay(if (details == null) TOAST_MILLIS else TOAST_WITH_DETAILS_MILLIS)
                visible = false
                delay(LedgeraMotion.FEEDBACK_MILLIS.toLong())
                onDismiss()
            }
            // The window of the message has its place and size from the first frame: Android moves a
            // window that grows by itself, and the message would fly in from a corner.
            val shown by animateFloatAsState(if (visible) 1f else 0f, LedgeraMotion.feedback())
            val density = LocalDensity.current
            Popup(
                alignment = Alignment.BottomCenter,
                // Not a padding: the window must leave the bar under it to the finger.
                offset = with(density) { IntOffset(0, -bottomBar.roundToPx()) },
                properties = PopupProperties(focusable = false),
            ) {
                Box(
                    Modifier.graphicsLayer {
                        alpha = shown
                        translationY = (1f - shown) * ToastMargin.toPx()
                    },
                ) {
                    ToastNotification(
                        message = text,
                        isError = isError,
                        onDetails = if (details == null || openDetails == null) {
                            null
                        } else {
                            { openDetails(details); onDismiss() }
                        },
                        modifier = Modifier.padding(horizontal = LedgeraSpacing.page, vertical = ToastMargin),
                    )
                }
            }
        }
    }
}

@Composable
private fun ToastNotification(
    message: String,
    isError: Boolean,
    onDetails: (() -> Unit)?,
    modifier: Modifier = Modifier,
) {
    Surface(
        modifier = modifier.widthIn(max = 560.dp),
        shape = MaterialTheme.shapes.medium,
        color = MaterialTheme.colorScheme.inverseSurface,
        contentColor = MaterialTheme.colorScheme.inverseOnSurface,
        tonalElevation = 6.dp,
        shadowElevation = 6.dp,
    ) {
        val localization = LocalAppLocalization.current
        Row(
            Modifier.padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = if (isError) localization.errorText(message) else localization.text(message),
                modifier = Modifier.weight(1f, fill = false).padding(vertical = 12.dp),
                style = MaterialTheme.typography.bodyMedium,
            )
            onDetails?.let {
                TextButton(
                    onClick = it,
                    colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.inversePrimary),
                ) { LText("Details") }
            }
        }
    }
}
