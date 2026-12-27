package app.ledgera.ui

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.InternalComposeUiApi
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.Density
import androidx.compose.ui.use
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.model.Money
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

    private class Form(private val scene: ImageComposeScene) {
        private var time = 0L

        fun settle() = repeat(30) { time += 20; scene.render(time * 1_000_000).close() }

        fun type(text: String) {
            val field = scene.semanticsOwners.flatMap { all(it.unmergedRootSemanticsNode) }
                .first { SemanticsActions.SetText in it.config }
            field.config[SemanticsActions.SetText].action!!.invoke(AnnotatedString(text))
            settle()
        }

        fun clickBeside() {
            scene.sendPointerEvent(PointerEventType.Press, Offset(5f, 5f))
            scene.sendPointerEvent(PointerEventType.Release, Offset(5f, 5f))
            settle()
        }

        fun pressEscape() {
            scene.sendKeyEvent(KeyEvent(Key.Escape, KeyEventType.KeyDown))
            scene.sendKeyEvent(KeyEvent(Key.Escape, KeyEventType.KeyUp))
            settle()
        }

        private fun all(node: SemanticsNode): List<SemanticsNode> = listOf(node) + node.children.flatMap(::all)
    }

    private fun form(check: Form.(closed: () -> Int) -> Unit) {
        var closed = 0
        ImageComposeScene(1200, 1200, Density(1f)).use { scene ->
            scene.setContent {
                CompositionLocalProvider(LocalAppLocalization provides AppLocalization(AppLanguage.ENGLISH, "KZ")) {
                    LedgeraTheme {
                        ProvideShortcutController(ShortcutController()) {
                            WalletProfileDialog(
                                wallet, listOf("#2acbb9"), listOf("wallet"), engineError = null,
                                submitting = false, onSave = {}, onCancel = { closed++ },
                            )
                        }
                    }
                }
            }
            Form(scene).apply { settle(); check { closed } }
        }
    }
}
