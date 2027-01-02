package app.ledgera.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.ledgera.distribution.DistributionScreen
import app.ledgera.distribution.DistributionViewModel
import app.ledgera.distribution.FakeDistributionEngine
import app.ledgera.distribution.item
import app.ledgera.model.DistributionSubitem
import app.ledgera.model.OperationFilter
import app.ledgera.operations.OperationFilters
import app.ledgera.settings.BackupExportFields
import app.ledgera.settings.BackupExportForm
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

/** What opens on a screen moves the things under it softly, both ways. */
class ExpandingPlacesTest {
    private var filter by mutableStateOf(OperationFilter())

    private fun filters(check: FormScene.() -> Unit) = inFormScene({
        Column(Modifier.width(380.dp)) {
            OperationFilters(filter, filter, emptyList(), emptyList(), emptyList(), null, null, collapsible = true) { filter = it }
            Text("Below")
        }
    }, check = check)

    @Test
    fun theFilters() = filters {
        movesSoftly("Filters", "Below")
        assertTrue(shows("Without transfers"))
        movesSoftly("Hide filters", "Below")
        assertFalse(shows("Without transfers"))
    }

    @Test
    fun theConditionsUnderTheFilters() {
        filter = OperationFilter(category = "Food")
        filters {
            // While they close, the conditions just removed are still there instead of an empty strip.
            movesSoftly("Reset filter", "Below") { assertTrue(shows("Food")) }
            assertEquals(OperationFilter(), filter)
            assertFalse(shows("Food"))
        }
    }

    @Test
    fun theGroupsAndSubitemsOfTheDistribution() {
        val first = item(1, "A")
        val subitems = listOf("Bread", "Milk").mapIndexed { index, name ->
            DistributionSubitem(index + 1L, 1, name, 0, 50.0, 5_000, true, first.amountBase)
        }
        val engine = FakeDistributionEngine(listOf(first.copy(subitems = subitems), item(2, "B")))
        val viewModel = DistributionViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()
        inFormScene({ DistributionScreen(viewModel, rememberScrollState()) }) {
            viewModel.toggleGroup("A")
            settle()
            assertFalse(shows("item-1"))
            movesSoftly("A", "B")
            assertTrue(shows("item-1"))
            assertFalse(shows("Milk"))
            viewModel.toggleExpanded("item-1")
            settle()
            assertTrue(shows("Milk"))
            movesSoftly("A", "B") { assertTrue(shows("Milk")) }
            assertFalse(shows("item-1"))
        }
    }

    @Test
    fun whatOpensInsideOfAnotherPlaceIsNotCutOff() {
        var inner by mutableStateOf(false)
        inFormScene({
            Column {
                Button({ inner = !inner }) { Text("Open") }
                Expanding(true, followsContent = false) {
                    Column {
                        Expanding(inner) { Box(Modifier.height(200.dp)) }
                        Text("Last")
                    }
                }
                Text("Below")
            }
        }) {
            val apart = boundsOf("Last").height
            movesSoftly("Open", "Below") { assertEquals(apart, boundsOf("Last").height) }
        }
    }

    @Test
    fun aPasswordIsTakenWithoutTheSpacesAroundIt() {
        val form = BackupExportForm(encrypted = true)
        val notice = "Spaces at the start and the end"
        inFormScene({ Column { BackupExportFields(form) } }) {
            type("long enough")
            type("long enough ", field = 1)
            assertFalse(shows(notice), "shown before the next word could follow")
            // The notice waits in real time, not in the time of the scene.
            Thread.sleep(700)
            settle()
            assertTrue(shows(notice))
            assertEquals(null, form.problem)
            assertEquals("long enough", form.passwordToUse)
            type("long enough", field = 1)
            assertFalse(shows(notice))
            // The spaces do not count towards the length.
            type(" short  ")
            type(" short  ", field = 1)
            assertEquals("The password needs at least 8 characters", form.problem)
        }
    }

    @Test
    fun thePasswordOfACopy() {
        val form = BackupExportForm(encrypted = false)
        inFormScene({ Column { BackupExportFields(form); Text("Below") } }) {
            movesSoftly("Protect with a password", "Below")
            assertEquals(2, fields().size)
            movesSoftly("Protect with a password", "Below")
            assertEquals(0, fields().size)
        }
    }
}
