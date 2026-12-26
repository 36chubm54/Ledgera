package app.ledgera.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.ledgera.localization.LText
import app.ledgera.resources.Res
import app.ledgera.resources.app_icon
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import kotlinx.coroutines.delay
import org.jetbrains.compose.resources.painterResource

private const val ProgressDelayMillis = 700L
private const val ProgressFadeMillis = 200

/** The product name, shown as a brand mark and therefore never translated. */
const val AppDisplayName = "Ledgera"

/**
 * Shown in the main window while the ledger opens. It repeats the layout of the JVM splash image
 * (icon beside the name) so the hand-over from that image to the window reads as one screen; when
 * the ledger cannot be opened the progress bar gives way to the error.
 */
@Composable
fun LaunchSplash(
    failed: Boolean,
    modifier: Modifier = Modifier,
    failure: String = "The ledger database could not be opened",
    /** What can be done about the failure. */
    actions: @Composable () -> Unit = {},
) {
    Box(modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.xl),
            ) {
                Image(
                    painter = painterResource(Res.drawable.app_icon),
                    contentDescription = null,
                    modifier = Modifier.size(96.dp),
                )
                Text(
                    AppDisplayName,
                    style = MaterialTheme.typography.displaySmall,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = (-0.5).sp,
                    color = MaterialTheme.colorScheme.onSurface,
                )
            }
            Spacer(Modifier.height(LedgeraSpacing.xxl))
            if (failed) {
                LText(
                    failure,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodyMedium,
                )
                actions()
            } else {
                // The first ~0.7 s after the window appears the UI thread is busy showing it, so a
                // progress bar drawn at once stood still. It fades in after that; until then the
                // screen reads as a continuation of the JVM splash.
                var progressVisible by remember { mutableStateOf(false) }
                LaunchedEffect(Unit) {
                    delay(ProgressDelayMillis)
                    progressVisible = true
                }
                val progressAlpha by animateFloatAsState(
                    targetValue = if (progressVisible) 1f else 0f,
                    animationSpec = tween(ProgressFadeMillis),
                )
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    modifier = Modifier.alpha(progressAlpha),
                ) {
                    LinearProgressIndicator(Modifier.width(220.dp))
                    Spacer(Modifier.height(LedgeraSpacing.md))
                    LText(
                        "Opening the ledger…",
                        color = Ledgera.colors.muted,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
            }
        }
    }
}
