package app.ledgera.bridge

import app.ledgera.model.UpdateMessages
import app.ledgera.model.UpdateResult
import app.ledgera.model.UpdateStatus

/** In-app updates; works while no ledger is open. Errors end with a code: `[update:network]`. */
interface UpdaterEngine {
    suspend fun status(): UpdateStatus

    /** The daily check is due and not turned off. */
    suspend fun checkDue(): Boolean

    /** Asks the server; true when a newer version is offered. */
    suspend fun check(): Boolean

    /** Returns when the files are on disk and verified. */
    suspend fun download()
    suspend fun cancelDownload()
    suspend fun setSkipped(build: Long, skipped: Boolean)
    suspend fun setAutomatic(automatic: Boolean)

    /** Whether to remind of an important update now; true once a day. */
    suspend fun takeReminder(): Boolean

    /** Whether to announce the offered version; true once per version. */
    suspend fun takeAnnouncement(): Boolean

    /** Copies the ledger and hands over to the installer. The app has to quit right after. */
    suspend fun install(messages: UpdateMessages)

    /** This version works. Tells once how an installation ended. */
    suspend fun confirmStarted(): UpdateResult?
}
