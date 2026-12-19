package app.ledgera.ui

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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.ledgera.localization.LText
import app.ledgera.resources.Res
import app.ledgera.resources.app_icon
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import org.jetbrains.compose.resources.painterResource

/** The product name, shown as a brand mark and therefore never translated. */
const val AppDisplayName = "Ledgera"

/**
 * Shown in the main window while the ledger opens. It repeats the layout of the JVM splash image
 * (icon beside the name) so the hand-over from that image to the window reads as one screen; when
 * the ledger cannot be opened the progress bar gives way to the error.
 */
@Composable
fun LaunchSplash(failed: Boolean, modifier: Modifier = Modifier) {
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
                    "The ledger database could not be opened",
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodyMedium,
                )
            } else {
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
