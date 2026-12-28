package app.ledgera.ui

import androidx.compose.foundation.layout.width
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.InternalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.pointer.PointerButton
import androidx.compose.ui.input.pointer.PointerButtons
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.WindowInfo
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import androidx.compose.ui.use
import app.ledgera.lock.RecoveryKeyText
import app.ledgera.shortcuts.ProvideShortcutController
import app.ledgera.shortcuts.rememberShortcutController
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

private const val KEY = "ABCD2345EFGH6789JKMN2345"
private const val HIDDEN_KEY = "••••••••••••••••••••••••"

@OptIn(ExperimentalComposeUiApi::class, InternalComposeUiApi::class)
class SecretFieldTest {
    @Test
    fun aRecoveryKeyKeepsNoSeparatorsAndIsShownInGroups() {
        assertEquals(KEY, RecoveryKeyText.input("abcd-2345 efgh-6789-jkmn-2345-"))
        assertEquals("ABCD-2345-EFGH-6789-JKMN-2345", RecoveryKeyGroups.filter(AnnotatedString(KEY)).text.text)
        assertEquals("ABCD", RecoveryKeyGroups.filter(AnnotatedString("ABCD")).text.text)
        assertEquals("", RecoveryKeyGroups.filter(AnnotatedString("")).text.text)
    }

    @Test
    fun theCursorFindsItsPlaceBetweenTheGroups() {
        for (length in 0..KEY.length) {
            val shown = RecoveryKeyGroups.filter(AnnotatedString(KEY.take(length)))
            for (offset in 0..length) {
                val there = shown.offsetMapping.originalToTransformed(offset)
                assertTrue(there in 0..shown.text.length)
                assertEquals(offset, shown.offsetMapping.transformedToOriginal(there))
            }
            for (offset in 0..shown.text.length) assertTrue(shown.offsetMapping.transformedToOriginal(offset) in 0..length)
        }
    }

    @Test
    fun theEyeShowsTheKeyAndHidesItAgain() = field {
        assertEquals(HIDDEN_KEY, text())
        clickEye()
        assertEquals("ABCD-2345-EFGH-6789-JKMN-2345", text())
        clickEye()
        assertEquals(HIDDEN_KEY, text())
    }

    @Test
    fun aPasswordIsShownAsItIs() = field(password = true) {
        assertEquals(HIDDEN_KEY, text())
        clickEye()
        assertEquals(KEY, text())
    }

    @Test
    fun anotherWindowInFrontHidesTheTextForGood() = field {
        clickEye()
        window.isWindowFocused = false
        assertEquals(HIDDEN_KEY, text())
        window.isWindowFocused = true
        assertEquals(HIDDEN_KEY, text())
    }

    @Test
    fun tryingTheSecretHidesItForGood() = field {
        clickEye()
        busy = true
        assertEquals(HIDDEN_KEY, text())
        busy = false
        assertEquals(HIDDEN_KEY, text())
    }

    @Test
    fun theEyeLeavesTheCursorInTheField() = field {
        click(Offset(60f, 35f))
        assertTrue(focused)
        clickEye()
        assertTrue(focused)
    }

    @Test
    fun withTheKeyboardTheFocusStaysOnTheEye() = field {
        click(Offset(60f, 35f))
        press(Key.Tab)
        assertFalse(focused)
        press(Key.Spacebar)
        assertEquals("ABCD-2345-EFGH-6789-JKMN-2345", text())
        assertFalse(focused)
    }

    private class FakeWindow : WindowInfo {
        override var isWindowFocused by mutableStateOf(true)
    }

    private class Field(private val scene: ImageComposeScene, val window: FakeWindow) {
        var busy by mutableStateOf(false)
        var focused = false
        private var time = 0L

        fun frames() = repeat(5) { time += 20; scene.render(time * 1_000_000) }

        fun text(): String {
            frames()
            val layouts = mutableListOf<TextLayoutResult>()
            nodes().first { SemanticsProperties.EditableText in it.config }
                .config.getOrNull(SemanticsActions.GetTextLayoutResult)?.action?.invoke(layouts)
            return layouts.single().layoutInput.text.text
        }

        fun clickEye() {
            frames()
            click(nodes().single { SemanticsProperties.ContentDescription in it.config }.boundsInRoot.center)
        }

        fun click(at: Offset) {
            send(PointerEventType.Move, at, PointerButtons(), null)
            send(PointerEventType.Press, at, PointerButtons(isPrimaryPressed = true), PointerButton.Primary)
            send(PointerEventType.Release, at, PointerButtons(), PointerButton.Primary)
            // Two clicks close together would select a word.
            time += 1000
            frames()
        }

        fun press(key: Key) {
            for (type in listOf(KeyEventType.KeyDown, KeyEventType.KeyUp)) {
                scene.sendKeyEvent(KeyEvent(key, type))
                frames()
            }
        }

        private fun send(type: PointerEventType, at: Offset, buttons: PointerButtons, button: PointerButton?) {
            time += 20
            scene.sendPointerEvent(type, at, timeMillis = time, buttons = buttons, button = button)
            scene.render(time * 1_000_000)
        }

        private fun nodes(): List<SemanticsNode> =
            scene.semanticsOwners.flatMap { all(it.unmergedRootSemanticsNode) }

        private fun all(node: SemanticsNode): List<SemanticsNode> = listOf(node) + node.children.flatMap(::all)
    }

    private fun field(password: Boolean = false, check: Field.() -> Unit) {
        val window = FakeWindow()
        ImageComposeScene(500, 100).use { scene ->
            val field = Field(scene, window)
            scene.setContent {
                CompositionLocalProvider(LocalWindowInfo provides window) {
                    ProvideShortcutController(rememberShortcutController()) {
                        val modifier = Modifier.width(480.dp).onFocusChanged { field.focused = it.isFocused }
                        if (password) {
                            PasswordField("Password", KEY, modifier, readOnly = field.busy) {}
                        } else {
                            RecoveryKeyField(KEY, field.busy, modifier) {}
                        }
                    }
                }
            }
            field.check()
        }
    }
}
