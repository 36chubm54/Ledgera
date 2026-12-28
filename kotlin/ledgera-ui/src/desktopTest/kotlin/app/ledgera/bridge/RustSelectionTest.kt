package app.ledgera.bridge

import app.ledgera.debts.DebtsViewModel
import app.ledgera.model.CreateDebtRequest
import app.ledgera.model.CreateOperationRequest
import app.ledgera.model.Money
import app.ledgera.model.RegisterDebtPaymentRequest
import app.ledgera.model.WalletOverdraft
import app.ledgera.operations.OperationsViewModel
import app.ledgera.settings.InitialSetupInput
import java.nio.file.Files
import kotlin.coroutines.EmptyCoroutineContext
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.joinAll
import kotlinx.coroutines.runBlocking

/** What is marked for deletion stays the same operation when the real engine renumbers the ledger. */
class RustSelectionTest {
    @Test
    fun ticksStayOnTheirOperationWhenAnOlderOneIsAdded() = onLedger { engine, viewModel, settle ->
        val last = engine.createRecord(income("2026-01-07", "C"))
        viewModel.refresh(); settle()
        viewModel.startSelectiveDelete()
        viewModel.toggleBulkRecord(last.id)
        viewModel.create(income("01.01.2026", "Older")); settle()

        val state = viewModel.state.value
        assertEquals(listOf("C"), state.records.filter { it.id in state.selectedBulkRecordIds }.map { it.category })
        viewModel.deleteSelectedOperations(); settle()
        assertEquals(setOf("A", "B", "Older"), viewModel.state.value.records.map { it.category }.toSet())
    }

    @Test
    fun aChangeTheListDoesNotShowYetDoesNotMisdirectADeletion() = onLedger { engine, viewModel, settle ->
        val last = engine.createRecord(income("2026-01-07", "C"))
        viewModel.refresh(); settle()
        // As after a cancelled edit: the row stays selected.
        viewModel.select(last.id)
        viewModel.closeEditDialog()
        engine.createRecord(income("2026-01-01", "Older"))
        viewModel.deleteSelected(); settle()
        assertEquals(null, viewModel.state.value.error)
        assertEquals(setOf("A", "B", "Older"), viewModel.state.value.records.map { it.category }.toSet())
    }

    @Test
    fun anOperationDeletedMeanwhileTakesNoOtherWithIt() = onLedger { engine, viewModel, settle ->
        val first = viewModel.state.value.records.single { it.category == "A" }
        viewModel.startSelectiveDelete()
        viewModel.toggleBulkRecord(first.id)
        engine.deleteRecord(first.id)
        viewModel.deleteSelectedOperations(); settle()
        assertEquals("The journal has changed. Check what is selected and try again", viewModel.state.value.error)
        assertEquals(listOf("B"), viewModel.state.value.records.map { it.category })
    }

    @Test
    fun anEditedOperationIsSelectedUnderItsNewId() = onLedger { _, viewModel, settle ->
        val second = viewModel.state.value.records.single { it.category == "B" }
        viewModel.select(second.id)
        viewModel.updateDraft(viewModel.state.value.editDraft!!.copy(date = "01.01.2026"))
        viewModel.updateSelected(); settle()
        val state = viewModel.state.value
        assertEquals("B", state.records.single { it.id == state.selectedRecordId }.category)
    }

    @Test
    fun deletingASpentRepaymentNamesTheWallet() = onLedger { engine, _, _ ->
        val loan = engine.createDebt(
            CreateDebtRequest(contactName = "Timur", kind = "loan", amount = "100", createdAt = "2026-01-08", walletId = 1, currency = "KZT", note = ""),
        )
        val payment = engine.registerDebtPayment(
            RegisterDebtPaymentRequest(debtId = loan.id, walletId = 1, amount = "100", paymentDate = "2026-01-09", note = ""),
        )
        engine.createRecord(income("2026-01-10", "Food").copy(type = "expense", amountOriginal = "150", amountBase = "150"))
        val debts = DebtsViewModel(engine, CoroutineScope(Job()))
        assertEquals(
            listOf(WalletOverdraft("Cash", Money(-5_000, "KZT"))),
            debts.overdraftsAfterDelete(payment.recordId!!),
        )
    }

    private fun income(date: String, category: String) = CreateOperationRequest(
        type = "income", date = date, walletId = 1, amountOriginal = "100", currency = "KZT",
        rateAtOperation = "1", amountBase = "100", category = category, note = "",
    )

    /** A ledger with operations A and B; `settle` waits until the view model has nothing left to do. */
    private fun onLedger(
        test: suspend (EngineAdapter, OperationsViewModel, suspend () -> Unit) -> Unit,
    ) = runBlocking {
        val folder = Files.createTempDirectory("ledgera-selection")
        val engine = RustEngineAdapter(folder.resolve("ledger.db").toString())
        val work = Job()
        val viewModel = OperationsViewModel(engine, CoroutineScope(coroutineContext + work), journalContext = EmptyCoroutineContext)
        val settle: suspend () -> Unit = {
            while (work.children.any()) work.children.toList().joinAll()
        }
        try {
            engine.completeInitialSetup(InitialSetupInput("KZT", "Cash", "0"))
            engine.createRecord(income("2026-01-05", "A"))
            engine.createRecord(income("2026-01-06", "B"))
            viewModel.refresh()
            settle()
            test(engine, viewModel, settle)
        } finally {
            work.cancel()
            engine.close()
            folder.toFile().deleteRecursively()
        }
    }
}
