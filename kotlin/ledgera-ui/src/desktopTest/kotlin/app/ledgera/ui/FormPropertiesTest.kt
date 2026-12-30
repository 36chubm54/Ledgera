package app.ledgera.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.InternalComposeUiApi
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.Density
import androidx.compose.ui.use
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.model.Money
import app.ledgera.model.UpdateWalletProfileRequest
import app.ledgera.model.WalletSettingsItem
import app.ledgera.settings.WalletProfileDialog
import app.ledgera.shortcuts.ProvideShortcutController
import app.ledgera.shortcuts.ShortcutController
import app.ledgera.theme.LedgeraTheme
import kotlin.test.Test
import kotlin.test.assertEquals

/** A click beside a form closes it only while nothing is typed; Escape always does. */
@OptIn(ExperimentalComposeUiApi::class, InternalComposeUiApi::class)
class FormPropertiesTest {
    private val zero = Money(0, "KZT")
    private val wallet = WalletSettingsItem(
        id = 7, name = "Kaspi", currency = "KZT", initialBalance = zero, balance = zero,
        system = false, allowNegative = false, active = true,
    )

    @Test
    fun anUntouchedFormClosesByAClickBesideIt() = form { closed ->
        clickBeside()
        assertEquals(1, closed())
    }

    @Test
    fun aFormWithInputStaysUntilEscape() = form { closed ->
        type("Kaspi Gold")
        clickBeside()
        assertEquals(0, closed())
        pressEscape()
        assertEquals(1, closed())
    }

    @Test
    fun inputTakenBackCountsAsNone() = form { closed ->
        type("Kaspi Gold")
        type("Kaspi")
        clickBeside()
        assertEquals(1, closed())
    }

    @Test
    fun aWalletFormFollowsAnotherDevice() {
        var now by mutableStateOf(wallet)
        val saved = mutableListOf<UpdateWalletProfileRequest>()
        inFormScene({
            WalletProfileDialog(
                now, listOf("#2acbb9"), listOf("wallet", "card"), engineError = null,
                submitting = false, onSave = { saved += it }, onCancel = {},
            )
        }) {
            type("Mine")
            now = wallet.copy(iconKey = "card", allowNegative = true)
            settle()
            assertEquals(false, shows("This entry was changed on another device"))
            click("Save")
            assertEquals(UpdateWalletProfileRequest(7, "Mine", "#2acbb9", "card", true), saved.single())

            now = now.copy(name = "Theirs")
            settle()
            assertEquals("Mine", fields()[0])
            click("Show the new version")
            assertEquals("Theirs", fields()[0])
        }
    }

    private fun form(check: FormScene.(closed: () -> Int) -> Unit) {
        var closed = 0
        inFormScene({
            WalletProfileDialog(
                wallet, listOf("#2acbb9"), listOf("wallet"), engineError = null,
                submitting = false, onSave = {}, onCancel = { closed++ },
            )
        }) { check { closed } }
    }
}

/** A dialog on screen, used by hand: typing, a click beside it and Escape. */
@OptIn(ExperimentalComposeUiApi::class, InternalComposeUiApi::class)
internal class FormScene(private val scene: ImageComposeScene) {
    private var time = 0L

    fun settle() = repeat(30) { time += 20; scene.render(time * 1_000_000).close() }

    /** What the text fields hold, in order. */
    fun fields(): List<String> = textFields().map { it.config[SemanticsProperties.EditableText].text }

    /** How wide the text fields are, in order; at density 1 these are dp. */
    fun fieldWidths(): List<Int> = textFields().map { it.size.width }

    fun fieldHeights(): List<Int> = textFields().map { it.size.height }

    fun shows(text: String): Boolean =
        nodes().any { node -> node.config.getOrNull(SemanticsProperties.Text)?.any { text in it.text } == true }

    fun type(text: String, field: Int = 0) {
        textFields()[field].config[SemanticsActions.SetText].action!!.invoke(AnnotatedString(text))
        settle()
    }

    fun clickBeside() {
        scene.sendPointerEvent(PointerEventType.Press, Offset(5f, 5f))
        scene.sendPointerEvent(PointerEventType.Release, Offset(5f, 5f))
        settle()
    }

    fun click(label: String) {
        val text = nodes().first { node -> node.config.getOrNull(SemanticsProperties.Text)?.any { it.text == label } == true }
        generateSequence(text) { it.parent }.first { SemanticsActions.OnClick in it.config }
            .config[SemanticsActions.OnClick].action!!.invoke()
        settle()
    }

    fun pressEscape() = press(Key.Escape)

    fun pressEnter() = press(Key.Enter)

    private fun press(key: Key) {
        scene.sendKeyEvent(KeyEvent(key, KeyEventType.KeyDown))
        scene.sendKeyEvent(KeyEvent(key, KeyEventType.KeyUp))
        settle()
    }

    /** Where the text [label] is on screen. */
    fun boundsOf(label: String): Rect =
        nodes().first { node -> node.config.getOrNull(SemanticsProperties.Text)?.any { it.text == label } == true }
            .boundsInRoot

    private fun textFields() = nodes().filter { SemanticsActions.SetText in it.config }

    private fun nodes() = scene.semanticsOwners.flatMap { all(it.unmergedRootSemanticsNode) }

    private fun all(node: SemanticsNode): List<SemanticsNode> = listOf(node) + node.children.flatMap(::all)
}

@OptIn(ExperimentalComposeUiApi::class)
internal fun inFormScene(content: @Composable () -> Unit, height: Int = 1200, check: FormScene.() -> Unit): Unit =
    ImageComposeScene(1200, height, Density(1f)).use { scene ->
        scene.setContent {
            CompositionLocalProvider(LocalAppLocalization provides AppLocalization(AppLanguage.ENGLISH, "KZ")) {
                LedgeraTheme { ProvideShortcutController(ShortcutController()) { ErrorDetailsHost(content) } }
            }
        }
        FormScene(scene).run { settle(); check() }
    }
