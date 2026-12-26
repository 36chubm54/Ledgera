package app.ledgera.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.PasswordVisualTransformation
import app.ledgera.localization.LText
import app.ledgera.shortcuts.focusOnOpen
import app.ledgera.shortcuts.formKeyboardNavigation
import app.ledgera.shortcuts.rememberInitialFocusRequester
import app.ledgera.shortcuts.shortcutTextInput
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.FormErrors
import app.ledgera.ui.dialogWidth

/** The rules for the password of a protected copy. */
internal object BackupPassword {
    const val MIN_LENGTH = 8

    /** Null when the password can be used. */
    fun problem(password: String, repeated: String): String? = when {
        password.length < MIN_LENGTH -> "The password needs at least 8 characters"
        password != repeated -> "The passwords are not the same"
        else -> null
    }

    /** A hint, not a rule: length counts most, a few repeated characters count little. */
    fun strength(password: String): String {
        val kinds = password.groupBy {
            when {
                it.isLowerCase() -> 0
                it.isDigit() -> 1
                it.isLetter() -> 2
                else -> 3
            }
        }.size
        val score = minOf(password.length, password.toSet().size * 2) + 2 * (kinds - 1)
        return when {
            score < 12 -> "Weak password: easy to guess"
            score < 18 -> "Fair password: a longer one is safer"
            else -> "Strong password"
        }
    }
}

/** What a new copy is to be: for an encrypted ledger protected unless the person chooses otherwise, for a plain one the other way round. */
internal class BackupExportForm(val encrypted: Boolean) {
    var protect by mutableStateOf(encrypted)
    var password by mutableStateOf("")
    var repeated by mutableStateOf("")

    /** Null when the copy can be made. */
    val problem: String? get() = if (protect) BackupPassword.problem(password, repeated) else null

    /** Null for an open copy. */
    val passwordToUse: String? get() = password.takeIf { protect }
}

/** [onExport] gets the password, or null for an open copy. */
@Composable
internal fun BackupExportDialog(encrypted: Boolean, onExport: (String?) -> Unit, onCancel: () -> Unit) {
    val form = remember { BackupExportForm(encrypted) }
    val export = { if (form.problem == null) onExport(form.passwordToUse) }
    AlertDialog(
        onDismissRequest = onCancel,
        title = { LText("Save a copy of the ledger") },
        text = {
            Column(
                Modifier.dialogWidth().verticalScroll(rememberScrollState()).formKeyboardNavigation(onCancel, export),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) { BackupExportFields(form) }
        },
        confirmButton = { Button(onClick = export, enabled = form.problem == null) { LText("Save a copy") } },
        dismissButton = { TextButton(onClick = onCancel) { LText("Cancel") } },
    )
}

@Composable
internal fun BackupExportFields(form: BackupExportForm) {
    if (form.encrypted) {
        ChoiceRow("Protected copy (.ledgera)", "Opens with the password below or with your recovery key.", form.protect) { form.protect = true }
        ChoiceRow("Open copy (JSON)", "For other programs. Not encrypted.", !form.protect) { form.protect = false }
    } else {
        CheckRow("Protect with a password", form.protect) { form.protect = it }
    }
    if (form.protect) {
        PasswordField("Password", form.password) { form.password = it }
        PasswordField("Repeat the password", form.repeated) { form.repeated = it }
        if (form.password.length >= BackupPassword.MIN_LENGTH) {
            LText(BackupPassword.strength(form.password), style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.muted)
        }
        val said = form.password.isNotEmpty() && (form.password.length < BackupPassword.MIN_LENGTH || form.repeated.isNotEmpty())
        FormErrors(form.problem.takeIf { said })
        if (!form.encrypted) {
            LText(
                "Without the password this copy cannot be opened: Ledgera does not keep it.",
                style = MaterialTheme.typography.bodySmall,
                color = Ledgera.colors.muted,
            )
        }
    } else {
        LText(
            "Anyone who gets this file can read the whole ledger.",
            style = MaterialTheme.typography.bodySmall,
            color = if (form.encrypted) Ledgera.colors.warning else Ledgera.colors.muted,
        )
    }
}

/** Opens a protected copy that this ledger's own key does not. */
@Composable
internal fun BackupSecretDialog(busy: Boolean, error: String?, onSubmit: (String) -> Unit, onCancel: () -> Unit) {
    var secret by remember { mutableStateOf("") }
    val initialFocus = rememberInitialFocusRequester()
    val submit = { if (!busy && secret.isNotBlank()) onSubmit(secret) }
    AlertDialog(
        onDismissRequest = { if (!busy) onCancel() },
        title = { LText("This backup is protected") },
        text = {
            Column(
                Modifier.dialogWidth().verticalScroll(rememberScrollState()).formKeyboardNavigation({ if (!busy) onCancel() }, submit),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
            ) {
                LText("Enter its password, or the recovery key the ledger had when the copy was made.")
                PasswordField("Password or recovery key", secret, readOnly = busy, modifier = Modifier.focusOnOpen(initialFocus)) { secret = it }
                FormErrors(error)
            }
        },
        confirmButton = {
            Button(onClick = submit, enabled = !busy && secret.isNotBlank()) { LText(if (busy) "Checking…" else "Open the copy") }
        },
        dismissButton = { TextButton(onClick = onCancel, enabled = !busy) { LText("Cancel") } },
    )
}

@Composable
internal fun PasswordField(
    label: String,
    value: String,
    modifier: Modifier = Modifier,
    readOnly: Boolean = false,
    onChange: (String) -> Unit,
) {
    OutlinedTextField(
        value,
        onChange,
        label = { LText(label) },
        singleLine = true,
        // Not disabled: that would take the focus away before the next try.
        readOnly = readOnly,
        visualTransformation = PasswordVisualTransformation(),
        modifier = modifier.fillMaxWidth().shortcutTextInput(),
    )
}

@Composable
internal fun CheckRow(label: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().toggleable(checked, role = Role.Checkbox, onValueChange = onChange),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
    ) {
        Checkbox(checked = checked, onCheckedChange = null)
        LText(label)
    }
}

/** One of several ways to go on, with a line on what it means. */
@Composable
internal fun ChoiceRow(title: String, description: String, selected: Boolean, onSelect: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().selectable(selected, role = Role.RadioButton, onClick = onSelect),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
    ) {
        RadioButton(selected, onClick = null)
        Column(Modifier.weight(1f)) {
            LText(title)
            LText(description, style = MaterialTheme.typography.bodySmall, color = Ledgera.colors.muted)
        }
    }
}
