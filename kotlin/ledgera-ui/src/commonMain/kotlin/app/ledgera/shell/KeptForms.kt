package app.ledgera.shell

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import app.ledgera.settings.SettingsPage

/**
 * An open form as Android holds it while the app is out of memory: what it is, then what is in
 * it. Only text, numbers, flags, null and lists or maps of them, so that the system can keep it.
 */
internal typealias KeptForm = List<Any?>

/** A screen whose view model holds its open forms. A password or a key never goes into [keptForms]. */
internal interface KeepsForms {
    fun keptForms(): List<KeptForm>

    /** Waits until the entries are there to find those of the forms; false when they could not be read. */
    suspend fun awaitEntries(): Boolean

    /** Opens a form with what was typed in it. One whose entry is gone says so instead. */
    fun reopen(form: KeptForm)
}

/** The row a form was opened on, in the list as it is now; its local id may be of another row by now. */
internal fun <T : Any, D> List<T>.keptRow(key: String?, entry: D, idOf: (T) -> Boolean, keyOf: (T) -> String?, draftOf: (T) -> D): T? =
    if (key != null && !key.startsWith(LOCAL_KEY_PREFIX)) {
        firstOrNull { keyOf(it) == key }
    } else {
        firstOrNull { idOf(it) && draftOf(it) == entry }
    }

/**
 * Where the person is in a ledger and what is typed there. Android ends an app in the background
 * at any moment and shows it again as if it had run on: it keeps this until then, in its own
 * memory and never in a file. Nowhere else is it ever asked for.
 */
internal class KeptLedger(private val ledger: OpenLedger, private var waiting: List<Any?>? = null) {
    private fun screen(section: DesktopSection): KeepsForms? = when (section) {
        DesktopSection.Operations -> ledger.operations
        DesktopSection.Debts -> ledger.debts
        DesktopSection.Mandatory -> ledger.mandatory
        DesktopSection.Budget -> ledger.budget
        else -> null
    }

    /** What is not opened again yet goes on waiting. */
    fun save(): List<Any?> = waiting ?: run {
        val section = ledger.navigation.state.value.section
        val shell = ledger.shell.state.value
        listOf(section.name, shell.settingsPage.name, shell.settingsListOpen, screen(section)?.keptForms().orEmpty())
    }

    suspend fun restore() {
        val kept = waiting ?: return
        try {
            // A ledger that stayed open while only its window went away has everything still.
            if (ledger.navigation.state.value != LedgerNavigationState()) return
            val section = DesktopSection.entries.firstOrNull { it.name == kept[0] } ?: return
            SettingsPage.entries.firstOrNull { it.name == kept[1] }?.let(ledger.shell::selectSettingsPage)
            if (kept[2] == true) ledger.shell.openSettingsList()
            ledger.navigation.open(section)
            val screen = screen(section) ?: return
            @Suppress("UNCHECKED_CAST")
            val forms = kept[3] as List<KeptForm>
            if (forms.isEmpty() || screen.keptForms().isNotEmpty() || !screen.awaitEntries()) return
            // A form of an earlier version of the app may not fit: it is left out.
            forms.forEach { runCatching { screen.reopen(it) } }
        } finally {
            waiting = null
        }
    }
}

/** Brings back the section and the open form of [ledger] after Android ended the app. */
@Composable
internal fun KeepPlaceAndForms(ledger: OpenLedger) {
    val kept = rememberSaveable(
        ledger,
        saver = Saver<KeptLedger, List<Any?>>(save = { it.save() }, restore = { KeptLedger(ledger, it) }),
    ) { KeptLedger(ledger) }
    LaunchedEffect(kept) { kept.restore() }
}
