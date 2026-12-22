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
    fun theMenuRunsItsActionsAndGreysOutSync() {
        val calls = mutableListOf<String>()
        val actions = object : TrayActions {
            override fun open() { calls += "open" }
            override fun addExpense() { calls += "expense" }
            override fun addIncome() { calls += "income" }
            override fun sync() { calls += "sync" }
            override fun exit() { calls += "exit" }
        }
        val texts = TrayTexts("tip", "o", "e", "i", "s", "x")

        val entries = trayMenuEntries(texts, syncEnabled = false, actions)
        entries.forEach { it.action() }

        assertEquals(listOf("o", "e", "i", "s", "x"), entries.map { it.label })
        assertEquals(listOf("open", "expense", "income", "sync", "exit"), calls)
        assertEquals(listOf("s"), entries.filterNot { it.enabled }.map { it.label })
        assertTrue(trayMenuEntries(texts, syncEnabled = true, actions).all { it.enabled })
    }

    @Test
    fun anAmpersandIsShownAsTyped() {
        assertEquals("Save && exit", "Save & exit".escapeMnemonic())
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
