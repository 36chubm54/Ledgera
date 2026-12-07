package app.ledgera.theme

import app.ledgera.localization.AppLocalization

enum class ThemeMode(val persistedValue: String, val label: String) {
    SYSTEM("system", "System"),
    LIGHT("light", "Light"),
    DARK("dark", "Dark"),
    OLED("oled", "Dark (OLED)");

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
    ThemeMode.OLED -> true
}
