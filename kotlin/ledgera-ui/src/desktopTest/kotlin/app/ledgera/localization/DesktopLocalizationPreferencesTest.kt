package app.ledgera.localization

import kotlin.test.Test
import kotlin.test.assertEquals

class DesktopLocalizationPreferencesTest {
    @Test
    fun countriesAreNamedInTheInterfaceLanguage() {
        fun kazakhstan(language: AppLanguage): String =
            DesktopLocalizationPreferences.regionOptions(language, "RU").single { it.code == "KZ" }.displayName

        assertEquals("Kazakhstan", kazakhstan(AppLanguage.ENGLISH))
        assertEquals("Казахстан", kazakhstan(AppLanguage.RUSSIAN))
        assertEquals("Қазақстан", kazakhstan(AppLanguage.KAZAKH))
    }
}
