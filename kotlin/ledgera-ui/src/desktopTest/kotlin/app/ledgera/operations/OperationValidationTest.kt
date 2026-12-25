package app.ledgera.operations

import app.ledgera.model.WalletOption
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class OperationValidationTest {
    private val usdWallets = listOf(
        WalletOption(id = 1, name = "Cash", currency = "KZT"),
        WalletOption(id = 2, name = "Dollars", currency = "USD"),
        WalletOption(id = 3, name = "Savings", currency = "USD"),
    )

    private fun validate(
        from: Long,
        to: Long,
        currency: String,
        commissionCurrency: String = "",
        wallets: List<WalletOption> = usdWallets,
    ): String? = OperationValidation.validateTransferFields(
        fromWalletId = from,
        toWalletId = to,
        date = "01.01.2026",
        amount = "10",
        currency = currency,
        commissionAmount = "0",
        commissionCurrency = commissionCurrency,
        baseCurrency = "KZT",
        wallets = wallets,
    )

    @Test
    fun transferBetweenNonBaseWalletsIsValidInTheirCurrency() {
        assertNull(validate(from = 2, to = 3, currency = "USD"))
    }

    @Test
    fun transferMustUseTheWalletCurrency() {
        assertEquals(
            "Transfer currency must match the wallet currency (USD)",
            validate(from = 2, to = 3, currency = "KZT"),
        )
        assertEquals(
            "Commission currency must match the source wallet",
            validate(from = 2, to = 3, currency = "USD", commissionCurrency = "KZT"),
        )
    }

    @Test
    fun walletsInDifferentCurrenciesNeedACurrencyTransfer() {
        assertEquals(
            "Wallet currencies differ; use a currency transfer",
            validate(from = 1, to = 2, currency = "KZT"),
        )
    }

    @Test
    fun withoutLoadedWalletsTheBaseCurrencyRuleApplies() {
        assertEquals(
            "Transfer flow currently supports base-currency transfers only (KZT)",
            validate(from = 2, to = 3, currency = "USD", wallets = emptyList()),
        )
    }
}
