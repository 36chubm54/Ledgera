package app.ledgera.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.window.DialogProperties
import app.ledgera.localization.LText
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.Caption

/** Asked once, on the first start of a phone, before the system asks in its own words. */
@Composable
fun NotificationsQuestion(onAnswer: (allow: Boolean) -> Unit) {
    AlertDialog(
        onDismissRequest = { onAnswer(false) },
        // A touch beside it is no answer.
        properties = DialogProperties(dismissOnClickOutside = false),
        title = { LText("Allow notifications?") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                LText("Ledgera will tell you about auto-payments that are waiting and about sync when it needs your answer.")
                Caption("You can change this later in Settings, General.")
            }
        },
        confirmButton = { Button(onClick = { onAnswer(true) }) { LText("Allow") } },
        dismissButton = { TextButton(onClick = { onAnswer(false) }) { LText("Not now") } },
    )
}
