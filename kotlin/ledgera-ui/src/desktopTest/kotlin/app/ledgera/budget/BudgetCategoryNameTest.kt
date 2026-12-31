package app.ledgera.budget

import androidx.compose.runtime.CompositionLocalProvider
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.LocalizationCatalogs
import app.ledgera.localization.buildLocalizationCatalogs
import app.ledgera.localization.parseLocalizationCatalog
import app.ledgera.bridge.BudgetEngine
import app.ledgera.model.BudgetItem
import app.ledgera.model.BudgetResultItem
import app.ledgera.model.CreateBudgetRequest
import app.ledgera.ui.inFormScene
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

/** The journal shows the categories the engine names in the language of the app: a budget takes them so too. */
class BudgetCategoryNameTest {
    private val russian = AppLocalization(AppLanguage.RUSSIAN, "KZ", catalogs())

    @Test
    fun aCategoryOfTheEngineIsTypedAsTheJournalShowsIt() {
        val viewModel = BudgetViewModel(NoBudgets, CoroutineScope(Dispatchers.Unconfined))
        viewModel.openCreateDialog()
        inFormScene({
            CompositionLocalProvider(LocalAppLocalization provides russian) {
                val state = viewModel.state.value
                BudgetCreateDialog(state, state.createDraft!!, viewModel)
            }
        }) {
            type("Обязательные")
            assertEquals("Mandatory", viewModel.state.value.createDraft?.scopeValue)
            type("Обязательные взносы")
            assertEquals("Обязательные взносы", viewModel.state.value.createDraft?.scopeValue)
        }
    }

    @Test
    fun aCategoryOfThePersonWins() {
        assertEquals("Обязательные", russian.storedCategory("Обязательные", listOf("Mandatory", "Обязательные")))
        assertEquals("Commission", russian.storedCategory("Комиссия", listOf("Food")))
        assertEquals("Food", russian.storedCategory("Food", emptyList()))
    }

    private object NoBudgets : BudgetEngine {
        override suspend fun listBudgets(): List<BudgetItem> = emptyList()
        override suspend fun listBudgetResults(today: String?): List<BudgetResultItem> = emptyList()
        override suspend fun budgetScopeSuggestions(scopeType: String): List<String> = listOf("Mandatory", "Food")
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
