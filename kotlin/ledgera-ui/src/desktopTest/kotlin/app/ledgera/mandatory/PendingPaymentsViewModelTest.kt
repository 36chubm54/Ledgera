package app.ledgera.mandatory

import app.ledgera.bridge.PendingPaymentsEngine
import app.ledgera.model.ConfirmPaymentRequest
import app.ledgera.model.PaymentPreview
import app.ledgera.model.PaymentState
import app.ledgera.model.PendingPayment
import app.ledgera.model.PendingPaymentList
import app.ledgera.model.SimilarRecord
import app.ledgera.model.SkipPaymentRequest
import app.ledgera.model.WalletOption
import app.ledgera.model.money
import app.ledgera.model.Money
import app.ledgera.validation.DateValidation
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

class PendingPaymentsViewModelTest {
    private var today = "2026-12-22"

    private fun viewModel(engine: FakePendingEngine) =
        PendingPaymentsViewModel(engine, CoroutineScope(Dispatchers.Unconfined)) { today }

    @Test
    fun theListOpensByItselfOnceADay() {
        val engine = FakePendingEngine(payment(1, "2026-12-20"))
        val viewModel = viewModel(engine)

        viewModel.check(canOpen = true)
        assertTrue(viewModel.state.value.open)
        assertEquals(1, viewModel.state.value.waitingCount)
        assertEquals("2026-12-22", engine.remindedOn)

        viewModel.close()
        viewModel.check(canOpen = true)
        assertFalse(viewModel.state.value.open)
        // The same day after a restart.
        val restarted = viewModel(engine)
        restarted.check(canOpen = true)
        assertFalse(restarted.state.value.open)
        assertEquals(1, restarted.state.value.waitingCount)

        today = "2026-12-23"
        viewModel.check(canOpen = true)
        assertTrue(viewModel.state.value.open)
    }

    @Test
    fun anotherDialogPutsTheListOff() {
        val viewModel = viewModel(FakePendingEngine(payment(1, "2026-12-20")))

        viewModel.check(canOpen = false)
        assertFalse(viewModel.state.value.open)
        viewModel.check(canOpen = true)
        assertTrue(viewModel.state.value.open)
    }

    @Test
    fun aNewDayInTheTrayReloadsWithoutOpening() {
        val engine = FakePendingEngine(payment(1, "2026-12-20"))
        val viewModel = viewModel(engine)
        viewModel.check(canOpen = true)
        viewModel.close()
        assertEquals("2026-12-22", viewModel.state.value.remindedOn)

        engine.waiting += payment(2, "2026-12-23")
        viewModel.reloadOnNewDay()
        assertEquals(1, viewModel.state.value.waitingCount)
        today = "2026-12-23"
        viewModel.reloadOnNewDay()

        assertEquals(2, viewModel.state.value.waitingCount)
        assertEquals("2026-12-22", viewModel.state.value.remindedOn)
        assertFalse(viewModel.state.value.open)
        viewModel.check(canOpen = true)
        assertTrue(viewModel.state.value.open)
    }

    @Test
    fun nothingWaitingOpensNothing() {
        val engine = FakePendingEngine()
        val viewModel = viewModel(engine)

        viewModel.check(canOpen = true)
        assertFalse(viewModel.state.value.open)
        assertEquals("", engine.remindedOn)
        viewModel.open()
        assertFalse(viewModel.state.value.open)
        assertEquals("No auto-payments are waiting", viewModel.state.value.notice)
    }

    @Test
    fun dailyPaymentsShareOneLineAndSimilarOnesStartUnchecked() {
        val similar = SimilarRecord(id = 9, date = "2026-12-21", category = "Coffee")
        val engine = FakePendingEngine(
            payment(1, "2026-12-20", period = "daily"),
            payment(1, "2026-12-21", period = "daily", similar = similar),
            payment(1, "2026-12-22", period = "daily"),
            payment(2, "2026-12-22"),
        )
        val viewModel = viewModel(engine)
        viewModel.open()

        val state = viewModel.state.value
        assertEquals(listOf("1:daily", "1:2026-12-21", "2:2026-12-22"), state.rows.map { it.key })
        assertEquals(listOf(2, 1, 1), state.rows.map { it.payments.size })
        assertEquals(listOf(true, false, true), state.rows.map { it.checked })
        assertEquals(similar, state.rows[1].similar)
        assertEquals(4, state.waitingCount)
        assertEquals(3, state.readyCount)
        assertEquals(money("30.00"), state.readyTotal)
    }

    @Test
    fun editsGoToTheRecordAndSurviveAReload() {
        val engine = FakePendingEngine(payment(1, "2026-12-20"), payment(2, "2026-12-21"))
        val viewModel = viewModel(engine)
        viewModel.open()

        viewModel.setAmount("1:2026-12-20", "12,5")
        viewModel.setDate("1:2026-12-20", DateValidation.formatForDisplay("2026-12-19"))
        viewModel.setWallet("1:2026-12-20", 2)
        viewModel.setChecked("2:2026-12-21", false)
        viewModel.reload()
        assertEquals(1, viewModel.state.value.readyCount)
        assertEquals(money("12.50"), viewModel.state.value.readyTotal)
        viewModel.book()

        assertEquals(
            listOf(ConfirmPaymentRequest(1, "2026-12-20", "2026-12-19", 2, "12.5")),
            engine.confirmed,
        )
        val state = viewModel.state.value
        assertFalse(state.open)
        assertFalse(state.inProgress)
        assertEquals("Auto-payments booked: 1", state.notice)
        assertEquals(1, state.bookedVersion)
        assertEquals(1, state.waitingCount)
    }

    @Test
    fun anUntouchedLineFollowsTheTemplate() {
        val engine = FakePendingEngine(payment(1, "2026-12-20"))
        val viewModel = viewModel(engine)
        viewModel.open()

        engine.waiting[0] = engine.waiting[0].copy(walletId = 2, amountOriginal = money("11.00"))
        viewModel.reload()

        val row = viewModel.state.value.rows.single()
        assertEquals(2, row.walletId)
        assertEquals("11.00", row.amount)
    }

    @Test
    fun aBlockedPaymentIsLeftOutOfTheTotal() {
        // The wallet has 25: two of the three days fit, and then nothing else.
        val engine = FakePendingEngine(
            payment(1, "2026-12-20", period = "daily"),
            payment(1, "2026-12-21", period = "daily"),
            payment(1, "2026-12-22", period = "daily"),
            payment(2, "2026-12-22"),
            balance = 2500,
        )
        val viewModel = viewModel(engine)
        viewModel.open()

        val (days, single) = viewModel.state.value.rows
        assertEquals(2, days.readyCount)
        assertEquals(PaymentState.InsufficientFunds, days.problem)
        assertEquals(money("5.00"), days.balanceAfter)
        assertEquals(0, single.readyCount)
        assertEquals(PaymentState.InsufficientFunds, single.problem)
        assertEquals(money("20.00"), viewModel.state.value.readyTotal)

        // Half-typed values block only their own line.
        viewModel.setAmount("1:daily", "abc")
        assertEquals(PaymentState.InvalidAmount, viewModel.state.value.rows[0].problem)
        assertEquals(1, viewModel.state.value.rows[1].readyCount)
    }

    @Test
    fun skippingAsksFirstAndClosesAnEmptyList() {
        val engine = FakePendingEngine(payment(1, "2026-12-20"))
        val viewModel = viewModel(engine)
        viewModel.open()

        viewModel.requestSkip("1:2026-12-20")
        assertTrue(engine.skipped.isEmpty())
        viewModel.confirmSkip()

        assertEquals(listOf(SkipPaymentRequest(1, "2026-12-20")), engine.skipped)
        assertFalse(viewModel.state.value.open)
        assertNull(viewModel.state.value.skipKey)
        assertEquals(0, viewModel.state.value.waitingCount)
    }

    @Test
    fun aDecisionFromAnotherDeviceClosesTheList() {
        val engine = FakePendingEngine(payment(1, "2026-12-20"))
        val viewModel = viewModel(engine)
        viewModel.open()

        engine.waiting.clear()
        viewModel.reload()

        assertFalse(viewModel.state.value.open)
    }

    @Test
    fun aFailedBookingKeepsTheListAndSaysWhy() {
        val engine = FakePendingEngine(payment(1, "2026-12-20"))
        val viewModel = viewModel(engine)
        viewModel.open()

        engine.failure = IllegalStateException("disk full")
        viewModel.book()

        assertTrue(viewModel.state.value.open)
        assertFalse(viewModel.state.value.inProgress)
        assertEquals("disk full", viewModel.state.value.error)
        assertEquals(0, viewModel.state.value.bookedVersion)
    }
}

private fun payment(
    templateId: Long,
    date: String,
    period: String = "monthly",
    similar: SimilarRecord? = null,
) = PendingPayment(
    templateId = templateId,
    plannedDate = date,
    walletId = 1,
    amountOriginal = money("10.00"),
    amountBase = money("10.00"),
    category = "Bills",
    note = "Internet",
    period = period,
    similarRecord = similar,
)

private class FakePendingEngine(vararg payments: PendingPayment, private val balance: Long = 100_000) :
    PendingPaymentsEngine {
    val waiting = payments.toMutableList()
    val confirmed = mutableListOf<ConfirmPaymentRequest>()
    val skipped = mutableListOf<SkipPaymentRequest>()
    var remindedOn = ""
    var failure: Throwable? = null

    override suspend fun baseCurrency(): String = "KZT"

    override suspend fun listWallets(): List<WalletOption> =
        listOf(WalletOption(1, "Cash", "KZT"), WalletOption(2, "Card", "KZT"))

    override suspend fun pendingPayments(today: String) = PendingPaymentList(waiting.toList(), remindedOn)

    override suspend fun previewPayments(payments: List<ConfirmPaymentRequest>): List<PaymentPreview> {
        var left = balance
        return payments.map { request ->
            val amount = request.amountOriginal.toDoubleOrNull()?.let { (it * 100).toLong() }
            when {
                amount == null -> PaymentPreview(PaymentState.InvalidAmount, Money.zero("KZT"))
                amount > left -> PaymentPreview(PaymentState.InsufficientFunds, Money(amount, "KZT"), Money(left, "KZT"))
                else -> {
                    left -= amount
                    PaymentPreview(PaymentState.Ready, Money(amount, "KZT"), Money(left, "KZT"))
                }
            }
        }
    }

    override suspend fun confirmPayments(payments: List<ConfirmPaymentRequest>): Int {
        failure?.let { throw it }
        confirmed += payments
        waiting.removeAll { item -> payments.any { it.templateId == item.templateId && it.plannedDate == item.plannedDate } }
        return payments.size
    }

    override suspend fun skipPayments(payments: List<SkipPaymentRequest>) {
        skipped += payments
        waiting.removeAll { item -> SkipPaymentRequest(item.templateId, item.plannedDate) in payments }
    }

    override suspend fun markPaymentsReminded(date: String) {
        remindedOn = date
    }
}
