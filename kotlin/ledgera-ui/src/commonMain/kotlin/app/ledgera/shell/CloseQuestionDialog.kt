package app.ledgera.shell

import androidx.compose.foundation.layout.Column
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import app.ledgera.localization.LText
import app.ledgera.shortcuts.DialogShortcutMarker
import app.ledgera.shortcuts.confirmationKeyboardNavigation
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.ui.DestructiveButton
import app.ledgera.ui.dialogWidth

/** The question the window asks before it hides or closes; Escape leaves everything as it was. */
@Composable
internal fun CloseQuestionDialog(question: CloseQuestion, model: WindowTrayModel) {
    DialogShortcutMarker()
    when (question) {
        CloseQuestion.HideOrExit -> AlertDialog(
            onDismissRequest = model::dismissQuestion,
            title = { LText("Keep Ledgera running in the tray?") },
            text = {
                Column(
                    Modifier.dialogWidth(LedgeraDialogWidth.confirm)
                        .confirmationKeyboardNavigation(model::dismissQuestion) { model.answerFirstClose(hide = true) },
                ) {
                    LText(
                        "In the tray it keeps syncing and reminds you about auto-payments. You can change this later in Settings.",
                    )
                }
            },
            confirmButton = {
                Button(onClick = { model.answerFirstClose(hide = true) }) { LText("Hide to tray") }
            },
            dismissButton = {
                TextButton(onClick = { model.answerFirstClose(hide = false) }) { LText("Close the app") }
            },
        )
        CloseQuestion.UnsavedInput -> AlertDialog(
            onDismissRequest = model::dismissQuestion,
            title = { LText("Close Ledgera?") },
            text = {
                Column(
                    // Enter goes back to the form: only a click may throw the input away.
                    Modifier.dialogWidth(LedgeraDialogWidth.confirm)
                        .confirmationKeyboardNavigation(model::dismissQuestion, model::dismissQuestion),
                ) {
                    LText("What you entered in the open window is not saved and will be lost.")
                }
            },
            confirmButton = { DestructiveButton(onClick = model::confirmExit, label = "Close the app") },
            dismissButton = { TextButton(onClick = model::dismissQuestion) { LText("Back to the form") } },
        )
    }
}
