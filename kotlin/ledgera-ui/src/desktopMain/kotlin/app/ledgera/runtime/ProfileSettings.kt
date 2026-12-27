package app.ledgera.runtime

import app.ledgera.distribution.DesktopDistributionPreferences
import app.ledgera.settings.SyncSettingsStore
import java.util.prefs.Preferences

/**
 * The id of a profile, as the engine's list of profiles gives it. The [First] one is the ledger
 * from before profiles: its settings and secrets keep the names they had, so an updated
 * installation stays in its sync group. Those of any other carry the id.
 */
data class LedgerProfileId(val value: String) {
    init {
        // It becomes a part of names in the preferences and in the password store.
        require(value == FIRST || value.matches(Regex("[0-9a-f]{32}"))) { "Invalid profile id" }
    }

    internal fun preferences(node: Preferences): Preferences =
        if (value == FIRST) node else node.node("profiles/$value")

    internal fun target(base: String): String = if (value == FIRST) base else "$base.$value"

    companion object {
        private const val FIRST = "main"
        val First = LedgerProfileId(FIRST)
    }
}

/**
 * What belongs to one profile and lies outside its ledger. The theme, the language, the tray,
 * the cloud sign-in (but not whether the profile uses it) and the keys of rate providers are the user's, not the profile's.
 */
class ProfileSettings(
    private val profile: LedgerProfileId,
    val sync: SyncSettingsStore = DesktopSyncSettingsStore(profile),
) {
    /** What the other profiles need to know while this one is closed. */
    val memory = ProfileMemory(profile)
    val distribution = DesktopDistributionPreferences {
        profile.preferences(DesktopProfile.preferences(DesktopDistributionPreferences::class.java))
    }

    /** The profile was deleted. Those of the first one belong to the installation and stay. */
    fun forget() {
        check(profile != LedgerProfileId.First)
        for (owner in listOf(DesktopSyncSettingsStore::class.java, DesktopDistributionPreferences::class.java)) {
            profile.preferences(DesktopProfile.preferences(owner)).removeNode()
        }
        sync.clearGroupKey()
    }
}
