package app.ledgera.android

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import app.ledgera.runtime.LedgeraAndroidApp

class MainActivity : ComponentActivity() {
    private val ledger get() = (application as LedgeraApplication).ledger

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent { LedgeraAndroidApp(ledger) }
    }

    override fun onStart() {
        super.onStart()
        ledger.visible(true)
    }

    override fun onStop() {
        ledger.visible(false)
        super.onStop()
    }
}
