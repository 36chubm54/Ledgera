package app.ledgera.operations

import app.ledgera.ui.inFormScene
import kotlin.test.Test
import kotlin.test.assertEquals

class WalletsWhileReadTest {
    @Test
    fun theCardsSayThereAreNoWalletsOnlyOnceTheyAreRead() = listOf(true, false).forEach { loading ->
        inFormScene({ PhoneWalletsCard(emptyList(), emptyMap(), open = false, loading = loading) {} }) {
            assertEquals(!loading, shows("No wallets found"))
        }
        inFormScene({ WalletBalancesCard(emptyList(), emptyMap(), loading) }) {
            assertEquals(!loading, shows("No wallets found"))
        }
    }
}
