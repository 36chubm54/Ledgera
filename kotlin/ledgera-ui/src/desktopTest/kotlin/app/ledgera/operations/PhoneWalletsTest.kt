package app.ledgera.operations

import app.ledgera.model.Money
import app.ledgera.model.WalletOption
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class PhoneWalletsTest {
    private fun wallet(id: Long, minor: Long, currency: String = "KZT", missing: List<String> = emptyList()) =
        WalletOption(id, "Wallet $id", "KZT", Money(minor, currency), missingRates = missing)

    @Test
    fun totalAddsDebtsToo() {
        assertEquals(Money(700, "KZT"), walletsTotal(listOf(wallet(1, 1000), wallet(2, -300))))
    }

    @Test
    fun walletWithoutRateIsLeftOut() {
        assertEquals(Money(1000, "KZT"), walletsTotal(listOf(wallet(1, 1000), wallet(2, 999, missing = listOf("USD")))))
    }

    @Test
    fun nothingToAddUp() {
        assertNull(walletsTotal(emptyList()))
        assertNull(walletsTotal(listOf(wallet(1, 5, missing = listOf("USD")))))
        assertNull(walletsTotal(listOf(wallet(1, 5), wallet(2, 5, "USD"))))
    }
}
