package app.ledgera.dashboard

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import app.ledgera.localization.LText
import app.ledgera.model.DashboardAsset
import app.ledgera.model.DashboardGoal
import app.ledgera.ui.CheckRow
import app.ledgera.shortcuts.confirmationKeyboardNavigation
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.Caption
import app.ledgera.ui.ConfirmDeleteDialog
import app.ledgera.ui.FormErrors
import app.ledgera.ui.LedgerDateField
import app.ledgera.theme.LedgeraDialogWidth
import app.ledgera.ui.dialogWidth
import app.ledgera.ui.formProperties
import app.ledgera.validation.DateValidation
import app.ledgera.validation.currentLedgerDate

/** The goals still being saved for that count this asset's money. */
internal fun goalsLosingProgress(asset: DashboardAsset, goals: List<DashboardGoal>): List<String> =
    if (asset.currentValue.minor <= 0) emptyList()
    else goals.filter { !it.isCompleted && asset.id in it.assetIds }.map { it.title }

/** The day from which an asset no longer counts: today, or an earlier one. */
private class LastDay {
    var text by mutableStateOf(DateValidation.formatYmd(currentLedgerDate()))
    val error get() = DateValidation.validateGuiNotFuture(text)
    val ymd get() = if (error == null) DateValidation.formatGuiDateToYmd(text) else null
}

@Composable
private fun LastDayField(day: LastDay) {
    LedgerDateField(
        value = day.text,
        onValueChange = { day.text = it },
        label = "Not counted from",
        modifier = Modifier.fillMaxWidth(),
        externalError = day.error,
    )
    Caption("The capital chart keeps the months before the month of this date.")
}

@Composable
private fun LosingProgress(goals: List<String>) {
    if (goals.isNotEmpty()) LText("Goals that will lose progress: ${goals.joinToString(", ")}")
}

@Composable
internal fun DeactivateAssetDialog(
    asset: DashboardAsset,
    goals: List<String>,
    onConfirm: (day: String) -> Unit,
    onCancel: () -> Unit,
    saving: Boolean = false,
    error: String? = null,
) {
    val day = remember { LastDay() }
    fun confirm() {
        day.ymd?.let(onConfirm)
    }
    fun cancel() {
        if (!saving) onCancel()
    }
    AlertDialog(
        onDismissRequest = ::cancel,
        properties = formProperties(day.text),
        title = { LText("Deactivate asset?") },
        text = {
            Column(
                Modifier.dialogWidth(LedgeraDialogWidth.confirm).confirmationKeyboardNavigation(::cancel, ::confirm),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field),
            ) {
                LText("\"${asset.name}\" will not count in net worth and goals until you activate it again.")
                LosingProgress(goals)
                LastDayField(day)
                FormErrors(error)
            }
        },
        confirmButton = { Button(onClick = ::confirm, enabled = day.ymd != null && !saving) { LText("Deactivate") } },
        dismissButton = { TextButton(onClick = ::cancel, enabled = !saving) { LText("Cancel") } },
    )
}

@Composable
internal fun DeleteAssetDialog(
    asset: DashboardAsset,
    goals: List<String>,
    onDelete: (day: String) -> Unit,
    onErase: () -> Unit,
    onCancel: () -> Unit,
    saving: Boolean = false,
    error: String? = null,
) {
    val day = remember { LastDay() }
    var erase by remember { mutableStateOf(false) }
    ConfirmDeleteDialog(
        title = "Delete asset?",
        message = "\"${asset.name}\" will no longer count in net worth and goals, on synced devices too. This cannot be undone.",
        submitting = saving,
        error = error,
        confirmEnabled = erase || day.ymd != null,
        onConfirm = { if (erase) onErase() else day.ymd?.let(onDelete) },
        onDismiss = onCancel,
        input = day.text to erase,
    ) {
        LosingProgress(goals)
        when {
            erase -> Caption("Its snapshots will be erased, and the past months of the capital chart will change.")
            // An inactive asset stopped counting when it was deactivated.
            asset.isActive -> LastDayField(day)
            else -> Caption("Its snapshots stay: the capital chart keeps the past months as they are.")
        }
        CheckRow("Erase it from the history too", erase) { erase = it }
    }
}
