package app.ledgera.runtime

import app.ledgera.shell.DesktopSection
import app.ledgera.shortcuts.ShortcutContext
import app.ledgera.shortcuts.ShortcutKey
import app.ledgera.shortcuts.ShortcutStroke
import app.ledgera.shortcuts.ShortcutTraceEntry
import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class DesktopShortcutTraceTest {
    private fun line(rawKey: String, stroke: ShortcutStroke?, failure: String? = null): String =
        DesktopShortcutTrace.format(
            ShortcutTraceEntry(
                rawKey = rawKey,
                stroke = stroke,
                context = ShortcutContext(DesktopSection.entries.first()),
                binding = null,
                handled = false,
                failure = failure,
            ),
        )

    @Test
    fun typedKeysAreNotWritten() {
        val typed = listOf(
            line("Key: 7", ShortcutStroke(ShortcutKey.DIGIT7)),
            line("Key: E", ShortcutStroke(ShortcutKey.E, shift = true)),
            line("Key: E", ShortcutStroke(ShortcutKey.E, ctrl = true, alt = true)),
            line("Key: 0", null),
            line("Key: 7", ShortcutStroke(ShortcutKey.DIGIT7), "IllegalStateException while handling DIGIT7 in a dialog"),
        )
        typed.forEach {
            assertTrue("key=-" in it, it)
            assertFalse("DIGIT7" in it || "Key:" in it || "key=E" in it, it)
        }
    }

    @Test
    fun shortcutsAndKeysThatTypeNothingAreWritten() {
        assertTrue("key=Key: E" in line("Key: E", ShortcutStroke(ShortcutKey.E, ctrl = true)))
        assertTrue("key=Key: Enter" in line("Key: Enter", ShortcutStroke(ShortcutKey.ENTER)))
    }
}
