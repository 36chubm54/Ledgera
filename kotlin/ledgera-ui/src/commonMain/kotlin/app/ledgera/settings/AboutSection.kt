package app.ledgera.settings

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LText
import app.ledgera.model.AppBuild
import app.ledgera.resources.Res
import app.ledgera.resources.app_icon
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.SectionCard
import org.jetbrains.compose.resources.painterResource

private const val SOURCE_CODE = "https://github.com/36chubm54/Ledgera"

/** What the program is and which version runs. */
@Composable
internal fun AboutSection(app: AppBuild?) {
    val links = LocalUriHandler.current
    SectionCard(null) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.lg)) {
            Image(painterResource(Res.drawable.app_icon), contentDescription = null, Modifier.size(48.dp))
            Column(Modifier.weight(1f)) {
                Text("Ledgera", style = MaterialTheme.typography.titleMedium)
                app?.let {
                    LText(
                        if (it.build > 0) "Version ${it.version}, build ${it.build}" else "Version ${it.version}",
                        style = MaterialTheme.typography.bodySmall,
                        color = Ledgera.colors.muted,
                    )
                }
            }
        }
        LText("Personal finances on your own devices. Free software under the MIT license.", style = MaterialTheme.typography.bodyMedium)
        TextButton(onClick = { runCatching { links.openUri(SOURCE_CODE) } }) { LText("Source code") }
    }
}
