package app.ledgera.operations

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.ledgera.ui.inFormScene
import kotlin.test.Test
import kotlin.test.assertTrue

class JournalHeadingTest {
    @Test
    fun onAPhoneOnItsSideTheFiltersStayClearOfTheCreateButton() = inFormScene({
        Box(Modifier.width(883.dp)) { JournalHeading(filtersOpen = false) {} }
    }) {
        assertTrue(boundsOf("Filters").right < 883 - 100, "${boundsOf("Filters")}")
    }

    @Test
    fun onAnUprightPhoneTheFiltersStandAtTheEnd() = inFormScene({
        Box(Modifier.width(380.dp)) { JournalHeading(filtersOpen = false) {} }
    }) {
        assertTrue(boundsOf("Filters").right > 380 - 30, "${boundsOf("Filters")}")
    }
}
