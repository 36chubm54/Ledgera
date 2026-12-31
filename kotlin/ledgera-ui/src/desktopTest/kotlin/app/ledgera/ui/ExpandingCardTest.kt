package app.ledgera.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.clickable
import androidx.compose.material3.Text
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.use
import java.util.concurrent.atomic.AtomicReference
import javax.swing.SwingUtilities
import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

@OptIn(ExperimentalComposeUiApi::class)
class ExpandingCardTest {
    private var open by mutableStateOf<Int?>(null)
    private val list = LazyListState()
    private val pressed = mutableListOf<Int>()
    private var frame = 0L

    private fun cards(height: Int, check: ImageComposeScene.() -> Unit) = onUiThread {
        ImageComposeScene(300, height).use { scene ->
            scene.setContent {
                LaunchedEffect(open) { open?.let { list.followExpanding(it) } }
                LazyColumn(state = list, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(6) { row ->
                        ExpandingCard(
                            open == row, open == row, flash = 0f, onClick = { open = row },
                            details = { Box(Modifier.fillMaxWidth().height(80.dp).clickable { pressed += row }) },
                        ) { Text("Row $row", Modifier.height(40.dp)) }
                    }
                }
            }
            scene.frames(3)
            scene.check()
        }
    }

    private fun ImageComposeScene.frames(count: Int, each: () -> Unit = {}) = repeat(count) {
        render(frame++ * 16_000_000L)
        each()
    }

    private fun size(row: Int) = list.layoutInfo.visibleItemsInfo.first { it.index == row }.size
    private fun top(row: Int) = list.layoutInfo.visibleItemsInfo.first { it.index == row }.offset

    @Test
    fun aCardOpensAndClosesWithoutAJump() = cards(500) {
        val sizes = mutableListOf<Int>()
        open = 1
        frames(30) { sizes += size(1) }
        assertEquals(120, sizes.last())
        assertTrue(sizes.zipWithNext().all { (before, after) -> after in before..before + 45 }, "$sizes")

        // The next one opens while it closes: the row under both stays where it was.
        val tops = mutableListOf<Int>()
        open = 2
        frames(30) { tops += top(3) }
        assertEquals(40, size(1))
        assertTrue(tops.all { abs(it - tops.first()) <= 2 }, "$tops")
    }

    @Test
    fun aCardAtTheEndOfTheScreenStaysInViewWhileItOpens() = cards(230) {
        open = 4
        frames(40)
        assertTrue(top(4) >= 0 && top(4) + size(4) <= 230, "${top(4)} + ${size(4)}")
    }

    @Test
    fun theButtonsOfAClosingCardDoNothing() = cards(500) {
        fun click(y: Float) {
            sendPointerEvent(PointerEventType.Press, Offset(150f, y))
            sendPointerEvent(PointerEventType.Release, Offset(150f, y))
        }
        open = 1
        frames(30)
        click(48f + 60f)
        frames(2)
        assertEquals(listOf(1), pressed)
        open = null
        frames(3)
        click(48f + 45f)
        frames(30)
        assertEquals(listOf(1), pressed)
    }

    private fun onUiThread(block: () -> Unit) {
        val failure = AtomicReference<Throwable?>()
        SwingUtilities.invokeAndWait { runCatching(block).onFailure(failure::set) }
        failure.get()?.let { throw it }
    }
}
