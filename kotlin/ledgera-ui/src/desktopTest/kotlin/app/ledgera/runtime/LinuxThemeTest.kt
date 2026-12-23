package app.ledgera.runtime

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class LinuxThemeTest {
    /** Answers by the last argument of the command; a missing answer is a tool that is not there. */
    private fun theme(vararg answers: Pair<String, String>) = LinuxTheme { command, _ ->
        val key = if (command.first() == "gdbus") "portal" else command.last()
        answers.toMap()[key]?.let { CommandLineSecretStore.CommandResult(0, it) }
    }

    @Test
    fun thePortalDecides() {
        assertTrue(theme("portal" to "(<<uint32 1>>,)\n").isDark())
        assertFalse(theme("portal" to "(<<uint32 2>>,)\n", "gtk-theme" to "'Adwaita-dark'\n").isDark())
    }

    @Test
    fun gnomeSettingsAnswerWithoutAPreferenceInThePortal() {
        assertTrue(theme("portal" to "(<<uint32 0>>,)", "color-scheme" to "'prefer-dark'\n").isDark())
        assertTrue(theme("color-scheme" to "'default'\n", "gtk-theme" to "'Yaru-Dark'\n").isDark())
        assertFalse(theme("color-scheme" to "'default'\n", "gtk-theme" to "'Yaru'\n").isDark())
    }

    @Test
    fun anUnknownDesktopIsLight() {
        assertFalse(theme().isDark())
        assertFalse(LinuxTheme { _, _ -> CommandLineSecretStore.CommandResult(1, "dark") }.isDark())
    }
}
