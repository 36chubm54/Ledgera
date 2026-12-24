package app.ledgera.runtime

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNull

class DesktopProfileTest {
    @Test
    fun noNameMeansTheRealData() {
        assertNull(DesktopProfile.parse(null))
        assertNull(DesktopProfile.parse("  "))
        assertEquals("relay-2", DesktopProfile.parse(" relay-2 "))
    }

    @Test
    fun aNameThatCannotBeUsedIsNotIgnored() {
        for (name in listOf("Relay", "my profile", "../v3", "a".repeat(33))) {
            assertFailsWith<IllegalArgumentException>(name) { DesktopProfile.parse(name) }
        }
    }
}
