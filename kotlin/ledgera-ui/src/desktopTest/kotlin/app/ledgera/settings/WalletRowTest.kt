package app.ledgera.settings

import androidx.compose.ui.unit.dp
import app.ledgera.model.Money
import app.ledgera.model.WalletSettingsItem
import app.ledgera.localization.regionAmount
import app.ledgera.ui.inFormScene
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class WalletRowTest {
    private val travel = WalletSettingsItem(
        id = 2,
        name = "Travel",
        currency = "EUR",
        initialBalance = Money(65_000, "EUR"),
        balance = Money(13_631_520, "KZT"),
        system = false,
        allowNegative = false,
        active = true,
        ownBalance = Money(24_342, "EUR"),
    )

    @Test
    fun aWalletInAnotherCurrencyShowsItsOwnBalanceOverTheBaseOne() = inFormScene({ WalletRow(travel, {}, {}) }) {
        assertTrue(boundsOf("243,42 EUR").bottom <= boundsOf("${travel.balance.regionAmount()} KZT").top + 1f)
    }

    @Test
    fun withoutARateTheOwnBalanceIsStillThere() =
        inFormScene({ WalletRow(travel.copy(missingRates = listOf("EUR")), {}, {}) }) {
            assertTrue(shows("243,42 EUR"))
            assertTrue(shows("No rate: EUR"))
            assertFalse(shows("KZT"))
        }

    @Test
    fun themesStandTwoToALineOnAPhone() {
        assertEquals((380.dp - 16.dp) / 2, themeCardWidth(380.dp))
        assertEquals(208.dp, themeCardWidth(900.dp))
    }
}
