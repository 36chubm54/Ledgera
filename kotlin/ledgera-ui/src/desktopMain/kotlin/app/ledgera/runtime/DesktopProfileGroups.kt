package app.ledgera.runtime

import app.ledgera.model.ProfileGroup
import app.ledgera.profiles.LedgerProfile
import app.ledgera.settings.CloudSettingsStore
import app.ledgera.settings.ProfileGroups
import java.util.prefs.Preferences

/** What this device keeps of the ledger and the sync of one profile, for when it is closed. */
class ProfileMemory internal constructor(private val profile: LedgerProfileId) {
    private val shared: Preferences by lazy { DesktopProfile.preferences(DesktopSyncSettingsStore::class.java) }
    private val preferences: Preferences by lazy { profile.preferences(shared) }

    /** Null until it is known: the profile was made before the cloud worked with more than one. */
    var inCloud: Boolean?
        get() = preferences.get(CLOUD_KEY, null)?.toBoolean()
        set(value) = put { put(CLOUD_KEY, value.toString()) }

    /** The number of the ledger, empty for the one from before profiles; null when sync never ran. */
    val ledger: String? get() = preferences.get(LEDGER_KEY, null)
    val baseCurrency: String? get() = preferences.get(CURRENCY_KEY, null)

    fun remember(ledger: String, baseCurrency: String?) = put {
        put(LEDGER_KEY, ledger)
        if (baseCurrency != null) put(CURRENCY_KEY, baseCurrency)
    }

    /** Another ledger is in its place. */
    fun forgetLedger() = put {
        remove(LEDGER_KEY)
        remove(CURRENCY_KEY)
    }

    /** The locked ledger of this profile is being replaced: if a new one is there, it has yet to leave the sync of the old. */
    var leavingSync: Boolean
        get() = preferences.getBoolean(LEAVING_KEY, false)
        set(value) = put { if (value) putBoolean(LEAVING_KEY, true) else remove(LEAVING_KEY) }

    /** Revokes of this device, in order: a device let in again and revoked once more is there twice. */
    private fun revokes(): List<Pair<Long, String>> = shared.get(REVOKES_KEY, "").lines().mapNotNull { line ->
        val number = line.substringBefore(':').toLongOrNull()
        if (number == null) null else number to line.substringAfter(':')
    }

    fun revoked(deviceId: String) {
        val all = revokes()
        val next = (all.lastOrNull()?.first ?: 0) + 1
        val kept = (all + (next to deviceId)).takeLast(REVOKES_KEPT)
        shared.put(REVOKES_KEY, kept.joinToString("\n") { (number, id) -> "$number:$id" })
        shared.flush()
    }

    fun revokesDue(): List<String> {
        val done = preferences.getLong(REVOKES_DONE_KEY, 0)
        return revokes().filter { it.first > done }.map { it.second }.distinct()
    }

    fun revokesDone() = put { putLong(REVOKES_DONE_KEY, revokes().lastOrNull()?.first ?: 0) }

    private fun put(change: Preferences.() -> Unit) {
        preferences.change()
        preferences.flush()
    }

    private companion object {
        const val CLOUD_KEY = "cloud_on"
        const val LEDGER_KEY = "ledger_number"
        const val CURRENCY_KEY = "ledger_currency"
        const val LEAVING_KEY = "leaving_sync"
        const val REVOKES_DONE_KEY = "revokes_done"
        const val REVOKES_KEY = "revokes"
        /** A preference holds 8192 characters. */
        const val REVOKES_KEPT = 100
    }
}

internal fun LedgerProfile.group(): ProfileGroup {
    val settings = ProfileSettings(LedgerProfileId(id))
    val key = runCatching { settings.sync.loadGroupKey().takeUnless { settings.sync.isGroupKeyDiscarded() } }
    return ProfileGroup(
        profileId = id,
        name = name,
        ledger = settings.memory.ledger,
        baseCurrency = settings.memory.baseCurrency,
        groupKey = key.getOrNull(),
        inCloud = settings.memory.inCloud == true,
    )
}

/** The profiles of this device around the [open] one. */
internal class DesktopProfileGroups(
    private val open: LedgerProfile,
    private val profiles: () -> List<LedgerProfile>,
) : ProfileGroups {
    private val memory = ProfileMemory(LedgerProfileId(open.id))

    override fun openName(): String = profiles().find { it.id == open.id }?.name ?: open.name
    override fun others(): List<ProfileGroup> = profiles().filter { it.id != open.id }.map { it.group() }
    override fun remember(ledger: String, baseCurrency: String?) = memory.remember(ledger, baseCurrency)
    override fun revoked(deviceId: String) = memory.revoked(deviceId)
    override fun revokesDue(): List<String> = memory.revokesDue()
    override fun revokesDone() = memory.revokesDone()
}

/** The sign-in of this device as the [open] profile uses it. */
internal class ProfileCloudStore(
    private val shared: CloudSettingsStore,
    private val open: LedgerProfile,
    private val profiles: () -> List<LedgerProfile>,
) : CloudSettingsStore by shared {
    private val memory = ProfileMemory(LedgerProfileId(open.id))

    override fun participates(): Boolean = memory.inCloud == true

    override fun setParticipates(participates: Boolean) {
        memory.inCloud = participates
    }

    /** One in the archive does not sync, so it does not need the sign-in. */
    override fun othersParticipate(): Boolean =
        profiles().any { it.id != open.id && !it.isArchived && ProfileMemory(LedgerProfileId(it.id)).inCloud == true }
}
