package app.ledgera.operations

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.ledgera.shell.onUiThread
import kotlin.test.Test
import kotlin.test.assertEquals

@OptIn(ExperimentalComposeUiApi::class)
class JournalStaysAtTopTest {
    /** The first row on screen once [arrived] came in above, with the list at [index] and [offset] before. */
    private fun firstShown(index: Int, offset: Int, arrived: List<Int>): Int {
        var rows by mutableStateOf((1..50).toList())
        val list = LazyListState(index, offset)
        val scene = ImageComposeScene(200, 200) {
            StayAtTop(list, rows.firstOrNull())
            LazyColumn(state = list) { items(rows, key = { it }) { Box(Modifier.height(20.dp)) } }
        }
        var time = 0L
        fun frames() = repeat(5) { scene.render(++time * 16_000_000).close() }
        try {
            frames()
            rows = arrived + rows
            frames()
            return rows[list.firstVisibleItemIndex]
        } finally {
            scene.close()
        }
    }

    @Test
    fun aRowFromAnotherDeviceIsSeenAtTheTopAtOnce() = onUiThread {
        assertEquals(101, firstShown(0, 0, listOf(101)))
        assertEquals(101, firstShown(0, 0, listOf(101, 102, 103)))
    }

    @Test
    fun aListScrolledDownKeepsItsPlace() = onUiThread {
        assertEquals(11, firstShown(10, 0, listOf(101)))
        assertEquals(1, firstShown(0, 7, listOf(101)))
    }
}
