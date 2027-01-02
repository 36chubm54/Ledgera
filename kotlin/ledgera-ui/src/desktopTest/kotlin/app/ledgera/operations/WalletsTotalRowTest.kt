package app.ledgera.operations

import app.ledgera.localization.regionAmount
import app.ledgera.model.Money
import app.ledgera.model.WalletOption
import app.ledgera.ui.inFormScene
import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class WalletsTotalRowTest {
    private fun wallet(id: Long, minor: Long, missing: List<String> = emptyList()) =
        WalletOption(id, "Wallet $id", "KZT", Money(minor, "KZT"), missingRates = missing)

    private fun card(vararg wallets: WalletOption, check: app.ledgera.ui.FormScene.() -> Unit) =
        inFormScene({ WalletBalancesCard(wallets.toList(), emptyMap(), loading = false) }, check = check)

    @Test
    fun theWalletsOfAComputerAreAddedUp() = card(wallet(1, 100_000), wallet(2, 23_450)) {
        assertTrue(shows("Total balance"))
        assertTrue(shows("${Money(123_450, "KZT").regionAmount()} KZT"))
    }

    @Test
    fun oneWalletIsItsOwnTotal() = card(wallet(1, 100_000)) { assertFalse(shows("Total balance")) }

    @Test
    fun theTotalSaysWhatItLeavesOut() = card(wallet(1, 100_000), wallet(2, 0), wallet(3, 500, listOf("USD"))) {
        assertTrue(shows("Total balance"))
        assertTrue(boundsOf("No rate: USD").top < boundsOf("Wallet 1").top)
    }

    @Test
    fun aWalletInAnotherCurrencyShowsItsOwnMoneyToo() {
        val dollars = wallet(2, 500_000).copy(currency = "USD", ownBalance = Money(1_000, "USD"))
        card(wallet(1, 100_000), dollars) {
            assertTrue(boundsOf("${Money(1_000, "USD").regionAmount()} USD").top < boundsOf("${Money(500_000, "KZT").regionAmount()} KZT").top)
        }
        card(dollars.copy(missingRates = listOf("USD"))) {
            assertTrue(shows("${Money(1_000, "USD").regionAmount()} USD"))
            assertTrue(shows("No rate: USD"))
        }
    }
}
