package app.ledgera.android

import android.app.Application
import android.content.ComponentName
import app.ledgera.runtime.AndroidEntryPoints
import app.ledgera.runtime.AndroidLedger

class LedgeraApplication : Application() {
    /** Lives as long as the process: turning the screen makes a new activity, not a new ledger. */
    val ledger by lazy {
        val entry = AndroidEntryPoints(
            round = ComponentName(this, BackgroundService::class.java),
            window = MainActivity::class.java,
            notificationIcon = R.drawable.ic_notification,
        )
        AndroidLedger(this, BuildConfig.RELAY_SERVER, entry)
    }
}
