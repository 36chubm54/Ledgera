package app.ledgera.distribution

import java.util.UUID
import java.util.prefs.Preferences
import kotlin.test.Test
import kotlin.test.assertEquals

class DesktopDistributionPreferencesTest {
    @Test
    fun reserveDefaultsToThreeDaysAndPersistsWithinLimit() {
        val node = Preferences.userRoot().node("ledgera-distribution-test-${UUID.randomUUID()}")
        val preferences = DesktopDistributionPreferences { node }
        try {
            assertEquals(3, preferences.loadAutoFreezeGraceDays())

            preferences.saveAutoFreezeGraceDays(5)
            assertEquals(5, preferences.loadAutoFreezeGraceDays())

            preferences.saveAutoFreezeGraceDays(0)
            assertEquals(0, preferences.loadAutoFreezeGraceDays())
        } finally {
            node.removeNode()
        }
    }

    @Test
    fun outOfRangeStoredReserveIsClampedToLimit() {
        val node = Preferences.userRoot().node("ledgera-distribution-test-${UUID.randomUUID()}")
        val preferences = DesktopDistributionPreferences { node }
        try {
            node.putInt("distribution_auto_freeze_grace_days", 40)
            assertEquals(
                MAX_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS,
                preferences.loadAutoFreezeGraceDays(),
            )

            node.putInt("distribution_auto_freeze_grace_days", -2)
            assertEquals(0, preferences.loadAutoFreezeGraceDays())

            node.put("distribution_auto_freeze_grace_days", "not a number")
            assertEquals(3, preferences.loadAutoFreezeGraceDays())
        } finally {
            node.removeNode()
        }
    }
}
