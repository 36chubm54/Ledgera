package app.ledgera.runtime

import app.ledgera.distribution.DesktopDistributionPreferences
import app.ledgera.profiles.LedgerProfile
import app.ledgera.settings.InMemoryCloudSettingsStore
import java.util.UUID
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertNotNull
import kotlin.test.assertTrue

class ProfileSettingsTest {
    // Random ids: the settings are the real ones of whoever runs the tests.
    private val one = newId()
    private val two = newId()

    @AfterTest
    fun removeNodes() {
        for (profile in listOf(one, two)) {
            for (owner in listOf(DesktopSyncSettingsStore::class.java, DesktopDistributionPreferences::class.java)) {
                profile.preferences(DesktopProfile.preferences(owner)).removeNode()
            }
        }
    }

    @Test
    fun theFirstProfileKeepsTheNamesFromBeforeProfiles() {
        val node = DesktopProfile.preferences(DesktopSyncSettingsStore::class.java)
        assertEquals(node.absolutePath(), LedgerProfileId.First.preferences(node).absolutePath())
        assertEquals(
            DesktopProfile.target("Ledgera.Sync.GroupKey"),
            DesktopCredentialStore.syncGroupKeyTarget(LedgerProfileId.First),
        )
    }

    @Test
    fun aGroupKeyBelongsToOneProfile() {
        val targets = listOf(LedgerProfileId.First, one, two).map(DesktopCredentialStore::syncGroupKeyTarget)
        assertEquals(3, targets.toSet().size)
        assertTrue(targets[1].contains(one.value))
    }

    @Test
    fun settingsOfOneProfileDoNotShowInAnother() {
        ProfileSettings(one).apply {
            sync.setEnabled(true)
            sync.setAutoSync(false)
            sync.setGroupKeyDiscarded(true)
            distribution.saveAutoFreezeGraceDays(5)
        }
        // Read again, as after a restart.
        ProfileSettings(one).apply {
            assertTrue(sync.isEnabled())
            assertFalse(sync.isAutoSync())
            assertTrue(sync.isGroupKeyDiscarded())
            assertEquals(5, distribution.loadAutoFreezeGraceDays())
        }
        ProfileSettings(two).apply {
            assertFalse(sync.isEnabled())
            assertTrue(sync.isAutoSync())
            assertFalse(sync.isGroupKeyDiscarded())
            assertEquals(3, distribution.loadAutoFreezeGraceDays())
        }
    }

    @Test
    fun aRevokeIsDueInEveryProfileUntilItIsDone() {
        val shared = DesktopProfile.preferences(DesktopSyncSettingsStore::class.java)
        val before = shared.get("revokes", null)
        try {
            val device = "device-${one.value}"
            listOf(one, two).forEach { profileMemory(it).revokesDone() }
            profileMemory(one).revoked(device)
            profileMemory(one).revokesDone()
            assertEquals(emptyList(), profileMemory(one).revokesDue())
            assertEquals(listOf(device), profileMemory(two).revokesDue())
            profileMemory(two).revokesDone()
            // Let in again and revoked once more.
            profileMemory(two).revoked(device)
            assertEquals(listOf(device), profileMemory(one).revokesDue())
        } finally {
            if (before == null) shared.remove("revokes") else shared.put("revokes", before)
        }
    }

    @Test
    fun eachProfileDecidesAboutTheCloudOfTheSharedAccount() {
        val here = LedgerProfile(one.value, "Here", "", "here.db")
        val other = LedgerProfile(two.value, "Other", "", "other.db")
        var list = listOf(here, other)
        val account = InMemoryCloudSettingsStore(token = "token")
        fun store(profile: LedgerProfile) = ProfileCloudStore(account, profile, { list }, ::profileMemory)
        assertFalse(store(here).participates(), "a new profile stays out until asked")
        store(other).setParticipates(true)
        assertFalse(store(here).participates())
        assertTrue(store(here).othersParticipate())
        assertEquals("token", store(here).loadDeviceToken())
        list = listOf(here, other.copy(archivedAt = 5))
        assertFalse(store(here).othersParticipate(), "one in the archive does not sync")
        ProfileSettings(two).forget()
        assertFalse(store(other).participates())
    }

    @Test
    fun nothingIsKeptForADeletedProfile() {
        for (profile in listOf(one, two)) ProfileSettings(profile).apply {
            sync.setEnabled(true)
            distribution.saveAutoFreezeGraceDays(5)
        }
        ProfileSettings(one).forget()
        assertFalse(ProfileSettings(one).sync.isEnabled())
        assertEquals(3, ProfileSettings(one).distribution.loadAutoFreezeGraceDays())
        assertTrue(ProfileSettings(two).sync.isEnabled())
        assertFailsWith<IllegalStateException> { ProfileSettings(LedgerProfileId.First).forget() }
    }

    @Test
    fun allProfilesAreOneInstallation() {
        val install = assertNotNull(ProfileSettings(one).sync.installId())
        assertEquals(install, ProfileSettings(two).sync.installId())
        assertEquals(install, ProfileSettings(LedgerProfileId.First).sync.installId())
        assertNotEquals("", install)
    }

    @Test
    fun anIdThatIsNotOneIsRefused() {
        for (value in listOf("", "Main", "../v3", "0123", "G".repeat(32))) {
            assertFailsWith<IllegalArgumentException>(value) { LedgerProfileId(value) }
        }
    }

    private fun newId() = LedgerProfileId(UUID.randomUUID().toString().replace("-", ""))
}
