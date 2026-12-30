package app.ledgera.runtime

import android.content.Context
import android.content.SharedPreferences
import android.telephony.TelephonyManager
import app.ledgera.distribution.DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.HomeRegion
import app.ledgera.localization.RegionOption
import app.ledgera.lock.LedgerMarks
import app.ledgera.settings.CloudSettingsStore
import app.ledgera.settings.SyncSettingsStore
import app.ledgera.shell.KnownNotices
import app.ledgera.theme.AppearanceSettings
import app.ledgera.theme.LedgeraThemes
import app.ledgera.theme.ThemeMode
import java.io.File
import java.util.Locale
import java.util.TimeZone
import java.util.UUID

/** The choices of this device: the look, the language and the region. Nothing secret goes here. */
class AndroidSettings(context: Context) {
    private val preferences: SharedPreferences = context.getSharedPreferences("ledgera", Context.MODE_PRIVATE)

    /** The country of the SIM card, the network or the time zone. None of them needs a permission. */
    internal val homeRegion: String? by lazy {
        val phone = context.getSystemService(TelephonyManager::class.java)
        val told = listOf(runCatching { phone?.simCountryIso }, runCatching { phone?.networkCountryIso })
        HomeRegion.of(told.map { it.getOrNull() }, TimeZone.getDefault().id)
    }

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
            ?: homeRegion
            ?: Locale.getDefault().country.uppercase(Locale.ROOT).takeIf { it.length == 2 && it.all(Char::isLetter) }
            ?: "KZ"
        set(value) = preferences.edit().putString("format_region", value).apply()

    /** The wallet charts were tapped once: they need no explanation any more. */
    var sparklineOpened: Boolean
        get() = preferences.getBoolean("sparkline_opened", false)
        set(value) = preferences.edit().putBoolean("sparkline_opened", value).apply()

    /** Whether the system wakes the app now and then while it is closed. */
    internal var backgroundWork: Boolean
        get() = flag("background_work", default = true)
        set(value) = setFlag("background_work", value)

    /** Off until the person asks for them: the system wants a permission. */
    internal var notifications: Boolean
        get() = flag("notifications")
        set(value) = setFlag("notifications", value)

    /** The question of the first start was answered. */
    internal var notificationsOffered: Boolean
        get() = flag("notifications_offered")
        set(value) = setFlag("notifications_offered", value)

    init {
        // Taken from the system once: another system language must not change how amounts and dates look here.
        if (!preferences.contains("ui_language")) language = language
        if (!preferences.contains("format_region")) region = region
    }

    internal fun flag(name: String, default: Boolean = false): Boolean = preferences.getBoolean(name, default)

    internal fun setFlag(name: String, value: Boolean) = preferences.edit().putBoolean(name, value).apply()

    /** One that is not set leaves nothing behind. */
    internal fun setMark(name: String, value: Boolean) =
        if (value) setFlag(name, true) else preferences.edit().remove(name).apply()

    internal fun number(name: String, default: Long = 0): Long = (preferences.all[name] as? Number)?.toLong() ?: default

    internal fun setNumber(name: String, value: Long) = preferences.edit().putLong(name, value).apply()

    internal fun text(name: String): String? = preferences.getString(name, null)?.takeIf { it.isNotBlank() }

    /** Null forgets it. */
    internal fun setText(name: String, value: String?) = preferences.edit().putString(name, value).apply()

    /** On the disk once it is set, for a crash right after. [own] turns the names into those of a profile. */
    internal fun kept(own: (String) -> String = { it }) = object : KeptTexts {
        // Before profiles some of them were not texts.
        override fun get(name: String): String? = preferences.all[own(name)]?.toString()
        override fun set(name: String, value: String?) {
            preferences.edit().putString(own(name), value).commit()
        }
    }

    internal fun forget(isGone: (name: String) -> Boolean) {
        val edit = preferences.edit()
        preferences.all.keys.filter(isGone).forEach { edit.remove(it) }
        edit.commit()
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

/**
 * What belongs to one profile and lies outside its ledger. The look, the language, the sign-in and the
 * work in the background are the person's, not the profile's.
 */
internal class AndroidProfileSettings(
    private val settings: AndroidSettings,
    val id: LedgerProfileId,
) : KeptForProfile {
    override val sync: SyncSettingsStore = AndroidSyncSettingsStore(settings, id)
    override val memory = ProfileMemory(own = settings.kept(id::target), shared = settings.kept())

    override fun distributionReserveDays(): Int =
        settings.number(id.target(RESERVE_DAYS), DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS.toLong()).toInt()

    fun saveDistributionReserveDays(days: Int) = settings.setNumber(id.target(RESERVE_DAYS), days.toLong())

    var knownNotices: KnownNotices
        get() = KnownNotices(
            paymentsOn = settings.text(id.target(PAYMENTS_ON)),
            replacedEdits = settings.number(id.target(REPLACED_EDITS)),
            keyChange = settings.flag(id.target(KEY_CHANGE)),
        )
        set(value) {
            settings.setText(id.target(PAYMENTS_ON), value.paymentsOn)
            settings.setNumber(id.target(REPLACED_EDITS), value.replacedEdits)
            settings.setFlag(id.target(KEY_CHANGE), value.keyChange)
        }

    override fun forget() {
        check(id != LedgerProfileId.First)
        settings.forget { it.endsWith(".${id.value}") }
        sync.clearGroupKey()
    }

    private companion object {
        const val RESERVE_DAYS = "distribution_reserve_days"
        const val PAYMENTS_ON = "notified_payments_on"
        const val REPLACED_EDITS = "notified_replaced_edits"
        const val KEY_CHANGE = "notified_key_change"
    }
}

/** The group key in the secret store, the choices in the settings. */
internal class AndroidSyncSettingsStore(
    private val settings: AndroidSettings,
    private val profile: LedgerProfileId,
) : SyncSettingsStore {
    private val groupKey = profile.target("sync.group")

    override fun loadGroupKey(): String? = AndroidSecretStore.read(groupKey)
    override fun saveGroupKey(key: String) = AndroidSecretStore.save(groupKey, key)
    override fun clearGroupKey() = AndroidSecretStore.delete(groupKey)
    override fun isGroupKeyDiscarded(): Boolean = settings.flag(profile.target("sync_key_discarded"))
    override fun setGroupKeyDiscarded(discarded: Boolean) = settings.setFlag(profile.target("sync_key_discarded"), discarded)
    override fun isEnabled(): Boolean = settings.flag(profile.target("sync_enabled"))
    override fun setEnabled(enabled: Boolean) = settings.setFlag(profile.target("sync_enabled"), enabled)
    override fun isAutoSync(): Boolean = settings.flag(profile.target("sync_auto"), default = true)
    override fun setAutoSync(enabled: Boolean) = settings.setFlag(profile.target("sync_auto"), enabled)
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

/** What is remembered about each ledger file. The [first] one keeps the names from before profiles, any other has its folder in them. */
internal class AndroidLedgerMarks(private val settings: AndroidSettings, private val first: String) : LedgerMarks {
    private fun named(name: String, ledger: String): String =
        if (ledger == first) name else "$name.${File(ledger).parentFile?.name}"

    override fun rememberedLedger(ledger: String): String? = settings.text(named("ledger_id", ledger))
    override fun rememberLedger(ledger: String, id: String?) = settings.setText(named("ledger_id", ledger), id)
    override fun reminder(ledger: String): Long? = settings.text(named("ledger_reminder_at", ledger))?.toLongOrNull()
    override fun setReminder(ledger: String, at: Long?) = settings.setText(named("ledger_reminder_at", ledger), at?.toString())
    override fun cloudKey(): String? = settings.text("cloud_key")
    override fun setCloudKey(mark: String?) = settings.setText("cloud_key", mark)
    override fun cloudBehind(): Boolean = settings.flag("cloud_key_behind")
    override fun setCloudBehind(behind: Boolean) = settings.setFlag("cloud_key_behind", behind)
    override fun plainCopies(ledger: String): Boolean = settings.flag(named("ledger_plain_copies", ledger))
    override fun setPlainCopies(ledger: String, left: Boolean) = settings.setMark(named("ledger_plain_copies", ledger), left)
}
