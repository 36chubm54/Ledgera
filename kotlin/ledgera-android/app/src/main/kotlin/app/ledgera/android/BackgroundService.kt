package app.ledgera.android

import android.app.job.JobParameters
import android.app.job.JobService
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** Started by the system about once an hour, also when the app is not running. */
class BackgroundService : JobService() {
    private var round: Job? = null

    override fun onStartJob(params: JobParameters): Boolean {
        val ledger = (application as LedgeraApplication).ledger
        round = CoroutineScope(Dispatchers.Main).launch {
            ledger.backgroundRound()
            jobFinished(params, false)
        }
        return true
    }

    /** The system wants the phone to rest now; the next round comes by itself. */
    override fun onStopJob(params: JobParameters): Boolean {
        round?.cancel()
        return false
    }
}
