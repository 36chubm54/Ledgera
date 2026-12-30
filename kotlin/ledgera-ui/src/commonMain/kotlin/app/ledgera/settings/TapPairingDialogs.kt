package app.ledgera.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.DialogProperties
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LText
import app.ledgera.model.SyncAskLook
import app.ledgera.model.SyncAskWant
import app.ledgera.model.SyncAsked
import app.ledgera.model.SyncNearbyDevice
import app.ledgera.shortcuts.LocalShortcutController
import app.ledgera.theme.Ledgera

/** What follows a tap on a device found nearby. */
@Composable
internal fun OutgoingAskDialog(viewModel: SyncViewModel, onByCode: (SyncNearbyDevice) -> Unit) {
    val state by viewModel.pairing.collectAsState()
    // The question of the other device comes first: it cannot wait.
    val ask = state.outgoing?.takeIf { state.incoming == null } ?: return
    // The button that was tapped shows how far it is.
    if (ask is OutgoingAsk.Transferring) return
    ShortcutsAside()
    when (ask) {
        is OutgoingAsk.Connecting -> AskDialog(
            title = "Connect to ${ask.name}",
            buttons = { CancelButton(viewModel::cancelAsking) },
        ) {
            LinearProgressIndicator(Modifier.fillMaxWidth())
        }
        is OutgoingAsk.Choosing -> ChoiceDialog(ask.look, viewModel::chooseLedger, viewModel::cancelAsking)
        is OutgoingAsk.Waiting -> AskDialog(
            title = "Connect to ${ask.name}",
            buttons = { CancelButton(viewModel::cancelAsking) },
        ) {
            LText("Allow the connection on the other device. It shows the same number:")
            PairingNumber(ask.number)
            LText("Time left: ${ask.secondsLeft} s", style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.muted)
        }
        is OutgoingAsk.Comparing -> AskDialog(
            title = "Is the number the same?",
            buttons = {
                CancelButton(viewModel::cancelAsking)
                Button(onClick = viewModel::confirmPairingNumber) { LText("The number matches") }
            },
        ) {
            LText("${ask.name} allowed the connection. Your entries go there after you compare the numbers.")
            PairingNumber(ask.number)
        }
        is OutgoingAsk.Transferring -> Unit
        is OutgoingAsk.Failed -> AskDialog(
            title = "Connect to ${ask.name}",
            buttons = {
                TextButton(onClick = viewModel::cancelAsking) { LText("Close") }
                ask.byCode?.let { device ->
                    Button(onClick = { viewModel.cancelAsking(); onByCode(device) }) { LText("Enter the code") }
                }
            },
        ) {
            LErrorText(ask.reason)
        }
    }
}

/** The question of another device; it shows over any screen of the open ledger. */
@Composable
fun IncomingAskDialog(viewModel: SyncViewModel) {
    val state by viewModel.pairing.collectAsState()
    val ask = state.incoming ?: return
    ShortcutsAside()
    when (ask) {
        is IncomingAsk.Question -> AskDialog(
            title = "Connect ${ask.asked.name}?",
            buttons = {
                TextButton(onClick = { viewModel.answerAsk(false) }, enabled = !ask.answering) { LText("Decline") }
                Button(onClick = { viewModel.answerAsk(true) }, enabled = !ask.answering) {
                    LText(if (ask.asked.replaces) "Replace and connect" else "Allow")
                }
            },
        ) {
            LText(askedText(ask.asked))
            if (ask.asked.leaves.isNotEmpty()) LeavesText(ask.asked.leaves)
            LText("Allow it only if that device shows the same number:")
            PairingNumber(ask.asked.number)
            LText("Time left: ${ask.asked.expiresInSeconds} s", style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.muted)
        }
        is IncomingAsk.Receiving -> AskDialog(
            title = "Connecting ${ask.name}",
            buttons = { TextButton(onClick = viewModel::hideAsk) { LText("Hide") } },
        ) {
            val loading = ask.loading
            if (loading == null) {
                LText("Now confirm the number on the other device. Its ledger arrives after that.")
                PairingNumber(ask.number)
                LinearProgressIndicator(Modifier.fillMaxWidth())
            } else {
                LText(loadingText(loading.percent))
                loading.percent?.let { LinearProgressIndicator({ it / 100f }, Modifier.fillMaxWidth()) }
                    ?: LinearProgressIndicator(Modifier.fillMaxWidth())
            }
        }
        is IncomingAsk.Failed -> AskDialog(
            title = "The devices are not connected",
            buttons = { TextButton(onClick = viewModel::hideAsk) { LText("Close") } },
        ) {
            LErrorText(ask.reason)
        }
    }
}

internal fun loadingText(percent: Int?): String = if (percent == null) "Loading…" else "Loading: $percent%"

/** The label of the button that was tapped, on every step that follows. */
internal fun askingText(ask: OutgoingAsk): String = when (ask) {
    is OutgoingAsk.Connecting -> "Connecting…"
    is OutgoingAsk.Waiting -> "Waiting for permission…"
    is OutgoingAsk.Transferring -> when {
        !ask.gives -> loadingText(ask.percent)
        ask.percent == null -> "Sending…"
        else -> "Sending: ${ask.percent}%"
    }
    is OutgoingAsk.Choosing, is OutgoingAsk.Comparing, is OutgoingAsk.Failed -> "Connect"
}

/** What allowing means for the ledger of this device. */
internal fun askedText(asked: SyncAsked): String = when {
    asked.keyOnly -> "It is one of your devices and only missed the new sync key."
    asked.want == SyncAskWant.TAKE -> "That device will get this ledger, and the two will stay in sync."
    asked.want == SyncAskWant.MERGE -> "The entries of both devices will become one ledger."
    asked.replaces -> "The ledger on this device will be replaced with the one from there. A copy of it is saved first."
    else -> "This device will get the ledger from there, and the two will stay in sync."
}

@Composable
private fun ChoiceDialog(look: SyncAskLook, onChoose: (SyncAskWant) -> Unit, onCancel: () -> Unit) {
    val want = look.want
    AskDialog(
        title = "Connect to ${look.name}",
        buttons = {
            CancelButton(onCancel)
            if (want != null) Button(onClick = { onChoose(want) }) { LText("Connect") }
        },
    ) {
        if (want == null) {
            LText("Both devices have entries. Which ledger should they share?")
            Choice("Take the ledger from there", "It replaces the one on this device. A copy of yours is saved first.") {
                onChoose(SyncAskWant.TAKE)
            }
            Choice("Give mine", "It replaces the one on the other device. A copy is saved there first.") {
                onChoose(SyncAskWant.GIVE)
            }
            Choice(
                "Merge",
                if (look.canMerge) {
                    "Both devices get all entries."
                } else {
                    "Not possible: the devices use different base currencies."
                },
                enabled = look.canMerge,
            ) { onChoose(SyncAskWant.MERGE) }
        }
        if (look.leaves.isNotEmpty()) {
            if (want == null) LText("If you take the ledger or merge:")
            LeavesText(look.leaves)
        }
    }
}

@Composable
private fun Choice(label: String, explanation: String, enabled: Boolean = true, onClick: () -> Unit) {
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        OutlinedButton(onClick = onClick, enabled = enabled, modifier = Modifier.fillMaxWidth()) { LText(label) }
        LText(
            explanation,
            modifier = Modifier.padding(horizontal = 8.dp),
            style = MaterialTheme.typography.bodySmall,
            color = Ledgera.colors.muted,
        )
    }
}

@Composable
private fun LeavesText(names: List<String>) {
    LText(
        "This device will stop syncing with: ${names.joinToString(", ")}",
        style = MaterialTheme.typography.bodyMedium,
        color = Ledgera.colors.warning,
    )
}

@Composable
private fun PairingNumber(number: String) {
    Text(number, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Medium, fontSize = 32.sp)
}

@Composable
private fun CancelButton(onClick: () -> Unit) {
    TextButton(onClick = onClick) { LText("Cancel") }
}

/** Closes only by its buttons: a stray tap must not answer for the person. */
@Composable
private fun AskDialog(title: String, buttons: @Composable () -> Unit, content: @Composable () -> Unit) {
    AlertDialog(
        onDismissRequest = {},
        properties = DialogProperties(dismissOnBackPress = false, dismissOnClickOutside = false),
        title = { LText(title) },
        text = {
            Column(
                Modifier.width(420.dp).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) { content() }
        },
        confirmButton = buttons,
    )
}

@Composable
private fun ShortcutsAside() {
    val shortcuts = LocalShortcutController.current
    DisposableEffect(shortcuts) {
        shortcuts.openModal()
        onDispose { shortcuts.closeModal() }
    }
}
