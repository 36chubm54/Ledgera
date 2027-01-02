package app.ledgera.distribution

import app.ledgera.ui.ENTRY_GONE_NOTICE
import app.ledgera.ui.inFormScene
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LocalizationCatalogs
import androidx.compose.foundation.rememberScrollState
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

class DistributionDialogTest {
    @Test
    fun onlyTheNameOfTheProgramIsTranslatedInTheGroups() {
        val viewModel = DistributionViewModel(
            FakeDistributionEngine(listOf(item(1, "Future"), item(2, ""))),
            CoroutineScope(Dispatchers.Unconfined),
        )
        viewModel.refresh()
        val words = AppLocalization(AppLanguage.RUSSIAN, "KZ", LocalizationCatalogs(mapOf(AppLanguage.RUSSIAN to mapOf("Future" to "Будущий", "Ungrouped" to "Без группы"))))
        inFormScene({ DistributionScreen(viewModel, rememberScrollState()) }, localization = words) {
            assertTrue(shows("Future"))
            assertTrue(shows("Без группы"))
        }
    }

    @Test
    fun enterSavesWhatIsTyped() {
        val engine = FakeDistributionEngine()
        val viewModel = DistributionViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        val item = DistributionDialog.EditNode(id = 1, subitem = false, initialName = "Food", initialPct = "10")
        var closed = 0

        inFormScene({ DistributionDialogHost(item, viewModel) { closed++ } }) {
            type("25", field = 1)
            pressEnter()
        }

        assertEquals(listOf("Food" to 25.0), engine.updatedItems.toList())
        assertEquals(1, closed)
    }

    @Test
    fun aRefusedItemStaysOpenWithWhatWasTypedAndTheReason() {
        val reason = "Distribution percentage precision is invalid"
        val engine = FakeDistributionEngine()
        val viewModel = DistributionViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        val item = DistributionDialog.EditNode(id = 1, subitem = false, initialName = "Food", initialPct = "10")
        val words = AppLocalization(AppLanguage.RUSSIAN, "KZ", LocalizationCatalogs(mapOf(AppLanguage.RUSSIAN to mapOf(reason to "Не больше двух знаков", "Save" to "Сохранить"))))
        var closed = 0

        inFormScene({ DistributionDialogHost(item, viewModel) { closed++ } }, localization = words) {
            engine.refusal = reason
            type("12,345", field = 1)
            click("Сохранить")
            assertEquals(0, closed)
            assertEquals(listOf("Food", "12,345"), fields())
            assertTrue(shows("Не больше двух знаков"))
            assertEquals(null, viewModel.state.value.error)

            type("12,34", field = 1)
            assertTrue(!shows("Не больше двух знаков"))
            engine.refusal = null
            click("Сохранить")
        }
        assertEquals(1, closed)
        assertEquals(listOf("Food" to 12.34), engine.updatedItems.toList())
    }

    @Test
    fun theFormFollowsAnotherDevice() {
        val engine = FakeDistributionEngine(listOf(item(1, "Food").copy(name = "Food", pct = 10.0), item(2, "")))
        val viewModel = DistributionViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        val dialog = DistributionDialog.EditNode(id = 1, subitem = false, initialName = "Food", initialPct = "10.0")
        var closed = 0

        inFormScene({ DistributionDialogHost(dialog, viewModel) { closed++ } }) {
            type("Meals")
            engine.items = listOf(engine.items[0].copy(pct = 30.0), engine.items[1])
            viewModel.reloadQuietly(reportFailure = true)
            settle()
            assertEquals(listOf("Meals", "30"), fields())

            engine.items = listOf(engine.items[0].copy(name = "Groceries"), engine.items[1])
            viewModel.reloadQuietly(reportFailure = true)
            settle()
            assertEquals("Meals", fields()[0])
            click("Show the new version")
            assertEquals("Groceries", fields()[0])

            engine.items = engine.items.drop(1)
            viewModel.reloadQuietly(reportFailure = true)
            settle()
        }
        assertEquals(1, closed)
        assertEquals(ENTRY_GONE_NOTICE, viewModel.state.value.notice)
    }
}
