package app.ledgera.android

import android.app.Application
import app.ledgera.runtime.AndroidLedger

class LedgeraApplication : Application() {
    /** Lives as long as the process: turning the screen makes a new activity, not a new ledger. */
    val ledger by lazy { AndroidLedger(this, BuildConfig.RELAY_SERVER) }
}
