package app.ledgera.settings

import app.ledgera.ui.AmountKeyboard
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import app.ledgera.localization.LText
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.validation.CurrencyValidation
import app.ledgera.validation.MoneyValidation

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
 * The ledger page of the first-launch wizard: the base currency (it cannot change once data
 * exists), then the system wallet's name and starting balance in that currency. Stateless: the
 * wizard keeps the values so they survive moving back and forth between pages.
 */
@Composable
internal fun LedgerSetupFields(
    quickCurrencies: List<String>,
    currency: String,
    onCurrencyChange: (String) -> Unit,
    walletName: String,
    onWalletNameChange: (String) -> Unit,
    balance: String,
    onBalanceChange: (String) -> Unit,
    showErrors: Boolean,
) {
    Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field)) {
        BaseCurrencyFields(quickCurrencies, currency, onCurrencyChange, showErrors)
        LText(
            "Enter the starting balance for the system wallet",
            style = MaterialTheme.typography.bodySmall,
        )
        OutlinedTextField(
            value = walletName,
            onValueChange = onWalletNameChange,
            label = { LText("Wallet name") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
            isError = showErrors && walletName.isBlank(),
        )
        OutlinedTextField(
            value = balance,
            onValueChange = onBalanceChange,
            label = { LText("Balance") },
            keyboardOptions = AmountKeyboard,
            suffix = { Text(CurrencyValidation.normalizeCurrencyCode(currency)) },
            placeholder = { Text("0") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
            isError = showErrors && !MoneyValidation.isNonNegativeMoneyAmount(balance.ifBlank { "0" }),
        )
    }
}

/** The currency of a new ledger, picked or typed. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun BaseCurrencyFields(
    quickCurrencies: List<String>,
    currency: String,
    onCurrencyChange: (String) -> Unit,
    showErrors: Boolean,
) {
    Column(verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.field)) {
        LText("Choose the base currency of this ledger. All totals are kept in it, and it cannot be changed after the first entry.")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm)) {
            quickCurrencies.forEach { code ->
                FilterChip(
                    selected = CurrencyValidation.normalizeCurrencyCode(currency) == code,
                    onClick = { onCurrencyChange(code) },
                    label = { Text(code) },
                )
            }
        }
        OutlinedTextField(
            value = currency,
            onValueChange = { onCurrencyChange(it.filter(Char::isLetter).uppercase().take(3)) },
            label = { LText("Base currency") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
            isError = showErrors && !CurrencyValidation.isValidCurrencyCode(currency),
        )
    }
}
