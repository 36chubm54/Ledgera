package app.ledgera.shortcuts

import app.ledgera.shell.DesktopSection
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull

class ShortcutsTest {
    private val registry = ShortcutRegistry()

    @Test
    fun `alt number follows navigation order`() {
        val section = registry.resolve(
            ShortcutStroke(ShortcutKey.DIGIT7, alt = true),
            ShortcutContext(DesktopSection.Operations),
        )
        assertNotNull(section)
        assertEquals(ShortcutId.SWITCH_TAB, section.id)
        assertEquals("Switch to Distribution", section.label)
    }

    @Test
    fun `tab shortcut is scoped to active section`() {
        assertNotNull(registry.resolve(ShortcutStroke(ShortcutKey.G, ctrl = true), ShortcutContext(DesktopSection.Reports)))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.G, ctrl = true), ShortcutContext(DesktopSection.Analytics)))
    }

    @Test
    fun `modal blocks global and tab shortcuts`() {
        val context = ShortcutContext(DesktopSection.Operations, modalOpen = true)
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.F5), context))
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.I, ctrl = true), context))
    }

    @Test
    fun `text input blocks destructive tab shortcuts but keeps help`() {
        val context = ShortcutContext(DesktopSection.Operations, textInputFocused = true)
        assertNull(registry.resolve(ShortcutStroke(ShortcutKey.DELETE), context))
        assertNotNull(registry.resolve(ShortcutStroke(ShortcutKey.F1), context))
        assertNotNull(registry.resolve(ShortcutStroke(ShortcutKey.QUESTION, shift = true), context))
        assertFalse(registry.helpRows().any { it.stroke == ShortcutStroke(ShortcutKey.L, ctrl = true, shift = true) })
    }
}
