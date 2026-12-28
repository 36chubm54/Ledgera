package app.ledgera.ui

import androidx.compose.ui.unit.Dp
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import app.ledgera.theme.LedgeraMotion
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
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
import app.ledgera.localization.LocalAppLocalization
import kotlinx.coroutines.delay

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
        message?.takeIf { it.isNotBlank() }?.let { text ->
            var visible by remember(text) { mutableStateOf(false) }
            LaunchedEffect(text) {
                visible = true
                delay(3_500)
                visible = false
                delay(140)
                onDismiss()
            }
            Popup(
                alignment = Alignment.BottomCenter,
                properties = PopupProperties(focusable = false),
            ) {
                AnimatedVisibility(
                    visible = visible,
                    enter = fadeIn(animationSpec = tween(LedgeraMotion.FEEDBACK_MILLIS, easing = LedgeraMotion.easing)) +
                        slideInVertically(animationSpec = tween(LedgeraMotion.FEEDBACK_MILLIS, easing = LedgeraMotion.easing)) { height -> height / 4 },
                    exit = fadeOut(animationSpec = tween(LedgeraMotion.FEEDBACK_MILLIS, easing = LedgeraMotion.easing)) +
                        slideOutVertically(animationSpec = tween(LedgeraMotion.FEEDBACK_MILLIS, easing = LedgeraMotion.easing)) { height -> height / 4 },
                ) {
                    ToastNotification(
                        message = text,
                        isError = isError,
                        modifier = Modifier.padding(bottom = bottomBar).padding(24.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun ToastNotification(message: String, isError: Boolean, modifier: Modifier = Modifier) {
    Surface(
        modifier = modifier.widthIn(max = 560.dp),
        shape = MaterialTheme.shapes.medium,
        color = MaterialTheme.colorScheme.inverseSurface,
        contentColor = MaterialTheme.colorScheme.inverseOnSurface,
        tonalElevation = 6.dp,
        shadowElevation = 6.dp,
    ) {
        val localization = LocalAppLocalization.current
        Text(
            text = if (isError) localization.errorText(message) else localization.text(message),
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}
