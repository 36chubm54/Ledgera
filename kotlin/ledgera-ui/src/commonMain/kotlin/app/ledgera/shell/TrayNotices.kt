package app.ledgera.shell

import app.ledgera.settings.KEY_CHANGED_MESSAGE
import app.ledgera.settings.KEY_LOST_MESSAGE
import app.ledgera.settings.SyncUiState
import app.ledgera.settings.friendlySyncError

/** Reminders about auto-payments wait until this hour. */
internal const val TRAY_REMINDER_HOUR = 9

/** A notification from the tray icon; both texts are catalog keys. */
data class TrayNotice(val title: String, val text: String)

/** What the notifications depend on, read once a minute and on every change. */
data class TraySnapshot(
    val hidden: Boolean,
    val today: String,
    val hour: Int,
    val waitingPayments: Int,
    /** The day the list of waiting auto-payments was last shown. */
    val paymentsRemindedOn: String,
    val replacedEdits: Long,
    val groupKeyChanged: Boolean,
    /** A new version waits and has not been announced yet. */
    val newVersion: String? = null,
)

/**
 * Decides what is worth a notification while the window is in the tray: waiting
 * auto-payments, once a day, and sync requests that need an answer, once each.
 * Everything seen in the open window counts as known.
 */
class TrayNotices {
    private var paymentsNotifiedOn: String? = null
    private var knownReplacedEdits = 0L
    private var knownKeyChange = false

    fun next(now: TraySnapshot): List<TrayNotice> {
        val notices = buildList {
            if (!now.hidden) return@buildList
            if (now.hour >= TRAY_REMINDER_HOUR && now.waitingPayments > 0 &&
                now.paymentsRemindedOn != now.today && paymentsNotifiedOn != now.today
            ) {
                paymentsNotifiedOn = now.today
                add(TrayNotice("Auto-payments are waiting", "Waiting auto-payments: ${now.waitingPayments}"))
            }
            if (now.replacedEdits > knownReplacedEdits) {
                add(TrayNotice("Sync needs your answer", "Another device replaced your edits. Keep or restore them in Settings"))
            }
            if (now.groupKeyChanged && !knownKeyChange) {
                add(TrayNotice("Sync needs your answer", KEY_CHANGED_MESSAGE))
            }
            if (now.newVersion != null) {
                add(TrayNotice("Update available", "Version ${now.newVersion} is ready. Open Settings to install it"))
            }
        }
        knownReplacedEdits = now.replacedEdits
        knownKeyChange = now.groupKeyChanged
        return notices
    }
}

/** The error the sync card shows, or null. */
internal fun SyncUiState.trayError(): String? =
    if (enabled) error ?: KEY_LOST_MESSAGE.takeIf { keyLost } ?: status?.lastError?.let(::friendlySyncError) else null

internal fun SyncUiState.groupKeyChanged(): Boolean = trayError() == KEY_CHANGED_MESSAGE

/** Lines of the icon's tooltip under the app name; catalog keys. */
internal fun trayTooltipLines(waitingPayments: Int, syncError: String?): List<String> = buildList {
    if (waitingPayments > 0) add("Waiting auto-payments: $waitingPayments")
    if (syncError != null) add(syncError)
}
