package app.ledgera.operations

import app.ledgera.bridge.OperationsEngine
import app.ledgera.model.CreateOperationRequest
import app.ledgera.model.CreateTransferRequest
import app.ledgera.model.CurrencyTransferRequest
import app.ledgera.model.CurrencyTransferQuote
import app.ledgera.model.OperationDraft
import app.ledgera.model.OperationDeleteResult
import app.ledgera.model.OperationFilter
import app.ledgera.model.OperationImportResult
import app.ledgera.model.OperationRecord
import app.ledgera.model.OperationSuggestions
import app.ledgera.model.TransferDraft
import app.ledgera.model.UpdateOperationRequest
import app.ledgera.model.UpdateTransferRequest
import app.ledgera.model.WalletBalanceSeries
import app.ledgera.model.WalletOption
import app.ledgera.validation.DateValidation
import app.ledgera.validation.CurrencyValidation
import app.ledgera.validation.MoneyValidation
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

data class OperationsUiState(
    val loading: Boolean = false,
    val records: List<OperationRecord> = emptyList(),
    val wallets: List<WalletOption> = emptyList(),
    /** Sparkline series by wallet id; a wallet without an entry shows no sparkline. */
    val walletSeries: Map<Long, WalletBalanceSeries> = emptyMap(),
    val baseCurrency: String = "KZT",
    val tags: List<String> = emptyList(),
    val tagColors: Map<String, String> = emptyMap(),
    val tagPalette: List<String> = emptyList(),
    val categories: List<String> = emptyList(),
    val noteSuggestions: List<String> = emptyList(),
    val incomeCategories: List<String> = emptyList(),
    val expenseCategories: List<String> = emptyList(),
    val incomeNoteSuggestions: List<String> = emptyList(),
    val expenseNoteSuggestions: List<String> = emptyList(),
    val filter: OperationFilter = OperationFilter(),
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
) {
    /** True while a filter narrows the list; "Delete all" still deletes the whole ledger. */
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

internal const val MANDATORY_ROW_READ_ONLY_NOTICE =
    "Mandatory payment rows are read-only here. Edit the template on the Mandatory tab or use Selective delete."

/** Days covered by the wallet sparklines on the Operations tab. */
const val WALLET_SPARKLINE_DAYS = 30

class OperationsViewModel(
    private val engine: OperationsEngine,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
    private val importFileSnapshotProvider: ImportFileSnapshotProvider = NoImportFileSnapshotProvider,
) {
    private val mutableState = MutableStateFlow(OperationsUiState(loading = true))
    private var quoteJob: Job? = null
    private var quoteGeneration = 0L
    private var refreshJob: Job? = null
    private var refreshGeneration = 0L
    val state: StateFlow<OperationsUiState> = mutableState.asStateFlow()

    /** Keeps typed dates meaning the same calendar day after the format region changes. */
    fun onRegionChanged(previousRegion: String) {
        fun String.reformat(): String = DateValidation.reformatDisplayDate(this, previousRegion)
        val current = mutableState.value
        mutableState.value = current.copy(
            filter = current.filter.copy(
                startDate = current.filter.startDate?.reformat(),
                endDate = current.filter.endDate?.reformat(),
            ),
            editDraft = current.editDraft?.let { it.copy(date = it.date.reformat()) },
            transferDraft = current.transferDraft?.let { it.copy(date = it.date.reformat()) },
        )
    }

    fun refresh(filter: OperationFilter = mutableState.value.filter) {
        refresh(filter = filter, notice = null)
    }

    /**
     * Filter edits arrive on every keystroke. A half-typed date is kept without an error
     * toast (the date field shows its own hint) and does not reload; a complete filter
     * reloads and supersedes any load still running for an older filter.
     */
    fun changeFilter(filter: OperationFilter) {
        if (validateFilter(filter) != null) {
            mutableState.value = mutableState.value.copy(filter = filter)
            return
        }
        refresh(filter = filter, notice = null)
    }

    private fun refresh(filter: OperationFilter = mutableState.value.filter, notice: String?) {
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
        val engineFilter = filter.normalizedForStorage()
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = notice, filter = filter)
        refreshJob?.cancel()
        val generation = ++refreshGeneration
        refreshJob = launchSafely {
            runCatching {
                val currentWallets = engine.walletCurrentBalances()
                val wallets = currentWallets.ifEmpty {
                    engine.walletBalances().ifEmpty { engine.listWallets() }
                }
                // Sparklines end at the balance shown next to them, which only holds for
                // current-rate balances; a failed series load just hides the sparklines.
                val walletSeries = if (currentWallets.isEmpty()) {
                    emptyMap()
                } else {
                    runCatching { engine.walletBalanceSeries(WALLET_SPARKLINE_DAYS) }
                        .getOrDefault(emptyList())
                        .filter { it.balances.size >= 2 }
                        .associateBy { it.walletId }
                }
                val baseCurrency = engine.baseCurrency()
                val records = engine.listRecords(engineFilter)
                val loadedState = mutableState.value
                val suggestions = runCatching { engine.operationSuggestions() }
                    .getOrElse { loadedState.toOperationSuggestions() }
                val tagColors = runCatching { engine.listTagColors() }
                    .getOrElse { loadedState.tagColors.entries.map { app.ledgera.model.TagColor(it.key, it.value) } }
                    .associate { it.name.lowercase() to it.color }
                val tagPalette = runCatching { engine.tagColorPalette() }
                    .getOrElse { loadedState.tagPalette }
                val categories = when (engineFilter.recordType) {
                    "income" -> suggestions.incomeCategories
                    "expense" -> suggestions.expenseCategories
                    else -> (suggestions.incomeCategories + suggestions.expenseCategories).distinct()
                }
                if (generation != refreshGeneration) return@runCatching
                // Merge into the state as it is now: dialogs, drafts, the transfer quote
                // and imports opened while loading must survive the refresh.
                val currentState = mutableState.value
                mutableState.value = currentState.copy(
                    loading = false,
                    records = records,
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
                    filter = filter,
                    selectedRecordId = currentState.selectedRecordId?.takeIf { selectedId ->
                        records.any { it.id == selectedId }
                    },
                    selectiveDeleteMode = currentState.selectiveDeleteMode,
                    selectedBulkRecordIds = currentState.selectedBulkRecordIds
                        .filterTo(mutableSetOf()) { selectedId ->
                            records.any { it.id == selectedId }
                        },
                    selectedBulkTransferIds = currentState.selectedBulkTransferIds
                        .filterTo(mutableSetOf()) { selectedId ->
                            records.any { it.transferId == selectedId }
                        },
                    editDraft = currentState.editDraft?.takeIf { draft ->
                        draft.id != null && records.any { it.id == draft.id }
                    },
                    error = null,
                    notice = notice,
                )
            }.onFailure { error ->
                if (error is kotlinx.coroutines.CancellationException || generation != refreshGeneration) {
                    return@onFailure
                }
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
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
        mutableState.value = mutableState.value.copy(
            selectedRecordId = recordId,
            editDraft = record?.toDraft(),
            transferDraft = null,
            error = if (record == null) "Record not found" else null,
            notice = null,
        )
    }

    fun clearSelection() {
        mutableState.value = mutableState.value.copy(
            selectedRecordId = null,
            selectiveDeleteMode = false,
            selectedBulkRecordIds = emptySet(),
            selectedBulkTransferIds = emptySet(),
            editDraft = null,
            transferDraft = null,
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
            error = null,
            notice = null,
        )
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
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val result = when (format) {
                    OperationsFileFormat.Csv -> engine.exportRecordsCsv(normalizedPath)
                    OperationsFileFormat.Xlsx -> engine.exportRecordsXlsx(normalizedPath)
                }
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = null,
                    notice = "Exported ${result.exportedRows} rows to ${result.path}",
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
        mutableState.value = mutableState.value.copy(editDraft = draft, error = null, notice = null)
    }

    fun selectTransfer(transferId: Long) {
        mutableState.value = mutableState.value.copy(
            loading = true,
            selectedRecordId = null,
            editDraft = null,
            transferDraft = null,
            error = null,
            notice = null,
        )
        launchSafely {
            runCatching {
                val transfer = engine.getTransfer(transferId)
                    ?: error("Transfer not found: $transferId")
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    transferDraft = transfer.toDraft(),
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
        mutableState.value = mutableState.value.copy(transferDraft = draft, error = null, notice = null)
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
                engine.createRecordWithTagColors(normalizedRequest)
                refresh(notice = "Operation added")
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
                refresh(notice = transferNotice(result.transferId, normalizedRequest, mutableState.value.wallets))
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
                refresh(notice = "Currency transfer created (id=${result.id})")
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
        quoteJob?.cancel()
        val generation = ++quoteGeneration
        mutableState.value = mutableState.value.copy(error = null, currencyTransferQuote = null)
        quoteJob = scope.launch {
            runCatching {
                engine.quoteCurrencyTransfer(
                    request.copy(
                        date = request.date.toStorageDate(),
                        amount = MoneyValidation.normalizeDecimalText(request.amount),
                        commissionAmount = MoneyValidation.normalizeDecimalText(request.commissionAmount),
                    )
                )
            }
                .onSuccess { quote ->
                    if (generation == quoteGeneration) {
                        mutableState.value = mutableState.value.copy(currencyTransferQuote = quote)
                    }
                }
                .onFailure { failure ->
                    if (generation == quoteGeneration && failure !is kotlinx.coroutines.CancellationException) {
                        mutableState.value = mutableState.value.copy(error = failure.message ?: "Unable to calculate transfer")
                    }
                }
        }
    }

    fun updateSelected() {
        val draft = mutableState.value.editDraft
        if (draft?.id == null) {
            mutableState.value = mutableState.value.copy(error = "Select a record first", notice = null)
            return
        }
        val validationError = validate(draft)
        if (validationError != null) {
            mutableState.value = mutableState.value.copy(error = validationError, notice = null)
            return
        }
        val request = draft.withHistoricalRate().toUpdateRequest()
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                // A date change renumbers record ids, so select the id the engine returns.
                val updated = engine.updateRecordWithTagColors(draft.id, request)
                mutableState.value = mutableState.value.copy(selectedRecordId = updated.id, editDraft = null)
                refresh(notice = "Operation updated")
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
        val request = draft.toUpdateRequest()
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val result = engine.updateTransfer(draft.id, request)
                mutableState.value = mutableState.value.copy(transferDraft = null)
                refresh(notice = "Transfer updated (id=${result.transferId})")
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun deleteSelected() {
        val recordId = mutableState.value.selectedRecordId
        if (recordId == null) {
            mutableState.value = mutableState.value.copy(error = "Select a record first", notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                engine.deleteRecord(recordId)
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
        val draft = mutableState.value.transferDraft
        if (draft == null) {
            mutableState.value = mutableState.value.copy(error = "Select a transfer first", notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                engine.deleteTransfer(draft.id)
                mutableState.value = mutableState.value.copy(transferDraft = null)
                refresh(notice = "Transfer deleted (id=${draft.id})")
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun deleteAllOperations() {
        // The list may be filtered: only an unfiltered empty list proves there is nothing to delete.
        if (!mutableState.value.hasBulkDeleteCandidates && !mutableState.value.filterActive) {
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
        val recordIds = mutableState.value.selectedBulkRecordIds.toList().sorted()
        val transferIds = mutableState.value.selectedBulkTransferIds.toList().sorted()
        if (recordIds.isEmpty() && transferIds.isEmpty()) {
            mutableState.value = mutableState.value.copy(error = "Select at least one operation or transfer", notice = null)
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val result = engine.deleteOperationsSelection(recordIds, transferIds)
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
        transferId: Long,
        request: CreateTransferRequest,
        wallets: List<WalletOption>,
    ): String {
        val fromWallet = wallets.firstOrNull { it.id == request.fromWalletId }?.name ?: "wallet #${request.fromWalletId}"
        val toWallet = wallets.firstOrNull { it.id == request.toWalletId }?.name ?: "wallet #${request.toWalletId}"
        return "Transfer created (id=$transferId): $fromWallet -> $toWallet, ${request.amount} ${request.currency}"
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

    private fun OperationRecord.toDraft(): OperationDraft =
        OperationDraft(
            id = id,
            type = type,
            date = date.toDisplayDate(),
            walletId = walletId,
            amountOriginal = amountOriginal,
            currency = currency,
            rateAtOperation = rateAtOperation,
            amountBase = amountBase,
            category = category,
            note = note,
            tagsText = tags.joinToString(", "),
            tagColors = tags.associateWith { tag -> mutableState.value.tagColors[tag.lowercase()].orEmpty() },
        )

    private fun app.ledgera.model.TransferDetails.toDraft(): TransferDraft =
        TransferDraft(
            id = id,
            fromWalletId = fromWalletId,
            toWalletId = toWalletId,
            date = date.toDisplayDate(),
            amount = amountOriginal,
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
            tagColors = tagColors,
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

private fun String.toStorageDate(): String =
    DateValidation.formatGuiDateToYmd(this) ?: trim()

private fun String.toDisplayDate(): String =
    DateValidation.formatYmdToDmy(this).ifBlank { trim() }

private fun isTransferCommissionMarker(note: String): Boolean =
    Regex("""^\[transfer:\d+]$""").matches(note.trim())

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
