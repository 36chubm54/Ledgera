package app.ledgera.shell

import app.ledgera.model.SyncStatus
import app.ledgera.settings.KEY_CHANGED_MESSAGE
import app.ledgera.settings.SyncUiState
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
            KEY_CHANGED_MESSAGE,
            notices.next(quiet.copy(replacedEdits = 3, groupKeyChanged = true)).single().text,
        )
        assertTrue(notices.next(quiet.copy(replacedEdits = 3, groupKeyChanged = true)).isEmpty())
    }

    @Test
    fun syncErrorsGoToTheTooltipOnly() {
        val status = SyncStatus(
            running = true, deviceId = "a", deviceName = "A", port = 1, paired = true, pairingOpen = false,
            pairingExpiresInSeconds = 0, discoveryActive = true, lastError = "x [sync:unreachable]",
        )
        val failing = SyncUiState(enabled = true, status = status)

        assertEquals(
            listOf("Waiting auto-payments: 1", "The device is not reachable"),
            trayTooltipLines(1, failing.trayError()),
        )
        assertEquals(false, failing.groupKeyChanged())
        assertTrue(failing.copy(status = status.copy(lastError = "x [sync:key_changed]")).groupKeyChanged())
        assertNull(failing.copy(enabled = false).trayError())
    }
}
