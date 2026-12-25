package app.ledgera.distribution

import java.util.UUID
import java.util.prefs.Preferences
import kotlin.test.Test
import kotlin.test.assertEquals

class DesktopDistributionPreferencesTest {
    @Test
    fun reserveDefaultsToThreeDaysAndPersistsWithinLimit() {
        val node = Preferences.userRoot().node("ledgera-distribution-test-${UUID.randomUUID()}")
        try {
            assertEquals(3, DesktopDistributionPreferences.loadAutoFreezeGraceDays(node))

            DesktopDistributionPreferences.saveAutoFreezeGraceDays(5, node)
            assertEquals(5, DesktopDistributionPreferences.loadAutoFreezeGraceDays(node))

            DesktopDistributionPreferences.saveAutoFreezeGraceDays(0, node)
            assertEquals(0, DesktopDistributionPreferences.loadAutoFreezeGraceDays(node))
        } finally {
            node.removeNode()
        }
    }

    @Test
    fun outOfRangeStoredReserveIsClampedToLimit() {
        val node = Preferences.userRoot().node("ledgera-distribution-test-${UUID.randomUUID()}")
        try {
            node.putInt("distribution_auto_freeze_grace_days", 40)
            assertEquals(
                MAX_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS,
                DesktopDistributionPreferences.loadAutoFreezeGraceDays(node),
            )

            node.putInt("distribution_auto_freeze_grace_days", -2)
            assertEquals(0, DesktopDistributionPreferences.loadAutoFreezeGraceDays(node))

            node.put("distribution_auto_freeze_grace_days", "not a number")
            assertEquals(3, DesktopDistributionPreferences.loadAutoFreezeGraceDays(node))
        } finally {
            node.removeNode()
        }
    }
}
