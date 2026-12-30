package app.ledgera.localization

import java.util.Locale
import java.util.prefs.Preferences

data class DesktopLocalizationPreferencesValue(
    val language: AppLanguage,
    val region: String,
    val languageWasChosen: Boolean,
    /** False: the region is that of the system language, a poor guess for a new ledger. */
    val regionWasChosen: Boolean,
)

object DesktopLocalizationPreferences {
    private const val LANGUAGE_KEY = "ui_language"
    private const val REGION_KEY = "format_region"
    private val preferences: Preferences by lazy {
        app.ledgera.runtime.DesktopProfile.preferences(DesktopLocalizationPreferences::class.java)
    }

    fun load(): DesktopLocalizationPreferencesValue = load(preferences, Locale.getDefault())

    fun saveLanguage(language: AppLanguage) {
        runCatching { preferences.put(LANGUAGE_KEY, language.code) }
    }

    fun saveRegion(region: String) {
        val normalized = normalizeRegion(region) ?: return
        runCatching { preferences.put(REGION_KEY, normalized) }
    }

    fun regionOptions(language: AppLanguage, selectedRegion: String): List<RegionOption> {
        val displayLocale = Locale.forLanguageTag("${language.code}-$selectedRegion")
        val options = Locale.getISOCountries().map { code ->
            RegionOption(code, Locale.of("", code).getDisplayCountry(displayLocale).ifBlank { code })
        }
        val selected = normalizeRegion(selectedRegion)?.let { code ->
            options.firstOrNull { it.code == code }
        }
        return (options + listOfNotNull(selected))
            .distinctBy(RegionOption::code)
            .sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.displayName })
    }

    internal fun load(store: Preferences, systemLocale: Locale): DesktopLocalizationPreferencesValue {
        val persistedLanguage = runCatching { store.get(LANGUAGE_KEY, null) }.getOrNull()
        val detectedLanguage = AppLanguage.fromCode(systemLocale.language)
        val selectedLanguage = persistedLanguage?.let(AppLanguage::fromCode) ?: detectedLanguage
        val persistedRegion = runCatching { store.get(REGION_KEY, null) }.getOrNull()?.let(::normalizeRegion)
        val region = persistedRegion
            ?: normalizeRegion(systemLocale.country)
            ?: "KZ"
        return DesktopLocalizationPreferencesValue(
            language = selectedLanguage,
            region = region,
            languageWasChosen = persistedLanguage != null,
            regionWasChosen = persistedRegion != null,
        )
    }

    private fun normalizeRegion(value: String?): String? = value
        ?.trim()
        ?.uppercase(Locale.ROOT)
        ?.takeIf { it.length == 2 && it.all(Char::isLetter) }
}
