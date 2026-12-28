package app.ledgera.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import app.ledgera.localization.LErrorText
import app.ledgera.localization.LocalAppLocalization

/** What is wrong with a row of an imported file; a row whose reason has no translation is still named. */
@Composable
fun LImportRowError(error: String) {
    val known = LocalAppLocalization.current.knowsReason(error)
    val row = error.substringBefore(':').substringAfter("row ", "").toIntOrNull()
    LErrorText(if (known || row == null) error else "Row $row could not be read\n$error", color = MaterialTheme.colorScheme.error)
}
