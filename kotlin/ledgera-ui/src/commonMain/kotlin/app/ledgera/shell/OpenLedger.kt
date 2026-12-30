package app.ledgera.shell

import app.ledgera.analytics.AnalyticsViewModel
import app.ledgera.bridge.EngineAdapter
import app.ledgera.budget.BudgetViewModel
import app.ledgera.dashboard.DashboardViewModel
import app.ledgera.debts.DebtsViewModel
import app.ledgera.distribution.DistributionViewModel
import app.ledgera.lock.LedgerProtection
import app.ledgera.lock.ProtectionViewModel
import app.ledgera.mandatory.MandatoryViewModel
import app.ledgera.operations.ImportFileSnapshotProvider
import app.ledgera.operations.OperationsViewModel
import app.ledgera.reports.ReportsViewModel
import app.ledgera.settings.AccountViewModel
import app.ledgera.settings.CloudSettingsStore
import app.ledgera.settings.NoOtherProfiles
import app.ledgera.settings.ProfileGroups
import app.ledgera.settings.ProfileRestorer
import app.ledgera.settings.SettingsPage
import app.ledgera.settings.SettingsViewModel
import app.ledgera.settings.SyncSettingsStore
import app.ledgera.settings.SyncViewModel
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/** What this device remembers outside the ledger file, and how to reach it. */
class LedgerSurroundings(
    val syncStore: SyncSettingsStore,
    val cloudStore: CloudSettingsStore,
    val deviceName: String,
    val importFiles: ImportFileSnapshotProvider,
    val distributionReserveDays: Int,
    /** A locked keyring may hold a thread for as long as its password dialog is open. */
    val storeDispatcher: CoroutineDispatcher,
    /** The profile is in the archive: nothing works on the ledger in the background. */
    val viewOnly: Boolean = false,
    /** Null where the ledger cannot be encrypted (tests). */
    val protection: LedgerProtection? = null,
    /** How the change of the protection that closed this ledger before failed. */
    val protectionFailure: String? = null,
    val profiles: ProfileGroups = NoOtherProfiles,
    val restorer: () -> ProfileRestorer? = { null },
)

/**
 * One open ledger: the models of its screens and everything that runs on it in the background,
 * from the first load to closing (ADR 0012). The window draws it, the tray and the updater use
 * it; none of them knows in which order its parts start or stop.
 */
class OpenLedger(
    val engine: EngineAdapter,
    setupPending: Boolean,
    surroundings: LedgerSurroundings,
    context: CoroutineContext = Dispatchers.Main,
    /** Where the journal rows are built; tests stay on their own thread. */
    journalContext: CoroutineContext = Dispatchers.Default,
) {
    /** The engine refuses every change: the screens show the ledger and nothing else runs. */
    val viewOnly: Boolean = surroundings.viewOnly

    /** What a person or a screen began. It ends by itself, so closing can wait for it. */
    private val work = SupervisorJob()
    private val workScope = CoroutineScope(context + work)

    /** What runs for as long as the ledger is open. */
    private val background = SupervisorJob()
    private val backgroundScope = CoroutineScope(context + background)

    val shell = AppShellViewModel(engine, workScope)

    // First of the screens: its load runs while the window composes its first frame.
    val operations = OperationsViewModel(engine, workScope, surroundings.importFiles, journalContext)
        .also { it.startStartupLoad() }

    val debts = DebtsViewModel(engine, workScope)
    val mandatory = MandatoryViewModel(engine, workScope, surroundings.importFiles)

    val reports = ReportsViewModel(engine, workScope)

    // Tabs hidden at startup load later (see start), so the first screen does not share the
    // engine and the CPU with four snapshots nobody sees yet.
    val budget = BudgetViewModel(engine, workScope, loadOnStart = false)

    /** The open tab and the way back; empty for every ledger that opens. */
    val navigation = LedgerNavigation(operations, debts, mandatory, budget)

    val analytics = AnalyticsViewModel(engine, workScope, loadOnStart = false)
    val distribution = DistributionViewModel(
        engine,
        workScope,
        autoFreezeGraceDays = surroundings.distributionReserveDays.takeUnless { viewOnly },
        loadOnStart = false,
    )
    val dashboard = DashboardViewModel(engine, workScope, loadOnStart = false)
    val settings = SettingsViewModel(engine, workScope)
    val sync = SyncViewModel(
        engine = engine,
        store = surroundings.syncStore,
        deviceName = surroundings.deviceName,
        scope = workScope,
        storeDispatcher = surroundings.storeDispatcher,
        profiles = surroundings.profiles,
    )
    val account = AccountViewModel(
        engine = engine,
        store = surroundings.cloudStore,
        host = sync,
        scope = workScope,
        storeDispatcher = surroundings.storeDispatcher,
        protection = surroundings.protection,
        restorer = surroundings.restorer,
    )
    /** Not in the archive: the card is not there, so nothing may send a person to it. */
    val protection: ProtectionViewModel? = surroundings.protection?.takeUnless { viewOnly }?.let {
        ProtectionViewModel(it, cloud = account, workScope, surroundings.storeDispatcher, surroundings.protectionFailure)
    }

    private val refresh = LedgerRefresh(
        revision = engine.ledgerRevision,
        screens = mapOf(
            DesktopSection.Operations to operations,
            DesktopSection.Debts to debts,
            DesktopSection.Mandatory to mandatory,
            DesktopSection.Reports to reports,
            DesktopSection.Budget to budget,
            DesktopSection.Analytics to analytics,
            DesktopSection.Distribution to distribution,
            DesktopSection.Dashboard to dashboard,
            DesktopSection.Settings to settings,
        ),
        always = listOf(mandatory.pendingPayments),
    )

    private val mutableSettled = MutableStateFlow(false)

    /** True once the first screen has its data: work that can wait begins then. */
    val settled: StateFlow<Boolean> = mutableSettled.asStateFlow()

    private val mutableSetupPending = MutableStateFlow(setupPending)

    /** The first-launch wizard has not finished yet. */
    val setupPending: StateFlow<Boolean> = mutableSetupPending.asStateFlow()

    private val mutableActivity = MutableStateFlow(LedgerActivity.Open)

    /** Anything but [LedgerActivity.Open]: the window takes no input. */
    val activity: StateFlow<LedgerActivity> = mutableActivity.asStateFlow()

    /** [windowHidden]: in the tray only the waiting payments follow the ledger. */
    fun start(windowHidden: Flow<Boolean>) {
        // Flows, not composition: a hidden window does not recompose.
        backgroundScope.launch {
            refresh.run(combine(navigation.state, windowHidden) { place, hidden -> place.section.takeUnless { hidden } })
        }
        backgroundScope.launch {
            operations.state.first { !it.loading }
            delay(SETTLE_MILLIS)
            // The window is closing: nothing begins any more, unless the closing is called off.
            activity.first { it == LedgerActivity.Open }
            mutableSettled.value = true
            refresh.preload(
                DesktopSection.Dashboard,
                DesktopSection.Budget,
                DesktopSection.Analytics,
                DesktopSection.Distribution,
            )
            if (viewOnly) return@launch
            // The cloud runs on top of local-network sync.
            sync.start()
            account.start()
            startRates()
        }
    }

    /** The wizard is done: the base currency is known, so rates can be fetched. */
    fun setupCompleted() {
        mutableSetupPending.value = false
        startRates()
    }

    /** The app came back to the front of a phone: what happened on the other devices meanwhile is fetched now. */
    fun wake() {
        // Before the first screen is there nothing of this has started; start does it then.
        if (viewOnly || !settled.value || activity.value != LedgerActivity.Open) return
        backgroundScope.launch {
            sync.wake()
            account.wake()
        }
    }

    /**
     * The system woke the app of a phone for a moment: what waits on the other devices is fetched, and the
     * waiting payments are read for today. Returns when the app may sleep again; false when there was nothing to do.
     */
    suspend fun backgroundRound(): Boolean {
        settled.first { it }
        if (viewOnly || setupPending.value || activity.value != LedgerActivity.Open) return false
        // In a process just started sync begins by itself, and exchanges first of all.
        sync.wake()
        account.wake()
        mandatory.pendingPayments.reloadQuietly(reportFailure = false)
        delay(if (sync.state.value.enabled) ROUND_EXCHANGE_MILLIS else ROUND_READ_MILLIS)
        return true
    }

    private fun startRates() {
        if (viewOnly || !settled.value || setupPending.value) return
        settings.startCurrencyRefresh(autoUpdate = true, intervalMinutes = RATES_INTERVAL_MINUTES)
    }

    /** The settings page with the protection card. */
    fun showProtection() {
        shell.selectSettingsPage(SettingsPage.Data)
        navigation.open(DesktopSection.Settings)
    }

    /** F5: also picks up what another program wrote into the ledger file. */
    fun refreshAll() = refresh.refreshAll()

    /** Keeps typed dates meaning the same calendar day after the format region changes. */
    fun onRegionChanged(previousRegion: String) {
        operations.onRegionChanged(previousRegion)
        navigation.onRegionChanged(previousRegion)
        debts.onRegionChanged(previousRegion)
        mandatory.onRegionChanged(previousRegion)
        reports.onRegionChanged(previousRegion)
        budget.onRegionChanged(previousRegion)
        analytics.onRegionChanged(previousRegion)
    }

    /**
     * Gives the ledger file to an update: [install] copies it and starts the installer, and
     * nothing may be written after that copy, because going back to it would lose the change.
     * Unless the app is to close now, everything runs again afterwards.
     */
    suspend fun handOver(install: suspend () -> Boolean): HandOver {
        mutableActivity.value = LedgerActivity.PreparingUpdate
        var result = HandOver.Refused
        try {
            holdBackground()
            if (!begunWorkEnds(HAND_OVER_WAIT_MILLIS, stoppedToo = true)) {
                result = HandOver.StillWriting
            } else {
                stopServices()
                if (install()) result = HandOver.Done
            }
        } finally {
            if (result != HandOver.Done) {
                releaseBackground()
                mutableActivity.value = LedgerActivity.Open
            }
        }
        return result
    }

    /** Before the app exits: lets a save or an import that has begun come to its end, for a while. */
    suspend fun finishWork() = finishWork(LedgerActivity.Closing)

    private suspend fun finishWork(activity: LedgerActivity) {
        mutableActivity.value = activity
        holdBackground()
        // A stopped status poll may hang in the network for longer than anyone wants to wait.
        begunWorkEnds(EXIT_WAIT_MILLIS, stoppedToo = false)
    }

    /** Ends everything that runs on this ledger and lets go of its file. It cannot be used after. */
    suspend fun close(activity: LedgerActivity = LedgerActivity.Closing) = withContext(NonCancellable) {
        finishWork(activity)
        shutDown()
    }

    /**
     * [close] for a change nobody is waiting to leave for: false when something begun is still
     * being saved after [HAND_OVER_WAIT_MILLIS], and then the ledger stays open.
     */
    suspend fun closeWhenDone(activity: LedgerActivity): Boolean = withContext(NonCancellable) {
        mutableActivity.value = activity
        holdBackground()
        val done = begunWorkEnds(HAND_OVER_WAIT_MILLIS, stoppedToo = false)
        if (done) {
            shutDown()
        } else {
            releaseBackground()
            mutableActivity.value = LedgerActivity.Open
        }
        done
    }

    private suspend fun shutDown() {
        background.cancelAndJoin()
        stopServices()
        work.cancelAndJoin()
        engine.close()
    }

    private fun holdBackground() {
        account.hold()
        sync.hold()
        settings.stopCurrencyRefresh()
    }

    private fun releaseBackground() {
        // Before the first screen is there these have not started; start does it then.
        sync.release(resume = settled.value && !viewOnly)
        account.release(resume = settled.value && !viewOnly)
        startRates()
    }

    private suspend fun stopServices() {
        // The cloud first: it runs on top of local-network sync.
        account.stopService()
        sync.stopService()
    }

    /**
     * True when everything begun has ended within [limitMillis]. [stoppedToo]: also wait for
     * engine calls of work that was cancelled, which run to their end.
     */
    private suspend fun begunWorkEnds(limitMillis: Long, stoppedToo: Boolean): Boolean =
        withTimeoutOrNull(limitMillis) {
            while (true) {
                // What ends may have begun something else, such as the reload after a save.
                val running = work.children.filter { stoppedToo || it.isActive }.toList()
                if (running.isEmpty()) break
                running.forEach { it.join() }
            }
            true
        } ?: false

    companion object {
        /** Pause after the first screen has loaded before the hidden tabs, sync and rates start. */
        const val SETTLE_MILLIS = 1_000L
        const val HAND_OVER_WAIT_MILLIS = 30_000L
        const val EXIT_WAIT_MILLIS = 5_000L

        /** Other devices announce themselves every 30 seconds, and are asked for changes every 5. */
        const val ROUND_EXCHANGE_MILLIS = 40_000L
        const val ROUND_READ_MILLIS = 5_000L
        private const val RATES_INTERVAL_MINUTES = 60
    }
}

/** What the open ledger is busy with as a whole. */
enum class LedgerActivity {
    Open,
    PreparingUpdate,
    Closing,
    /** The file is being encrypted, decrypted or given another key; the ledger opens again after it. */
    ChangingProtection,
    /** Another profile opens in its place. */
    Switching,
}

/** How handing the ledger over to an update ended. */
enum class HandOver {
    /** The installer waits for the app to close. */
    Done,

    /** The installation could not begin; the updater says why. */
    Refused,

    /** Something begun earlier did not end in time. */
    StillWriting,
}
