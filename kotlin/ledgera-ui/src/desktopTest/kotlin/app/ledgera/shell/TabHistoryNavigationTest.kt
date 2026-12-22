package app.ledgera.shell

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerButton
import androidx.compose.ui.input.pointer.PointerButtons
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.use
import kotlin.test.Test
import kotlin.test.assertEquals

@OptIn(ExperimentalComposeUiApi::class)
class TabHistoryNavigationTest {
    private val back = PointerButtons(isBackPressed = true) to PointerButton.Back
    private val forward = PointerButtons(isForwardPressed = true) to PointerButton.Forward
    private val primary = PointerButtons(isPrimaryPressed = true) to PointerButton.Primary

    @Test
    fun sideButtonsGoBackAndForwardOverAControl() {
        assertEquals(listOf("back", "forward"), actionsFor(enabled = true, back, forward))
    }

    @Test
    fun primaryButtonStillReachesTheControl() {
        assertEquals(listOf("click"), actionsFor(enabled = true, primary))
    }

    @Test
    fun sideButtonsDoNothingWhileADialogIsOpen() {
        assertEquals(emptyList(), actionsFor(enabled = false, back, forward))
    }

    private fun actionsFor(enabled: Boolean, vararg presses: Pair<PointerButtons, PointerButton>): List<String> {
        val actions = mutableListOf<String>()
        ImageComposeScene(100, 100) {
            Box(
                Modifier.fillMaxSize().tabHistoryMouseButtons(
                    enabled = enabled,
                    onBack = { actions += "back" },
                    onForward = { actions += "forward" },
                ),
            ) {
                Box(Modifier.fillMaxSize().clickable { actions += "click" })
            }
        }.use { scene ->
            val center = Offset(50f, 50f)
            var time = 0L
            fun send(type: PointerEventType, buttons: PointerButtons, button: PointerButton?) {
                time += 10
                scene.sendPointerEvent(type, center, timeMillis = time, buttons = buttons, button = button)
                scene.render(time * 1_000_000)
            }
            scene.render(0)
            send(PointerEventType.Enter, PointerButtons(), null)
            for ((buttons, button) in presses) {
                send(PointerEventType.Press, buttons, button)
                send(PointerEventType.Release, PointerButtons(), button)
            }
        }
        return actions
    }
}
