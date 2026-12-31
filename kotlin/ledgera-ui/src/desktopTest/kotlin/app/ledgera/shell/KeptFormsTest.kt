package app.ledgera.shell

import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.LocalSaveableStateRegistry
import androidx.compose.runtime.saveable.SaveableStateRegistry
import app.ledgera.dashboard.DashboardScreen
import app.ledgera.dashboard.DashboardViewModel
import app.ledgera.dashboard.FakeDashboardEngine
import app.ledgera.dashboard.asset
import app.ledgera.model.BudgetItem
import app.ledgera.model.DebtItem
import app.ledgera.model.MandatoryTemplateItem
import app.ledgera.model.OperationFilter
import app.ledgera.model.OperationRecord
import app.ledgera.model.money
import app.ledgera.operations.CHANGED_ELSEWHERE_GONE_NOTICE
import app.ledgera.operations.FakeEngineAdapter
import app.ledgera.operations.OperationsScreen
import app.ledgera.operations.OperationsViewModel
import app.ledgera.operations.operationRecord
import app.ledgera.settings.InMemoryCloudSettingsStore
import app.ledgera.settings.InMemorySyncSettingsStore
import app.ledgera.settings.SettingsPage
import app.ledgera.ui.ENTRY_GONE_NOTICE
import app.ledgera.ui.FormScene
import app.ledgera.ui.inFormScene
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.ObjectInputStream
import java.io.ObjectOutputStream
import java.io.Serializable
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

/** What crosses the end of the app: anything the system could not carry fails here. */
@Suppress("UNCHECKED_CAST")
private fun <T> carried(value: T): T {
    val bytes = ByteArrayOutputStream().also { ObjectOutputStream(it).writeObject(value) }.toByteArray()
    return ObjectInputStream(ByteArrayInputStream(bytes)).readObject() as T
}

/** Android ends the app in the background with a form open, and the person comes back to it. */
class KeptFormsTest {
    private val time = ManualTime()
    private val engine = Engine()
    private var ledger = open()

    private fun open() = OpenLedger(
        engine,
        setupPending = false,
        LedgerSurroundings(
            syncStore = InMemorySyncSettingsStore(),
            cloudStore = InMemoryCloudSettingsStore(default = "https://relay.example"),
            deviceName = "Phone",
            importFiles = { null },
            distributionReserveDays = 5,
            storeDispatcher = time,
        ),
        context = time,
        journalContext = EmptyCoroutineContext,
    ).also {
        it.start(MutableStateFlow(false))
        time.advance(5_000)
    }

    private fun at(section: DesktopSection) {
        ledger.navigation.open(section)
        time.advance(1_000)
    }

    private fun endAndReturn(meanwhile: Engine.() -> Unit = {}) {
        val kept = carried(KeptLedger(ledger).save())
        engine.meanwhile()
        ledger = open()
        CoroutineScope(time).launch { KeptLedger(ledger, kept).restore() }
        time.advance(1_000)
    }

    @Test
    fun anEditedOperationKeepsWhatWasTyped() {
        ledger.operations.select(1)
        ledger.operations.updateDraft(ledger.operations.state.value.editDraft!!.copy(note = "mine", tagsText = "new", tagColors = mapOf("new" to "#112233")))
        val typed = ledger.operations.state.value.editDraft
        endAndReturn()
        val state = ledger.operations.state.value
        assertEquals(typed, state.editDraft)
        assertEquals(1, state.selectedRecordId)
        assertTrue(state.formTouched)
    }

    @Test
    fun anOperationRenumberedMeanwhileIsFoundByItsKey() {
        ledger.operations.select(1)
        ledger.operations.updateDraft(ledger.operations.state.value.editDraft!!.copy(note = "mine"))
        endAndReturn { records = listOf(record(1, "other").copy(key = "uuid-9"), record(2, "theirs").copy(key = "uuid-1")) }
        val state = ledger.operations.state.value
        assertEquals(2, state.editDraft?.id)
        assertEquals("mine", state.editDraft?.note)
        assertTrue(state.changedElsewhere, "the other device wrote a note too")
    }

    @Test
    fun aDeletedOperationIsSaid() {
        ledger.operations.select(1)
        endAndReturn { records = emptyList() }
        assertNull(ledger.operations.state.value.editDraft)
        assertEquals(CHANGED_ELSEWHERE_GONE_NOTICE, ledger.operations.state.value.notice)
    }

    @Test
    fun anEditedTransferComesBack() {
        ledger.operations.selectTransfer(42)
        time.advance(100)
        ledger.operations.updateTransferDraft(ledger.operations.state.value.transferDraft!!.copy(note = "mine"))
        engine.records += record(3, "").copy(transferId = 42)
        endAndReturn()
        assertEquals("mine", ledger.operations.state.value.transferDraft?.note)
    }

    @Test
    fun aNewDebtAndItsTabComeBack() {
        at(DesktopSection.Debts)
        ledger.debts.openCreateDialog("loan")
        ledger.debts.updateDraft(ledger.debts.state.value.createDraft!!.copy(contactName = "Timur", amount = "5"))
        val typed = ledger.debts.state.value.createDraft
        endAndReturn()
        assertEquals(DesktopSection.Debts, ledger.navigation.state.value.section)
        assertEquals(typed, ledger.debts.state.value.createDraft)
    }

    @Test
    fun aDebtEditAndAPaymentComeBackToTheSameDebt() {
        at(DesktopSection.Debts)
        ledger.debts.selectDebt(2)
        ledger.debts.openEditDialog()
        ledger.debts.updateEditDraft(ledger.debts.state.value.editDraft!!.copy(contactName = "Timur K."))
        endAndReturn { debts = debts.reversed().mapIndexed { index, debt -> debt.copy(id = index + 1L) } }
        assertEquals("Timur K.", ledger.debts.state.value.editDraft?.contactName)
        assertEquals(1, ledger.debts.state.value.editDraft?.debtId)
        ledger.debts.closeEditDialog()

        ledger.debts.openDebtAction("payment")
        ledger.debts.updateActionDraft(ledger.debts.state.value.actionDraft!!.copy(amount = "3"))
        val typed = ledger.debts.state.value.actionDraft
        endAndReturn()
        assertEquals(typed, ledger.debts.state.value.actionDraft)
        assertEquals(1, ledger.debts.state.value.selectedDebtId)
    }

    @Test
    fun aTemplateAndAPaymentFromItComeBack() {
        at(DesktopSection.Mandatory)
        ledger.mandatory.openCreateDialog()
        ledger.mandatory.updateDraft(ledger.mandatory.state.value.editDraft!!.copy(category = "Gym", amountOriginal = "7"))
        endAndReturn()
        assertEquals("Gym", ledger.mandatory.state.value.editDraft?.category)
        assertNull(ledger.mandatory.state.value.editDraft?.id)
        ledger.mandatory.closeEditDialog()

        ledger.mandatory.openEditDialog(1)
        ledger.mandatory.updateDraft(ledger.mandatory.state.value.editDraft!!.copy(period = "weekly"))
        endAndReturn()
        assertEquals("weekly", ledger.mandatory.state.value.editDraft?.period)
        assertTrue(ledger.mandatory.state.value.formTouched)
        ledger.mandatory.closeEditDialog()

        ledger.mandatory.openAddToRecordsDialog()
        ledger.mandatory.updateAddToRecordsDraft(ledger.mandatory.state.value.addToRecordsDraft!!.copy(walletId = 2))
        endAndReturn { templates = emptyList() }
        assertNull(ledger.mandatory.state.value.addToRecordsDraft)
        assertEquals(ENTRY_GONE_NOTICE, ledger.mandatory.state.value.notice)
    }

    @Test
    fun aBudgetAndALimitComeBack() {
        at(DesktopSection.Budget)
        ledger.budget.openCreateDialog()
        ledger.budget.updateDraft(ledger.budget.state.value.createDraft!!.copy(scopeType = "tag", scopeValue = "food", limitBase = "9"))
        val typed = ledger.budget.state.value.createDraft
        endAndReturn()
        assertEquals(typed, ledger.budget.state.value.createDraft)
        ledger.budget.closeCreateDialog()

        ledger.budget.selectBudget(1)
        ledger.budget.openEditLimit()
        ledger.budget.updateEditLimit("77")
        endAndReturn()
        assertEquals(1, ledger.budget.state.value.editLimitBudgetId)
        assertEquals("77", ledger.budget.state.value.editLimit)
        assertTrue(ledger.budget.state.value.formTouched)
    }

    @Test
    fun aPageOfTheSettingsComesBack() {
        at(DesktopSection.Settings)
        ledger.shell.selectSettingsPage(SettingsPage.Wallets)
        endAndReturn()
        assertEquals(DesktopSection.Settings, ledger.navigation.state.value.section)
        assertEquals(SettingsPage.Wallets, ledger.shell.state.value.settingsPage)
        assertEquals(false, ledger.shell.state.value.settingsListOpen)
    }

    @Test
    fun aLedgerThatStayedOpenIsLeftAsItIs() {
        ledger.operations.select(1)
        val kept = carried(KeptLedger(ledger).save())
        ledger.operations.closeEditDialog()
        at(DesktopSection.Debts)
        CoroutineScope(time).launch { KeptLedger(ledger, kept).restore() }
        time.advance(1_000)
        assertEquals(DesktopSection.Debts, ledger.navigation.state.value.section)
        assertNull(ledger.operations.state.value.editDraft)
    }

    @Test
    fun whatIsNotOpenedAgainYetIsKeptForTheNextTime() {
        at(DesktopSection.Debts)
        val kept = KeptLedger(ledger).save()
        assertEquals(kept, KeptLedger(open(), kept).save())
    }

    private class Engine : FakeEngineAdapter() {
        var records = listOf(record(1, "A"), record(2, "B"))
        var debts = listOf(debt(1, "Aigerim"), debt(2, "Timur"))
        var templates = listOf(template(1))

        override suspend fun listRecords(filter: OperationFilter): List<OperationRecord> = records
        override suspend fun listDebts(): List<DebtItem> = debts
        override suspend fun listMandatoryTemplates(): List<MandatoryTemplateItem> = templates
        override suspend fun listBudgets(): List<BudgetItem> =
            listOf(BudgetItem(1, "Food", "category", "Food", "2026-01-01", "2026-01-31", money("50.00"), false))
    }
}

/** The dialogs that keep their fields themselves. */
class KeptDialogsTest {
    /** As the registry of Android: a state is carried by its value, all else has to be a plain object. */
    private fun kept(registry: SaveableStateRegistry): Map<String, List<Any?>> =
        registry.performSave().mapValues { (_, values) -> values.map(::carry) }

    private fun carry(value: Any?): Any? =
        if (value is MutableState<*>) mutableStateOf(carried(value.value)) else carried(value)

    private fun storable(value: Any): Boolean =
        if (value is MutableState<*>) value.value?.let(::storable) ?: true else value is Serializable

    private fun acrossTheEnd(content: @Composable () -> Unit, type: FormScene.() -> Unit, after: FormScene.() -> Unit) {
        var kept: Map<String, List<Any?>>? = null
        listOf(type, after).forEach { step ->
            val registry = SaveableStateRegistry(kept, ::storable)
            inFormScene({ CompositionLocalProvider(LocalSaveableStateRegistry provides registry, content = content) }) {
                step()
                kept = kept(registry)
            }
        }
    }

    @Test
    fun aNewOperationComesBackAndAClickBesideItKeepsIt() {
        val content: @Composable () -> Unit = {
            val viewModel = remember {
                OperationsViewModel(FakeEngineAdapter(), CoroutineScope(Dispatchers.Unconfined), journalContext = EmptyCoroutineContext)
                    .also { it.refresh() }
            }
            OperationsScreen(viewModel, PlaceScroll(), { _, _ -> }, { _, _ -> }, fileActions = NoOperationsFileActions)
        }
        acrossTheEnd(content, {
            click("Add operation")
            type("777", field = 3)
            type("Gym", field = 5)
        }) {
            assertTrue("777" in fields(), fields().toString())
            assertTrue("Gym" in fields())
            clickBeside()
            assertTrue("777" in fields())
        }
    }

    @Test
    fun anEditedAssetComesBack() {
        val engine = FakeDashboardEngine(assets = listOf(asset(1).copy(currentSnapshotDate = "2026-02-01"), asset(2)))
        val content: @Composable () -> Unit = {
            val viewModel = remember {
                DashboardViewModel(engine, CoroutineScope(Dispatchers.Unconfined)).also { it.refresh(); it.selectAsset(asset(1)) }
            }
            DashboardScreen(viewModel, rememberScrollState())
        }
        acrossTheEnd(content, {
            click("Edit")
            type("Broker")
        }) {
            assertEquals("Broker", fields()[0])
            click("Save")
            assertEquals("Broker", engine.updatedAsset?.first())
        }
    }
}

private fun record(id: Long, note: String) = operationRecord(id = id, category = "Food").copy(note = note, key = "uuid-$id")

private fun debt(id: Long, name: String) = DebtItem(
    id = id,
    contactName = name,
    kind = "debt",
    totalAmount = money("10.00"),
    remainingAmount = money("5.00"),
    currency = "KZT",
    interestRate = "0",
    status = "open",
    createdAt = "2026-01-01",
    key = "uuid-$id",
)

private fun template(id: Long) = MandatoryTemplateItem(
    id = id,
    walletId = 1,
    amountOriginal = money("10.00"),
    currency = "KZT",
    rateAtOperation = "1",
    amountBase = money("10.00"),
    category = "Bills",
    note = "",
    period = "monthly",
    date = "2026-01-05",
    autoPay = true,
    key = "uuid-$id",
)
