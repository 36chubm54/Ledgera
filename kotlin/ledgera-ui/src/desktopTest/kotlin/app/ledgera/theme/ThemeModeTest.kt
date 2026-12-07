package app.ledgera.theme

import java.util.UUID
import java.util.prefs.Preferences
import kotlin.test.Test
import kotlin.test.assertEquals

class ThemeModeTest {
    @Test
    fun unknownPersistedValueFallsBackToSystem() {
        assertEquals(ThemeMode.SYSTEM, ThemeMode.fromPersisted("unsupported"))
        assertEquals(ThemeMode.SYSTEM, ThemeMode.fromPersisted(null))
    }

    @Test
    fun systemModeFollowsPlatformWhileExplicitModesWin() {
        assertEquals(true, ThemeMode.SYSTEM.resolveDark(systemIsDark = true))
        assertEquals(false, ThemeMode.SYSTEM.resolveDark(systemIsDark = false))
        assertEquals(false, ThemeMode.LIGHT.resolveDark(systemIsDark = true))
        assertEquals(true, ThemeMode.DARK.resolveDark(systemIsDark = false))
    }

    @Test
    fun preferenceRoundTripKeepsAppearance() {
        withNode { node ->
            val dark = AppearanceSettings(themeId = "ocean", mode = ThemeMode.DARK, trueBlack = true)
            DesktopThemePreferences.save(dark, node)
            assertEquals(dark, DesktopThemePreferences.load(node))

            val light = AppearanceSettings(themeId = "amber", mode = ThemeMode.LIGHT, trueBlack = false)
            DesktopThemePreferences.save(light, node)
            assertEquals(light, DesktopThemePreferences.load(node))
        }
    }

    @Test
    fun emptyPreferencesGiveDefaults() {
        withNode { node ->
            assertEquals(AppearanceSettings(), DesktopThemePreferences.load(node))
            assertEquals(LedgeraThemes.default.id, DesktopThemePreferences.load(node).themeId)
        }
    }

    @Test
    fun legacyOledModeMigratesToDarkWithTrueBlack() {
        withNode { node ->
            node.put("theme_mode", "oled")
            val loaded = DesktopThemePreferences.load(node)
            assertEquals(AppearanceSettings(themeId = "ledgera", mode = ThemeMode.DARK, trueBlack = true), loaded)
            assertEquals("dark", node.get("theme_mode", null))
            assertEquals(true, node.getBoolean("true_black", false))
        }
    }

    @Test
    fun unknownThemeIdFallsBackToDefaultTheme() {
        withNode { node ->
            node.put("theme_id", "removed-theme")
            assertEquals(LedgeraThemes.default.id, DesktopThemePreferences.load(node).themeId)
        }
    }

    private fun withNode(block: (Preferences) -> Unit) {
        val node = Preferences.userRoot().node("ledgera-theme-test-${UUID.randomUUID()}")
        try {
            block(node)
        } finally {
            node.removeNode()
        }
    }
}
