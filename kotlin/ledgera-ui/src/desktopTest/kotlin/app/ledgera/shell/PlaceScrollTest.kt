package app.ledgera.shell

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.CompositionLocalProvider
import app.ledgera.theme.LocalPhoneLayout
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import java.util.concurrent.ExecutionException
import java.util.concurrent.FutureTask
import javax.swing.SwingUtilities
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

@OptIn(ExperimentalComposeUiApi::class)
class PlaceScrollTest {
    @Test
    fun aListGoesBackToItsPlaceOnceItHasRows() = onUiThread {
        val scroll = PlaceScroll().apply { wanted = ListPosition(index = 30, offset = 5) }
        var rows by mutableStateOf(0)
        var shown by mutableStateOf(true)
        val scene = ImageComposeScene(200, 200) {
            if (shown) {
                val list = rememberPlaceListState(scroll, ready = rows > 0)
                if (rows > 0) LazyColumn(state = list) { items(rows) { Box(Modifier.height(20.dp)) } }
            }
        }
        var time = 0L
        fun frames() = repeat(5) { scene.render(++time * 16_000_000).close() }
        try {
            frames()
            assertEquals(ListPosition(30, 5), scroll.wanted, "nothing to scroll yet")
            rows = 100
            frames()
            assertNull(scroll.wanted)
            assertEquals(ListPosition(30, 5), scroll.read?.invoke())

            // The same tab, another place in it.
            scroll.wanted = ListPosition(index = 60, offset = 0)
            frames()
            assertEquals(ListPosition(60, 0), scroll.read?.invoke())

            shown = false
            frames()
            assertNull(scroll.read)
            shown = true
            frames()
            assertEquals(ListPosition(0, 0), scroll.read?.invoke(), "opened anew, from the top")
        } finally {
            scene.close()
        }
    }

    @Test
    fun aPhoneOpensATabWhereItWasLeft() = onUiThread {
        val scroll = PlaceScroll()
        var shown by mutableStateOf(true)
        lateinit var list: LazyListState
        val scene = ImageComposeScene(200, 200) {
            CompositionLocalProvider(LocalPhoneLayout provides true) {
                if (shown) {
                    list = rememberPlaceListState(scroll, ready = true)
                    LazyColumn(state = list) { items(100) { Box(Modifier.height(20.dp)) } }
                }
            }
        }
        var time = 0L
        fun frames() = repeat(5) { scene.render(++time * 16_000_000).close() }
        try {
            frames()
            list.requestScrollToItem(40, 7)
            frames()
            shown = false
            frames()
            shown = true
            frames()
            assertEquals(ListPosition(40, 7), scroll.read?.invoke())
            assertNull(scroll.wanted)
        } finally {
            scene.close()
        }
    }
}

/**
 * Compose announces changed state on the UI thread. A scene driven from another one can then
 * recompose on both at once and lose a change.
 */
internal fun onUiThread(test: () -> Unit) {
    val run = FutureTask(test)
    SwingUtilities.invokeLater(run)
    try {
        run.get()
    } catch (failure: ExecutionException) {
        throw failure.cause ?: failure
    }
}
