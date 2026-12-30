package app.ledgera.shell

import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncStatus
import app.ledgera.settings.SyncUiState
import app.ledgera.settings.syncErrorText
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class TrayNoticesTest {
    private val hidden = TraySnapshot(
        hidden = true,
        today = "2026-12-23",
        hour = 10,
        waitingPayments = 2,
        paymentsRemindedOn = "2026-12-22",
        replacedEdits = 0,
        groupKeyChanged = false,
    )

    @Test
    fun paymentsAreAnnouncedOnceADayFromNine() {
        val notices = TrayNotices()

        assertTrue(notices.next(hidden.copy(hour = 8)).isEmpty())
        assertEquals(
            listOf(TrayNotice("Auto-payments are waiting", "Waiting auto-payments: 2")),
            notices.next(hidden.copy(hour = 9)),
        )
        assertTrue(notices.next(hidden.copy(hour = 10, waitingPayments = 3)).isEmpty())
        assertEquals(1, notices.next(hidden.copy(today = "2026-12-24")).size)
    }

    @Test
    fun paymentsStaySilentWhenShownTodayOrNothingWaits() {
        assertTrue(TrayNotices().next(hidden.copy(paymentsRemindedOn = "2026-12-23")).isEmpty())
        assertTrue(TrayNotices().next(hidden.copy(waitingPayments = 0)).isEmpty())
        assertTrue(TrayNotices().next(hidden.copy(hidden = false)).isEmpty())
    }

    @Test
    fun syncRequestsAreAnnouncedOnceAndNotWhenSeenInTheWindow() {
        val quiet = hidden.copy(waitingPayments = 0)
        val notices = TrayNotices()

        notices.next(quiet.copy(hidden = false, replacedEdits = 2))
        assertTrue(notices.next(quiet.copy(replacedEdits = 2)).isEmpty())
        assertEquals(1, notices.next(quiet.copy(replacedEdits = 3)).size)
        assertTrue(notices.next(quiet.copy(replacedEdits = 3)).isEmpty())
        assertEquals(
            syncErrorText(SyncErrorCode.KEY_CHANGED),
            notices.next(quiet.copy(replacedEdits = 3, groupKeyChanged = true)).single().text,
        )
        assertTrue(notices.next(quiet.copy(replacedEdits = 3, groupKeyChanged = true)).isEmpty())
        // Another problem in between does not make the same key news again; a new change is.
        assertTrue(notices.next(quiet.copy(replacedEdits = 3, groupKeyChanged = null)).isEmpty())
        assertTrue(notices.next(quiet.copy(replacedEdits = 3, groupKeyChanged = true)).isEmpty())
        assertTrue(notices.next(quiet.copy(replacedEdits = 3, groupKeyChanged = false)).isEmpty())
        assertEquals(1, notices.next(quiet.copy(replacedEdits = 3, groupKeyChanged = true)).size)
    }

    @Test
    fun aPhoneRemembersBetweenRoundsWhatItAnnounced() {
        val first = TrayNotices()
        assertEquals(3, first.next(hidden.copy(replacedEdits = 2, groupKeyChanged = true)).size)

        val second = TrayNotices(first.known)
        // Sync has not started yet in the new process: nothing is known, so nothing is forgotten.
        assertTrue(second.next(hidden.copy(replacedEdits = null, groupKeyChanged = null)).isEmpty())
        assertTrue(second.next(hidden.copy(replacedEdits = 2, groupKeyChanged = true)).isEmpty())
        assertEquals(1, second.next(hidden.copy(replacedEdits = 3, groupKeyChanged = true)).size)
        assertEquals(1, second.next(hidden.copy(today = "2026-12-24", replacedEdits = 3, groupKeyChanged = true)).size)
    }

    @Test
    fun syncErrorsGoToTheTooltipOnly() {
        val status = SyncStatus(
            running = true, deviceId = "a", deviceName = "A", port = 1, paired = true, pairingOpen = false,
            pairingExpiresInSeconds = 0, discoveryActive = true, lastError = SyncErrorCode.UNREACHABLE,
        )
        val failing = SyncUiState(enabled = true, status = status)

        assertEquals(
            listOf("Waiting auto-payments: 1", "The device is not reachable"),
            trayTooltipLines(1, failing.trayError()),
        )
        assertNull(failing.groupKeyChanged())
        assertEquals(false, failing.copy(status = status.copy(lastError = null)).groupKeyChanged())
        // Also while the card shows the error of something the person just did.
        val changed = failing.copy(status = status.copy(lastError = SyncErrorCode.KEY_CHANGED), error = "Wrong pairing code")
        assertEquals(true, changed.groupKeyChanged())
        assertNull(failing.copy(enabled = false).trayError())
    }
}
