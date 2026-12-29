package app.ledgera.runtime

import android.content.Context
import app.ledgera.lock.LockedLedgerViewModel
import app.ledgera.profiles.LedgerHost
import app.ledgera.profiles.LedgerProfile
import app.ledgera.profiles.LedgerView
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.flowOf

/** The one ledger of the app, in the private folder of the app. */
class AndroidLedger(context: Context) {
    val settings = AndroidSettings(context)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    val files = AndroidFiles(context, scope)
    private val profile = LedgerProfile(
        id = LedgerProfile.FIRST_ID,
        name = "",
        colour = "",
        ledger = context.filesDir.resolve("ledger.db").path,
    )
    private val opener = AndroidLedgerOpener(settings)
    val host = LedgerHost(opener, list = null, profile, scope, Dispatchers.IO, windowHidden = flowOf(false), quit = {})

    init {
        AndroidSecretStore.connect(context)
        host.start()
    }

    internal fun locked(view: LedgerView.Locked, scope: CoroutineScope) = LockedLedgerViewModel(
        gate = opener.gate(profile),
        locked = view.door,
        scope = scope,
        dispatcher = Dispatchers.IO,
        leavingSync = opener::leavingSync,
        onOpen = host::unlocked,
    )
}
