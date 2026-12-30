package app.ledgera.reports

import androidx.compose.runtime.CompositionLocalProvider
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.LocalizationCatalogs
import app.ledgera.localization.buildLocalizationCatalogs
import app.ledgera.localization.parseLocalizationCatalog
import app.ledgera.model.Money
import app.ledgera.model.ReportFilters
import app.ledgera.model.ReportOperationRow
import app.ledgera.ui.inFormScene
import java.io.File
import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** What the engine calls an operation reads in the language of the app; the person's own words stay. */
class ReportLabelsTest {
    private fun row(type: String, category: String) =
        ReportOperationRow("2026-12-29", type, type.lowercase(), category, "", Money(100, "KZT"), Money(100, "KZT"), "")

    @Test
    fun theOperationsOfAReportAreInTheLanguageOfTheApp() {
        val result = reportResult(ReportFilters()).copy(
            operations = listOf(row("Income", "Debt"), row("Expense", "Debt payment"), row("Expense", "Commission"), row("Expense", "Trip")),
        )
        inFormScene({
            CompositionLocalProvider(LocalAppLocalization provides AppLocalization(AppLanguage.RUSSIAN, "KZ", catalogs())) {
                ReportOperationsTable(result, emptyMap())
            }
        }) {
            for (text in listOf("Доход", "Расход", "Долг", "Платёж по долгу", "Комиссия", "Trip")) assertTrue(shows(text), text)
            for (text in listOf("Income", "Expense", "Debt", "Commission")) assertFalse(shows(text), text)
        }
    }

    private fun catalogs(): LocalizationCatalogs {
        val module = generateSequence(File("").absoluteFile) { it.parentFile }
            .map { if (File(it, "src/commonMain").isDirectory) it else File(it, "kotlin/ledgera-ui") }
            .first { File(it, "src/commonMain").isDirectory }
        val (en, ru, kk) = listOf("en", "ru", "kk").map {
            parseLocalizationCatalog(File(module, "src/commonMain/composeResources/files/i18n/$it.tsv").readBytes())
        }
        return buildLocalizationCatalogs(en, ru, kk)
    }
}
