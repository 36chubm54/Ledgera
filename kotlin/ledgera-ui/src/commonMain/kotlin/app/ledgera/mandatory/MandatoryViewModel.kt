package app.ledgera.mandatory

import kotlinx.coroutines.flow.first
import app.ledgera.shell.keptRow
import app.ledgera.shell.KeptForm
import app.ledgera.shell.KeepsForms
import app.ledgera.localization.inputText
import app.ledgera.ui.SaveTarget
import app.ledgera.bridge.KeyedRow
import app.ledgera.bridge.MandatoryEngine
import app.ledgera.bridge.currentVersion
import app.ledgera.model.AddMandatoryToRecordsRequest
import app.ledgera.model.CreateMandatoryTemplateRequest
import app.ledgera.model.MandatoryAddToRecordsDraft
import app.ledgera.model.MandatoryImportResult
import app.ledgera.model.MandatoryTemplateDraft
import app.ledgera.model.MandatoryTemplateItem
import app.ledgera.model.MandatoryTemplateQuoteRequest
import app.ledgera.model.UpdateMandatoryTemplateRequest
import app.ledgera.model.WalletOption
import app.ledgera.operations.ImportFileSnapshotProvider
import app.ledgera.operations.CreatedRow
import app.ledgera.operations.RowHighlight
import app.ledgera.shell.LatestLoad
import app.ledgera.shell.LedgerScreen
import app.ledgera.shell.PlaceRow
import app.ledgera.shell.PlaceRows
import app.ledgera.shell.findIn
import app.ledgera.validation.CurrencyValidation
import app.ledgera.validation.DateValidation
import app.ledgera.validation.MoneyValidation
import app.ledgera.shell.FollowedRows
import app.ledgera.ui.ENTRY_GONE_NOTICE
import app.ledgera.ui.FormField
import app.ledgera.ui.LEDGER_CHANGED_ERROR
import app.ledgera.ui.OpenForm
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class MandatoryUiState(
    val loading: Boolean = false,
    val templates: List<MandatoryTemplateItem> = emptyList(),
    val selectedTemplateId: Long? = null,
    /** The template that shows its actions under itself. */
    val openTemplateId: Long? = null,
    /** The template a link has just opened, until the list has scrolled to it. */
    val scrollToTemplateId: Long? = null,
    /** The template just created, to bring into view and flash once. */
    val highlight: RowHighlight<Long>? = null,
    val wallets: List<WalletOption> = emptyList(),
    val baseCurrency: String = "KZT",
    val categorySuggestions: List<String> = emptyList(),
    val editDraft: MandatoryTemplateDraft? = null,
    val addToRecordsDraft: MandatoryAddToRecordsDraft? = null,
    val deleteTemplateId: Long? = null,
    val confirmDeleteAll: Boolean = false,
    val importPreview: MandatoryImportResult? = null,
    val importPath: String? = null,
    val importFileSnapshot: String? = null,
    val inProgress: Boolean = false,
    val error: String? = null,
    val notice: String? = null,
    /** The template open in its form changed on another device in a field that is typed here. */
    val changedElsewhere: Boolean = false,
    /** Something is typed in the form of an existing template. */
    val formTouched: Boolean = false,
)

private val templateFields = arrayOf(
    FormField<MandatoryTemplateDraft>({ it.walletId }, { into, from -> into.copy(walletId = from.walletId) }),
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
    FormField({ it.period }, { into, from -> into.copy(period = from.period) }),
    FormField({ it.date }, { into, from -> into.copy(date = from.date) }),
)

private fun MandatoryTemplateDraft.kept(): List<Any?> =
    listOf(id, walletId, amountOriginal, currency, rateAtOperation, amountBase, category, note, period, date)

private fun keptTemplateDraft(kept: Any?): MandatoryTemplateDraft = (kept as List<*>).let {
    MandatoryTemplateDraft(
        it[0] as Long?, it[1] as Long, it[2] as String, it[3] as String, it[4] as String, it[5] as String, it[6] as String,
        it[7] as String, it[8] as String, it[9] as String,
    )
}

class MandatoryViewModel(
    private val engine: MandatoryEngine,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main),
    private val importFileSnapshotProvider: ImportFileSnapshotProvider = NoMandatoryImportFileSnapshotProvider,
) : LedgerScreen, PlaceRows, KeepsForms {
    private val mutableState = MutableStateFlow(MandatoryUiState(loading = true))
    val state: StateFlow<MandatoryUiState> = mutableState.asStateFlow()
    private val loads = LatestLoad(scope, engine::currentVersion)
    override val ledgerLoads get() = loads
    private val quoteLoads = LatestLoad(scope)
    private val editForm = OpenForm(*templateFields)

    /** The ledger revision the templates on screen were read at: their ids are the ones of then. */
    private var listedRevision = 0L

    /** Finds the template a link or Back leads to in the next load: ids may have changed since. */
    private var pendingTemplate: ((List<MandatoryTemplateItem>) -> MandatoryTemplateItem?)? = null
    /** [pendingTemplate] comes from a link, which opens the template too. */
    private var pendingOpens = false

    /** The template just created, until the reloaded list has it. */
    private val createdTemplate = CreatedRow<Long>()

    /** Auto-payments of these templates that wait for the user's decision. */
    val pendingPayments = PendingPaymentsViewModel(engine, scope)

    /** Keeps typed dates meaning the same calendar day after the format region changes. */
    fun onRegionChanged(previousRegion: String) {
        fun String.reformat(): String = DateValidation.reformatDisplayDate(this, previousRegion)
        pendingPayments.onRegionChanged(previousRegion)
        editForm.restate { it.copy(date = it.date.reformat()) }
        val current = mutableState.value
        mutableState.value = current.copy(
            editDraft = current.editDraft?.let { it.copy(date = it.date.reformat()) },
            addToRecordsDraft = current.addToRecordsDraft?.let { it.copy(date = it.date.reformat()) },
        )
    }

    override fun refresh() {
        refresh(null)
    }

    /**
     * The ledger changed: open dialogs, drafts and the message on screen stay as they are.
     * [pendingPayments] is kept up to date on its own, also while this tab is closed.
     */
    override fun reloadQuietly(reportFailure: Boolean): Boolean {
        load(quiet = true, reportFailure = reportFailure)
        return true
    }

    private fun refresh(notice: String?) {
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = notice)
        pendingPayments.refresh()
        load()
    }

    private fun load(quiet: Boolean = false, reportFailure: Boolean = true) {
        loads.launch(quiet = quiet, reportFailure = reportFailure, onFailure = { error ->
            mutableState.value = mutableState.value.copy(
                loading = loads.loadingAfter(mutableState.value.loading),
                error = error.message ?: error::class.simpleName ?: "Unknown error",
                notice = null,
            )
        }) { isCurrent ->
            val revision = engine.ledgerRevision.value
            val baseCurrency = engine.baseCurrency()
            val wallets = engine.listWallets()
            val templates = engine.listMandatoryTemplates()
            val suggestions = engine.operationSuggestions()
            if (!isCurrent()) return@launch
            // Merge into the state as it is now: dialogs, drafts and imports opened
            // while loading survive the refresh.
            val current = mutableState.value
            val link = pendingTemplate
            pendingTemplate = null
            val linked = link?.invoke(templates)?.id
            val follow = FollowedRows(
                current.templates, listedRevision, templates, engine,
                KeyedRow.MandatoryTemplate, { it.id }, { it.key }, { it.looks() },
            )
            listedRevision = revision
            // The form of a new template has no entry to follow.
            val editDraft = current.editDraft?.let { draft ->
                if (draft.id == null) draft else follow.latest(draft.id)?.let { editForm.follow(draft, it.toDraft()) }
            }
            val addToRecordsDraft = current.addToRecordsDraft?.let { draft ->
                follow.same(draft.templateId)?.let { draft.copy(templateId = it.id) }
            }
            val deleteTemplateId = current.deleteTemplateId?.let { follow.same(it)?.id }
            val openTemplateId = if (link != null && pendingOpens) linked else current.openTemplateId?.let { follow.same(it)?.id }
            val gone = (current.editDraft != null && editDraft == null) ||
                (current.addToRecordsDraft != null && addToRecordsDraft == null) ||
                (current.deleteTemplateId != null && deleteTemplateId == null)
            val highlight = createdTemplate.take { id -> templates.any { it.id == id } }
            mutableState.value = current.copy(
                loading = loads.loadingAfter(current.loading),
                error = loads.errorAfter(current.error),
                templates = templates,
                // A template that is gone by now is not replaced by another one.
                selectedTemplateId = if (link != null) linked else openTemplateId ?: current.selectedTemplateId?.takeIf { id ->
                    templates.any { it.id == id }
                } ?: templates.firstOrNull()?.id,
                openTemplateId = openTemplateId?.takeIf { link == null || it == linked },
                scrollToTemplateId = if (link != null) linked else current.scrollToTemplateId,
                highlight = highlight ?: current.highlight,
                wallets = wallets,
                baseCurrency = baseCurrency,
                categorySuggestions = (suggestions.expenseCategories + templates.map { it.category })
                    .map(String::trim)
                    .filter(String::isNotEmpty)
                    .distinct()
                    .sorted(),
                addToRecordsDraft = addToRecordsDraft,
                deleteTemplateId = deleteTemplateId,
                notice = if (gone) ENTRY_GONE_NOTICE else current.notice,
            ).withForm(editDraft)
        }
    }

    /** Opens the actions of the template a link leads to and brings it into view; the form stays closed. */
    fun reveal(key: String) {
        pendingTemplate = { templates -> templates.firstOrNull { it.key == key } }
        pendingOpens = true
        refresh()
    }

    override fun markedRow(): PlaceRow? {
        if (!loads.settled) return null
        val current = mutableState.value
        val template = current.templates.firstOrNull { it.id == current.selectedTemplateId } ?: return null
        return template.key?.let { PlaceRow(it, template.looks(), engine.ledgerRevision.value) }
    }

    override fun returnTo(row: PlaceRow) {
        val find = { templates: List<MandatoryTemplateItem> ->
            row.findIn(templates, engine, KeyedRow.MandatoryTemplate, { it.key }, { it.looks() })
        }
        if (loads.settled) {
            val current = mutableState.value
            val found = find(current.templates)?.id
            mutableState.value = current.copy(selectedTemplateId = found, scrollToTemplateId = found, openTemplateId = current.openTemplateId?.takeIf { it == found })
        } else {
            pendingTemplate = find
            pendingOpens = false
        }
    }

    private fun MandatoryTemplateItem.looks(): List<Any?> = listOf(note, category, period)

    /** The list has scrolled to the template a link opened. */
    fun templateShown() {
        mutableState.value = mutableState.value.copy(scrollToTemplateId = null)
    }

    /** The screen has started showing [highlight]; it is not shown again on recomposition. */
    fun highlightShown(highlight: RowHighlight<Long>) =
        mutableState.update { if (it.highlight == highlight) it.copy(highlight = null) else it }

    /** Marks the template and shows its actions, or hides them again. */
    fun toggleTemplate(templateId: Long) {
        pendingTemplate = null
        mutableState.update {
            it.copy(
                selectedTemplateId = templateId,
                openTemplateId = templateId.takeUnless { id -> id == it.openTemplateId },
                error = null,
                notice = null,
            )
        }
    }

    fun openEditDialog(templateId: Long? = mutableState.value.selectedTemplateId) {
        pendingTemplate = null
        val template = mutableState.value.templates.firstOrNull { it.id == templateId }
        if (template == null) {
            mutableState.value = mutableState.value.copy(error = "Mandatory template not found", notice = null)
            return
        }
        val draft = template.toDraft()
        editForm.open(draft)
        mutableState.value = mutableState.value.withForm(draft).copy(
            selectedTemplateId = templateId,
            error = null,
            notice = null,
        )
    }

    fun openCreateDialog() {
        val state = mutableState.value
        editForm.open(null)
        mutableState.value = state.copy(
            changedElsewhere = false,
            formTouched = false,
            editDraft = MandatoryTemplateDraft(
                walletId = state.wallets.firstOrNull()?.id ?: 0,
                currency = state.baseCurrency,
                rateAtOperation = "1",
                category = "Mandatory",
                period = "monthly",
            ),
            error = null,
            notice = null,
        )
    }

    fun closeEditDialog() {
        quoteLoads.cancel()
        mutableState.value = mutableState.value.copy(editDraft = null, inProgress = false, error = null)
    }

    /** The open form drops what was typed and shows the template as another device changed it. */
    fun takeChangedVersion() {
        quoteLoads.cancel()
        val current = mutableState.value
        if (current.editDraft != null) mutableState.value = current.withForm(editForm.takeEntry())
    }

    private fun MandatoryUiState.withForm(draft: MandatoryTemplateDraft?) = copy(
        editDraft = draft,
        formTouched = draft != null && editForm.touched(draft),
        changedElsewhere = draft != null && editForm.disputed(draft),
    )

    fun updateDraft(draft: MandatoryTemplateDraft) {
        val before = mutableState.value.editDraft
        mutableState.value = mutableState.value.withForm(draft).copy(error = null, notice = null)
        when {
            draft.id == null || draft.amountOriginal != before?.amountOriginal -> quoteDraft(draft)
            // Typed by hand: an answer still on its way must not replace it.
            draft.amountBase != before.amountBase -> quoteLoads.cancel()
        }
    }

    /**
     * Shows what a template will cost in the base currency. For a new one the engine resolves
     * the rate and the base amount, here for the preview and again when it saves the template.
     * An existing one keeps its rate, and the base amount shown here is what is saved. The
     * shown value stays until the new quote arrives.
     */
    private fun quoteDraft(draft: MandatoryTemplateDraft) {
        fun applyQuote(rateAtOperation: String, amountBase: String) {
            val current = mutableState.value.editDraft ?: return
            if (current.id != draft.id || !current.hasSameQuoteInputs(draft)) return
            mutableState.value = mutableState.value.withForm(
                current.copy(
                    rateAtOperation = if (draft.id == null) rateAtOperation else current.rateAtOperation,
                    amountBase = amountBase,
                ),
            )
        }
        if (MoneyValidation.validatePositiveAmount(draft.amountOriginal) != null ||
            CurrencyValidation.validateSupportedCurrency(draft.currency.trim()) != null
        ) {
            quoteLoads.cancel()
            applyQuote(rateAtOperation = "", amountBase = "")
            return
        }
        val request = MandatoryTemplateQuoteRequest(
            amountOriginal = MoneyValidation.normalizeDecimalText(draft.amountOriginal),
            currency = draft.currency.trim().uppercase(),
            date = draft.date.toStorageDate(),
            rate = draft.rateAtOperation.takeIf { draft.id != null },
        )
        // A missing rate leaves the base amount empty; the form then says the rate is unavailable.
        quoteLoads.launch(onFailure = { applyQuote(rateAtOperation = "", amountBase = "") }) { isCurrent ->
            val quote = engine.quoteMandatoryTemplate(request)
            if (!isCurrent()) return@launch
            applyQuote(rateAtOperation = quote.rateAtOperation, amountBase = quote.amountBase.toDecimalText())
        }
    }

    private fun MandatoryTemplateDraft.hasSameQuoteInputs(other: MandatoryTemplateDraft): Boolean =
        amountOriginal == other.amountOriginal && currency == other.currency &&
            // The rate of an existing template does not follow its date.
            (id != null || date == other.date)

    fun saveTemplate() {
        val editing = mutableState.value.editDraft ?: return
        if (editing.id == null || (!quoteLoads.running && loads.settled)) return saveDraft()
        val known = mutableState.value.changedElsewhere
        mutableState.value = mutableState.value.copy(inProgress = true, error = null, notice = null)
        launchSafely {
            // The base amount shown may still be that of the old amount, and the template older than the ledger.
            quoteLoads.join()
            val upToDate = loads.catchUp { load(quiet = true) }
            mutableState.value = mutableState.value.copy(inProgress = false)
            val now = mutableState.value
            when {
                !upToDate -> mutableState.value = now.copy(error = LEDGER_CHANGED_ERROR)
                now.editDraft?.id != null && (known || !now.changedElsewhere) -> saveDraft()
            }
        }
    }

    private fun saveDraft() {
        val state = mutableState.value
        val draft = state.editDraft ?: return
        val validationError = if (draft.id == null) {
            MandatoryValidation.validateCreateDraft(draft, state.baseCurrency)
        } else {
            MandatoryValidation.validateUpdateDraft(draft, state.baseCurrency)
        }
        if (validationError != null) {
            mutableState.value = state.copy(error = validationError, notice = null)
            return
        }
        mutableState.value = state.copy(inProgress = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val saved = if (draft.id == null) {
                    engine.createMandatoryTemplate(
                        CreateMandatoryTemplateRequest(
                            walletId = draft.walletId,
                            amountOriginal = MoneyValidation.normalizeDecimalText(draft.amountOriginal),
                            currency = draft.currency.trim().uppercase(),
                            category = draft.category.trim(),
                            note = draft.note.trim(),
                            period = draft.period.trim().lowercase(),
                            date = draft.date.toStorageDate(),
                        )
                    )
                } else {
                    engine.updateMandatoryTemplate(
                        draft.id,
                        UpdateMandatoryTemplateRequest(
                            walletId = draft.walletId,
                            amountOriginal = MoneyValidation.normalizeDecimalText(draft.amountOriginal)
                                .takeIf { draft.isForeign(state.baseCurrency) },
                            amountBase = MoneyValidation.normalizeDecimalText(draft.amountBase),
                            period = draft.period.trim().lowercase(),
                            date = draft.date.toStorageDate(),
                        )
                    )
                }
                mutableState.value = mutableState.value.copy(
                    selectedTemplateId = saved.id,
                    editDraft = null,
                    inProgress = false,
                )
                if (draft.id == null) createdTemplate.remember(saved.id)
                refresh(
                    if (draft.id == null) {
                        "Mandatory template created"
                    } else {
                        "Mandatory template updated"
                    }
                )
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    inProgress = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    /** A change that arrived just now may have given the template another id, or taken it away. */
    private suspend fun catchUp() = check(loads.catchUp { load(quiet = true) }) { LEDGER_CHANGED_ERROR }

    /** Over the open form of the template, if any: what was typed there stays. */
    fun openAddToRecordsDialog() {
        val state = mutableState.value
        val templateId = state.selectedTemplateId
        if (templateId == null) {
            mutableState.value = state.copy(error = "Select a mandatory template first", notice = null)
            return
        }
        mutableState.value = state.copy(
            addToRecordsDraft = MandatoryAddToRecordsDraft(
                templateId = templateId,
                walletId = state.wallets.firstOrNull()?.id ?: 0,
                date = todayDisplayText(),
            ),
            error = null,
            notice = null,
        )
    }

    override fun keptForms(): List<KeptForm> {
        val current = mutableState.value
        return listOfNotNull(
            current.editDraft?.let { draft ->
                listOf("edit", current.templates.firstOrNull { it.id == draft.id }?.key, editForm.entry?.kept(), draft.kept())
            },
            current.addToRecordsDraft?.let { draft ->
                val template = current.templates.firstOrNull { it.id == draft.templateId }
                listOf("add", template?.key, template?.toDraft()?.kept(), draft.walletId, draft.date)
            },
        )
    }

    override suspend fun awaitEntries(): Boolean = state.first { !it.loading }.error == null

    override fun reopen(form: KeptForm) {
        if (form[2] == null) {
            openCreateDialog()
            updateDraft(keptTemplateDraft(form[3]))
            return
        }
        val entry = keptTemplateDraft(form[2])
        val template = mutableState.value.templates
            .keptRow(form[1] as String?, entry, { it.id == entry.id }, { it.key }) { it.toDraft() }
        if (template == null) {
            mutableState.value = mutableState.value.copy(notice = ENTRY_GONE_NOTICE)
            return
        }
        mutableState.value = if (form[0] == "edit") {
            mutableState.value.withForm(editForm.reopen(entry, keptTemplateDraft(form[3]), template.toDraft()))
        } else {
            mutableState.value.copy(addToRecordsDraft = MandatoryAddToRecordsDraft(template.id, form[3] as Long, form[4] as String))
        }.copy(selectedTemplateId = template.id, openTemplateId = template.id)
    }

    fun closeAddToRecordsDialog() {
        mutableState.value = mutableState.value.copy(addToRecordsDraft = null, inProgress = false, error = null)
    }

    fun updateAddToRecordsDraft(draft: MandatoryAddToRecordsDraft) {
        mutableState.value = mutableState.value.copy(addToRecordsDraft = draft, error = null, notice = null)
    }

    fun addToRecords() {
        val state = mutableState.value
        MandatoryValidation.validateAddToRecordsDraft(state.addToRecordsDraft ?: return)?.let { validationError ->
            mutableState.value = state.copy(error = validationError, notice = null)
            return
        }
        mutableState.value = state.copy(inProgress = true, error = null, notice = null)
        launchSafely {
            runCatching {
                catchUp()
                val draft = mutableState.value.addToRecordsDraft
                if (draft == null) {
                    mutableState.value = mutableState.value.copy(inProgress = false)
                    return@launchSafely
                }
                engine.addMandatoryToRecords(
                    AddMandatoryToRecordsRequest(
                        templateId = draft.templateId,
                        date = draft.date.toStorageDate(),
                        walletId = draft.walletId,
                    )
                )
                mutableState.value = mutableState.value.copy(
                    addToRecordsDraft = null,
                    editDraft = mutableState.value.editDraft?.takeIf(editForm::touched),
                    inProgress = false,
                    selectedTemplateId = draft.templateId,
                )
                refresh("Mandatory record added")
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    inProgress = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    /** Over the open form of the template, if any: it is there again when nothing is deleted. */
    fun requestDeleteSelectedTemplate() {
        val state = mutableState.value
        val templateId = state.selectedTemplateId
        if (templateId == null) {
            mutableState.value = state.copy(error = "Select a mandatory template first", notice = null)
            return
        }
        mutableState.value = state.copy(
            deleteTemplateId = templateId,
            error = null,
            notice = null,
        )
    }

    fun closeDeleteTemplateDialog() {
        mutableState.value = mutableState.value.copy(deleteTemplateId = null, inProgress = false, error = null)
    }

    fun deleteSelectedTemplate() {
        val state = mutableState.value
        if (state.deleteTemplateId == null) return
        mutableState.value = state.copy(inProgress = true, error = null, notice = null)
        launchSafely {
            runCatching {
                catchUp()
                val templateId = mutableState.value.deleteTemplateId
                if (templateId == null) {
                    mutableState.value = mutableState.value.copy(inProgress = false)
                    return@launchSafely
                }
                engine.deleteMandatoryTemplate(templateId)
                mutableState.value = mutableState.value.copy(
                    deleteTemplateId = null,
                    editDraft = null,
                    selectedTemplateId = null,
                    openTemplateId = null,
                    inProgress = false,
                )
                refresh("Mandatory template deleted")
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    inProgress = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun requestDeleteAllTemplates() {
        mutableState.value = mutableState.value.copy(confirmDeleteAll = true, error = null, notice = null)
    }

    fun closeDeleteAllDialog() {
        mutableState.value = mutableState.value.copy(confirmDeleteAll = false, inProgress = false, error = null)
    }

    fun deleteAllTemplates() {
        val state = mutableState.value
        mutableState.value = state.copy(inProgress = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val deleted = engine.deleteAllMandatoryTemplates()
                mutableState.value = mutableState.value.copy(
                    confirmDeleteAll = false,
                    selectedTemplateId = null,
                    inProgress = false,
                )
                refresh("All mandatory templates deleted ($deleted)")
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    inProgress = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun previewImportMandatory(path: String?) {
        val normalizedPath = path?.trim().orEmpty()
        if (normalizedPath.isEmpty()) {
            return
        }
        val format = mandatoryFileFormat(normalizedPath)
        if (format == null) {
            mutableState.value = mutableState.value.copy(
                error = "Unsupported mandatory file format. Use .csv or .xlsx",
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
                    MandatoryFileFormat.Csv -> engine.previewImportMandatoryCsv(normalizedPath)
                    MandatoryFileFormat.Xlsx -> engine.previewImportMandatoryXlsx(normalizedPath)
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

    fun cancelImportPreview() {
        mutableState.value = mutableState.value.copy(
            importPreview = null,
            importPath = null,
            importFileSnapshot = null,
            error = null,
        )
    }

    fun confirmImportMandatory() {
        val state = mutableState.value
        val path = state.importPath
        if (path.isNullOrBlank()) {
            mutableState.value = state.copy(error = "Import file is required", notice = null)
            return
        }
        if (state.importPreview?.blockingErrors == true) {
            mutableState.value = state.copy(
                loading = false,
                error = "Import preview has blocking errors. Fix the file and run preview again.",
                notice = null,
            )
            return
        }
        val expectedSnapshot = state.importFileSnapshot
        val currentSnapshot = importFileSnapshotProvider.snapshot(path)
        if (expectedSnapshot != null && currentSnapshot != expectedSnapshot) {
            mutableState.value = state.copy(
                loading = false,
                error = "Import file changed after preview. Run preview again.",
                notice = null,
            )
            return
        }
        val format = mandatoryFileFormat(path)
        if (format == null) {
            mutableState.value = state.copy(
                error = "Unsupported mandatory file format. Use .csv or .xlsx",
                notice = null,
            )
            return
        }
        mutableState.value = state.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val result = when (format) {
                    MandatoryFileFormat.Csv -> engine.importMandatoryCsv(path)
                    MandatoryFileFormat.Xlsx -> engine.importMandatoryXlsx(path)
                }
                mutableState.value = mutableState.value.copy(
                    selectedTemplateId = null,
                    importPreview = null,
                    importPath = null,
                    importFileSnapshot = null,
                )
                refresh("Mandatory templates imported: ${result.imported}")
            }.onFailure { error ->
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = error.message ?: error::class.simpleName ?: "Unknown error",
                    notice = null,
                )
            }
        }
    }

    fun exportMandatory(path: String?) {
        val normalizedPath = path?.trim().orEmpty()
        if (normalizedPath.isNotEmpty()) exportMandatory(SaveTarget(normalizedPath))
    }

    fun exportMandatory(target: SaveTarget) {
        val format = mandatoryFileFormat(target.path)
        if (format == null) {
            mutableState.value = mutableState.value.copy(
                error = "Unsupported mandatory file format. Use .csv or .xlsx",
                notice = null,
            )
            return
        }
        mutableState.value = mutableState.value.copy(loading = true, error = null, notice = null)
        launchSafely {
            runCatching {
                val result = target.write { path ->
                    when (format) {
                        MandatoryFileFormat.Csv -> engine.exportMandatoryCsv(path)
                        MandatoryFileFormat.Xlsx -> engine.exportMandatoryXlsx(path)
                    }
                }
                mutableState.value = mutableState.value.copy(
                    loading = false,
                    error = null,
                    notice = "Mandatory templates exported: ${result.exportedRows}",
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

    fun clearNotice() {
        mutableState.value = mutableState.value.copy(notice = null)
    }

    fun clearFeedback() {
        mutableState.value = mutableState.value.copy(error = null, notice = null)
    }

    private fun launchSafely(block: suspend () -> Unit) {
        scope.launch { block() }
    }

    private fun MandatoryTemplateItem.toDraft(): MandatoryTemplateDraft =
        MandatoryTemplateDraft(
            id = id,
            walletId = walletId,
            amountOriginal = amountOriginal.inputText(),
            currency = currency,
            rateAtOperation = rateAtOperation,
            amountBase = amountBase.toDecimalText(),
            category = category,
            note = note,
            period = period,
            date = date.toDisplayDate(),
        )

    private fun todayDisplayText(): String = DateValidation.todayForDisplay()

    private fun String.toStorageDate(): String =
        DateValidation.formatGuiDateToYmd(this) ?: trim()

    private fun String.toDisplayDate(): String =
        DateValidation.formatYmdToDmy(this).ifBlank { trim() }
}

private enum class MandatoryFileFormat {
    Csv,
    Xlsx,
}

private fun mandatoryFileFormat(path: String): MandatoryFileFormat? =
    when (path.substringAfterLast('.', missingDelimiterValue = "").lowercase()) {
        "csv" -> MandatoryFileFormat.Csv
        "xlsx" -> MandatoryFileFormat.Xlsx
        else -> null
    }

private object NoMandatoryImportFileSnapshotProvider : ImportFileSnapshotProvider {
    override fun snapshot(path: String): String? = null
}
