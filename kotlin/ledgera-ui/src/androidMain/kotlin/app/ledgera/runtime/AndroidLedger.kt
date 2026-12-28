package app.ledgera.runtime

import android.content.Context
import android.os.Build
import android.util.Log
import app.ledgera.bridge.RustEngineAdapter
import app.ledgera.bridge.RustLedgerLock
import app.ledgera.distribution.DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS
import app.ledgera.lock.LedgerFileKind
import app.ledgera.settings.InMemoryCloudSettingsStore
import app.ledgera.shell.LedgerSurroundings
import app.ledgera.shell.OpenLedger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

sealed interface AndroidLedgerState {
    data object Opening : AndroidLedgerState
    data object Failed : AndroidLedgerState
    class Open(val ledger: OpenLedger) : AndroidLedgerState
}

/** The one ledger of the app, in the private folder of the app. */
class AndroidLedger(context: Context) {
    val settings = AndroidSettings(context)
    private val file = context.filesDir.resolve("ledger.db")
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    val files = AndroidFiles(context, scope)
    private val mutableState = MutableStateFlow<AndroidLedgerState>(AndroidLedgerState.Opening)
    val state: StateFlow<AndroidLedgerState> = mutableState.asStateFlow()

    init {
        scope.launch { mutableState.value = open() }
    }

    private suspend fun open(): AndroidLedgerState = try {
        val (engine, setupPending) = withContext(Dispatchers.IO) {
            check(RustLedgerLock.lock(file.path).kind in setOf(LedgerFileKind.Missing, LedgerFileKind.Plain))
            val engine = RustEngineAdapter(file.path)
            engine to engine.initialSetupPending()
        }
        val ledger = OpenLedger(
            engine,
            setupPending = setupPending,
            LedgerSurroundings(
                syncStore = AndroidSyncSettingsStore(settings),
                cloudStore = InMemoryCloudSettingsStore(),
                deviceName = Build.MODEL,
                importFiles = { null },
                distributionReserveDays = DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS,
                storeDispatcher = Dispatchers.IO,
            ),
        )
        ledger.start(windowHidden = flowOf(false))
        AndroidLedgerState.Open(ledger)
    } catch (failure: Throwable) {
        // Also a missing or broken engine library (an Error). The type only: a message may carry the path.
        Log.e("Ledgera", "engine failed to open: ${failure::class.java.simpleName}")
        AndroidLedgerState.Failed
    }
}
