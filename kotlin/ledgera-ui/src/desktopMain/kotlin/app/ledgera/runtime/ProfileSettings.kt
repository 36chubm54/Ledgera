package app.ledgera.runtime

import app.ledgera.distribution.DesktopDistributionPreferences
import app.ledgera.settings.SyncSettingsStore
import java.util.prefs.Preferences

internal fun LedgerProfileId.preferences(node: Preferences): Preferences =
    if (this == LedgerProfileId.First) node else node.node("profiles/$value")

/** [node] is looked up at the first use. */
private class KeptPreferences(node: () -> Preferences) : KeptTexts {
    private val preferences by lazy(node)

    override fun get(name: String): String? = preferences.get(name, null)

    override fun set(name: String, value: String?) {
        if (value == null) preferences.remove(name) else preferences.put(name, value)
        preferences.flush()
    }
}

/** What this device keeps of [profile] for when it is closed. */
internal fun profileMemory(profile: LedgerProfileId): ProfileMemory {
    val node = { DesktopProfile.preferences(DesktopSyncSettingsStore::class.java) }
    return ProfileMemory(own = KeptPreferences { profile.preferences(node()) }, shared = KeptPreferences(node))
}

/**
 * What belongs to one profile and lies outside its ledger. The theme, the language, the tray,
 * the cloud sign-in (but not whether the profile uses it) and the keys of rate providers are the user's, not the profile's.
 */
class ProfileSettings(
    private val profile: LedgerProfileId,
    override val sync: SyncSettingsStore = DesktopSyncSettingsStore(profile),
) : KeptForProfile {
    override val memory = profileMemory(profile)
    val distribution = DesktopDistributionPreferences {
        profile.preferences(DesktopProfile.preferences(DesktopDistributionPreferences::class.java))
    }

    override fun distributionReserveDays(): Int = distribution.loadAutoFreezeGraceDays()

    override fun forget() {
        check(profile != LedgerProfileId.First)
        for (owner in listOf(DesktopSyncSettingsStore::class.java, DesktopDistributionPreferences::class.java)) {
            profile.preferences(DesktopProfile.preferences(owner)).removeNode()
        }
        sync.clearGroupKey()
    }
}
