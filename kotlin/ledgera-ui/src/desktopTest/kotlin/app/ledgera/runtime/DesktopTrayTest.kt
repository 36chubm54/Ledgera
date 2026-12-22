package app.ledgera.runtime

import java.util.UUID
import java.util.prefs.Preferences
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class DesktopTrayTest {
    @Test
    fun longTooltipsAreCutToWhatWindowsKeeps() {
        assertEquals("Ledgera", trayTooltip("Ledgera"))
        val cut = trayTooltip("a".repeat(200))
        assertEquals(127, cut.length)
        assertTrue(cut.endsWith("…"))
    }

    @Test
    fun theCloseChoiceIsKept() {
        val node = Preferences.userRoot().node("ledgera-test-${UUID.randomUUID()}")
        try {
            val store = DesktopTraySettingsStore(node)
            assertFalse(store.hideOnClose() || store.closeAsked())
            store.setHideOnClose(true)
            store.setCloseAsked()
            assertTrue(DesktopTraySettingsStore(node).hideOnClose())
            assertTrue(DesktopTraySettingsStore(node).closeAsked())
        } finally {
            node.removeNode()
        }
    }
}
