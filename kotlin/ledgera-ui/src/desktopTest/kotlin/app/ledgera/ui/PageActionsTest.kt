package app.ledgera.ui

import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.graphics.toComposeImageBitmap
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.Alignment
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.unit.dp
import androidx.compose.ui.use
import app.ledgera.localization.LText
import app.ledgera.shell.onUiThread
import app.ledgera.theme.LocalPhoneLayout
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

@OptIn(ExperimentalComposeUiApi::class)
class PageActionsTest {
    private val done = mutableListOf<String>()
    private val shell = PhonePage()
    private var create by mutableStateOf(listOf(action("Add debt"), action("Add loan")))
    private var shown by mutableStateOf(true)
    private var rows by mutableStateOf(0)

    private fun action(label: String) = PageAction(label) { done += label }

    @Test
    fun aPhoneHandsTheMenuToTheShellAndTakesItBack() = page {
        assertEquals(listOf("Import"), shell.menu.map { it.label })
        assertTrue(shell.hasCreateButton)
        assertFalse(has("Toolbar"))

        shown = false
        settle()
        assertTrue(shell.menu.isEmpty())
        assertFalse(shell.hasCreateButton)
    }

    @Test
    fun theMenuOfTheNextPageIsNotTakenAwayByTheOneThatLeaves() {
        val first = Any()
        val second = Any()
        shell.show(first, listOf(action("Import")), hasCreateButton = true)
        shell.show(second, listOf(action("Refresh")), hasCreateButton = false)
        shell.hide(first)
        assertEquals(listOf("Refresh"), shell.menu.map { it.label })
    }

    @Test
    fun severalActionsAreAChoiceAndClosingItDoesNothing() = page {
        click("Add")
        assertTrue(has("Add debt") && has("Add loan"))
        assertTrue(done.isEmpty())

        click("Add loan")
        assertEquals(listOf("Add loan"), done)
        assertTrue(has("Add"))
        assertFalse(has("Add debt"))
    }

    @Test
    fun theOnlyActionNeedsNoChoice() {
        create = listOf(action("New budget"))
        page {
            click("New budget")
            assertEquals(listOf("New budget"), done)
        }
    }

    @Test
    fun theCreateButtonLeavesTheRowsOnTheWayDownAndReturnsOnTheWayUp() {
        rows = 40
        page {
            assertTrue(has("Add"))
            drag(200f)
            assertFalse(has("Add"))
            drag(-60f)
            assertTrue(has("Add"))
        }
    }

    @Test
    fun theCreateButtonIsBackAtTheEndAndWhenTheListGoes() {
        rows = 40
        page {
            drag(200f)
            assertFalse(has("Add"))
            repeat(4) { drag(500f) }
            assertTrue(has("Row 39") && has("Add"))
            drag(-300f)
            drag(100f)
            assertFalse(has("Add"))
            rows = 0
            settle()
            assertTrue(has("Add"))
        }
    }

    /** A fading layer is cut at its bounds: without room in it the shadow ended in a rectangle until the end. */
    @Test
    fun theShadowOfTheCreateButtonIsWholeWhileItAppears() = onUiThread {
        val scroll = CreateButtonScroll().apply { shown = false }
        ImageComposeScene(200, 200).use { scene ->
            scene.setContent {
                Box(Modifier.fillMaxSize().background(Color.White), Alignment.BottomEnd) {
                    ScrollingCreateButton(listOf(action("Add debt")), scroll)
                }
            }
            repeat(3) { scene.render(it * 16_000_000L) }
            scroll.shown = true
            // Just under the button, on its axis.
            val shades = (3..60).map { frame ->
                val pixels = scene.render(frame * 16_000_000L).toComposeImageBitmap().toPixelMap()
                val x = 200 - 24 - 28
                val bottom = (199 downTo 0).first { pixels[x, it].luminance() < .5f || it == 0 }
                if (bottom == 0) null else 1f - pixels[x, bottom + 3].luminance()
            }
            assertTrue(checkNotNull(shades.last()) > .02f, "the button at rest has a shadow")
            val appearing = shades.filterNotNull().takeWhile { it != shades.last() }
            assertTrue(appearing.isNotEmpty() && appearing.all { it > .01f }, "$shades")
        }
    }

    @Test
    fun theDesktopKeepsItsToolbar() = page(phone = false) {
        assertTrue(has("Toolbar"))
        assertFalse(has("Add"))
        assertTrue(shell.menu.isEmpty())
    }

    private class Page(val scene: ImageComposeScene) {
        private var nanos = 0L

        fun settle() = repeat(40) {
            nanos += 16_000_000
            scene.render(nanos)
        }

        private fun nodes() = scene.semanticsOwners.flatMap { all(it.rootSemanticsNode) }
        private fun all(node: SemanticsNode): List<SemanticsNode> = listOf(node) + node.children.flatMap(::all)
        private fun SemanticsNode.says(label: String) =
            config.getOrNull(SemanticsProperties.Text)?.any { it.text == label } == true ||
                config.getOrNull(SemanticsProperties.ContentDescription)?.contains(label) == true

        fun has(label: String) = nodes().any { it.says(label) }

        /** Moves the page under the finger: up by a positive distance, to the rows below. */
        fun drag(up: Float) {
            fun touch(type: PointerEventType, y: Float) {
                nanos += 16_000_000
                scene.sendPointerEvent(type, Offset(200f, y), timeMillis = nanos / 1_000_000, type = PointerType.Touch)
                scene.render(nanos)
            }
            val from = 350f + up / 2
            touch(PointerEventType.Press, from)
            repeat(10) { touch(PointerEventType.Move, from - up * (it + 1) / 10) }
            // The finger stops before it leaves, so that nothing goes on by itself.
            repeat(10) { touch(PointerEventType.Move, from - up) }
            touch(PointerEventType.Release, from - up)
            settle()
        }

        fun click(label: String) {
            nodes().first { it.says(label) && SemanticsActions.OnClick in it.config }
                .config[SemanticsActions.OnClick].action!!.invoke()
            settle()
        }
    }

    private fun page(phone: Boolean = true, check: Page.() -> Unit) = onUiThread {
        ImageComposeScene(400, 700) {
            CompositionLocalProvider(LocalPhoneLayout provides phone, LocalPhonePage provides shell) {
                if (shown) {
                    PageScaffold(create = create, menu = listOf(action("Import")), toolbar = { LText("Toolbar") }) {
                        if (rows == 0) LText("Content") else LazyColumn(contentPadding = createButtonPadding()) {
                            items(rows) { LText("Row $it", Modifier.fillMaxWidth().height(40.dp)) }
                        }
                    }
                }
            }
        }.use { scene -> Page(scene).apply { settle() }.check() }
    }
}
