package app.ledgera.shell

import app.ledgera.model.SyncErrorCode
import app.ledgera.settings.KEY_LOST_MESSAGE
import app.ledgera.settings.SyncUiState
import app.ledgera.settings.syncErrorText

/** Reminders about auto-payments wait until this hour. */
internal const val TRAY_REMINDER_HOUR = 9

/** A notification of the tray icon, or of a phone; both texts are catalog keys. */
data class TrayNotice(val title: String, val text: String)

/** What the notifications depend on, read once a minute and on every change. */
data class TraySnapshot(
    val hidden: Boolean,
    val today: String,
    val hour: Int,
    val waitingPayments: Int,
    /** The day the list of waiting auto-payments was last shown. */
    val paymentsRemindedOn: String,
    /** Null while sync does not run: the edits wait in the ledger all the same. */
    val replacedEdits: Long?,
    /** Null while another problem hides whether it still is so. */
    val groupKeyChanged: Boolean?,
    /** A new version waits and has not been announced yet. */
    val newVersion: String? = null,
)

/** What was announced or seen already. A phone keeps it between its rounds in the background, a new process each. */
data class KnownNotices(val paymentsOn: String? = null, val replacedEdits: Long = 0, val keyChange: Boolean = false)

/**
 * Decides what is worth a notification while the window is in the tray, or the app of a phone in the background: waiting
 * auto-payments, once a day, and sync requests that need an answer, once each.
 * Everything seen in the open window counts as known.
 */
class TrayNotices(known: KnownNotices = KnownNotices()) {
    var known: KnownNotices = known
        private set

    fun next(now: TraySnapshot): List<TrayNotice> {
        val notices = buildList {
            if (!now.hidden) return@buildList
            if (now.hour >= TRAY_REMINDER_HOUR && now.waitingPayments > 0 &&
                now.paymentsRemindedOn != now.today && known.paymentsOn != now.today
            ) {
                known = known.copy(paymentsOn = now.today)
                add(TrayNotice("Auto-payments are waiting", "Waiting auto-payments: ${now.waitingPayments}"))
            }
            if (now.replacedEdits != null && now.replacedEdits > known.replacedEdits) {
                add(TrayNotice("Sync needs your answer", "Another device replaced your edits. Keep or restore them in Settings"))
            }
            if (now.groupKeyChanged == true && !known.keyChange) {
                add(TrayNotice("Sync needs your answer", syncErrorText(SyncErrorCode.KEY_CHANGED)))
            }
            if (now.newVersion != null) {
                add(TrayNotice("Update available", "Version ${now.newVersion} is ready. Open Settings to install it"))
            }
        }
        known = known.copy(
            replacedEdits = now.replacedEdits ?: known.replacedEdits,
            keyChange = now.groupKeyChanged ?: known.keyChange,
        )
        return notices
    }
}

/** The error the sync card shows, or null. */
internal fun SyncUiState.trayError(): String? =
    if (enabled) error ?: KEY_LOST_MESSAGE.takeIf { keyLost } ?: status?.lastError?.let(::syncErrorText) else null

/** Whether the group moved to a key this device lacks; null while the last exchange says nothing about it. */
internal fun SyncUiState.groupKeyChanged(): Boolean? = when {
    !enabled -> false
    status == null -> null
    status.lastError == null -> false
    status.lastError == SyncErrorCode.KEY_CHANGED -> true
    else -> null
}

/** Lines of the icon's tooltip under the app name; catalog keys. */
internal fun trayTooltipLines(waitingPayments: Int, syncError: String?): List<String> = buildList {
    if (waitingPayments > 0) add("Waiting auto-payments: $waitingPayments")
    if (syncError != null) add(syncError)
}
