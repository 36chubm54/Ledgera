package app.ledgera.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import app.ledgera.bridge.SettingsEngine
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.ui.FormErrors
import app.ledgera.ui.dialogWidth
import app.ledgera.validation.CurrencyValidation
import app.ledgera.validation.MoneyValidation
import kotlinx.coroutines.launch

/** What the first launch of a new ledger asks for before anything is recorded. */
data class InitialSetupInput(
    val baseCurrency: String,
    val walletName: String,
    val initialBalance: String,
)

internal object InitialSetupValidation {
    /** Quick picks, as in the legacy first-run wizard; any other three-letter code can be typed. */
    val QUICK_CURRENCIES: List<String> = listOf("KZT", "USD", "EUR", "RUB")

    /** Quick picks with the region's currency first when it is not one of them. */
    fun quickCurrencies(suggested: String?): List<String> {
        val normalized = suggested?.let(CurrencyValidation::normalizeCurrencyCode)
            ?.takeIf(CurrencyValidation::isValidCurrencyCode)
        return if (normalized == null || normalized in QUICK_CURRENCIES) {
            QUICK_CURRENCIES
        } else {
            listOf(normalized) + QUICK_CURRENCIES
        }
    }

    /** The default base currency: the region's when it is known, KZT otherwise (legacy default). */
    fun defaultCurrency(suggested: String?): String =
        suggested?.let(CurrencyValidation::normalizeCurrencyCode)
            ?.takeIf(CurrencyValidation::isValidCurrencyCode)
            ?: "KZT"

    fun validate(input: InitialSetupInput): String? = when {
        !CurrencyValidation.isValidCurrencyCode(input.baseCurrency) -> "Currency code must contain 3 letters"
        input.walletName.isBlank() -> "Enter a wallet name"
        input.walletName.trim().length > 100 -> "Wallet name must be 100 characters or fewer"
        !MoneyValidation.isNonNegativeMoneyAmount(input.initialBalance.ifBlank { "0" }) ->
            "Enter a valid non-negative number"
        else -> null
    }

    /** The values sent to the engine; call only after [validate] returned null. */
    fun canonical(input: InitialSetupInput): InitialSetupInput = InitialSetupInput(
        baseCurrency = CurrencyValidation.normalizeCurrencyCode(input.baseCurrency),
        walletName = input.walletName.trim(),
        initialBalance = MoneyValidation.normalizeDecimalText(input.initialBalance.ifBlank { "0" })
            .removePrefix("+"),
    )
}

/**
 * First launch of a new ledger: the base currency (it cannot change once data exists), then the
 * system wallet's name and starting balance in that currency. The dialog cannot be dismissed.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun InitialSetupDialog(
    engine: SettingsEngine,
    suggestedCurrency: String?,
    onCompleted: (baseCurrency: String) -> Unit,
) {
    val localization = LocalAppLocalization.current
    val quickCurrencies = remember(suggestedCurrency) { InitialSetupValidation.quickCurrencies(suggestedCurrency) }
    var currency by remember(suggestedCurrency) { mutableStateOf(InitialSetupValidation.defaultCurrency(suggestedCurrency)) }
    // The catalog may still be loading when the dialog first composes, so the default name
    // follows the current translation until the user types their own.
    var customName by remember { mutableStateOf<String?>(null) }
    val name = customName ?: localization.text("Main Wallet")
    var balance by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var submitting by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    AlertDialog(
        onDismissRequest = {},
        title = { LText("Welcome to Ledgera") },
        text = {
            Column(
                modifier = Modifier.dialogWidth(),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field),
            ) {
                LText("Choose the base currency of this ledger. All totals are kept in it, and it cannot be changed after the first entry.")
                FlowRow(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
                    quickCurrencies.forEach { code ->
                        FilterChip(
                            selected = CurrencyValidation.normalizeCurrencyCode(currency) == code,
                            onClick = { currency = code; error = null },
                            label = { Text(code) },
                        )
                    }
                }
                OutlinedTextField(
                    value = currency,
                    onValueChange = { currency = it.filter(Char::isLetter).uppercase().take(3); error = null },
                    label = { LText("Base currency") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    isError = error != null && !CurrencyValidation.isValidCurrencyCode(currency),
                )
                LText(
                    "Enter the starting balance for the system wallet.",
                    style = MaterialTheme.typography.bodySmall,
                )
                OutlinedTextField(
                    value = name,
                    onValueChange = { customName = it; error = null },
                    label = { LText("Wallet name") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    isError = error != null && name.isBlank(),
                )
                OutlinedTextField(
                    value = balance,
                    onValueChange = { balance = it; error = null },
                    label = { LText("Balance") },
                    suffix = { Text(CurrencyValidation.normalizeCurrencyCode(currency)) },
                    placeholder = { Text("0") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    isError = error != null,
                )
                FormErrors(error)
            }
        },
        confirmButton = {
            Button(
                enabled = !submitting,
                onClick = {
                    val input = InitialSetupInput(currency, name, balance)
                    InitialSetupValidation.validate(input)?.let {
                        error = it
                        return@Button
                    }
                    val canonical = InitialSetupValidation.canonical(input)
                    submitting = true
                    scope.launch {
                        runCatching { engine.completeInitialSetup(canonical) }
                            .onSuccess { onCompleted(canonical.baseCurrency) }
                            .onFailure { failure ->
                                submitting = false
                                error = failure.message ?: "Unable to save balance"
                            }
                    }
                },
            ) { LText("Continue") }
        },
    )
}
