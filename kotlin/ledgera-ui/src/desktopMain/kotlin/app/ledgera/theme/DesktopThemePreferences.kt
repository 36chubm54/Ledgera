package app.ledgera.theme

import java.util.prefs.Preferences

/** Stores [AppearanceSettings] per OS user; appearance is a device setting and is not synced. */
object DesktopThemePreferences {
    private const val THEME_MODE_KEY = "theme_mode"
    private const val THEME_ID_KEY = "theme_id"
    private const val TRUE_BLACK_KEY = "true_black"

    /** Value written by builds that had a separate "Dark (OLED)" mode. */
    private const val LEGACY_OLED_MODE = "oled"

    private val preferences: Preferences by lazy {
        app.ledgera.runtime.DesktopProfile.preferences(DesktopThemePreferences::class.java)
    }

    fun load(): AppearanceSettings = load(preferences)

    fun save(settings: AppearanceSettings) {
        save(settings, preferences)
    }

    internal fun load(store: Preferences): AppearanceSettings {
        val rawMode = runCatching { store.get(THEME_MODE_KEY, null) }.getOrNull()
        val rawThemeId = runCatching { store.get(THEME_ID_KEY, null) }.getOrNull()
        val trueBlack = runCatching { store.getBoolean(TRUE_BLACK_KEY, false) }.getOrDefault(false)
        val legacyOled = rawMode?.trim().equals(LEGACY_OLED_MODE, ignoreCase = true)
        val settings = AppearanceSettings(
            themeId = LedgeraThemes.byId(rawThemeId).id,
            mode = if (legacyOled) ThemeMode.DARK else ThemeMode.fromPersisted(rawMode),
            trueBlack = trueBlack || legacyOled,
        )
        if (legacyOled) save(settings, store)
        return settings
    }

    internal fun save(settings: AppearanceSettings, store: Preferences) {
        runCatching {
            store.put(THEME_MODE_KEY, settings.mode.persistedValue)
            store.put(THEME_ID_KEY, settings.theme.id)
            store.putBoolean(TRUE_BLACK_KEY, settings.trueBlack)
        }
    }
}
