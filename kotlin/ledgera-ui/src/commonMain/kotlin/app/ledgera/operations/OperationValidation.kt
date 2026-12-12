package app.ledgera.operations

import app.ledgera.model.WalletOption
import app.ledgera.validation.CurrencyValidation
import app.ledgera.validation.DateValidation
import app.ledgera.validation.MoneyValidation
import app.ledgera.validation.TagValidation

internal object OperationValidation {
    fun validateFields(
        type: String,
        date: String,
        walletId: Long,
        amountOriginal: String,
        currency: String,
        category: String,
        tagsText: String,
        baseCurrency: String? = null,
    ): String? {
        val normalizedType = type.trim().lowercase()
        val dateError = if (date.isBlank()) null else DateValidation.validateDmyNotFuture(date)
        val amountError = if (amountOriginal.isBlank()) null else MoneyValidation.validatePositiveAmount(amountOriginal)
        val currencyError = CurrencyValidation.validateSupportedCurrency(currency)
        val tagError = TagValidation.validateTagText(tagsText)
        return when {
            normalizedType != "income" && normalizedType != "expense" -> "Only income and expense are supported"
            date.isBlank() -> "Date is required"
            dateError != null -> dateError
            walletId <= 0 -> "Wallet is required"
            amountOriginal.isBlank() -> "Amount is required"
            amountError != null -> amountError
            currencyError != null -> currencyError
            category.isBlank() -> "Category is required"
            tagError != null -> tagError
            else -> null
        }
    }

    fun normalizeCurrency(value: String): String =
        CurrencyValidation.normalizeCurrencyCode(value)

    fun parseTags(value: String): List<String> =
        TagValidation.parseTagText(value)

    fun validateTransferFields(
        fromWalletId: Long,
        toWalletId: Long,
        date: String,
        amount: String,
        currency: String,
        commissionAmount: String,
        commissionCurrency: String,
        baseCurrency: String,
        wallets: List<WalletOption> = emptyList(),
    ): String? {
        // Rust requires the transfer and its commission in the wallets' own currency;
        // the base currency is only the fallback while wallets are not loaded.
        val sourceCurrency = wallets.firstOrNull { it.id == fromWalletId }?.currency?.trim()?.uppercase()
        val targetCurrency = wallets.firstOrNull { it.id == toWalletId }?.currency?.trim()?.uppercase()
        val normalizedCommission = commissionAmount.ifBlank { "0" }
        val normalizedCommissionCurrency = commissionCurrency.ifBlank { sourceCurrency ?: baseCurrency }
        val dateError = if (date.isBlank()) null else DateValidation.validateDmyNotFuture(date)
        val amountError = if (amount.isBlank()) null else MoneyValidation.validatePositiveAmount(amount)
        val commissionError = MoneyValidation.validateNonNegativeAmount(normalizedCommission)
        val currencyError = CurrencyValidation.validateSupportedCurrency(currency)
        val commissionCurrencyError =
            CurrencyValidation.validateSupportedCurrency(normalizedCommissionCurrency)
        val walletCurrencyError = when {
            sourceCurrency != null && targetCurrency != null && sourceCurrency != targetCurrency ->
                "Wallet currencies differ; use a currency transfer"
            sourceCurrency != null -> validateTransferWalletCurrency(currency, sourceCurrency)
            else -> validateTransferBaseCurrencyOnly(currency, baseCurrency)
        }
        val commissionWalletCurrencyError = if (sourceCurrency != null) {
            if (normalizedCommissionCurrency.trim().uppercase() == sourceCurrency) {
                null
            } else {
                "Commission currency must match the source wallet"
            }
        } else {
            validateTransferBaseCurrencyOnly(normalizedCommissionCurrency, baseCurrency)
        }
        return when {
            fromWalletId <= 0 -> "Source wallet is required"
            toWalletId <= 0 -> "Target wallet is required"
            fromWalletId == toWalletId -> "Transfer wallets must be different"
            date.isBlank() -> "Date is required"
            dateError != null -> dateError
            amount.isBlank() -> "Amount is required"
            amountError != null -> amountError
            currencyError != null -> currencyError
            walletCurrencyError != null -> walletCurrencyError
            commissionError != null -> commissionError
            commissionCurrencyError != null -> commissionCurrencyError
            commissionWalletCurrencyError != null -> commissionWalletCurrencyError
            else -> null
        }
    }

    private fun validateTransferWalletCurrency(currency: String, walletCurrency: String): String? =
        if (currency.trim().uppercase() == walletCurrency) {
            null
        } else {
            "Transfer currency must match the wallet currency ($walletCurrency)"
        }

    private fun validateTransferBaseCurrencyOnly(currency: String, baseCurrency: String): String? {
        // Never guess the base currency: a hard-coded fallback would reject or accept the wrong code.
        val normalizedBase = baseCurrency.trim().uppercase().ifEmpty { return "Base currency is not loaded yet" }
        val normalizedCurrency = currency.trim().uppercase()
        return if (normalizedCurrency == normalizedBase) {
            null
        } else {
            "Transfer flow currently supports base-currency transfers only ($normalizedBase)"
        }
    }
}
