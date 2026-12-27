package app.ledgera.bridge

import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.buildLocalizationCatalogs
import app.ledgera.localization.parseLocalizationCatalog
import app.ledgera.model.CreateOperationRequest
import app.ledgera.model.UpdateOperationRequest
import app.ledgera.settings.InitialSetupInput
import java.io.File
import java.nio.file.Files
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFails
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
                "В кошельке недостаточно средств, а отрицательный остаток для него запрещён",
                russian().errorText(error.message.orEmpty()),
            )
        } finally {
            engine.close()
            folder.toFile().deleteRecursively()
        }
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
