package app.ledgera.runtime

import app.ledgera.model.AppBuild
import android.content.Context
import android.net.wifi.WifiManager
import android.os.Build
import android.provider.Settings
import app.ledgera.lock.LockedLedgerViewModel
import app.ledgera.profiles.LedgerHost
import app.ledgera.profiles.LedgerProfile
import app.ledgera.profiles.LedgerView
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/** As the person called the phone in its settings, else its model. */
private fun deviceName(context: Context): String =
    Settings.Global.getString(context.contentResolver, "device_name")?.trim()?.takeIf { it.isNotEmpty() } ?: Build.MODEL

/** The one ledger of the app, in the private folder of the app. */
@OptIn(ExperimentalCoroutinesApi::class)
class AndroidLedger(context: Context, relayServer: String) {
    val settings = AndroidSettings(context)
    val build = AppBuild(context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    val files = AndroidFiles(context, scope)
    private val profile = LedgerProfile(
        id = LedgerProfile.FIRST_ID,
        name = "",
        colour = "",
        ledger = context.filesDir.resolve("ledger.db").path,
    )
    private val opener = AndroidLedgerOpener(settings, deviceName(context), relayServer)
    private val visible = MutableStateFlow(false)
    val host = LedgerHost(opener, list = null, profile, scope, Dispatchers.IO, windowHidden = visible.map { !it }, quit = {})

    init {
        AndroidSecretStore.connect(context)
        host.start()
        scope.launch { holdMulticast(context) }
    }

    /** The app came to the front, or left it. In the background the system may pause it at any moment. */
    fun visible(now: Boolean) {
        visible.value = now
        if (now) host.open?.ledger?.wake()
    }

    /**
     * Without this lock the Wi-Fi of a phone drops the announcements of other devices. It costs
     * battery, so only while the app is in front and sync is on
     * or looks for devices to pair with.
     */
    private suspend fun holdMulticast(context: Context) {
        val wifi = context.getSystemService(WifiManager::class.java) ?: return
        val lock = wifi.createMulticastLock("ledgera-sync").apply { setReferenceCounted(false) }
        val syncing = host.state.flatMapLatest { state ->
            (state.view as? LedgerView.Open)?.ledger?.sync?.state?.map { it.enabled || it.searching } ?: flowOf(false)
        }
        combine(visible, syncing) { front, on -> front && on }.distinctUntilChanged().collect { needed ->
            if (needed) lock.acquire() else if (lock.isHeld) lock.release()
        }
    }

    internal fun locked(view: LedgerView.Locked, scope: CoroutineScope) = LockedLedgerViewModel(
        gate = opener.gate(profile),
        locked = view.door,
        scope = scope,
        dispatcher = Dispatchers.IO,
        leavingSync = { replace -> opener.leavingSync(profile, replace) },
        onOpen = host::unlocked,
    )
}
