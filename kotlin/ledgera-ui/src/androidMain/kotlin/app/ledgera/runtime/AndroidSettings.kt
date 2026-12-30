package app.ledgera.runtime

import android.content.Context
import android.content.SharedPreferences
import app.ledgera.distribution.DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.RegionOption
import app.ledgera.lock.LedgerMarks
import app.ledgera.settings.CloudSettingsStore
import app.ledgera.settings.SyncSettingsStore
import app.ledgera.shell.KnownNotices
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

    /** For how many days a closed month stays open to changes in the distribution. */
    var distributionReserveDays: Int
        get() = preferences.getInt("distribution_reserve_days", DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS)
        set(value) = preferences.edit().putInt("distribution_reserve_days", value).apply()

    /** Whether the system wakes the app now and then while it is closed. */
    internal var backgroundWork: Boolean
        get() = flag("background_work", default = true)
        set(value) = setFlag("background_work", value)

    /** Off until the person asks for them: the system wants a permission. */
    internal var notifications: Boolean
        get() = flag("notifications")
        set(value) = setFlag("notifications", value)

    internal var knownNotices: KnownNotices
        get() = KnownNotices(
            paymentsOn = text("notified_payments_on"),
            replacedEdits = preferences.getLong("notified_replaced_edits", 0),
            keyChange = flag("notified_key_change"),
        )
        set(value) = preferences.edit()
            .putString("notified_payments_on", value.paymentsOn)
            .putLong("notified_replaced_edits", value.replacedEdits)
            .putBoolean("notified_key_change", value.keyChange)
            .apply()

    init {
        // Taken from the system once: another system language must not change how amounts and dates look here.
        if (!preferences.contains("ui_language")) language = language
        if (!preferences.contains("format_region")) region = region
    }

    /** A new ledger is taking the place of a locked one; written at once, for a crash in between. */
    internal var leavingSync: Boolean
        get() = flag("leaving_sync")
        set(value) { preferences.edit().putBoolean("leaving_sync", value).commit() }

    internal fun flag(name: String, default: Boolean = false): Boolean = preferences.getBoolean(name, default)

    internal fun setFlag(name: String, value: Boolean) = preferences.edit().putBoolean(name, value).apply()

    internal fun text(name: String): String? = preferences.getString(name, null)?.takeIf { it.isNotBlank() }

    /** Null forgets it. */
    internal fun setText(name: String, value: String?) = preferences.edit().putString(name, value).apply()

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

/** The group key in the secret store, the choices in the settings. */
internal class AndroidSyncSettingsStore(private val settings: AndroidSettings) : SyncSettingsStore {
    override fun loadGroupKey(): String? = AndroidSecretStore.read("sync.group")
    override fun saveGroupKey(key: String) = AndroidSecretStore.save("sync.group", key)
    override fun clearGroupKey() = AndroidSecretStore.delete("sync.group")
    override fun isGroupKeyDiscarded(): Boolean = settings.flag("sync_key_discarded")
    override fun setGroupKeyDiscarded(discarded: Boolean) = settings.setFlag("sync_key_discarded", discarded)
    override fun isEnabled(): Boolean = settings.flag("sync_enabled")
    override fun setEnabled(enabled: Boolean) = settings.setFlag("sync_enabled", enabled)
    override fun isAutoSync(): Boolean = settings.flag("sync_auto", default = true)
    override fun setAutoSync(enabled: Boolean) = settings.setFlag("sync_auto", enabled)
    override fun installId(): String = settings.installId()
}

/** The device token in the secret store, the server and the email in the settings. */
internal class AndroidCloudSettingsStore(
    private val settings: AndroidSettings,
    /** The server of this build; empty when the person enters their own. */
    private val relayServer: String,
) : CloudSettingsStore {
    override fun defaultServer(): String = relayServer
    override fun server(): String? = settings.text("cloud_server")
    override fun email(): String? = settings.text("cloud_email")
    override fun saveAccount(server: String, email: String) {
        settings.setText("cloud_server", server)
        settings.setText("cloud_email", email)
    }
    override fun loadDeviceToken(): String? = AndroidSecretStore.read("cloud.device")
    override fun saveDeviceToken(token: String) = AndroidSecretStore.save("cloud.device", token)
    override fun clearDeviceToken() = AndroidSecretStore.delete("cloud.device")
}

/** What is remembered about the ledger file. There is one here, so its path is not part of the names. */
internal class AndroidLedgerMarks(private val settings: AndroidSettings) : LedgerMarks {
    override fun rememberedLedger(ledger: String): String? = settings.text("ledger_id")
    override fun rememberLedger(ledger: String, id: String?) = settings.setText("ledger_id", id)
    override fun reminder(ledger: String): Long? = settings.text("ledger_reminder_at")?.toLongOrNull()
    override fun setReminder(ledger: String, at: Long?) = settings.setText("ledger_reminder_at", at?.toString())
    override fun cloudKey(): String? = settings.text("cloud_key")
    override fun setCloudKey(mark: String?) = settings.setText("cloud_key", mark)
    override fun cloudBehind(): Boolean = settings.flag("cloud_key_behind")
    override fun setCloudBehind(behind: Boolean) = settings.setFlag("cloud_key_behind", behind)
    override fun plainCopies(ledger: String): Boolean = settings.flag("ledger_plain_copies")
    override fun setPlainCopies(ledger: String, left: Boolean) = settings.setFlag("ledger_plain_copies", left)
}
