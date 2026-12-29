package app.ledgera.runtime

import android.content.Context
import android.content.SharedPreferences
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.RegionOption
import app.ledgera.settings.SyncSettingsStore
import app.ledgera.theme.AppearanceSettings
import app.ledgera.theme.LedgeraThemes
import app.ledgera.theme.ThemeMode
import java.util.Locale
import java.util.UUID

/** The choices of this device: the look, the language and the region. Nothing secret goes here. */
class AndroidSettings(context: Context) {
    private val preferences: SharedPreferences = context.getSharedPreferences("ledgera", Context.MODE_PRIVATE)

    var appearance: AppearanceSettings
        get() = AppearanceSettings(
            themeId = LedgeraThemes.byId(preferences.getString("theme_id", null)).id,
            mode = ThemeMode.fromPersisted(preferences.getString("theme_mode", null)),
            trueBlack = preferences.getBoolean("true_black", false),
        )
        set(value) = preferences.edit()
            .putString("theme_id", value.theme.id)
            .putString("theme_mode", value.mode.persistedValue)
            .putBoolean("true_black", value.trueBlack)
            .apply()

    var language: AppLanguage
        get() = AppLanguage.fromCode(preferences.getString("ui_language", null) ?: Locale.getDefault().language)
        set(value) = preferences.edit().putString("ui_language", value.code).apply()

    var region: String
        get() = preferences.getString("format_region", null)
            ?: Locale.getDefault().country.uppercase(Locale.ROOT).takeIf { it.length == 2 && it.all(Char::isLetter) }
            ?: "KZ"
        set(value) = preferences.edit().putString("format_region", value).apply()

    /** The wallet charts were tapped once: they need no explanation any more. */
    var sparklineOpened: Boolean
        get() = preferences.getBoolean("sparkline_opened", false)
        set(value) = preferences.edit().putBoolean("sparkline_opened", value).apply()

    init {
        // Taken from the system once: another system language must not change how amounts and dates look here.
        if (!preferences.contains("ui_language")) language = language
        if (!preferences.contains("format_region")) region = region
    }

    fun installId(): String = preferences.getString("sync_install_id", null)
        ?: UUID.randomUUID().toString().also { preferences.edit().putString("sync_install_id", it).apply() }
}

internal fun regionOptions(language: AppLanguage): List<RegionOption> {
    val display = Locale.forLanguageTag(language.code)
    return Locale.getISOCountries()
        .map { code -> RegionOption(code, Locale.Builder().setRegion(code).build().getDisplayCountry(display).ifBlank { code }) }
        // The system knows codes it has no name for.
        .filter { it.displayName != it.code }
        .sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.displayName })
}

/** Sync does not start here yet: the group key needs the Android Keystore first. */
internal class AndroidSyncSettingsStore(private val settings: AndroidSettings) : SyncSettingsStore {
    override fun loadGroupKey(): String? = null
    override fun saveGroupKey(key: String): Unit = error("Secure storage unavailable")
    override fun clearGroupKey() = Unit
    override fun isGroupKeyDiscarded(): Boolean = false
    override fun setGroupKeyDiscarded(discarded: Boolean) = Unit
    override fun isEnabled(): Boolean = false
    override fun setEnabled(enabled: Boolean) = Unit
    override fun installId(): String = settings.installId()
}
