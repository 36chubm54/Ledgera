package app.ledgera.theme

import app.ledgera.localization.AppLocalization

enum class ThemeMode(val persistedValue: String, val label: String) {
    SYSTEM("system", "System"),
    LIGHT("light", "Light"),
    DARK("dark", "Dark");

    companion object {
        fun fromPersisted(value: String?): ThemeMode =
            entries.firstOrNull { it.persistedValue.equals(value?.trim(), ignoreCase = true) } ?: SYSTEM
    }
}

fun ThemeMode.localizedLabel(localization: AppLocalization): String =
    localization.text(label)

internal fun ThemeMode.resolveDark(systemIsDark: Boolean): Boolean = when (this) {
    ThemeMode.SYSTEM -> systemIsDark
    ThemeMode.LIGHT -> false
    ThemeMode.DARK -> true
}

/**
 * The device-local appearance choice: which color theme, which mode, and whether dark palettes use
 * a pure black background. Not synchronized between devices.
 */
data class AppearanceSettings(
    val themeId: String = LedgeraThemes.default.id,
    val mode: ThemeMode = ThemeMode.SYSTEM,
    val trueBlack: Boolean = false,
) {
    val theme: LedgeraColorTheme get() = LedgeraThemes.byId(themeId)

    /** The pure black option only matters when a dark palette can be shown. */
    val trueBlackAvailable: Boolean get() = mode != ThemeMode.LIGHT
}

fun LedgeraColorTheme.localizedLabel(localization: AppLocalization): String =
    localization.text(label)
