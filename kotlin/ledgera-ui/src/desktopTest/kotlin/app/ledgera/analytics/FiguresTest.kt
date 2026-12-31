package app.ledgera.analytics

import app.ledgera.model.DebtPaymentItem
import app.ledgera.debts.PaymentRow
import androidx.compose.runtime.Composable
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.InternalComposeUiApi
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.pointer.PointerButton
import androidx.compose.ui.input.pointer.PointerButtons
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.use
import app.ledgera.model.AnalyticsBreakdownDetail
import app.ledgera.model.AnalyticsBreakdownRow
import app.ledgera.model.OperationFilter
import app.ledgera.model.money
import app.ledgera.shortcuts.ProvideShortcutController
import app.ledgera.shortcuts.ShortcutController
import app.ledgera.shortcuts.ShortcutInputKind
import app.ledgera.ui.FigureText
import app.ledgera.ui.SHOW_OPERATIONS
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** What a click and the keyboard open on figures and charts. */
@OptIn(ExperimentalComposeUiApi::class, InternalComposeUiApi::class)
class FiguresTest {
    private val income = OperationFilter(recordType = "income")
    private val expenses = OperationFilter(recordType = "expense")
    private val opened = mutableListOf<OperationFilter>()
    private val controller = ShortcutController()
    private val open: (OperationFilter) -> Unit = { opened += it }

    @Test
    fun aFigureOpensItsRecordsByClickAndByEnter() = screen({ FigureText("1 200", income, open) }) {
        click(node("1 200").boundsInRoot.center)
        assertEquals(listOf(income), opened)

        press(Key.Tab)
        assertEquals(ShortcutInputKind.LINK, controller.focusTracker.inputKind, "Enter is not a shortcut of the tab")
        press(Key.Enter)
        assertEquals(listOf(income, income), opened)
    }

    @Test
    fun aFigureWithoutRecordsIsPlainText() = screen({ FigureText("0", null, open) }) {
        click(node("0").boundsInRoot.center)
        press(Key.Tab)
        press(Key.Enter)
        assertTrue(opened.isEmpty())
        assertEquals(ShortcutInputKind.NONE, controller.focusTracker.inputKind)
    }

    @Test
    fun aColumnOpensItsIncomeAboveTheLineAndItsExpensesBelow() {
        val bars = listOf(
            CashflowBar("2026-01", money("5.00"), money("0.00"), OperationFilter(category = "other"), null),
            CashflowBar("2026-02", money("3.00"), money("4.00"), income, expenses),
        )
        screen({ CashflowChart(bars, open, labelStep = 1, stretchToWidth = true) }) {
            val chart = nodes().first { SemanticsProperties.Focused in it.config }.boundsInRoot
            val x = chart.left + chart.width * .75f
            click(Offset(x, chart.top + chart.height * .25f))
            click(Offset(x, chart.top + chart.height * .75f))
            assertEquals(listOf(income, expenses), opened)
            // January has no expenses, so its lower half opens nothing.
            click(Offset(chart.left + chart.width * .25f, chart.top + chart.height * .75f))
            assertEquals(2, opened.size)
        }
    }

    @Test
    fun theAmountsOfAColumnStandUnderTheChart() {
        val bars = listOf(CashflowBar("2026-01", money("5.00"), money("4.00"), income, expenses))
        screen({ CashflowChart(bars, open, labelStep = 1, stretchToWidth = true) }) {
            val chart = nodes().first { SemanticsProperties.Focused in it.config }.boundsInRoot
            press(Key.Tab)
            press(Key.DirectionRight)
            assertEquals(chart, nodes().first { SemanticsProperties.Focused in it.config }.boundsInRoot, "the chart stays in its place")
            val texts = nodes().filter { node -> node.config.getOrNull(SemanticsProperties.Text)?.any { it.text == "2026-01" || it.text.startsWith("Expenses: ") } == true }
            assertEquals(2, texts.size)
            assertTrue(texts.all { it.boundsInRoot.top >= chart.bottom })
        }
    }

    @Test
    fun aColumnIsReachedByTheKeyboard() {
        val bars = List(3) { CashflowBar("2026-0${it + 1}", money("5.00"), money("0.00"), OperationFilter(category = "$it"), null) }
        screen({ CashflowChart(bars, open, labelStep = 1, stretchToWidth = true) }) {
            press(Key.Tab)
            repeat(2) { press(Key.DirectionRight) }
            press(Key.Tab)
            press(Key.Enter)
            assertEquals(listOf(OperationFilter(category = "1")), opened)
        }
    }

    @Test
    fun aSliceOpensItsCategoryAndOtherOnlyItsParts() {
        fun row(label: String, filter: OperationFilter?, details: List<AnalyticsBreakdownDetail> = emptyList()) =
            AnalyticsBreakdownRow(label, money("10.00"), 1, "", isOther = details.isNotEmpty(), details, filter)
        val part = OperationFilter(category = "Small")
        val rows = listOf(
            row("Food", OperationFilter(category = "Food")),
            row("Other", null, listOf(AnalyticsBreakdownDetail("Small", money("10.00"), 1, part))),
        )
        screen({ CategoryChart(rows, open) }) {
            press(Key.Tab)
            press(Key.DirectionRight)
            click(node(SHOW_OPERATIONS).boundsInRoot.center)
            assertEquals(listOf(OperationFilter(category = "Food")), opened)
        }
        screen({ CategoryChart(rows, open) }) {
            press(Key.Tab)
            repeat(2) { press(Key.DirectionRight) }
            assertTrue(texts().none { it == SHOW_OPERATIONS }, "'Other' as a whole has no list")
            click(node("More...").boundsInRoot.center)
            click(nodes().first { text(it).orEmpty().startsWith("Small") }.boundsInRoot.center)
            assertEquals(part, opened.last())
            assertTrue(texts().none { it.startsWith("Small") }, "the dialog is closed")
        }
    }

    @Test
    fun aPaymentUnderItsDebtOpensItsOperationFromAnyPlace() {
        val shown = mutableListOf<String>()
        var deleted = 0
        val payment = DebtPaymentItem(1, 1, 1, "Loan payment", money("7000.00"), isWriteOff = false, "2026-04-10", recordKey = "key")
        screen({ PaymentRow(payment, "KZT", { shown += it }, { deleted++ }, inDebt = true) }) {
            click(nodes().first { text(it).orEmpty().endsWith(" KZT") }.boundsInRoot.center)
            click(node("Loan payment").boundsInRoot.center)
            click(node("Show operation").boundsInRoot.center)
            assertEquals(listOf("key", "key", "key"), shown)
            click(node("Delete").boundsInRoot.center)
            assertEquals(3 to 1, shown.size to deleted)
        }
        screen({ PaymentRow(payment.copy(recordKey = null), "KZT", { shown += it }, {}, inDebt = true) }) {
            click(node("Loan payment").boundsInRoot.center)
            assertEquals(3, shown.size, "a write-off has no operation")
        }
    }

    private inner class Screen(private val scene: ImageComposeScene) {
        private var time = 0L

        private fun frames() = repeat(30) { time += 20; scene.render(time * 1_000_000) }

        fun nodes(): List<SemanticsNode> {
            frames()
            return scene.semanticsOwners.flatMap { all(it.unmergedRootSemanticsNode) }
        }

        fun text(node: SemanticsNode): String? =
            node.config.getOrNull(SemanticsProperties.Text)?.joinToString("") { it.text }

        fun texts(): List<String> = nodes().mapNotNull(::text)

        fun node(text: String): SemanticsNode = nodes().first { text(it) == text }

        fun click(at: Offset) {
            send(PointerEventType.Move, at, PointerButtons(), null)
            send(PointerEventType.Press, at, PointerButtons(isPrimaryPressed = true), PointerButton.Primary)
            send(PointerEventType.Release, at, PointerButtons(), PointerButton.Primary)
            time += 1000
            frames()
        }

        fun press(key: Key) {
            for (type in listOf(KeyEventType.KeyDown, KeyEventType.KeyUp)) {
                scene.sendKeyEvent(KeyEvent(key, type))
                frames()
            }
        }

        private fun send(type: PointerEventType, at: Offset, buttons: PointerButtons, button: PointerButton?) {
            time += 20
            scene.sendPointerEvent(type, at, timeMillis = time, buttons = buttons, button = button)
            scene.render(time * 1_000_000)
        }

        private fun all(node: SemanticsNode): List<SemanticsNode> = listOf(node) + node.children.flatMap(::all)
    }

    private fun screen(content: @Composable () -> Unit, check: Screen.() -> Unit) {
        ImageComposeScene(700, 500).use { scene ->
            scene.setContent { ProvideShortcutController(controller) { content() } }
            Screen(scene).apply { nodes() }.check()
        }
    }
}
