package app.ledgera.ui

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.use
import app.ledgera.localization.LText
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

        fun click(label: String) {
            nodes().first { it.says(label) && SemanticsActions.OnClick in it.config }
                .config[SemanticsActions.OnClick].action!!.invoke()
            settle()
        }
    }

    private fun page(phone: Boolean = true, check: Page.() -> Unit) = ImageComposeScene(400, 700) {
        CompositionLocalProvider(LocalPhoneLayout provides phone, LocalPhonePage provides shell) {
            if (shown) {
                PageScaffold(create = create, menu = listOf(action("Import")), toolbar = { LText("Toolbar") }) {
                    LText("Content")
                }
            }
        }
    }.use { scene -> Page(scene).apply { settle() }.check() }
}
