package app.ledgera.runtime

import app.ledgera.model.AppBuild
import android.content.Context
import android.net.wifi.WifiManager
import android.os.Build
import android.provider.Settings
import app.ledgera.bridge.RustProfiles
import app.ledgera.lock.LockedLedgerViewModel
import app.ledgera.profiles.LedgerHost
import app.ledgera.profiles.LedgerProfile
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.RegionFormatRuntime
import app.ledgera.profiles.LedgerView
import app.ledgera.profiles.ProfilesViewModel
import app.ledgera.shell.OpenLedger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/** As the person called the phone in its settings, else its model. */
private fun deviceName(context: Context): String =
    Settings.Global.getString(context.contentResolver, "device_name")?.trim()?.takeIf { it.isNotEmpty() } ?: Build.MODEL

/** How long a round waits for the ledger to open. */
private const val ROUND_START_MILLIS = 60_000L

/** What lives as long as the process does, whichever ledger is open. The ledgers are in the private folder of the app. */
@OptIn(ExperimentalCoroutinesApi::class)
class AndroidLedger(context: Context, relayServer: String, entry: AndroidEntryPoints) {
    val settings = AndroidSettings(context)
    val build = AppBuild(context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    val files = AndroidFiles(context, scope)
    private val first = LedgerProfile(
        id = LedgerProfile.FIRST_ID,
        name = "",
        colour = "",
        ledger = context.filesDir.resolve("ledger.db").path,
    )
    private val list = RustProfiles(context.filesDir.toPath(), settings::installId, { deviceName(context) }, first.ledger)
    private val opener = AndroidLedgerOpener(
        settings, deviceName(context), relayServer, first,
        profiles = { list.list().profiles },
        restorer = { profiles },
    )
    private val visible = MutableStateFlow(false)
    private val inRound = MutableStateFlow(false)
    internal val background = AndroidBackground(context, settings, entry)
    val isVisible: Boolean get() = visible.value
    val host: LedgerHost = LedgerHost(opener, list, first, scope, Dispatchers.IO, windowHidden = visible.map { !it }, quit = {})
    val profiles: ProfilesViewModel = ProfilesViewModel(host, list, scope, Dispatchers.IO)

    internal fun settings(profile: LedgerProfile): AndroidProfileSettings = opener.settings(profile)

    init {
        AndroidSecretStore.connect(context)
        // Before the first list is read: its dates are written as they are in the region.
        RegionFormatRuntime.regionCode = settings.region
        host.start()
        scope.launch { holdMulticast(context) }
        scope.launch { followNews() }
    }

    /** The app came to the front, or left it. In the background the system may pause it at any moment. */
    fun visible(now: Boolean) {
        visible.value = now
        // Sync and the permission may have been turned on or off meanwhile, here or in the settings of the phone.
        scheduleRounds()
        if (!now) return
        background.seen()
        host.open?.ledger?.wake()
    }

    /** The rounds are for the open profile. While none is, nobody knows whether they are needed. */
    private fun scheduleRounds() {
        if (host.open != null) background.schedule(settings(host.state.value.current))
    }

    /** One waking in the background: exchanges with the other devices and tells about what waits. */
    suspend fun backgroundRound() {
        val view = withTimeoutOrNull(ROUND_START_MILLIS) { host.state.first { it.view !is LedgerView.Opening }.view }
        // It opens the profile that was open last. A locked ledger waits for its person.
        val ledger = (view as? LedgerView.Open)?.ledger ?: return
        inRound.value = true
        try {
            withTimeoutOrNull(ROUND_START_MILLIS + OpenLedger.ROUND_EXCHANGE_MILLIS) { ledger.backgroundRound() }
            // The hour may have come for what was no news earlier in the day.
            lookForNews(ledger)
        } finally {
            inRound.value = false
        }
    }

    private suspend fun followNews() {
        host.state.map { (it.view as? LedgerView.Open)?.ledger }.distinctUntilChanged().collectLatest { ledger ->
            ledger ?: return@collectLatest
            scheduleRounds()
            combine(visible, ledger.settled, ledger.mandatory.pendingPayments.state, ledger.sync.state) { _, _, _, _ -> }
                .collect { lookForNews(ledger) }
        }
    }

    private suspend fun lookForNews(ledger: OpenLedger) = background.look(ledger, settings(host.state.value.current), visible.value) {
        AppLocalization(settings.language, settings.region, withContext(Dispatchers.Default) { loadCatalogs() })
    }

    /**
     * Without this lock the Wi-Fi of a phone drops the announcements of other devices. It costs
     * battery, so only while the app is in front, or has
     * been woken for a round, and sync is on or looks for devices to pair with.
     */
    private suspend fun holdMulticast(context: Context) {
        val wifi = context.getSystemService(WifiManager::class.java) ?: return
        val lock = wifi.createMulticastLock("ledgera-sync").apply { setReferenceCounted(false) }
        val syncing = host.state.flatMapLatest { state ->
            (state.view as? LedgerView.Open)?.ledger?.sync?.state?.map { it.enabled || it.searching } ?: flowOf(false)
        }
        combine(visible, inRound, syncing) { front, round, on -> (front || round) && on }.distinctUntilChanged().collect { needed ->
            if (needed) lock.acquire() else if (lock.isHeld) lock.release()
        }
    }

    internal fun locked(view: LedgerView.Locked, profile: LedgerProfile, scope: CoroutineScope) = LockedLedgerViewModel(
        gate = opener.gate(profile),
        locked = view.door,
        scope = scope,
        dispatcher = Dispatchers.IO,
        leavingSync = { replace -> opener.leavingSync(profile, replace) },
        onOpen = host::unlocked,
    )
}
