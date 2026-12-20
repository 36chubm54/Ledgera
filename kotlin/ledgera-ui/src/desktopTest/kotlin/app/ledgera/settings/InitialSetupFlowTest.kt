package app.ledgera.settings

import app.ledgera.settings.InitialSetupStep.ACCOUNT
import app.ledgera.settings.InitialSetupStep.DONE
import app.ledgera.settings.InitialSetupStep.LEDGER
import app.ledgera.settings.InitialSetupStep.SYNC
import app.ledgera.settings.InitialSetupStep.WELCOME
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class InitialSetupFlowTest {
    @Test
    fun walksEveryPageOfANewLedgerInOrder() {
        assertEquals(listOf(WELCOME, ACCOUNT, LEDGER, SYNC, DONE), InitialSetupFlow.steps(ledgerReady = false))
        assertEquals(ACCOUNT, InitialSetupFlow.next(WELCOME, ledgerReady = false))
        assertEquals(LEDGER, InitialSetupFlow.next(ACCOUNT, ledgerReady = false))
        assertEquals(SYNC, InitialSetupFlow.next(LEDGER, ledgerReady = false))
        assertEquals(DONE, InitialSetupFlow.next(SYNC, ledgerReady = false))
        assertNull(InitialSetupFlow.next(DONE, ledgerReady = false))
        assertNull(InitialSetupFlow.previous(WELCOME, ledgerReady = false))
        assertEquals(LEDGER, InitialSetupFlow.previous(SYNC, ledgerReady = false))
        assertEquals(1 to 5, InitialSetupFlow.position(WELCOME, ledgerReady = false))
        assertEquals(5 to 5, InitialSetupFlow.position(DONE, ledgerReady = false))
    }

    @Test
    fun skipsTheLedgerPageOnceDataArrived() {
        assertEquals(listOf(WELCOME, ACCOUNT, SYNC, DONE), InitialSetupFlow.steps(ledgerReady = true))
        assertEquals(SYNC, InitialSetupFlow.next(ACCOUNT, ledgerReady = true))
        assertEquals(ACCOUNT, InitialSetupFlow.previous(SYNC, ledgerReady = true))
        assertEquals(3 to 4, InitialSetupFlow.position(SYNC, ledgerReady = true))
        // Restored from a backup while on the ledger page: move on from where that page stood.
        assertEquals(SYNC, InitialSetupFlow.next(LEDGER, ledgerReady = true))
        assertEquals(ACCOUNT, InitialSetupFlow.previous(LEDGER, ledgerReady = true))
    }
}
