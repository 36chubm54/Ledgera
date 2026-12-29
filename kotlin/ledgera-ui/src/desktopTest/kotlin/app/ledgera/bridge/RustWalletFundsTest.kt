package app.ledgera.bridge

import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.buildLocalizationCatalogs
import app.ledgera.localization.parseLocalizationCatalog
import app.ledgera.model.CreateOperationRequest
import app.ledgera.model.CreateWalletRequest
import app.ledgera.model.Money
import app.ledgera.model.OperationFilter
import app.ledgera.model.UpdateOperationRequest
import app.ledgera.model.WalletOverdraft
import app.ledgera.settings.InitialSetupInput
import java.io.File
import java.nio.file.Files
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFails
import kotlin.test.assertTrue
import kotlinx.coroutines.runBlocking

/** The rule "no negative balance" on a real ledger, down to the words the form shows. */
class RustWalletFundsTest {
    @Test
    fun turningIncomeIntoAnExpenseBeyondTheBalanceSaysWhy() = runBlocking {
        val folder = Files.createTempDirectory("ledgera-funds")
        val engine = RustEngineAdapter(folder.resolve("ledger.db").toString())
        try {
            engine.completeInitialSetup(InitialSetupInput("KZT", "Cash", "0"))
            val income = engine.createRecord(
                CreateOperationRequest(
                    type = "income", date = "2026-01-05", walletId = 1, amountOriginal = "100", currency = "KZT",
                    rateAtOperation = "1", amountBase = "100", category = "Salary", note = "",
                ),
            )
            val error = assertFails {
                engine.updateRecordWithTagColors(
                    income.id,
                    UpdateOperationRequest(
                        type = "expense", date = "2026-01-05", walletId = 1, amountOriginal = "100", currency = "KZT",
                        rateAtOperation = "1", amountBase = "100", category = "Food", note = "",
                    ),
                )
            }
            assertEquals(
                "В кошельке «Cash» недостаточно средств, а отрицательный остаток для него запрещён",
                russian().errorText(error.message.orEmpty()),
            )

            engine.createRecord(
                CreateOperationRequest(
                    type = "expense", date = "2026-01-06", walletId = 1, amountOriginal = "30", currency = "KZT",
                    rateAtOperation = "1", amountBase = "30", category = "Food", note = "",
                ),
            )
            assertEquals(
                listOf(WalletOverdraft("Cash", Money(-3_000, "KZT"))),
                engine.overdraftsAfterDelete(listOf(income.id), emptyList()),
            )
            assertTrue(engine.deleteRecord(income.id), "a warning, not a ban")
        } finally {
            engine.close()
            folder.toFile().deleteRecursively()
        }
    }

    @Test
    fun aDeactivatedWalletComesWithTheOperationsThatNameIt() = runBlocking {
        val folder = Files.createTempDirectory("ledgera-inactive")
        val engine = RustEngineAdapter(folder.resolve("ledger.db").toString())
        try {
            engine.completeInitialSetup(InitialSetupInput("KZT", "Cash", "0"))
            val card = engine.createWallet(CreateWalletRequest("Card", "KZT", "0", allowNegative = false))
            listOf("income" to "Salary", "expense" to "Food").forEach { (type, category) ->
                engine.createRecord(
                    CreateOperationRequest(
                        type = type, date = "2026-01-05", walletId = card.id, amountOriginal = "100", currency = "KZT",
                        rateAtOperation = "1", amountBase = "100", category = category, note = "",
                    ),
                )
            }
            engine.deleteWallet(card.id)

            val snapshot = engine.operationsSnapshot(OperationFilter(), 30)
            assertEquals(listOf("Cash"), snapshot.wallets.map { it.name })
            assertEquals(listOf(card.id to "Card"), snapshot.inactiveWallets.map { it.id to it.name })
        } finally {
            engine.close()
            folder.toFile().deleteRecursively()
        }
    }

    @Test
    fun theRefusalNamesTheWalletWhateverItIsCalled() {
        val long = "Card: Kaspi \"Gold\" " + "x".repeat(80)
        fun said(wallet: String) = russian().errorText("Insufficient funds in wallet \"$wallet\"")
        fun expected(wallet: String) =
            "В кошельке «$wallet» недостаточно средств, а отрицательный остаток для него запрещён"
        assertEquals(expected(long), said(long))
        assertEquals(expected("Income"), said("Income"), "a person's word is not a label")
        assertEquals(expected("Основной кошелёк"), said("Main Wallet"))
        assertEquals("Не удалось выполнить запрос.", russian().errorText("SqliteError: no such column: wallet"))
    }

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
