package app.ledgera.distribution

import java.util.prefs.Preferences

/** Distribution settings of one profile, kept in its preferences node. */
class DesktopDistributionPreferences(node: () -> Preferences) {
    private val store: Preferences by lazy(node)

    fun loadAutoFreezeGraceDays(): Int =
        coerceDistributionAutoFreezeGraceDays(
            runCatching {
                store.getInt(AUTO_FREEZE_GRACE_DAYS_KEY, DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS)
            }.getOrDefault(DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS),
        )

    fun saveAutoFreezeGraceDays(days: Int) {
        runCatching { store.putInt(AUTO_FREEZE_GRACE_DAYS_KEY, coerceDistributionAutoFreezeGraceDays(days)) }
    }

    private companion object {
        const val AUTO_FREEZE_GRACE_DAYS_KEY = "distribution_auto_freeze_grace_days"
    }
}
