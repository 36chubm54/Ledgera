package app.ledgera.shell

import app.ledgera.bridge.LedgerVersion
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch

/** A screen that shows the ledger, as [LedgerRefresh] sees it. */
interface LedgerScreen {
    /** The loads that read this screen's data; they know which ledger version it shows. */
    val ledgerLoads: LatestLoad

    /** Reads everything again on the user's request, with the loading state on screen. */
    fun refresh()

    /**
     * Reads the ledger again without the user noticing more than new numbers: open dialogs,
     * drafts, selection and messages stay, and no button is disabled. False when the screen
     * cannot load now (a filter or a period is half typed).
     */
    fun reloadQuietly(reportFailure: Boolean): Boolean
}

/**
 * Keeps the screens in step with the ledger (ADR 0010).
 *
 * Nobody reports a change here: the engine's ledger revision says that there was one. The tab
 * on screen reloads at once; a hidden one is only known to be out of date and reloads when it
 * is opened, so a tab whose ledger version did not change opens without reading anything.
 */
class LedgerRefresh(
    private val revision: StateFlow<Long>,
    private val screens: Map<DesktopSection, LedgerScreen>,
    /** Shown outside its tab too (the number of waiting payments): never left out of date. */
    private val always: List<LedgerScreen> = emptyList(),
) {
    private var visible: LedgerScreen? = null
    private val updates = mutableMapOf<LedgerScreen, Job>()

    /** Screens that failed twice, with the version they failed at. */
    private val gaveUp = mutableMapOf<LedgerScreen, LedgerVersion?>()

    /** Runs until cancelled. [section] is the tab on screen, null while the window is hidden. */
    suspend fun run(section: Flow<DesktopSection?>): Unit = coroutineScope {
        launch {
            section.distinctUntilChanged().collect { shown ->
                val screen = shown?.let(screens::get)
                visible = screen
                if (screen != null) {
                    gaveUp.remove(screen)
                    update(screen)
                }
            }
        }
        launch {
            revision.drop(1).collect {
                // The screen that saved something reloads itself first; an import or a sync
                // round is many changes in a row.
                delay(SETTLE_MILLIS)
                updateShown()
            }
        }
        while (true) {
            delay(DAY_CHECK_MILLIS)
            updateShown()
        }
    }

    /** Loads tabs nobody opened yet, so that opening them is quick. */
    fun preload(vararg sections: DesktopSection) {
        sections.mapNotNull(screens::get)
            .filter { it.ledgerLoads.neverStarted }
            .forEach { it.reloadQuietly(reportFailure = true) }
    }

    /** F5: also picks up what another program wrote into the ledger file. */
    fun refreshAll() {
        screens.values.forEach { screen ->
            if (screen === visible) screen.refresh() else screen.ledgerLoads.invalidate()
        }
        always.forEach(LedgerScreen::refresh)
    }

    private fun shown(screen: LedgerScreen): Boolean = screen === visible || screen in always

    private fun CoroutineScope.updateShown() {
        (always + listOfNotNull(visible)).forEach { update(it) }
    }

    private fun CoroutineScope.update(screen: LedgerScreen) {
        val loads = screen.ledgerLoads
        if (!loads.stale || updates[screen]?.isActive == true) return
        if (screen in gaveUp && gaveUp[screen] == loads.currentVersion) return
        updates[screen] = launch { bringUpToDate(screen) }
    }

    private suspend fun bringUpToDate(screen: LedgerScreen) {
        val loads = screen.ledgerLoads
        var failedOnce = false
        while (shown(screen) && loads.stale) {
            if (!screen.reloadQuietly(reportFailure = failedOnce)) return
            loads.join()
            when {
                // Changed again while it was read, as during a long sync: not without a pause.
                !loads.failed -> {
                    failedOnce = false
                    if (loads.stale) delay(AGAIN_MILLIS)
                }
                failedOnce -> {
                    gaveUp[screen] = loads.currentVersion
                    return
                }
                else -> {
                    failedOnce = true
                    delay(RETRY_MILLIS)
                }
            }
        }
    }

    companion object {
        const val SETTLE_MILLIS = 150L
        const val AGAIN_MILLIS = 1_000L
        const val RETRY_MILLIS = 3_000L
        const val DAY_CHECK_MILLIS = 60_000L
    }
}
