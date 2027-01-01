package app.ledgera.operations

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.compose.ui.use
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.buildLocalizationCatalogs
import app.ledgera.localization.parseLocalizationCatalog
import app.ledgera.debts.DeletePaymentConfirmDialog
import app.ledgera.model.DebtPaymentItem
import app.ledgera.model.Money
import app.ledgera.model.WalletOption
import app.ledgera.model.WalletOverdraft
import app.ledgera.shortcuts.ProvideShortcutController
import app.ledgera.shortcuts.ShortcutController
import app.ledgera.theme.LedgeraTheme
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** The delete confirmation names what is deleted and the wallets that will go below zero. */
@OptIn(ExperimentalComposeUiApi::class)
class DeleteWarningTest {
    @Test
    fun aWalletGoingBelowZeroIsNamedWithItsBalance() {
        val texts = shownFor(listOf(WalletOverdraft("Наличные", Money(-300_000, "KZT"))))
        val warning = texts.single { "уйдёт в минус" in it }
        assertTrue(warning.startsWith("Кошелёк «Наличные» уйдёт в минус: ") && warning.endsWith("KZT"), warning)
        assertTrue("Удалить" in texts, "deleting stays possible")
    }

    @Test
    fun withoutSuchWalletsNothingIsAdded() {
        assertEquals(0, shownFor(emptyList()).count { "минус" in it })
    }

    @Test
    fun theOperationIsNamed() {
        val row = shownFor(emptyList()).single { "Продукты" in it }
        assertTrue("07.01.2026" in row && "-150" in row, row)
    }

    @Test
    fun ofManyOperationsTheFirstAreNamedAndTheRestCounted() {
        val items = buildOperationJournal((1L..7L).map { operationRecord(id = it, category = "Продукты") })
        val texts = shown { DeleteSelectedOperationsConfirmDialog(items, items.size, emptyList(), onConfirm = {}, onCancel = {}) }
        assertEquals(5, texts.count { "Продукты" in it })
        assertTrue("И ещё 2" in texts, "$texts")
    }

    @Test
    fun aLongTransferWrapsInsteadOfBeingCut() {
        val lines = inDialog({ DeleteConfirmDialog(longTransfers(1), emptyList(), onConfirm = {}, onCancel = {}) }) { nodes ->
            nodes.mapNotNull(::layoutOf).single { "Накопительный" in it.layoutInput.text }
                .let { layout -> layout.lineCount.also { assertFalse(layout.hasVisualOverflow || layout.isLineEllipsized(it - 1)) } }
        }
        assertTrue(lines > 1, "$lines")
    }

    @Test
    fun inALowWindowTheTextScrollsAndTheButtonsStay() {
        val items = longTransfers(5)
        inDialog({ DeleteSelectedOperationsConfirmDialog(items, items.size, emptyList(), onConfirm = {}, onCancel = {}) }) { nodes ->
            assertTrue(nodes.mapNotNull { it.config.getOrNull(SemanticsProperties.VerticalScrollAxisRange) }.any { it.maxValue() > 0f })
            val button = nodes.single { layoutOf(it)?.layoutInput?.text?.text == "Удалить выбранное" }
            assertEquals(button.size.height.toFloat(), button.boundsInWindow.height, "the button is not clipped")
        }
    }

    @Test
    fun aDebtPaymentDeletedWithItsOperationWarnsToo() {
        val payment = DebtPaymentItem(
            id = 1, debtId = 1, recordId = 5, operationType = "loan_collect", principalPaid = Money(10_000, "KZT"),
            isWriteOff = false, paymentDate = "2026-01-07",
        )
        val texts = shown {
            DeletePaymentConfirmDialog(
                payment, listOf(WalletOverdraft("Наличные", Money(-300_000, "KZT"))), deleteLinkedRecord = true, overpaid = true,
                engineError = null, submitting = false, onDeleteLinkedRecordChange = {}, onConfirm = {}, onCancel = {},
            )
        }
        assertEquals(1, texts.count { "Кошелёк «Наличные» уйдёт в минус: " in it }, "$texts")
    }

    @Test
    fun anOverpaidDebtAsksAboutTheOperationOfTheExtraPayment() {
        val payment = DebtPaymentItem(
            id = 5, debtId = 1, recordId = 77, operationType = "debt_repay", principalPaid = Money(200_000, "KZT"),
            isWriteOff = false, paymentDate = "2026-01-07",
        )
        fun asks(overpaid: Boolean, ticked: Boolean) = shown {
            DeletePaymentConfirmDialog(
                payment, emptyList(), deleteLinkedRecord = ticked, overpaid = overpaid,
                engineError = null, submitting = false, onDeleteLinkedRecordChange = {}, onConfirm = {}, onCancel = {},
            )
        }.any { "записан дважды" in it }
        assertEquals(true, asks(overpaid = true, ticked = false))
        assertEquals(false, asks(overpaid = true, ticked = true))
        assertEquals(false, asks(overpaid = false, ticked = false))
    }

    private fun shownFor(overdrafts: List<WalletOverdraft>): List<String> = shown {
        val item = operationRecord(id = 1, type = "expense", date = "2026-01-07", amountOriginal = "150", category = "Продукты")
        DeleteConfirmDialog(buildOperationJournal(listOf(item)), overdrafts, onConfirm = {}, onCancel = {})
    }

    private fun longTransfers(count: Int): List<OperationJournalItem> = buildOperationJournal(
        (1L..count).flatMap { id ->
            listOf(
                operationRecord(id = id * 2, type = "expense", walletId = 1, transferId = id, amountOriginal = "1500000"),
                operationRecord(id = id * 2 + 1, type = "income", walletId = 2, transferId = id, amountOriginal = "1500000"),
            )
        },
        listOf(
            WalletOption(1, "Основной счёт (BCC)", "KZT"),
            WalletOption(2, "Накопительный депозит на отпуск BCC", "KZT"),
        ),
    )

    private fun layoutOf(node: SemanticsNode): TextLayoutResult? = buildList {
        node.config.getOrNull(SemanticsActions.GetTextLayoutResult)?.action?.invoke(this)
    }.firstOrNull()

    private fun shown(dialog: @Composable () -> Unit): List<String> = inDialog(dialog) { nodes ->
        nodes.mapNotNull { node -> node.config.getOrNull(SemanticsProperties.Text)?.joinToString("") { it.text } }
    }

    private fun <T> inDialog(dialog: @Composable () -> Unit, read: (List<SemanticsNode>) -> T): T =
        ImageComposeScene(1200, 640, Density(2f)).use { scene ->
            scene.setContent {
                CompositionLocalProvider(LocalAppLocalization provides russian()) {
                    LedgeraTheme {
                        ProvideShortcutController(ShortcutController()) {
                            dialog()
                        }
                    }
                }
            }
            repeat(30) { scene.render(it * 20_000_000L).close() }
            read(scene.semanticsOwners.flatMap { all(it.unmergedRootSemanticsNode) })
        }

    private fun all(node: SemanticsNode): List<SemanticsNode> = listOf(node) + node.children.flatMap(::all)

    private fun russian(): AppLocalization {
        val module = generateSequence(File("").absoluteFile) { it.parentFile }
            .map { if (File(it, "src/commonMain").isDirectory) it else File(it, "kotlin/ledgera-ui") }
            .first { File(it, "src/commonMain").isDirectory }
        val (en, ru, kk) = listOf("en", "ru", "kk").map {
            parseLocalizationCatalog(File(module, "src/commonMain/composeResources/files/i18n/$it.tsv").readBytes())
        }
        return AppLocalization(AppLanguage.RUSSIAN, "KZ", buildLocalizationCatalogs(en, ru, kk))
    }
}
