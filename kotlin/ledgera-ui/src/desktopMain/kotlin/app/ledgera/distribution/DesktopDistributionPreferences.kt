package app.ledgera.distribution

import java.util.prefs.Preferences

object DesktopDistributionPreferences {
    private const val AUTO_FREEZE_GRACE_DAYS_KEY = "distribution_auto_freeze_grace_days"
    private val preferences: Preferences by lazy {
        app.ledgera.runtime.DesktopProfile.preferences(DesktopDistributionPreferences::class.java)
    }

    fun loadAutoFreezeGraceDays(): Int = loadAutoFreezeGraceDays(preferences)

    fun saveAutoFreezeGraceDays(days: Int) {
        saveAutoFreezeGraceDays(days, preferences)
    }

    internal fun loadAutoFreezeGraceDays(store: Preferences): Int =
        coerceDistributionAutoFreezeGraceDays(
            runCatching {
                store.getInt(AUTO_FREEZE_GRACE_DAYS_KEY, DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS)
            }.getOrDefault(DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS),
        )

    internal fun saveAutoFreezeGraceDays(days: Int, store: Preferences) {
        runCatching { store.putInt(AUTO_FREEZE_GRACE_DAYS_KEY, coerceDistributionAutoFreezeGraceDays(days)) }
    }
}
