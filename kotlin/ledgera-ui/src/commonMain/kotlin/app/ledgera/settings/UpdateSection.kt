package app.ledgera.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.model.UpdateOffer
import app.ledgera.model.UpdateOutcome
import app.ledgera.model.UpdatePhase
import app.ledgera.shortcuts.DialogShortcutMarker
import app.ledgera.shortcuts.confirmationKeyboardNavigation
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.LedgeraCard
import app.ledgera.ui.dialogWidth
import app.ledgera.validation.currentEpochSeconds

/** Settings card: the running version, what is new, and installing it. */
@Composable
internal fun UpdateSection(viewModel: UpdateViewModel, onInstall: () -> Unit) {
    val state by viewModel.state.collectAsState()
    val status = state.status
    LedgeraCard(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(LedgeraSpacing.card), verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md)) {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                LText("Updates", style = MaterialTheme.typography.titleMedium)
                LText(
                    if (state.app.build > 0) "Version ${state.app.version}, build ${state.app.build}" else "Version ${state.app.version}",
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.muted,
                )
            }
            if (!state.supported) {
                LText("This copy does not update itself: install new versions by hand.", style = MaterialTheme.typography.bodyMedium)
                return@Column
            }
            state.result?.let { result ->
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    LText(
                        updateResultText(result),
                        modifier = Modifier.weight(1f),
                        style = MaterialTheme.typography.bodyMedium,
                        color = if (result.outcome == UpdateOutcome.Updated) Ledgera.colors.muted else Ledgera.colors.warning,
                    )
                    TextButton(onClick = viewModel::dismissResult) { LText("Got it") }
                }
            }
            val offer = status.offer
            if (offer == null) {
                LText(
                    if (status.lastCheckSeconds == null) "Updates have not been checked yet" else "You have the latest version",
                    style = MaterialTheme.typography.bodyMedium,
                )
            } else {
                OfferDetails(offer)
            }
            if (status.phase == UpdatePhase.Downloading && offer != null) {
                LinearProgressIndicator(
                    progress = { (status.downloadedBytes.toFloat() / offer.sizeBytes.coerceAtLeast(1)).coerceIn(0f, 1f) },
                    modifier = Modifier.fillMaxWidth(),
                )
                LText(
                    "Downloaded ${updateMegabytes(status.downloadedBytes)} of ${updateMegabytes(offer.sizeBytes)} MB",
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.muted,
                )
            }
            state.error?.let {
                LErrorText(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
            }
            UpdateActions(state, viewModel, onInstall)
            if (state.app.asksForPassword && status.phase == UpdatePhase.Ready && offer?.skipped == false) {
                LText(
                    "The system will ask for the administrator password after Ledgera closes.",
                    style = MaterialTheme.typography.bodySmall,
                    color = Ledgera.colors.muted,
                )
            }
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    LText("Check daily and download in the background", style = MaterialTheme.typography.bodyMedium)
                    LText(
                        "Nothing is installed until you choose it.",
                        style = MaterialTheme.typography.bodySmall,
                        color = Ledgera.colors.muted,
                    )
                }
                Switch(checked = status.automatic, onCheckedChange = viewModel::setAutomatic, enabled = !state.installing)
            }
        }
    }
}

@Composable
private fun OfferDetails(offer: UpdateOffer) {
    val language = LocalAppLocalization.current.language.code
    LText(
        if (offer.skipped) "Version ${offer.version} is skipped" else "Version ${offer.version} is available",
        style = MaterialTheme.typography.titleSmall,
    )
    if (offer.important) {
        // Texts of a release come translated from the update channel.
        offer.reason.inLanguage(language)?.let {
            Text(it, style = MaterialTheme.typography.bodyMedium, color = Ledgera.colors.warning)
        }
    }
    offer.notes.inLanguage(language)?.forEach { Text("• $it", style = MaterialTheme.typography.bodyMedium) }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun UpdateActions(state: UpdateUiState, viewModel: UpdateViewModel, onInstall: () -> Unit) {
    val status = state.status
    val offer = status.offer
    val links = LocalUriHandler.current
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.action),
        verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        when {
            state.installing || state.installRequested -> Button(onClick = {}, enabled = false) { LText("Preparing the update…") }
            status.phase == UpdatePhase.Checking -> Button(onClick = {}, enabled = false) { LText("Checking…") }
            status.phase == UpdatePhase.Downloading ->
                TextButton(onClick = viewModel::cancelDownload) { LText("Stop the download") }
            offer == null || offer.skipped -> Button(onClick = viewModel::checkNow) { LText("Check for updates") }
            !offer.installable -> Button(onClick = { runCatching { links.openUri(offer.page) } }) { LText("Open the release page") }
            status.phase == UpdatePhase.Ready -> Button(onClick = onInstall) { LText("Restart and update") }
            else -> Button(onClick = viewModel::download) { LText("Download (${updateMegabytes(offer.sizeBytes)} MB)") }
        }
        if (offer != null && !state.installing && !state.installRequested) {
            when {
                offer.skipped -> TextButton(onClick = { viewModel.setSkipped(false) }) { LText("Offer it again") }
                !offer.important -> TextButton(onClick = { viewModel.setSkipped(true) }) { LText("Skip this version") }
            }
        }
        if (offer == null || offer.skipped) {
            LText(
                lastCheckText(status.lastCheckSeconds, currentEpochSeconds()),
                style = MaterialTheme.typography.bodySmall,
                color = Ledgera.colors.muted,
            )
        }
    }
}

/** The daily reminder about an important update; it never blocks the work. */
@Composable
internal fun ImportantUpdateDialog(viewModel: UpdateViewModel, onInstall: () -> Unit) {
    val state by viewModel.state.collectAsState()
    val offer = state.status.offer
    val links = LocalUriHandler.current
    if (offer == null) return
    DialogShortcutMarker()
    fun act() {
        viewModel.dismissReminder()
        if (!offer.installable) {
            runCatching { links.openUri(offer.page) }
        } else if (state.status.phase == UpdatePhase.Ready) {
            onInstall()
        } else if (state.status.phase == UpdatePhase.Available) {
            viewModel.download()
        }
    }
    AlertDialog(
        onDismissRequest = viewModel::dismissReminder,
        title = { LText("Important update ${offer.version}") },
        text = {
            Column(
                // Enter does not restart the app: only a click may.
                Modifier.dialogWidth(LedgeraDialogWidth.confirm)
                    .confirmationKeyboardNavigation(viewModel::dismissReminder, viewModel::dismissReminder),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                offer.reason.inLanguage(LocalAppLocalization.current.language.code)?.let { Text(it) }
                LText("You can keep working and update later.")
            }
        },
        confirmButton = {
            Button(onClick = ::act) {
                LText(
                    when {
                        !offer.installable -> "Open the release page"
                        state.status.phase == UpdatePhase.Ready -> "Restart and update"
                        else -> "Download"
                    },
                )
            }
        },
        dismissButton = { TextButton(onClick = viewModel::dismissReminder) { LText("Later") } },
    )
}
