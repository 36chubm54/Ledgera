package app.ledgera.operations

import kotlinx.coroutines.flow.first
import app.ledgera.shell.keptRow
import app.ledgera.shell.KeptForm
import app.ledgera.shell.KeepsForms
import app.ledgera.localization.inputText
import app.ledgera.ui.SaveTarget
import app.ledgera.bridge.KeyedRow
import app.ledgera.bridge.LedgerVersion
import app.ledgera.bridge.OperationsEngine
import app.ledgera.bridge.currentVersion
import app.ledgera.bridge.overdraftWarnings
import app.ledgera.model.CreateOperationRequest
import app.ledgera.model.CreateTransferRequest
import app.ledgera.model.CurrencyTransferQuote
import app.ledgera.model.CurrencyTransferRequest
import app.ledgera.model.OperationDeleteResult
import app.ledgera.model.OperationDraft
import app.ledgera.model.OperationFilter
import app.ledgera.model.OperationImportResult
import app.ledgera.model.OperationRecord
import app.ledgera.model.OperationSuggestions
import app.ledgera.model.OperationTotals
import app.ledgera.model.TransferDraft
import app.ledgera.model.UpdateOperationRequest
import app.ledgera.model.UpdateTransferRequest
import app.ledgera.model.WalletBalanceSeries
import app.ledgera.model.WalletOption
import app.ledgera.model.WalletOverdraft
import app.ledgera.shell.LOCAL_KEY_PREFIX
import app.ledgera.shell.FollowedRows
import app.ledgera.shell.LatestLoad
import app.ledgera.shell.LedgerScreen
import app.ledgera.shell.PlaceRow
import app.ledgera.shell.findIn
import app.ledgera.ui.FormField
import app.ledgera.ui.LEDGER_CHANGED_ERROR
import app.ledgera.ui.OpenForm
import app.ledgera.validation.CurrencyValidation
import app.ledgera.validation.DateValidation
import app.ledgera.validation.MoneyValidation
import kotlin.coroutines.CoroutineContext
import kotlin.coroutines.EmptyCoroutineContext
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class OperationsUiState(
    val loading: Boolean = false,
    val records: List<OperationRecord> = emptyList(),
    /** [records] as journal rows, built with them off the UI thread (see [buildOperationJournal]). */
    val journal: List<OperationJournalItem> = emptyList(),
    val wallets: List<WalletOption> = emptyList(),
    /** Sparkline series by wallet id; a wallet without an entry shows no sparkline. */
    val walletSeries: Map<Long, WalletBalanceSeries> = emptyMap(),
    val baseCurrency: String = "KZT",
    val tags: List<String> = emptyList(),
    val tagColors: Map<String, String> = emptyMap(),
    val tagPalette: List<String> = emptyList(),
    /** The categories the journal can be filtered by; suggestions for a new entry are apart. */
    val categories: List<String> = emptyList(),
    val noteSuggestions: List<String> = emptyList(),
    val incomeCategories: List<String> = emptyList(),
    val expenseCategories: List<String> = emptyList(),
    val incomeNoteSuggestions: List<String> = emptyList(),
    val expenseNoteSuggestions: List<String> = emptyList(),
    val filter: OperationFilter = OperationFilter(),
    /** The filter [records] were read with; [filter] may hold a date that is still being typed. */
    val listedFilter: OperationFilter = OperationFilter(),
    /** What the mandatory template of [filter] is called, when it has one. */
    val filterTemplateName: String? = null,
    /** What [records] add up to, from the engine. */
    val totals: OperationTotals? = null,
    val selectedRecordId: Long? = null,
    val selectiveDeleteMode: Boolean = false,
    val selectedBulkRecordIds: Set<Long> = emptySet(),
    val selectedBulkTransferIds: Set<Long> = emptySet(),
    val editDraft: OperationDraft? = null,
    val transferDraft: TransferDraft? = null,
    val currencyTransferQuote: CurrencyTransferQuote? = null,
    val importPreview: OperationImportResult? = null,
    val importPath: String? = null,
    val importFileSnapshot: String? = null,
    val error: String? = null,
    val notice: String? = null,
    /** The journal row ([OperationJournalItem.key]) to bring into view and flash once, after a save in a dialog. */
    val journalHighlight: RowHighlight<String>? = null,
    /** The page has to scroll to the start of the journal, once it is listed. */
    val journalWanted: Boolean = false,
    /** A phone shows many wallets as one total until the person opens them. */
    val walletsOpen: Boolean = false,
    /**
     * The entry open in the edit dialog changed on another device since the dialog opened;
     * saving would replace that change.
     */
    val changedElsewhere: Boolean = false,
    /** Something is typed in the open edit dialog. */
    val formTouched: Boolean = false,
) {
    /** True while a filter narrows the list; the whole ledger cannot be deleted from it. */
    /** The filter in effect: a date still being typed leaves the period as it was. */
    val filterInEffect: OperationFilter
        get() {
            fun String?.orListed(listed: String?) = if (DateValidation.validateOptionalDmy(orEmpty()) == null) this else listed
            return filter.copy(
                startDate = filter.startDate.orListed(listedFilter.startDate),
                endDate = filter.endDate.orListed(listedFilter.endDate),
            )
        }
    val filterActive: Boolean
        get() = filter != OperationFilter()

    val hasBulkDeleteCandidates: Boolean
        get() = records.any { record ->
            if (record.transferId != null) {
                true
            } else {
                (record.type == "income" || record.type == "expense" || record.type == "mandatory_expense") &&
                    !isTransferCommissionMarker(record.note)
            }
        }
}

internal const val OPERATION_ADDED_NOTICE = "Operation added"
internal const val OPERATION_ADDED_HIDDEN_NOTICE = "Operation added, but hidden by the current filter"
internal const val DELETE_ALL_FILTERED_NOTICE = "Reset the filter to delete all operations"
internal const val JOURNAL_CHANGED_ERROR = "The journal has changed. Check what is selected and try again"
internal const val SAVED_HIDDEN_NOTICE = "Saved, but hidden by the current filter"

internal const val CHANGED_ELSEWHERE_GONE_NOTICE =
    "Another device deleted this entry or moved it out of the current filter"

/** What a person sees of the operation: neither its local id nor how links name it. */
private fun OperationRecord.content(): OperationRecord = copy(id = 0, key = null, debtKey = null, templateKey = null)

private val operationFields = arrayOf(
    FormField<OperationDraft>({ it.type }, { into, from -> into.copy(type = from.type) }),
    FormField({ it.date }, { into, from -> into.copy(date = from.date) }),
    FormField({ it.walletId }, { into, from -> into.copy(walletId = from.walletId) }),
    FormField(
        { listOf(it.amountOriginal, it.currency, it.rateAtOperation, it.amountBase) },
        { into, from ->
            into.copy(
                amountOriginal = from.amountOriginal,
                currency = from.currency,
                rateAtOperation = from.rateAtOperation,
                amountBase = from.amountBase,
            )
        },
    ),
    FormField({ it.category }, { into, from -> into.copy(category = from.category) }),
    FormField({ it.note }, { into, from -> into.copy(note = from.note) }),
    FormField(
        { it.tagsText to it.tagColors },
        { into, from -> into.copy(tagsText = from.tagsText, tagColors = from.tagColors) },
    ),
)

private val transferFields = arrayOf(
    FormField<TransferDraft>({ it.fromWalletId }, { into, from -> into.copy(fromWalletId = from.fromWalletId) }),
    FormField({ it.toWalletId }, { into, from -> into.copy(toWalletId = from.toWalletId) }),
    FormField({ it.date }, { into, from -> into.copy(date = from.date) }),
    FormField({ it.amount to it.currency }, { into, from -> into.copy(amount = from.amount, currency = from.currency) }),
    FormField({ it.note }, { into, from -> into.copy(note = from.note) }),
)

private fun OperationDraft.kept(): List<Any?> = listOf(
    id, type, date, walletId, amountOriginal, currency, rateAtOperation, amountBase, category, note, tagsText, HashMap(tagColors),
)

@Suppress("UNCHECKED_CAST")
private fun keptOperationDraft(kept: Any?): OperationDraft = (kept as List<Any?>).let {
    OperationDraft(
        it[0] as Long?, it[1] as String, it[2] as String, it[3] as Long, it[4] as String, it[5] as String, it[6] as String,
        it[7] as String, it[8] as String, it[9] as String, it[10] as String, it[11] as Map<String, String>,
    )
}

private fun TransferDraft.kept(): List<Any?> = listOf(id, fromWalletId, toWalletId, date, amount, currency, note)

private fun keptTransferDraft(kept: Any?): TransferDraft = (kept as List<*>).let {
    TransferDraft(
        it[0] as Long, it[1] as Long, it[2] as Long, it[3] as String, it[4] as String, it[5] as String, it[6] as String,
    )
}

internal fun recordJournalKey(recordId: Long): String = "record:$recordId"

private fun OperationRecord.journalKey(): String = transferId?.let(::transferJournalKey) ?: recordJournalKey(id)

internal fun transferJournalKey(transferId: Long): String = "transfer:$transferId"

/** True when the loaded records show the journal row [key] (see [operationJournalItems]). */
internal fun journalKeyShown(records: List<OperationRecord>, key: String): Boolean = when {
    key.startsWith("record:") -> key.removePrefix("record:").toLongOrNull()
        ?.let { id -> records.any { it.id == id && it.transferId == null } } == true
    key.startsWith("transfer:") -> key.removePrefix("transfer:").toLongOrNull()
        ?.let { id -> records.any { it.transferId == id } } == true
    else -> false
}

internal const val MANDATORY_ROW_READ_ONLY_NOTICE =
    "Mandatory payment rows are read-only here. Edit the template on the Payments tab or use Selective delete."

/** Days covered by the wallet sparklines on the Operations tab. */
const val WALLET_SPARKLINE_DAYS = 30

class OperationsViewModel(
    private val engine: OperationsEngine,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
    private val importFileSnapshotProvider: ImportFileSnapshotProvider = NoImportFileSnapshotProvider,
    /** Where a load builds the journal rows; tests pass [EmptyCoroutineContext] to stay synchronous. */
    private val journalContext: CoroutineContext = Dispatchers.Default,
) : LedgerScreen, KeepsForms {
    private val mutableState = MutableStateFlow(OperationsUiState(loading = true))
    private val quoteLoads = LatestLoad(scope)
    private val refreshLoads = LatestLoad(scope, engine::currentVersion)
    override val ledgerLoads get() = refreshLoads

    /**
     * The row saved last, waiting for the reload that shows it. Kept outside the state so a
     * newer reload (a filter change, another device's changes) that supersedes the save's
     * own reload still brings it into view.
     */
    private var pendingHighlightKey: String? = null

    /** The operation a link leads to, looked up in the records of the next load. */
    private var pendingReveal: ((OperationRecord) -> Boolean)? = null
    private var highlightSeq = 0L

    /** The operation just saved in the edit dialog, selected in the list that shows its new id. */
    private var savedRecordId: Long? = null

    /** The ledger revision the records on screen were read at: their ids are the ones of then. */
    private var listedRevision = 0L

    /** The operation Back or Forward returns to, waiting for a list that is up to date. */
    private var pendingReturn: PlaceRow? = null

    /** The whole journal, kept while a filter is on: going back to it reads nothing. */
    private class FullJournal(val version: LedgerVersion?, val invalidations: Int, val shown: OperationsUiState)

    private var fullJournal: FullJournal? = null

    private val editForm = OpenForm(*operationFields)
    private val transferForm = OpenForm(*transferFields)
    val state: StateFlow<OperationsUiState> = mutableState.asStateFlow()

    /** Keeps typed dates meaning the same calendar day after the format region changes. */
    fun onRegionChanged(previousRegion: String) {
        fun String.reformat(): String = DateValidation.reformatDisplayDate(this, previousRegion)
        editForm.restate { it.copy(date = it.date.reformat()) }
        transferForm.restate { it.copy(date = it.date.reformat()) }
        val current = mutableState.value
        fun OperationFilter.reformat() = copy(startDate = startDate?.reformat(), endDate = endDate?.reformat())
        mutableState.value = current.copy(
            filter = current.filter.reformat(),
            listedFilter = current.listedFilter.reformat(),
            editDraft = current.editDraft?.let { it.copy(date = it.date.reformat()) },
            transferDraft = current.transferDraft?.let { it.copy(date = it.date.reformat()) },
        )
    }

    override fun refresh() {
        // Asked for by hand: another program may have written into the file.
        fullJournal = null
        refresh(filter = mutableState.value.filter, notice = null)
    }

    fun refresh(filter: OperationFilter) {
        refresh(filter = filter, notice = null)
    }

    /**
     * Starts the first load as soon as the view model exists, so the engine reads the ledger
     * while the window composes its first frame instead of after it.
     */
    fun startStartupLoad() {
        // Undispatched: the engine call leaves for its background thread right away instead of
        // waiting in the UI queue behind the first composition.
        refresh(filter = mutableState.value.filter, notice = null, start = CoroutineStart.UNDISPATCHED)
    }

    /**
     * The ledger changed: open dialogs, drafts and the message on screen stay as they are.
     * A filter still being typed reloads once it is complete, not now with an error.
     */
    override fun reloadQuietly(reportFailure: Boolean): Boolean {
        val filter = mutableState.value.filter
        if (validateFilter(filter) != null) return false
        load(filter, quiet = true, reportFailure = reportFailure)
        return true
    }

    /**
     * Filter edits arrive on every keystroke. A half-typed date is kept without an error
     * toast (the date field shows its own hint), and the list keeps its period while the other
     * conditions apply; a complete filter reloads and supersedes any load still running for an
     * older filter.
     */
    fun changeFilter(filter: OperationFilter) {
        pendingReturn = null
        keepFullJournal()
        if (validateFilter(filter) != null) {
            mutableState.value = mutableState.value.copy(filter = filter)
            val inEffect = mutableState.value.filterInEffect
            if (inEffect != mutableState.value.listedFilter) {
                mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
                load(inEffect)
            }
            return
        }
        if (!showFullJournal(filter)) refresh(filter = filter, notice = null)
    }

    private fun keepFullJournal() {
        val current = mutableState.value
        if (current.filterActive || !refreshLoads.settled) return
        fullJournal = FullJournal(refreshLoads.currentVersion, refreshLoads.invalidations, current)
    }

    /** Shows the kept journal if [filter] asks for it and the ledger has not changed since. */
    private fun showFullJournal(filter: OperationFilter): Boolean {
        val kept = fullJournal ?: return false
        val current = mutableState.value
        if (filter != OperationFilter() || !current.filterActive) return false
        fullJournal = null
        if (kept.version != refreshLoads.currentVersion || kept.invalidations != refreshLoads.invalidations) return false
        refreshLoads.adopt()
        listedRevision = kept.version?.revision ?: listedRevision
        mutableState.value = current.copy(
            loading = false,
            error = null,
            notice = null,
            filter = filter,
            listedFilter = filter,
            filterTemplateName = null,
            records = kept.shown.records,
            journal = kept.shown.journal,
            totals = kept.shown.totals,
            categories = kept.shown.categories,
        )
        return true
    }

    private fun refresh(
        filter: OperationFilter = mutableState.value.filter,
        notice: String?,
        highlightKey: String? = null,
        start: CoroutineStart = CoroutineStart.DEFAULT,
    ) {
        if (highlightKey != null) {
            pendingHighlightKey = highlightKey
            pendingReveal = null
        }
        val filterError = validateFilter(filter)
        if (filterError != null) {
            mutableState.value = mutableState.value.copy(
                loading = false,
                error = filterError,
                notice = null,
                filter = filter,
            )
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = notice, filter = filter)
        load(filter, start = start)
    }

    private fun load(
        filter: OperationFilter,
        start: CoroutineStart = CoroutineStart.DEFAULT,
        quiet: Boolean = false,
        reportFailure: Boolean = true,
    ) {
        val engineFilter = filter.normalizedForStorage()
        refreshLoads.launch(
            quiet = quiet,
            reportFailure = reportFailure,
            onFailure = { error ->
                mutableState.value = mutableState.value.copy(
                    loading = refreshLoads.loadingAfter(mutableState.value.loading),
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            },
            start = start,
        ) { isCurrent ->
            val revision = engine.ledgerRevision.value
            val snapshot = engine.operationsSnapshot(engineFilter, WALLET_SPARKLINE_DAYS)
            val records = snapshot.records
            val wallets = snapshot.wallets
            // A series too short to draw is dropped; the row keeps its place without it.
            val walletSeries = snapshot.walletSeries
                .filter { it.balances.size >= 2 }
                .associateBy { it.walletId }
            val baseCurrency = snapshot.baseCurrency
            // Parts the engine could not read keep what the screen already shows.
            val loadedState = mutableState.value
            val suggestions = snapshot.suggestions ?: loadedState.toOperationSuggestions()
            val tagColors = (
                snapshot.tagColors
                    ?: loadedState.tagColors.entries.map { app.ledgera.model.TagColor(it.key, it.value) }
                ).associate { it.name.lowercase() to it.color }
            val tagPalette = snapshot.tagPalette ?: loadedState.tagPalette
            val filterCategories = snapshot.filterCategories
            val categories = when {
                filterCategories == null -> loadedState.categories
                engineFilter.recordType == "income" -> filterCategories.income
                engineFilter.recordType == "expense" -> filterCategories.expense
                else -> (filterCategories.income + filterCategories.expense).distinct().sortedBy { it.lowercase() }
            }
            if (!isCurrent()) return@launch
            // The rows depend only on what this load read, so they are built before the
            // write and off the UI thread; a click later only changes the selection.
            val journal = withContext(journalContext) { buildOperationJournal(records, wallets + snapshot.inactiveWallets, tagColors) }
            if (!isCurrent()) return@launch
            fun follow() = FollowedRows(
                mutableState.value.records, listedRevision, records, engine, KeyedRow.Record, { it.id }, { it.key }, { it.content() },
            )
            // The rows of a transfer follow their keys, and it follows them.
            val openTransferId = mutableState.value.transferDraft?.id
            val transferNow = openTransferId?.let { id ->
                val follow = follow()
                val rows = mutableState.value.records.filter { it.transferId == id }
                val idNow = if (rows.isEmpty()) id else rows.firstNotNullOfOrNull { follow.latest(it.id)?.transferId }
                idNow?.let { engine.getTransfer(it) }
            }
            if (!isCurrent()) return@launch
            // Merge into the state as it is now: dialogs, drafts, the transfer quote
            // and imports opened while loading must survive the refresh.
            val currentState = mutableState.value
            val savedKey = pendingHighlightKey
            pendingHighlightKey = null
            val revealed = (pendingReveal?.let { wanted -> records.firstOrNull(wanted) } ?: returned(records))?.journalKey()
            pendingReveal = null
            pendingReturn = null
            if (fullJournal?.version != refreshLoads.currentVersion) fullJournal = null
            val savedShown = savedKey != null && journalKeyShown(records, savedKey)
            val journalHighlight = when {
                revealed != null -> RowHighlight(revealed, ++highlightSeq)
                savedKey == null -> currentState.journalHighlight
                savedShown -> RowHighlight(savedKey, ++highlightSeq)
                else -> null
            }
            val follow = follow()
            listedRevision = revision
            val selectedNow = savedRecordId?.takeIf { id -> records.any { it.id == id } }
                ?: currentState.selectedRecordId?.let { follow.same(it)?.id }
            savedRecordId = null
            val edited = currentState.editDraft?.takeIf { it.id != null }
            val editNow = edited?.id?.let(follow::latest)?.toDraft(tagColors)?.let { editForm.follow(edited, it) }
            val movedTransfer = currentState.transferDraft
            // One opened during this load was read just now: the next load follows it.
            val transferDraft = if (movedTransfer == null || movedTransfer.id != openTransferId) {
                movedTransfer
            } else {
                transferNow?.let { transferForm.follow(movedTransfer, it.toDraft()) }
            }
            val editGone = (edited != null && editNow == null) || (movedTransfer != null && transferDraft == null)
            val loadedNotice = when {
                editGone -> CHANGED_ELSEWHERE_GONE_NOTICE
                savedKey == null || savedShown -> currentState.notice
                currentState.notice == OPERATION_ADDED_NOTICE -> OPERATION_ADDED_HIDDEN_NOTICE
                else -> SAVED_HIDDEN_NOTICE
            }
            mutableState.value = currentState.copy(
                loading = refreshLoads.loadingAfter(currentState.loading),
                error = refreshLoads.errorAfter(currentState.error),
                records = records,
                totals = snapshot.totals,
                filterTemplateName = snapshot.filterTemplateName,
                journal = journal,
                listedFilter = filter,
                wallets = wallets,
                walletSeries = walletSeries,
                baseCurrency = baseCurrency,
                tags = suggestions.tags,
                tagColors = tagColors,
                tagPalette = tagPalette,
                categories = categories,
                noteSuggestions = suggestions.notes,
                incomeCategories = suggestions.incomeCategories,
                expenseCategories = suggestions.expenseCategories,
                incomeNoteSuggestions = suggestions.incomeNotes,
                expenseNoteSuggestions = suggestions.expenseNotes,
                selectedRecordId = selectedNow,
                selectiveDeleteMode = currentState.selectiveDeleteMode,
                selectedBulkRecordIds = currentState.selectedBulkRecordIds.mapNotNullTo(mutableSetOf()) { follow.same(it)?.id },
                selectedBulkTransferIds = currentState.selectedBulkTransferIds
                    .filterTo(mutableSetOf()) { selectedId ->
                        records.any { it.transferId == selectedId }
                    },
                notice = loadedNotice,
                journalHighlight = journalHighlight,
            ).withForms(editNow, transferDraft)
        }
    }

    /** The screen has started showing [highlight]; it is not shown again on recomposition. */
    fun journalHighlightShown(highlight: RowHighlight<String>) {
        if (mutableState.value.journalHighlight == highlight) {
            mutableState.value = mutableState.value.copy(journalHighlight = null)
        }
    }

    /** The journal is in view, or the person scrolls by themselves. */
    fun journalBroughtIntoView() {
        if (mutableState.value.journalWanted) mutableState.value = mutableState.value.copy(journalWanted = false)
    }

    fun toggleWallets() {
        mutableState.value = mutableState.value.copy(walletsOpen = !mutableState.value.walletsOpen)
    }

    fun select(recordId: Long) {
        val record = mutableState.value.records.firstOrNull { it.id == recordId }
        if (record?.transferId != null) {
            mutableState.value = mutableState.value.copy(
                selectedRecordId = null,
                editDraft = null,
                transferDraft = null,
                error = null,
                notice = "Transfer-linked rows are read-only in this beta.1 slice",
            )
            return
        }
        if (record?.type == "mandatory_expense") {
            // The edit dialog only saves income/expense, which would turn the generated
            // mandatory payment into an ordinary expense.
            mutableState.value = mutableState.value.copy(
                selectedRecordId = null,
                editDraft = null,
                transferDraft = null,
                error = null,
                notice = MANDATORY_ROW_READ_ONLY_NOTICE,
            )
            return
        }
        if (record?.relatedDebtId != null) {
            mutableState.value = mutableState.value.copy(
                selectedRecordId = null,
                editDraft = null,
                transferDraft = null,
                error = null,
                notice = "Debt-linked rows are read-only. Use Selective delete to remove them from Operations and debt history.",
            )
            return
        }
        val draft = record?.toDraft()
        editForm.open(draft)
        savedRecordId = null
        mutableState.value = mutableState.value.withForms(draft, null).copy(
            selectedRecordId = recordId,
            error = if (record == null) "Record not found" else null,
            notice = null,
        )
    }

    fun clearSelection() {
        savedRecordId = null
        mutableState.value = mutableState.value.copy(
            selectedRecordId = null,
            selectiveDeleteMode = false,
            selectedBulkRecordIds = emptySet(),
            selectedBulkTransferIds = emptySet(),
            editDraft = null,
            transferDraft = null,
            changedElsewhere = false,
            importPreview = null,
            importPath = null,
            importFileSnapshot = null,
            error = null,
            notice = null,
        )
    }

    fun closeEditDialog() {
        mutableState.value = mutableState.value.copy(
            editDraft = null,
            transferDraft = null,
            changedElsewhere = false,
            error = null,
            notice = null,
        )
    }

    /**
     * The open dialog drops what was typed and shows the entry as another device changed it.
     */
    fun takeChangedVersion() {
        val current = mutableState.value
        mutableState.value = current.withForms(
            current.editDraft?.let { editForm.takeEntry() },
            current.transferDraft?.let { transferForm.takeEntry() },
        )
    }

    private fun OperationsUiState.withForms(edit: OperationDraft?, transfer: TransferDraft?) = copy(
        editDraft = edit,
        transferDraft = transfer,
        formTouched = edit?.let(editForm::touched) ?: transfer?.let(transferForm::touched) ?: false,
        changedElsewhere = edit?.let(editForm::disputed) ?: transfer?.let(transferForm::disputed) ?: false,
    )

    /**
     * Shows the journal narrowed to [filter] instead of whatever it showed. The old rows go at
     * once, and so do the marks of selective delete: rows nobody sees any more must not be deleted.
     * [bringIntoView] is for a person who asked for these very operations; Back has its own place.
     */
    fun show(filter: OperationFilter, bringIntoView: Boolean = false) {
        pendingHighlightKey = null
        pendingReveal = null
        pendingReturn = null
        keepFullJournal()
        clearSelection()
        mutableState.value = mutableState.value.copy(journalHighlight = null, journalWanted = bringIntoView)
        if (showFullJournal(filter)) return
        mutableState.value = mutableState.value.copy(
            records = emptyList(),
            journal = emptyList(),
            totals = null,
        )
        refresh(filter = filter, notice = null)
    }

    /** The operation a person leaves the journal from, to come back to. */
    fun rowOf(recordId: Long): PlaceRow? {
        if (!refreshLoads.settled) return null
        val record = mutableState.value.records.firstOrNull { it.id == recordId } ?: return null
        return record.key?.let { PlaceRow(it, record.looks(), engine.ledgerRevision.value) }
    }

    /**
     * Flashes the operation a person left from. The list is not read for it: one that is out of
     * date is about to be read anyway (see LedgerRefresh). An operation that is gone is not
     * looked for further.
     */
    fun returnTo(row: PlaceRow) {
        pendingReturn = row
        if (!refreshLoads.settled) return
        val record = returned(mutableState.value.records)
        pendingReturn = null
        if (record != null) {
            mutableState.value = mutableState.value.copy(
                journalHighlight = RowHighlight(record.journalKey(), ++highlightSeq),
            )
        }
    }

    private fun returned(records: List<OperationRecord>): OperationRecord? =
        pendingReturn?.findIn(records, engine, KeyedRow.Record, { it.key }, { it.looks() })

    private fun OperationRecord.looks(): List<Any?> = listOf(type, date, walletId, amountOriginal, currency, note)

    /** The filter under which [wanted] is listed: the one in effect, or none if that hides it. */
    fun filterShowing(wanted: (OperationRecord) -> Boolean): OperationFilter =
        if (mutableState.value.records.any(wanted)) mutableState.value.filter else OperationFilter()

    /**
     * Brings an operation into view and flashes it, dropping a filter that hides it. One that is
     * gone by now is not looked for: the journal just opens.
     */
    fun reveal(wanted: (OperationRecord) -> Boolean) {
        val filter = filterShowing(wanted)
        pendingHighlightKey = null
        pendingReturn = null
        if (filter != mutableState.value.filter) keepFullJournal()
        clearSelection()
        // Reading a long journal again only to flash one of its rows would be felt.
        val listed = mutableState.value.records.firstOrNull(wanted)
        if (listed != null && refreshLoads.settled && validateFilter(filter) == null) {
            pendingReveal = null
            mutableState.value = mutableState.value.copy(
                journalHighlight = RowHighlight(listed.journalKey(), ++highlightSeq),
            )
            return
        }
        pendingReveal = wanted
        refresh(filter = filter, notice = null)
    }

    fun selectFirst() {
        mutableState.value.records.firstOrNull()?.let { select(it.id) }
    }

    fun selectLast() {
        mutableState.value.records.lastOrNull()?.let { select(it.id) }
    }

    fun clearFeedback() {
        mutableState.value = mutableState.value.copy(error = null, notice = null)
    }

    fun clearNotice() {
        mutableState.value = mutableState.value.copy(notice = null)
    }

    fun previewImportRecords(path: String?) {
        val normalizedPath = path?.trim().orEmpty()
        if (normalizedPath.isEmpty()) {
            return
        }
        val format = importExportFormat(normalizedPath)
        if (format == null) {
            mutableState.value = mutableState.value.copy(
                error = "Unsupported operations file format. Use .csv or .xlsx",
                notice = null,
            )
            return
        }
        mutableState.value = mutableState.value.copy(
            loading = true,
            error = null,
            notice = null,
            importPreview = null,
            importPath = normalizedPath,
            importFileSnapshot = importFileSnapshotProvider.snapshot(normalizedPath),
        )
        launchSafely {
            runCatching {
                val result = when (format) {
                    OperationsFileFormat.Csv -> engine.previewImportRecordsCsv(normalizedPath)
                    OperationsFileFormat.Xlsx -> engine.previewImportRecordsXlsx(normalizedPath)
                }
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    importPreview = result,
                    importPath = normalizedPath,
                    importFileSnapshot = importFileSnapshotProvider.snapshot(normalizedPath),
                    error = null,
                    notice = null,
                )
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    importPreview = null,
                    importPath = null,
                    importFileSnapshot = null,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun previewImportRecordsCsv(path: String?) = previewImportRecords(path)

    fun cancelImportPreview() {
        mutableState.value = mutableState.value.copy(
            importPreview = null,
            importPath = null,
            importFileSnapshot = null,
            error = null,
        )
    }

    fun confirmImportRecords() {
        val path = mutableState.value.importPath
        if (path.isNullOrBlank()) {
            mutableState.value = mutableState.value.copy(error = "Import file is required", notice = null)
            return
        }
        if (mutableState.value.importPreview?.blockingErrors == true) {
            mutableState.value = mutableState.value.copy(
                loading = false,
                error = "Import preview has blocking errors. Fix the file and run preview again.",
                notice = null,
            )
            return
        }
        val expectedSnapshot = mutableState.value.importFileSnapshot
        val currentSnapshot = importFileSnapshotProvider.snapshot(path)
        if (expectedSnapshot != null && currentSnapshot != expectedSnapshot) {
            mutableState.value = mutableState.value.copy(
                loading = false,
                error = "Import file changed after preview. Run preview again.",
                notice = null,
            )
            return
        }
        val format = importExportFormat(path)
        if (format == null) {
            mutableState.value = mutableState.value.copy(
                error = "Unsupported operations file format. Use .csv or .xlsx",
                notice = null,
            )
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val result = when (format) {
                    OperationsFileFormat.Csv -> engine.importRecordsCsv(path)
                    OperationsFileFormat.Xlsx -> engine.importRecordsXlsx(path)
                }
                mutableState.value = mutableState.value.copy(
                    selectedRecordId = null,
                    editDraft = null,
                    transferDraft = null,
                    importPreview = null,
                    importPath = null,
                    importFileSnapshot = null,
                    selectiveDeleteMode = false,
                    selectedBulkRecordIds = emptySet(),
                    selectedBulkTransferIds = emptySet(),
                )
                refresh(notice = importNotice(result))
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun confirmImportRecordsCsv() = confirmImportRecords()

    fun exportRecords(path: String?) {
        val normalizedPath = path?.trim().orEmpty()
        if (normalizedPath.isNotEmpty()) exportRecords(SaveTarget(normalizedPath))
    }

    fun exportRecords(target: SaveTarget) {
        val format = importExportFormat(target.path)
        if (format == null) {
            mutableState.value = mutableState.value.copy(
                error = "Unsupported operations file format. Use .csv or .xlsx",
                notice = null,
            )
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val result = target.write { path ->
                    when (format) {
                        OperationsFileFormat.Csv -> engine.exportRecordsCsv(path)
                        OperationsFileFormat.Xlsx -> engine.exportRecordsXlsx(path)
                    }
                }
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = null,
                    notice = "Exported ${result.exportedRows} rows to ${target.shownAs}",
                )
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun exportRecordsCsv(path: String?) = exportRecords(path)

    fun startSelectiveDelete() {
        mutableState.value = mutableState.value.copy(
            selectiveDeleteMode = true,
            selectedBulkRecordIds = emptySet(),
            selectedBulkTransferIds = emptySet(),
            selectedRecordId = null,
            editDraft = null,
            transferDraft = null,
            error = null,
            notice = null,
        )
    }

    fun cancelSelectiveDelete() {
        mutableState.value = mutableState.value.copy(
            selectiveDeleteMode = false,
            selectedBulkRecordIds = emptySet(),
            selectedBulkTransferIds = emptySet(),
            error = null,
            notice = null,
        )
    }

    fun toggleBulkRecord(recordId: Long) {
        if (recordId <= 0) {
            mutableState.value = mutableState.value.copy(error = "Record is required", notice = null)
            return
        }
        val record = mutableState.value.records.firstOrNull { it.id == recordId }
        if (record == null) {
            mutableState.value = mutableState.value.copy(error = "Record not found", notice = null)
            return
        }
        if (
            record.transferId != null ||
            (record.type != "income" && record.type != "expense" && record.type != "mandatory_expense") ||
            isTransferCommissionMarker(record.note)
        ) {
            mutableState.value = mutableState.value.copy(
                error = "This record cannot be selected for bulk delete",
                notice = null,
            )
            return
        }
        mutableState.value = mutableState.value.copy(
            selectiveDeleteMode = true,
            selectedBulkRecordIds = toggleId(mutableState.value.selectedBulkRecordIds, recordId),
            error = null,
            notice = null,
        )
    }

    fun toggleBulkTransfer(transferId: Long) {
        if (transferId <= 0) {
            mutableState.value = mutableState.value.copy(error = "Transfer is required", notice = null)
            return
        }
        if (mutableState.value.records.none { it.transferId == transferId }) {
            mutableState.value = mutableState.value.copy(error = "Transfer not found", notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(
            selectiveDeleteMode = true,
            selectedBulkTransferIds = toggleId(mutableState.value.selectedBulkTransferIds, transferId),
            error = null,
            notice = null,
        )
    }

    fun updateDraft(draft: OperationDraft) {
        mutableState.value = mutableState.value.withForms(draft, null).copy(error = null, notice = null)
    }

    fun selectTransfer(transferId: Long) {
        mutableState.value = mutableState.value.copy(
            loading = true,
            selectedRecordId = null,
            editDraft = null,
            transferDraft = null,
            changedElsewhere = false,
            error = null,
            notice = null,
        )
        launchSafely {
            runCatching {
                val transfer = engine.getTransfer(transferId)
                    ?: error("Transfer not found: $transferId")
                val draft = transfer.toDraft()
                transferForm.open(draft)
                mutableState.value = mutableState.value.withForms(null, draft).copy(
                    loading = false,
                    error = null,
                    notice = null,
                )
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun updateTransferDraft(draft: TransferDraft) {
        mutableState.value = mutableState.value.withForms(null, draft).copy(error = null, notice = null)
    }

    fun create(request: CreateOperationRequest) {
        val validationError = validate(request)
        if (validationError != null) {
            mutableState.value = mutableState.value.copy(error = validationError, notice = null)
            return
        }
        val normalizedRequest = request.copy(
            date = request.date.toStorageDate(),
            amountOriginal = MoneyValidation.normalizeDecimalText(request.amountOriginal),
            rateAtOperation = MoneyValidation.normalizeDecimalText(request.rateAtOperation),
            amountBase = MoneyValidation.normalizeDecimalText(request.amountBase),
        )
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val created = engine.createRecordWithTagColors(normalizedRequest)
                refresh(notice = OPERATION_ADDED_NOTICE, highlightKey = recordJournalKey(created.id))
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun createTransfer(request: CreateTransferRequest) {
        val validationError = validate(request)
        if (validationError != null) {
            mutableState.value = mutableState.value.copy(error = validationError, notice = null)
            return
        }
        val normalizedRequest = request.copy(
            date = request.date.toStorageDate(),
            amount = MoneyValidation.normalizeDecimalText(request.amount),
            commissionAmount = MoneyValidation.normalizeDecimalText(request.commissionAmount),
        )
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val result = engine.createTransfer(normalizedRequest)
                refresh(
                    notice = transferNotice(normalizedRequest, mutableState.value.wallets),
                    highlightKey = transferJournalKey(result.transferId),
                )
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun createCurrencyTransfer(request: CurrencyTransferRequest, onSuccess: () -> Unit = {}) {
        val dateError = DateValidation.validateDmyNotFuture(request.date)
        val selectedWalletCurrencies = walletCurrencies(request.fromWalletId, request.toWalletId)
        val error = when {
            request.fromWalletId <= 0 || request.toWalletId <= 0 || request.fromWalletId == request.toWalletId -> "Select different source and target wallets"
            dateError != null -> dateError
            MoneyValidation.validatePositiveAmount(request.amount) != null -> "Transfer amount must be positive"
            !CurrencyValidation.isSupportedCurrency(request.amountCurrency) -> "Select a valid amount currency"
            selectedWalletCurrencies.isNotEmpty() &&
                request.amountCurrency.trim().uppercase() !in selectedWalletCurrencies ->
                "Amount currency must match the source or target wallet"
            else -> null
        }
        if (error != null) {
            mutableState.value = mutableState.value.copy(error = error, notice = null, currencyTransferQuote = null)
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null, currencyTransferQuote = null)
        val normalizedRequest = request.copy(
            date = request.date.toStorageDate(),
            amount = MoneyValidation.normalizeDecimalText(request.amount),
            commissionAmount = MoneyValidation.normalizeDecimalText(request.commissionAmount),
        )
        launchSafely {
            runCatching {
                val result = engine.createCurrencyTransfer(normalizedRequest)
                onSuccess()
                refresh(
                    notice = "Transfer created",
                    highlightKey = transferJournalKey(result.id),
                )
            }.onFailure { failure ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = failure.message ?: failure::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    private fun walletCurrencies(fromWalletId: Long, toWalletId: Long): Set<String> =
        mutableState.value.wallets
            .filter { it.id == fromWalletId || it.id == toWalletId }
            .map { it.currency.trim().uppercase() }
            .toSet()

    fun quoteCurrencyTransfer(request: CurrencyTransferRequest) {
        mutableState.value = mutableState.value.copy(error = null, currencyTransferQuote = null)
        quoteLoads.launch(
            onFailure = { failure ->
                mutableState.value = mutableState.value.copy(error = failure.message ?: "Unable to calculate transfer")
            },
        ) { isCurrent ->
            val quote = engine.quoteCurrencyTransfer(
                request.copy(
                    date = request.date.toStorageDate(),
                    amount = MoneyValidation.normalizeDecimalText(request.amount),
                    commissionAmount = MoneyValidation.normalizeDecimalText(request.commissionAmount),
                )
            )
            if (isCurrent()) {
                mutableState.value = mutableState.value.copy(currencyTransferQuote = quote)
            }
        }
    }

    override fun keptForms(): List<KeptForm> {
        val current = mutableState.value
        return listOfNotNull(
            current.editDraft?.let { draft ->
                listOf("edit", current.records.firstOrNull { it.id == draft.id }?.key, editForm.entry?.kept(), draft.kept())
            },
            current.transferDraft?.let { draft ->
                listOf("transfer", current.records.firstOrNull { it.transferId == draft.id }?.key, transferForm.entry?.kept(), draft.kept())
            },
        )
    }

    override suspend fun awaitEntries(): Boolean = state.first { !it.loading }.error == null

    override fun reopen(form: KeptForm) {
        val key = form[1] as String?
        val current = mutableState.value
        if (form[0] == "edit") {
            val entry = keptOperationDraft(form[2])
            val colors = current.tagColors
            val record = current.records.keptRow(key, entry, { it.id == entry.id }, { it.key }) { it.toDraft(colors) }
            if (record == null) return reportGone()
            mutableState.value = current.withForms(editForm.reopen(entry, keptOperationDraft(form[3]), record.toDraft(colors)), null)
                .copy(selectedRecordId = record.id)
        } else {
            val entry = keptTransferDraft(form[2])
            val local = key == null || key.startsWith(LOCAL_KEY_PREFIX)
            val id = current.records.firstOrNull { if (local) it.transferId == entry.id else it.key == key }?.transferId
                ?: return reportGone()
            launchSafely {
                val now = runCatching { engine.getTransfer(id) }.getOrNull()?.toDraft()
                if (now == null || (local && now != entry)) return@launchSafely reportGone()
                mutableState.value = mutableState.value.withForms(null, transferForm.reopen(entry, keptTransferDraft(form[3]), now))
            }
        }
    }

    private fun reportGone() {
        mutableState.value = mutableState.value.copy(notice = CHANGED_ELSEWHERE_GONE_NOTICE)
    }

    fun updateSelected() {
        if (mutableState.value.editDraft?.id == null) {
            mutableState.value = mutableState.value.copy(error = "Select a record first", notice = null)
            return
        }
        val validationError = mutableState.value.editDraft?.let(::validate)
        if (validationError != null) {
            mutableState.value = mutableState.value.copy(error = validationError, notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                if (!formReadyToSave()) return@launchSafely
                val draft = mutableState.value.editDraft
                val id = draft?.id ?: return@launchSafely
                val request = draft.withHistoricalRate().toUpdateRequest()
                // A date change renumbers record ids, so the list to come selects the id the engine returns.
                val updated = engine.updateRecordWithTagColors(id, request)
                savedRecordId = updated.id
                mutableState.value = mutableState.value.copy(selectedRecordId = null, editDraft = null)
                refresh(notice = "Operation updated", highlightKey = recordJournalKey(updated.id))
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun updateSelectedTransfer() {
        val draft = mutableState.value.transferDraft
        if (draft == null) {
            mutableState.value = mutableState.value.copy(error = "Select a transfer first", notice = null)
            return
        }
        val validationError = validate(draft)
        if (validationError != null) {
            mutableState.value = mutableState.value.copy(error = validationError, notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                if (!formReadyToSave()) return@launchSafely
                val current = mutableState.value.transferDraft ?: return@launchSafely
                val result = engine.updateTransfer(current.id, current.toUpdateRequest())
                mutableState.value = mutableState.value.copy(transferDraft = null)
                refresh(
                    notice = "Transfer updated",
                    highlightKey = transferJournalKey(result.transferId),
                )
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    /**
     * Before what is selected is deleted by its ids: they are the ones of the list on screen,
     * and a change since may have given them to other operations.
     */
    private suspend fun catchUp() {
        check(refreshLoads.catchUp { load(mutableState.value.filterInEffect, quiet = true) }) { JOURNAL_CHANGED_ERROR }
    }

    /**
     * Before the open form is saved. False when a change that arrived just now ends the save: the
     * entry is gone, or the same field changed and the person has not seen that yet.
     */
    private suspend fun formReadyToSave(): Boolean {
        val known = mutableState.value.changedElsewhere
        check(refreshLoads.catchUp { load(mutableState.value.filterInEffect, quiet = true) }) { LEDGER_CHANGED_ERROR }
        val current = mutableState.value
        val open = current.editDraft != null || current.transferDraft != null
        if (open && (known || !current.changedElsewhere)) return true
        mutableState.value = current.copy(loading = false)
        return false
    }

    fun deleteSelected() {
        if (mutableState.value.selectedRecordId == null) {
            mutableState.value = mutableState.value.copy(error = "Select a record first", notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                catchUp()
                engine.deleteRecord(checkNotNull(mutableState.value.selectedRecordId) { JOURNAL_CHANGED_ERROR })
                mutableState.value = mutableState.value.copy(selectedRecordId = null, editDraft = null)
                refresh(notice = "Operation deleted")
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun deleteSelectedTransfer() {
        if (mutableState.value.transferDraft == null) {
            mutableState.value = mutableState.value.copy(error = "Select a transfer first", notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                catchUp()
                engine.deleteTransfer(checkNotNull(mutableState.value.transferDraft) { JOURNAL_CHANGED_ERROR }.id)
                mutableState.value = mutableState.value.copy(transferDraft = null)
                refresh(notice = "Transfer deleted")
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    /** The wallets to warn about in a delete confirmation. */
    suspend fun overdraftsAfterDelete(recordIds: List<Long>, transferIds: List<Long>): List<WalletOverdraft> =
        engine.overdraftWarnings(recordIds, transferIds)

    fun deleteAllOperations() {
        if (mutableState.value.filterActive) {
            mutableState.value = mutableState.value.copy(error = null, notice = DELETE_ALL_FILTERED_NOTICE)
            return
        }
        if (!mutableState.value.hasBulkDeleteCandidates) {
            mutableState.value = mutableState.value.copy(
                error = null,
                notice = "No operations, transfers, mandatory, or debt-linked rows to delete",
            )
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val result = engine.deleteAllOperations()
                mutableState.value = mutableState.value.copy(
                    selectedRecordId = null,
                    editDraft = null,
                    transferDraft = null,
                    selectiveDeleteMode = false,
                    selectedBulkRecordIds = emptySet(),
                    selectedBulkTransferIds = emptySet(),
                )
                refresh(notice = deleteNotice(result))
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun deleteSelectedOperations() {
        fun recordIds() = mutableState.value.selectedBulkRecordIds.toList().sorted()
        fun transferIds() = mutableState.value.selectedBulkTransferIds.toList().sorted()
        if (recordIds().isEmpty() && transferIds().isEmpty()) {
            mutableState.value = mutableState.value.copy(error = "Select at least one operation or transfer", notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                catchUp()
                check(recordIds().isNotEmpty() || transferIds().isNotEmpty()) { JOURNAL_CHANGED_ERROR }
                val result = engine.deleteOperationsSelection(recordIds(), transferIds())
                mutableState.value = mutableState.value.copy(
                    selectedRecordId = null,
                    editDraft = null,
                    transferDraft = null,
                    selectiveDeleteMode = false,
                    selectedBulkRecordIds = emptySet(),
                    selectedBulkTransferIds = emptySet(),
                )
                refresh(notice = deleteNotice(result))
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    private fun validate(request: CreateOperationRequest): String? =
        OperationValidation.validateFields(
            type = request.type,
            date = request.date,
            walletId = request.walletId,
            amountOriginal = request.amountOriginal,
            currency = request.currency,
            category = request.category,
            tagsText = request.tags.joinToString(", "),
            baseCurrency = mutableState.value.baseCurrency,
        )

    private fun validate(request: UpdateOperationRequest): String? =
        OperationValidation.validateFields(
            type = request.type,
            date = request.date,
            walletId = request.walletId,
            amountOriginal = request.amountOriginal,
            currency = request.currency,
            category = request.category,
            tagsText = request.tags.joinToString(", "),
            baseCurrency = mutableState.value.baseCurrency,
        )

    private fun validate(request: CreateTransferRequest): String? =
        OperationValidation.validateTransferFields(
            fromWalletId = request.fromWalletId,
            toWalletId = request.toWalletId,
            date = request.date,
            amount = request.amount,
            currency = request.currency,
            commissionAmount = request.commissionAmount,
            commissionCurrency = request.commissionCurrency,
            baseCurrency = mutableState.value.baseCurrency,
            wallets = mutableState.value.wallets,
        )

    private fun validate(draft: TransferDraft): String? =
        OperationValidation.validateTransferFields(
            fromWalletId = draft.fromWalletId,
            toWalletId = draft.toWalletId,
            date = draft.date,
            amount = draft.amount,
            currency = draft.currency,
            commissionAmount = "0",
            commissionCurrency = "",
            baseCurrency = mutableState.value.baseCurrency,
            wallets = mutableState.value.wallets,
        )

    private fun validate(draft: OperationDraft): String? =
        OperationValidation.validateFields(
            type = draft.type,
            date = draft.date,
            walletId = draft.walletId,
            amountOriginal = draft.amountOriginal,
            currency = draft.currency,
            category = draft.category,
            tagsText = draft.tagsText,
            baseCurrency = mutableState.value.baseCurrency,
        )

    private fun transferNotice(
        request: CreateTransferRequest,
        wallets: List<WalletOption>,
    ): String {
        val fromWallet = wallets.firstOrNull { it.id == request.fromWalletId }?.name ?: "wallet #${request.fromWalletId}"
        val toWallet = wallets.firstOrNull { it.id == request.toWalletId }?.name ?: "wallet #${request.toWalletId}"
        return "Transfer created: $fromWallet -> $toWallet, ${request.amount} ${request.currency}"
    }

    private fun importNotice(result: OperationImportResult): String {
        val base = "Imported ${result.imported} rows"
        return if (result.skipped > 0 || result.errors.isNotEmpty()) {
            val firstError = result.errors.firstOrNull()
            if (firstError == null) {
                "$base. Skipped ${result.skipped} rows"
            } else {
                "$base. Skipped ${result.skipped} rows. First error: $firstError"
            }
        } else {
            base
        }
    }

    private fun deleteNotice(result: OperationDeleteResult): String {
        val base =
            "Deleted ${result.deletedRecords} records, ${result.deletedTransfers} transfers, and ${result.deletedDebtLinkedRecords} debt-linked records"
        return if (result.skippedRecords > 0) {
            "$base. Skipped ${result.skippedRecords} unsupported linked records"
        } else {
            base
        }
    }

    private fun toggleId(ids: Set<Long>, id: Long): Set<Long> =
        if (ids.contains(id)) ids - id else ids + id

    private fun OperationRecord.toDraft(colors: Map<String, String> = mutableState.value.tagColors): OperationDraft =
        OperationDraft(
            id = id,
            type = type,
            date = date.toDisplayDate(),
            walletId = walletId,
            amountOriginal = amountOriginal.inputText(),
            currency = currency,
            rateAtOperation = rateAtOperation,
            amountBase = amountBase.toDecimalText(),
            category = category,
            note = note,
            tagsText = tags.joinToString(", "),
            tagColors = tags.associateWith { tag -> colors[tag.lowercase()].orEmpty() },
        )

    private fun app.ledgera.model.TransferDetails.toDraft(): TransferDraft =
        TransferDraft(
            id = id,
            fromWalletId = fromWalletId,
            toWalletId = toWalletId,
            date = date.toDisplayDate(),
            amount = amountOriginal.inputText(),
            currency = currency,
            note = note,
        )

    /**
     * The stored base amount is history: an edit that keeps the date and the
     * currency keeps the rate the operation was recorded with. Only a new date
     * or currency asks the engine for the rate again (rate "1" = resolve).
     */
    private fun OperationDraft.withHistoricalRate(): OperationDraft {
        val historicalRate = mutableState.value.records
            .firstOrNull { it.id == id }
            ?.takeIf { original ->
                original.currency.equals(currency, ignoreCase = true) &&
                    original.date == date.toStorageDate()
            }
            ?.rateAtOperation
        return if (historicalRate != null) {
            copy(rateAtOperation = historicalRate)
        } else {
            copy(rateAtOperation = "1", amountBase = amountOriginal)
        }
    }

    private fun OperationDraft.toUpdateRequest(): UpdateOperationRequest =
        UpdateOperationRequest(
            type = type,
            date = date.toStorageDate(),
            walletId = walletId,
            amountOriginal = MoneyValidation.normalizeDecimalText(amountOriginal),
            currency = currency,
            rateAtOperation = MoneyValidation.normalizeDecimalText(rateAtOperation),
            amountBase = MoneyValidation.normalizeDecimalText(amountBase),
            category = category,
            note = note,
            tags = OperationValidation.parseTags(tagsText),
            // With the saved ones: a tag left without a color on purpose keeps having none.
            tagColors = mutableState.value.tagColors + tagColors,
        )

    private fun TransferDraft.toUpdateRequest(): UpdateTransferRequest =
        UpdateTransferRequest(
            fromWalletId = fromWalletId,
            toWalletId = toWalletId,
            date = date.toStorageDate(),
            amount = MoneyValidation.normalizeDecimalText(amount),
            currency = currency,
            note = note,
        )

    private fun launchSafely(block: suspend () -> Unit): Job? =
        try {
            scope.launch { block() }
        } catch (error: Throwable) {
            mutableState.value = mutableState.value.copy(
                loading = false,
                error = error.message ?: error::class.simpleName ?: "Unknown error",
                notice = null,
            )
            null
        }
}

private fun OperationsUiState.toOperationSuggestions(): OperationSuggestions =
    OperationSuggestions(
        tags = tags,
        incomeCategories = incomeCategories,
        expenseCategories = expenseCategories,
        notes = noteSuggestions,
        incomeNotes = incomeNoteSuggestions,
        expenseNotes = expenseNoteSuggestions,
    )

private fun validateFilter(filter: OperationFilter): String? {
    filter.startDate?.let { DateValidation.validateOptionalDmy(it)?.let { error -> return "From: $error" } }
    filter.endDate?.let { DateValidation.validateOptionalDmy(it)?.let { error -> return "To: $error" } }
    return null
}

private fun OperationFilter.normalizedForStorage(): OperationFilter =
    copy(
        startDate = startDate?.toStorageDate(),
        endDate = endDate?.toStorageDate(),
    )

/** The filter of a figure as the journal's date fields show it. */
internal fun OperationFilter.fromEngineDates(): OperationFilter =
    copy(startDate = startDate?.toDisplayDate(), endDate = endDate?.toDisplayDate())

private fun String.toStorageDate(): String =
    DateValidation.formatGuiDateToYmd(this) ?: trim()

private fun String.toDisplayDate(): String =
    DateValidation.formatYmdToDmy(this).ifBlank { trim() }

private enum class OperationsFileFormat {
    Csv,
    Xlsx,
}

private fun importExportFormat(path: String): OperationsFileFormat? =
    when (path.substringAfterLast('.', missingDelimiterValue = "").lowercase()) {
        "csv" -> OperationsFileFormat.Csv
        "xlsx" -> OperationsFileFormat.Xlsx
        else -> null
    }

fun interface ImportFileSnapshotProvider {
    fun snapshot(path: String): String?
}

private object NoImportFileSnapshotProvider : ImportFileSnapshotProvider {
    override fun snapshot(path: String): String? = null
}
