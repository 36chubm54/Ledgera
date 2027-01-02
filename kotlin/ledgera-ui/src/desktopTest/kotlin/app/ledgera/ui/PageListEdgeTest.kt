package app.ledgera.ui

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.ledgera.theme.LocalPhoneLayout
import app.ledgera.theme.LedgeraSpacing
import kotlin.test.Test
import kotlin.test.assertEquals

class PageListEdgeTest {
    @Test
    fun aListThatIsThePageIsSeenDownToTheEdgeOfTheScreen() {
        // 1200 is the height of the scene: the row that does not fit is cut there and not above it.
        assertEquals(1200f, lowestRow(start = 0))
    }

    @Test
    fun theLastRowStopsAboveTheCreateButton() {
        val room = CreateButtonSize + LedgeraSpacing.sm
        val bottom = lowestRow(start = ROWS - 1)
        assertEquals(1200f - room.value - page, bottom)
    }

    private var page = 0f

    private fun lowestRow(start: Int): Float {
        var bottom = 0f
        inFormScene({
            CompositionLocalProvider(LocalPhoneLayout provides true) {
                page = LedgeraSpacing.page.value
                PageScaffold(listToEdge = true, create = listOf(PageAction("Add operation") {})) {
                    LazyColumn(
                        Modifier.weight(1f),
                        state = rememberLazyListState(start),
                        contentPadding = createButtonPadding(toEdge = true),
                    ) {
                        items(ROWS) { Text(row(it), Modifier.fillMaxWidth().height(70.dp)) }
                    }
                }
            }
        }) {
            bottom = (0 until ROWS).filter { shows(row(it)) }.maxOf { boundsOf(row(it)).bottom }
        }
        return bottom
    }

    /** Of one length, so that none is a part of another. */
    private fun row(number: Int) = "row ${100 + number}"

    private companion object {
        const val ROWS = 40
    }
}
