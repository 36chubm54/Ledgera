package app.ledgera.distribution

import app.ledgera.ui.inFormScene
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

class DistributionDialogTest {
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
}
