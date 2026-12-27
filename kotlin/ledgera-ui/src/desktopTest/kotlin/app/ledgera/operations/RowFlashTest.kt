package app.ledgera.operations

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.use
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

@OptIn(ExperimentalComposeUiApi::class)
class RowFlashTest {
    @Test
    fun aRowOutOfViewIsScrolledToTheMiddleAndFlashesOnce() {
        var highlight by mutableStateOf<RowHighlight<Long>?>(null)
        var taken = 0
        var flashing = 0f
        var others = 0f
        var visible = emptyList<Pair<Int, Int>>()
        ImageComposeScene(200, 200) {
            val list = rememberLazyListState()
            val flash = rememberRowFlash(highlight, onTaken = { taken++; highlight = null }) { id ->
                list.revealCentered(id.toInt())
            }
            LazyColumn(Modifier.fillMaxSize(), state = list) {
                items(100) { index -> Box(Modifier.height(20.dp)) }
            }
            val now = flash.of(70)
            val other = flash.of(3)
            SideEffect {
                flashing = now
                others = maxOf(others, other)
            }
            visible = list.layoutInfo.visibleItemsInfo.map { it.index to it.offset }
        }.use { scene ->
            var time = 0L
            fun run(millis: Int) = repeat(millis / 16) { scene.render(++time * 16_000_000).close() }
            run(100)
            assertTrue(visible.none { it.first == 70 })

            highlight = RowHighlight(70, seq = 1)
            var peak = 0f
            fun watch() = repeat(100) {
                run(16)
                peak = maxOf(peak, flashing)
            }
            watch()
            // The flash holds in real time, not in the time of the frames.
            Thread.sleep(JOURNAL_FLASH_HOLD_MILLIS + 200L)
            watch()

            assertEquals(90, visible.first { it.first == 70 }.second)
            assertEquals(1f, peak)
            assertEquals(0f, flashing, "the flash is over")
            assertEquals(0f, others, "only the saved row flashes")
            assertEquals(1, taken)
        }
    }
}
