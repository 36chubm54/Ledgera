package app.ledgera.settings

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.CompositionLocalProvider
import app.ledgera.theme.LocalPhoneLayout
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerButton
import androidx.compose.ui.input.pointer.PointerButtons
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.use
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

@OptIn(ExperimentalComposeUiApi::class)
class SettingsPagesTest {
    @Test
    fun clickingTheListOpensThatPage() {
        val opened = render(width = 1000) { click(Offset(100f, 24f + 44f + 20f)) }

        assertEquals(SettingsPage.Appearance, opened.page)
    }

    @Test
    fun narrowWindowPutsTheListAboveThePage() {
        val wide = render(width = 1000)
        val narrow = render(width = 528)

        assertTrue(wide.content.x > 200f, "wide: ${wide.content}")
        assertEquals(24f, narrow.content.x)
        assertTrue(narrow.content.y > wide.content.y, "narrow: ${narrow.content}")
    }

    @Test
    fun aPhoneOpensThePageFromTheListOfTheWholeScreen() {
        val opened = render(width = 400, phone = true) { click(Offset(100f, 8f + 64f + 32f)) }
        assertEquals(SettingsPage.Appearance, opened.page)
        assertEquals(Offset.Zero, opened.content, "no page is composed under the list")
    }

    @Test
    fun syncPageIsMarkedOnlyWhenSomethingWaits() {
        assertNull(syncPageBadge(SyncUiState(enabled = true)))
        assertNull(syncPageBadge(SyncUiState(enabled = false, conflictTotal = 3)))
        assertEquals("3", syncPageBadge(SyncUiState(enabled = true, conflictTotal = 3)))
        assertEquals("99+", syncPageBadge(SyncUiState(enabled = true, conflictTotal = 250)))
        assertEquals("!", syncPageBadge(SyncUiState(enabled = true, conflictTotal = 3, error = "Sync failed")))
    }

    @Test
    fun customProviderOffersOnlyTheOtherModes() {
        assertEquals(listOf("fallback", "manual-only"), otherProviderModes("primary").map { it.first })
        assertEquals(listOf("primary", "manual-only"), otherProviderModes("fallback").map { it.first })
        assertEquals(listOf("primary", "fallback"), otherProviderModes("manual-only").map { it.first })
        assertEquals(listOf("primary", "fallback"), otherProviderModes(null).map { it.first })
    }

    private class Rendered(val page: SettingsPage, val content: Offset)

    private fun render(width: Int, phone: Boolean = false, actions: Pointer.() -> Unit = {}): Rendered {
        var page by mutableStateOf(SettingsPage.General)
        var content = Offset.Zero
        ImageComposeScene(width, 600) {
            CompositionLocalProvider(LocalPhoneLayout provides phone) {
                SettingsPagesLayout(page, { page = it }, rememberSettingsPageScroll(), emptyMap(), listOpen = phone) {
                    Box(Modifier.fillMaxSize().onGloballyPositioned { content = it.positionInRoot() })
                }
            }
        }.use { scene ->
            scene.render(0)
            Pointer(scene).actions()
        }
        return Rendered(page, content)
    }

    private class Pointer(private val scene: ImageComposeScene) {
        private var time = 0L

        fun click(at: Offset) {
            send(PointerEventType.Enter, at, PointerButtons(), null)
            send(PointerEventType.Press, at, PointerButtons(isPrimaryPressed = true), PointerButton.Primary)
            send(PointerEventType.Release, at, PointerButtons(), PointerButton.Primary)
        }

        private fun send(type: PointerEventType, at: Offset, buttons: PointerButtons, button: PointerButton?) {
            time += 10
            scene.sendPointerEvent(type, at, timeMillis = time, buttons = buttons, button = button)
            scene.render(time * 1_000_000)
        }
    }
}
