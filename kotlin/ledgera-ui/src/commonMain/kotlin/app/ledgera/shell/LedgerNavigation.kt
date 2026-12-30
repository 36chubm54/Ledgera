package app.ledgera.shell

import app.ledgera.budget.BudgetViewModel
import app.ledgera.debts.DebtsViewModel
import app.ledgera.mandatory.MandatoryViewModel
import app.ledgera.model.OperationFilter
import app.ledgera.model.OperationRecord
import app.ledgera.operations.OperationsViewModel
import app.ledgera.operations.fromEngineDates
import app.ledgera.validation.DateValidation
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Where a person is in the open ledger. [journal] is the filter to come back to: always set for
 * the journal itself, and for another tab only when a figure opened from it replaced the filter,
 * so going back to that tab also gives back the journal as it was.
 *
 * [row] and [position] are known for a place that was left: the operation whose link was
 * followed, or the marked row of another tab, and how far its list was scrolled.
 */
data class LedgerPlace(
    val section: DesktopSection,
    val journal: OperationFilter? = null,
    val row: PlaceRow? = null,
    val position: ListPosition? = null,
)

data class LedgerNavigationState(
    val place: LedgerPlace = LedgerPlace(DesktopSection.Operations),
    /** Places visited before and after this one, nearest last. They live until the ledger closes. */
    val backStack: List<LedgerPlace> = emptyList(),
    val forwardStack: List<LedgerPlace> = emptyList(),
    /** The way to [place] was back, so its screen comes from the left whatever it is. */
    val cameBack: Boolean = false,
) {
    val section: DesktopSection get() = place.section
    val canGoBack: Boolean get() = backStack.isNotEmpty()
    val canGoForward: Boolean get() = forwardStack.isNotEmpty()
}

/** Oldest entries are dropped beyond this, so a long session does not grow the history forever. */
internal const val MAX_HISTORY = 50

/**
 * Opens places of one ledger and walks back and forward between them. Screens ask it for a place
 * and do not know each other. A step is made by opening a place; editing the filter changes the
 * step a person is on.
 */
class LedgerNavigation(
    private val journal: OperationsViewModel,
    private val debts: DebtsViewModel,
    private val templates: MandatoryViewModel,
    budgets: BudgetViewModel,
) {
    private val markedRows: Map<DesktopSection, PlaceRows> = mapOf(
        DesktopSection.Debts to debts,
        DesktopSection.Mandatory to templates,
        DesktopSection.Budget to budgets,
    )

    /** The tabs whose main list Back and Forward scroll to where it was. */
    private val scrolls = (markedRows.keys + DesktopSection.Operations).associateWith { PlaceScroll() }

    fun scroll(section: DesktopSection): PlaceScroll = scrolls.getValue(section)

    private val mutableState = MutableStateFlow(LedgerNavigationState())
    val state: StateFlow<LedgerNavigationState> = mutableState.asStateFlow()

    /** Opens a tab as it was left. */
    fun open(section: DesktopSection) {
        if (section != state.value.section) step(LedgerPlace(section), replacesFilter = false)
    }

    /** Turns to a tab of the same row: Back leaves the row instead of walking through its tabs. */
    fun turnTo(section: DesktopSection) {
        val current = state.value
        if (section == current.section) return
        scrolls[section]?.wanted = null
        mutableState.value = LedgerNavigationState(LedgerPlace(section), current.backStack)
    }

    /** Lists the records a figure adds up; [filter] is the one that came with it from the engine. */
    fun openRecords(filter: OperationFilter) {
        val wanted = filter.fromEngineDates()
        val current = state.value
        if (current.section != DesktopSection.Operations || journal.state.value.filterInEffect != wanted) {
            step(LedgerPlace(DesktopSection.Operations), replacesFilter = true)
        }
        journal.show(wanted, bringIntoView = true)
    }

    /** Brings one operation into view, without a filter if it is hidden by one. */
    fun openRecord(recordId: Long) = openRecord { it.id == recordId }

    /** The same for an operation that a link names by its key. */
    fun openRecord(key: String) = openRecord { it.key == key }

    private fun openRecord(wanted: (OperationRecord) -> Boolean) {
        if (state.value.section != DesktopSection.Operations || journal.filterShowing(wanted) != journal.state.value.filterInEffect) {
            step(LedgerPlace(DesktopSection.Operations), replacesFilter = true)
        }
        journal.reveal(wanted)
    }

    /** Opens the debt or loan that the operation [from] belongs to. */
    fun openDebt(key: String, from: Long? = null) {
        openFrom(from, DesktopSection.Debts)
        debts.reveal(key)
    }

    /** Shows the template that the mandatory payment [from] was booked from. */
    fun openTemplate(key: String, from: Long? = null) {
        openFrom(from, DesktopSection.Mandatory)
        templates.reveal(key)
    }

    /** [open] by the link of an operation, which Back then returns to. */
    private fun openFrom(recordId: Long?, section: DesktopSection) {
        if (section == state.value.section) return
        step(LedgerPlace(section), replacesFilter = false, row = recordId?.let(journal::rowOf))
    }

    /** Returns to the place opened before this one; does nothing at the start of the history. */
    fun goBack() {
        val current = state.value
        val previous = current.backStack.lastOrNull() ?: return
        mutableState.value = LedgerNavigationState(
            place = previous,
            backStack = current.backStack.dropLast(1),
            forwardStack = current.forwardStack + leaving(replacesFilter = previous.journal != null),
            cameBack = true,
        )
        restore(previous)
    }

    /** Undoes [goBack]; does nothing when no place was left by going back. */
    fun goForward() {
        val current = state.value
        val next = current.forwardStack.lastOrNull() ?: return
        mutableState.value = LedgerNavigationState(
            place = next,
            backStack = current.backStack + leaving(replacesFilter = next.journal != null),
            forwardStack = current.forwardStack.dropLast(1),
        )
        restore(next)
    }

    /** Keeps the dates in the history meaning the same days after the format region changes. */
    fun onRegionChanged(previousRegion: String) {
        fun String.reformat() = DateValidation.reformatDisplayDate(this, previousRegion)
        fun LedgerPlace.reformat() = copy(
            journal = journal?.let { it.copy(startDate = it.startDate?.reformat(), endDate = it.endDate?.reformat()) },
        )
        val current = state.value
        mutableState.value = LedgerNavigationState(
            current.place.reformat(),
            current.backStack.map { it.reformat() },
            current.forwardStack.map { it.reformat() },
            current.cameBack,
        )
    }

    private fun step(place: LedgerPlace, replacesFilter: Boolean, row: PlaceRow? = null) {
        val current = state.value
        val left = leaving(replacesFilter, row)
        // A tab opened anew starts from the top.
        scrolls[place.section]?.wanted = null
        mutableState.value = LedgerNavigationState(
            place = place,
            backStack = (current.backStack + left).takeLast(MAX_HISTORY),
        )
    }

    /** The current place as the history keeps it. */
    private fun leaving(replacesFilter: Boolean, row: PlaceRow? = null): LedgerPlace {
        val section = state.value.section
        val keepsFilter = replacesFilter || section == DesktopSection.Operations
        return LedgerPlace(
            section = section,
            journal = if (keepsFilter) journal.state.value.filterInEffect else null,
            row = row ?: markedRows[section]?.markedRow(),
            position = scrolls[section]?.read?.invoke(),
        )
    }

    private fun restore(place: LedgerPlace) {
        place.journal?.takeIf { it != journal.state.value.filterInEffect }?.let(journal::show)
        scrolls[place.section]?.wanted = place.position
        val row = place.row ?: return
        if (place.section == DesktopSection.Operations) journal.returnTo(row) else markedRows[place.section]?.returnTo(row)
    }
}
