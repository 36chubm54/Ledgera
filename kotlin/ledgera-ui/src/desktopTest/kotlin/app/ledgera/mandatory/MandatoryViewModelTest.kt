package app.ledgera.mandatory

import app.ledgera.bridge.MandatoryEngine
import app.ledgera.ui.ENTRY_GONE_NOTICE
import app.ledgera.model.money
import app.ledgera.model.AddMandatoryToRecordsRequest
import app.ledgera.model.CreateMandatoryTemplateRequest
import app.ledgera.model.MandatoryTemplateQuote
import app.ledgera.model.MandatoryTemplateDraft
import app.ledgera.model.MandatoryTemplateQuoteRequest
import app.ledgera.model.MandatoryExportResult
import app.ledgera.model.MandatoryImportResult
import app.ledgera.model.MandatoryTemplateItem
import app.ledgera.model.OperationRecord
import app.ledgera.model.UpdateMandatoryTemplateRequest
import app.ledgera.model.WalletOption
import app.ledgera.operations.ImportFileSnapshotProvider
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

class MandatoryViewModelTest {
    @Test
    fun refreshLoadsWalletsTemplatesAndSelection() {
        val engine = FakeMandatoryEngine()
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()

        assertEquals("KZT", viewModel.state.value.baseCurrency)
        assertEquals(listOf("Cash"), viewModel.state.value.wallets.map { it.name })
        assertEquals(listOf("Rent"), viewModel.state.value.templates.map { it.category })
        assertEquals(1, viewModel.state.value.selectedTemplateId)
    }

    @Test
    fun createRejectsInvalidDraftBeforeEngineCall() {
        val engine = FakeMandatoryEngine()
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openCreateDialog()
        viewModel.updateDraft(viewModel.state.value.editDraft!!.copy(note = "", amountOriginal = "10", amountBase = "10"))
        viewModel.saveTemplate()

        assertEquals("Note is required", viewModel.state.value.error)
        assertEquals(0, engine.createCalls)
    }

    @Test
    fun createSuccessRefreshesAndShowsNotice() {
        val engine = FakeMandatoryEngine(templates = mutableListOf())
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openCreateDialog()
        viewModel.updateDraft(
            viewModel.state.value.editDraft!!.copy(
                amountOriginal = "25",
                amountBase = "25",
                note = "Internet",
            )
        )
        viewModel.saveTemplate()

        assertEquals(1, engine.createCalls)
        assertNull(viewModel.state.value.editDraft)
        assertEquals("Mandatory template created", viewModel.state.value.notice)
        assertEquals(listOf("Internet"), viewModel.state.value.templates.map { it.note })

        val highlight = viewModel.state.value.highlight!!
        assertEquals(1L, highlight.key)
        viewModel.highlightShown(highlight)
        viewModel.refresh()
        assertNull(viewModel.state.value.highlight)
    }

    @Test
    fun createAcceptsLocalizedDecimalAmountAndSendsCanonicalValue() {
        val engine = FakeMandatoryEngine(templates = mutableListOf())
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openCreateDialog()
        viewModel.updateDraft(
            viewModel.state.value.editDraft!!.copy(
                amountOriginal = "25,50",
                note = "Internet",
            )
        )
        viewModel.saveTemplate()

        assertEquals(1, engine.createCalls)
        assertEquals("25.50", engine.lastCreateRequest?.amountOriginal)
        assertEquals("25.50", viewModel.state.value.templates.single().amountBase.toDecimalText())
        assertNull(viewModel.state.value.error)
    }

    @Test
    fun createDraftShowsTheEngineQuoteForForeignCurrency() {
        val engine = FakeMandatoryEngine(templates = mutableListOf())
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openCreateDialog()
        viewModel.updateDraft(
            viewModel.state.value.editDraft!!.copy(
                amountOriginal = "2,5",
                currency = "USD",
                note = "Hosting",
                date = "01.02.2026",
            )
        )

        assertEquals(
            MandatoryTemplateQuoteRequest(amountOriginal = "2.5", currency = "USD", date = "2026-02-01"),
            engine.quoteRequests.last(),
        )
        assertEquals("1250.00", viewModel.state.value.editDraft?.amountBase)
        assertEquals("500", viewModel.state.value.editDraft?.rateAtOperation)
    }

    @Test
    fun createDraftWithoutRateCannotBeSaved() {
        val engine = FakeMandatoryEngine(templates = mutableListOf())
        engine.rates.remove("USD")
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openCreateDialog()
        viewModel.updateDraft(
            viewModel.state.value.editDraft!!.copy(amountOriginal = "10", currency = "USD", note = "Hosting")
        )
        viewModel.saveTemplate()

        assertEquals("", viewModel.state.value.editDraft?.amountBase)
        assertEquals("Currency rate is unavailable for the selected currency and date", viewModel.state.value.error)
        assertEquals(0, engine.createCalls)
    }

    @Test
    fun createAllowsFutureAutoPayAnchorDate() {
        val engine = FakeMandatoryEngine(templates = mutableListOf())
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openCreateDialog()
        viewModel.updateDraft(
            viewModel.state.value.editDraft!!.copy(
                amountOriginal = "25",
                amountBase = "25",
                note = "Internet",
                date = "01.01.2099",
            )
        )
        viewModel.saveTemplate()

        assertEquals(1, engine.createCalls)
        assertEquals("2099-01-01", engine.lastCreateRequest?.date)
        assertNull(viewModel.state.value.error)
        assertEquals("2099-01-01", viewModel.state.value.templates.single().date)
    }

    @Test
    fun updateSuccessClosesDialogAndShowsNotice() {
        val engine = FakeMandatoryEngine()
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openEditDialog(1)
        viewModel.updateDraft(viewModel.state.value.editDraft!!.copy(amountBase = "35", period = "weekly"))
        viewModel.saveTemplate()

        assertEquals(1, engine.updateCalls)
        assertNull(viewModel.state.value.editDraft)
        assertEquals("Mandatory template updated", viewModel.state.value.notice)
        assertEquals("weekly", viewModel.state.value.templates.first().period)
    }

    @Test
    fun aForeignTemplateGetsANewAmountAtItsOwnRate() {
        val engine = FakeMandatoryEngine(templates = mutableListOf(foreignTemplate()))
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openEditDialog(1)
        fun edit(change: (MandatoryTemplateDraft) -> MandatoryTemplateDraft) =
            viewModel.updateDraft(change(viewModel.state.value.editDraft!!))
        edit { it.copy(period = "weekly") }
        assertEquals(emptyList(), engine.quoteRequests)

        edit { it.copy(amountOriginal = "12,5") }
        assertEquals("450.000000", engine.quoteRequests.single().rate)
        assertEquals("5625.00", viewModel.state.value.editDraft?.amountBase)
        assertEquals("450.000000", viewModel.state.value.editDraft?.rateAtOperation)

        // The base amount can still be set by hand and stays.
        edit { it.copy(amountBase = "5600") }
        viewModel.saveTemplate()
        assertEquals("12.5", engine.lastUpdateRequest?.amountOriginal)
        assertEquals("5600", engine.lastUpdateRequest?.amountBase)
        assertEquals(1, engine.quoteRequests.size)
    }

    @Test
    fun savingWaitsForTheBaseAmountOfTheNewAmount() {
        val gate = CompletableDeferred<Unit>()
        val engine = FakeMandatoryEngine(templates = mutableListOf(foreignTemplate()), quoteGate = gate)
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openEditDialog(1)
        viewModel.updateDraft(viewModel.state.value.editDraft!!.copy(amountOriginal = "20"))
        viewModel.saveTemplate()
        assertEquals(0, engine.updateCalls)
        assertEquals(true, viewModel.state.value.inProgress)

        gate.complete(Unit)
        assertEquals("9000.00", engine.lastUpdateRequest?.amountBase)
        assertNull(viewModel.state.value.editDraft)
        assertEquals(false, viewModel.state.value.inProgress)
    }

    @Test
    fun aTemplateInTheBaseCurrencyIsSavedWithOneAmount() {
        val engine = FakeMandatoryEngine()
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openEditDialog(1)
        viewModel.updateDraft(viewModel.state.value.editDraft!!.copy(amountBase = "35"))
        viewModel.saveTemplate()

        assertNull(engine.lastUpdateRequest?.amountOriginal)
        assertEquals("35", engine.lastUpdateRequest?.amountBase)
    }

    @Test
    fun updateAllowsFutureAutoPayAnchorDate() {
        val engine = FakeMandatoryEngine()
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openEditDialog(1)
        viewModel.updateDraft(viewModel.state.value.editDraft!!.copy(date = "01.01.2099"))
        viewModel.saveTemplate()

        assertEquals(1, engine.updateCalls)
        assertEquals("2099-01-01", engine.lastUpdateRequest?.date)
        assertNull(viewModel.state.value.error)
        assertEquals("2099-01-01", viewModel.state.value.templates.first().date)
    }

    @Test
    fun addToRecordsSuccessRefreshesAndShowsNotice() {
        val engine = FakeMandatoryEngine()
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openAddToRecordsDialog()
        viewModel.updateAddToRecordsDraft(viewModel.state.value.addToRecordsDraft!!.copy(date = "05.03.2026"))
        viewModel.addToRecords()

        assertEquals(1, engine.addToRecordsCalls)
        assertEquals("2026-03-05", engine.lastAddToRecordsRequest?.date)
        assertNull(viewModel.state.value.addToRecordsDraft)
        assertEquals("Mandatory record added", viewModel.state.value.notice)
    }

    @Test
    fun addToRecordsRejectsFutureRecordDate() {
        val engine = FakeMandatoryEngine()
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openAddToRecordsDialog()
        viewModel.updateAddToRecordsDraft(viewModel.state.value.addToRecordsDraft!!.copy(date = "01.01.2099"))
        viewModel.addToRecords()

        assertEquals(0, engine.addToRecordsCalls)
        assertEquals("Date cannot be in the future", viewModel.state.value.error)
    }

    @Test
    fun theWindowsOverAnEditedTemplateKeepWhatWasTyped() {
        val viewModel = MandatoryViewModel(FakeMandatoryEngine(), CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()
        viewModel.openEditDialog(1)
        viewModel.updateDraft(viewModel.state.value.editDraft!!.copy(period = "yearly"))
        fun typed() = viewModel.state.value.editDraft?.period

        viewModel.requestDeleteSelectedTemplate()
        viewModel.closeDeleteTemplateDialog()
        assertEquals("yearly", typed())
        viewModel.openAddToRecordsDialog()
        viewModel.closeAddToRecordsDialog()
        assertEquals("yearly", typed())
        viewModel.openAddToRecordsDialog()
        viewModel.addToRecords()
        assertEquals("yearly", typed())
        viewModel.requestDeleteSelectedTemplate()
        viewModel.deleteSelectedTemplate()
        assertNull(typed())
    }

    @Test
    fun aTemplateShowsItsActionsAndHidesThemAgain() {
        val viewModel = MandatoryViewModel(FakeMandatoryEngine(), CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()
        assertNull(viewModel.state.value.openTemplateId)
        viewModel.toggleTemplate(1)
        assertEquals(1L, viewModel.state.value.openTemplateId)
        assertNull(viewModel.state.value.editDraft)

        viewModel.openEditDialog()
        assertEquals(1L, viewModel.state.value.editDraft?.id)
        viewModel.closeEditDialog()
        viewModel.refresh()
        assertEquals(1L, viewModel.state.value.openTemplateId, "still open after the form and a refresh")

        viewModel.toggleTemplate(1)
        assertNull(viewModel.state.value.openTemplateId)
        assertEquals(1L, viewModel.state.value.selectedTemplateId, "the shortcuts still have their template")
    }

    @Test
    fun anUntouchedTemplateFormClosesWhenItsPaymentIsAdded() {
        val viewModel = MandatoryViewModel(FakeMandatoryEngine(), CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()
        viewModel.openEditDialog(1)
        viewModel.openAddToRecordsDialog()
        viewModel.addToRecords()
        assertNull(viewModel.state.value.editDraft)
    }

    @Test
    fun anAmountTypedAndClearedLeavesTheNewTemplateUntouched() {
        val viewModel = MandatoryViewModel(FakeMandatoryEngine(), CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()
        viewModel.openCreateDialog()
        val opened = viewModel.state.value.editDraft!!
        viewModel.updateDraft(opened.copy(amountOriginal = "10"))
        viewModel.updateDraft(viewModel.state.value.editDraft!!.copy(amountOriginal = ""))
        assertEquals(opened.typed, viewModel.state.value.editDraft!!.typed)
    }

    @Test
    fun deleteSelectedSuccessRefreshesAndShowsNotice() {
        val engine = FakeMandatoryEngine()
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.requestDeleteSelectedTemplate()
        viewModel.deleteSelectedTemplate()

        assertEquals(1, engine.deleteCalls)
        assertEquals("Mandatory template deleted", viewModel.state.value.notice)
        assertEquals(emptyList(), viewModel.state.value.templates)
    }

    @Test
    fun deleteAllSuccessRefreshesAndShowsNotice() {
        val engine = FakeMandatoryEngine()
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.requestDeleteAllTemplates()
        viewModel.deleteAllTemplates()

        assertEquals(1, engine.deleteAllCalls)
        assertEquals("All mandatory templates deleted (1)", viewModel.state.value.notice)
        assertEquals(emptyList(), viewModel.state.value.templates)
    }

    @Test
    fun engineErrorKeepsDialogOpen() {
        val engine = FakeMandatoryEngine(createError = IllegalStateException("boom"))
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.openCreateDialog()
        viewModel.updateDraft(
            viewModel.state.value.editDraft!!.copy(
                amountOriginal = "25",
                amountBase = "25",
                note = "Internet",
            )
        )
        viewModel.saveTemplate()

        assertEquals("boom", viewModel.state.value.error)
        assertEquals(1, engine.createCalls)
        assertEquals("Internet", viewModel.state.value.editDraft?.note)
    }

    @Test
    fun importPreviewSuccessStoresPreviewAndPath() {
        val engine = FakeMandatoryEngine()
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.previewImportMandatory("C:\\Temp\\mandatory.xlsx")

        assertEquals(1, engine.previewXlsxCalls)
        assertEquals(2, viewModel.state.value.importPreview?.imported)
        assertEquals("C:\\Temp\\mandatory.xlsx", viewModel.state.value.importPath)
    }

    @Test
    fun importRejectsUnsupportedExtensionBeforeEngineCall() {
        val engine = FakeMandatoryEngine()
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.previewImportMandatory("C:\\Temp\\mandatory.json")
        viewModel.exportMandatory("C:\\Temp\\mandatory.json")

        assertEquals(0, engine.previewCsvCalls + engine.previewXlsxCalls + engine.exportCsvCalls + engine.exportXlsxCalls)
        assertEquals("Unsupported mandatory file format. Use .csv or .xlsx", viewModel.state.value.error)
    }

    @Test
    fun confirmImportSuccessRefreshesAndShowsNotice() {
        val engine = FakeMandatoryEngine(templates = mutableListOf(mandatoryTemplate(note = "Old")))
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.previewImportMandatory("C:\\Temp\\mandatory.csv")
        viewModel.confirmImportMandatory()

        assertEquals(1, engine.importCsvCalls)
        assertNull(viewModel.state.value.importPreview)
        assertEquals("Mandatory templates imported: 2", viewModel.state.value.notice)
        assertEquals(listOf("Imported"), viewModel.state.value.templates.map { it.note })
    }

    @Test
    fun confirmImportRejectsChangedFileSnapshot() {
        val snapshotProvider = MutableSnapshotProvider("a")
        val engine = FakeMandatoryEngine()
        val viewModel = MandatoryViewModel(
            engine,
            importFileSnapshotProvider = snapshotProvider,
            scope = CoroutineScope(Dispatchers.Unconfined),
        )

        viewModel.previewImportMandatory("C:\\Temp\\mandatory.csv")
        snapshotProvider.value = "b"
        viewModel.confirmImportMandatory()

        assertEquals(0, engine.importCsvCalls)
        assertEquals("Import file changed after preview. Run preview again.", viewModel.state.value.error)
    }

    @Test
    fun exportSuccessShowsToastNotice() {
        val engine = FakeMandatoryEngine()
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.exportMandatory("C:\\Temp\\mandatory.xlsx")

        assertEquals(1, engine.exportXlsxCalls)
        assertEquals("Mandatory templates exported: 3", viewModel.state.value.notice)
    }

    @Test
    fun anOpenTemplateTakesWhatAnotherDeviceChanged() {
        val templates = mutableListOf(mandatoryTemplate())
        val engine = FakeMandatoryEngine(templates)
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()
        viewModel.openEditDialog(1)
        viewModel.updateDraft(viewModel.state.value.editDraft!!.copy(period = "yearly"))

        templates[0] = mandatoryTemplate(amountOriginal = "45.00", amountBase = "45.00")
        viewModel.reloadQuietly(reportFailure = true)
        assertEquals("45.00", viewModel.state.value.editDraft?.amountBase)
        assertEquals("yearly", viewModel.state.value.editDraft?.period)
        assertEquals(false, viewModel.state.value.changedElsewhere)

        viewModel.saveTemplate()
        assertEquals("45.00", engine.lastUpdateRequest?.amountBase)
        assertEquals("yearly", engine.lastUpdateRequest?.period)
    }

    @Test
    fun aTemplateChangedInTheSameFieldAsks() {
        val templates = mutableListOf(mandatoryTemplate())
        val viewModel = MandatoryViewModel(FakeMandatoryEngine(templates), CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()
        viewModel.openEditDialog(1)
        viewModel.updateDraft(viewModel.state.value.editDraft!!.copy(period = "yearly"))
        templates[0] = mandatoryTemplate(period = "weekly")
        viewModel.reloadQuietly(reportFailure = true)
        assertEquals("yearly", viewModel.state.value.editDraft?.period)
        assertEquals(true, viewModel.state.value.changedElsewhere)
        viewModel.takeChangedVersion()
        assertEquals("weekly", viewModel.state.value.editDraft?.period)

        templates.clear()
        viewModel.reloadQuietly(reportFailure = true)
        assertEquals(null, viewModel.state.value.editDraft)
        assertEquals(ENTRY_GONE_NOTICE, viewModel.state.value.notice)
    }

    @Test
    fun theWindowsOverATemplateStayOnIt() {
        val templates = mutableListOf(mandatoryTemplate(id = 1).copy(key = "rent"), mandatoryTemplate(id = 2, note = "Gym").copy(key = "gym"))
        val engine = FakeMandatoryEngine(templates)
        val viewModel = MandatoryViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()
        viewModel.openEditDialog(1)
        viewModel.openAddToRecordsDialog()
        viewModel.requestDeleteSelectedTemplate()

        templates[0] = mandatoryTemplate(id = 1, note = "Gym").copy(key = "gym")
        templates[1] = mandatoryTemplate(id = 2).copy(key = "rent")
        viewModel.reloadQuietly(reportFailure = true)
        assertEquals(2, viewModel.state.value.editDraft?.id)
        assertEquals(2, viewModel.state.value.addToRecordsDraft?.templateId)
        assertEquals(2, viewModel.state.value.deleteTemplateId)

        viewModel.addToRecords()
        assertEquals(2, engine.lastAddToRecordsRequest?.templateId)
    }
}

private class FakeMandatoryEngine(
    private val templates: MutableList<MandatoryTemplateItem> = mutableListOf(mandatoryTemplate()),
    private val createError: Throwable? = null,
    private val quoteGate: CompletableDeferred<Unit>? = null,
) : MandatoryEngine {
    var createCalls = 0
    var updateCalls = 0
    var addToRecordsCalls = 0
    var deleteCalls = 0
    var deleteAllCalls = 0
    var previewCsvCalls = 0
    var previewXlsxCalls = 0
    var importCsvCalls = 0
    var importXlsxCalls = 0
    var exportCsvCalls = 0
    var exportXlsxCalls = 0
    var lastCreateRequest: CreateMandatoryTemplateRequest? = null
    val quoteRequests = mutableListOf<MandatoryTemplateQuoteRequest>()
    /** Rates the fake engine knows, to the base currency KZT. */
    val rates = mutableMapOf("KZT" to "1", "USD" to "500")
    var lastUpdateRequest: UpdateMandatoryTemplateRequest? = null
    var lastAddToRecordsRequest: AddMandatoryToRecordsRequest? = null

    override suspend fun baseCurrency(): String = "KZT"

    override suspend fun listWallets(): List<WalletOption> =
        listOf(WalletOption(id = 1, name = "Cash", currency = "KZT", balance = money("100.00")))

    override suspend fun listMandatoryTemplates(): List<MandatoryTemplateItem> = templates.toList()

    override suspend fun getMandatoryTemplate(templateId: Long): MandatoryTemplateItem? =
        templates.firstOrNull { it.id == templateId }

    override suspend fun quoteMandatoryTemplate(request: MandatoryTemplateQuoteRequest): MandatoryTemplateQuote {
        quoteRequests += request
        quoteGate?.await()
        request.rate?.let { rate ->
            val base = request.amountOriginal.toDouble() * rate.toDouble()
            return MandatoryTemplateQuote(rate, money("%.2f".format(java.util.Locale.ROOT, base)))
        }
        return MandatoryTemplateQuote(
            rateAtOperation = rates[request.currency] ?: error("No currency rate for ${request.currency} on ${request.date}"),
            amountBase = money(quoteAmountBase(request.amountOriginal, request.currency)),
        )
    }

    private fun quoteAmountBase(amountOriginal: String, currency: String): String {
        val rate = rates[currency] ?: error("No currency rate for $currency")
        return "%.2f".format(java.util.Locale.ROOT, amountOriginal.toDouble() * rate.toDouble())
    }

    override suspend fun createMandatoryTemplate(request: CreateMandatoryTemplateRequest): MandatoryTemplateItem {
        createCalls += 1
        createError?.let { throw it }
        lastCreateRequest = request
        val template = mandatoryTemplate(
            id = (templates.maxOfOrNull { it.id } ?: 0) + 1,
            walletId = request.walletId,
            amountOriginal = request.amountOriginal,
            amountBase = quoteAmountBase(request.amountOriginal, request.currency),
            category = request.category,
            note = request.note,
            period = request.period,
            date = request.date,
        )
        templates += template
        return template
    }

    override suspend fun updateMandatoryTemplate(
        templateId: Long,
        request: UpdateMandatoryTemplateRequest,
    ): MandatoryTemplateItem {
        updateCalls += 1
        lastUpdateRequest = request
        val updated = templates.first { it.id == templateId }.copy(
            walletId = request.walletId,
            amountBase = money(request.amountBase),
            period = request.period,
            date = request.date,
            autoPay = request.date.isNotBlank(),
        )
        templates[templates.indexOfFirst { it.id == templateId }] = updated
        return updated
    }

    override suspend fun deleteMandatoryTemplate(templateId: Long): Boolean {
        deleteCalls += 1
        templates.removeIf { it.id == templateId }
        return true
    }

    override suspend fun deleteAllMandatoryTemplates(): Long {
        deleteAllCalls += 1
        val deleted = templates.size.toLong()
        templates.clear()
        return deleted
    }

    override suspend fun addMandatoryToRecords(request: AddMandatoryToRecordsRequest): OperationRecord {
        addToRecordsCalls += 1
        lastAddToRecordsRequest = request
        return operationRecord(id = 7, date = request.date, walletId = request.walletId)
    }

    override suspend fun previewImportMandatoryCsv(path: String): MandatoryImportResult {
        previewCsvCalls += 1
        return MandatoryImportResult(imported = 2, skipped = 0, errors = emptyList(), dryRun = true)
    }

    override suspend fun importMandatoryCsv(path: String): MandatoryImportResult {
        importCsvCalls += 1
        templates.clear()
        templates += mandatoryTemplate(note = "Imported")
        return MandatoryImportResult(imported = 2, skipped = 0, errors = emptyList(), dryRun = false)
    }

    override suspend fun exportMandatoryCsv(path: String): MandatoryExportResult {
        exportCsvCalls += 1
        return MandatoryExportResult(exportedRows = 3, path = path)
    }

    override suspend fun previewImportMandatoryXlsx(path: String): MandatoryImportResult {
        previewXlsxCalls += 1
        return MandatoryImportResult(imported = 2, skipped = 0, errors = emptyList(), dryRun = true)
    }

    override suspend fun importMandatoryXlsx(path: String): MandatoryImportResult {
        importXlsxCalls += 1
        templates.clear()
        templates += mandatoryTemplate(note = "Imported")
        return MandatoryImportResult(imported = 2, skipped = 0, errors = emptyList(), dryRun = false)
    }

    override suspend fun exportMandatoryXlsx(path: String): MandatoryExportResult {
        exportXlsxCalls += 1
        return MandatoryExportResult(exportedRows = 3, path = path)
    }
}

private class MutableSnapshotProvider(var value: String?) : ImportFileSnapshotProvider {
    override fun snapshot(path: String): String? = value
}

private fun foreignTemplate() =
    mandatoryTemplate(amountOriginal = "10.00", amountBase = "4500.00")
        .copy(currency = "USD", rateAtOperation = "450.000000")

private fun mandatoryTemplate(
    id: Long = 1,
    walletId: Long = 1,
    amountOriginal: String = "30.00",
    amountBase: String = "30.00",
    category: String = "Rent",
    note: String = "Monthly rent",
    period: String = "monthly",
    date: String = "2026-01-01",
) = MandatoryTemplateItem(
    id = id,
    walletId = walletId,
    amountOriginal = money(amountOriginal),
    currency = "KZT",
    rateAtOperation = "1.000000",
    amountBase = money(amountBase),
    category = category,
    note = note,
    period = period,
    date = date,
    autoPay = date.isNotBlank(),
)

private fun operationRecord(
    id: Long,
    date: String = "2026-01-01",
    walletId: Long = 1,
) = OperationRecord(
    id = id,
    type = "mandatory_expense",
    date = date,
    walletId = walletId,
    amountOriginal = money("10.00"),
    currency = "KZT",
    rateAtOperation = "1.000000",
    amountBase = money("10.00"),
    category = "Rent",
    note = "Monthly rent",
    tags = emptyList(),
)
