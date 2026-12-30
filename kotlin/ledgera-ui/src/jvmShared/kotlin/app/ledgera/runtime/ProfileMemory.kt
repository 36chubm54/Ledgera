package app.ledgera.runtime

import app.ledgera.model.ProfileGroup
import app.ledgera.profiles.LedgerProfile
import app.ledgera.settings.CloudSettingsStore
import app.ledgera.settings.ProfileGroups
import app.ledgera.settings.SyncSettingsStore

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

    internal fun target(base: String): String = if (value == FIRST) base else "$base.$value"

    companion object {
        private const val FIRST = LedgerProfile.FIRST_ID
        val First = LedgerProfileId(FIRST)
    }
}

/** What belongs to one profile and lies outside its ledger. */
interface KeptForProfile {
    val sync: SyncSettingsStore

    /** What the other profiles need to know while this one is closed. */
    val memory: ProfileMemory

    /** For how many days a closed month stays open to changes in the distribution. */
    fun distributionReserveDays(): Int

    /** The profile was deleted. Those of the first one belong to the installation and stay. */
    fun forget()
}

/** Texts this device keeps by name. What is set is there after a crash too. */
interface KeptTexts {
    operator fun get(name: String): String?

    /** Null forgets it. */
    operator fun set(name: String, value: String?)
}

/** What this device keeps of the ledger and the sync of one profile, for when it is closed. */
class ProfileMemory(
    private val own: KeptTexts,
    /** Those of all profiles together. */
    private val shared: KeptTexts,
) {
    /** Null until it is known: the profile was made before the cloud worked with more than one. */
    var inCloud: Boolean?
        get() = own[CLOUD_KEY]?.toBoolean()
        set(value) { own[CLOUD_KEY] = value.toString() }

    /** The number of the ledger, empty for the one from before profiles; null when sync never ran. */
    val ledger: String? get() = own[LEDGER_KEY]
    val baseCurrency: String? get() = own[CURRENCY_KEY]

    fun remember(ledger: String, baseCurrency: String?) {
        own[LEDGER_KEY] = ledger
        if (baseCurrency != null) own[CURRENCY_KEY] = baseCurrency
    }

    /** Another ledger is in its place. */
    fun forgetLedger() {
        own[LEDGER_KEY] = null
        own[CURRENCY_KEY] = null
    }

    /** The locked ledger of this profile is being replaced: if a new one is there, it has yet to leave the sync of the old. */
    var leavingSync: Boolean
        get() = own[LEAVING_KEY].toBoolean()
        set(value) { own[LEAVING_KEY] = "true".takeIf { value } }

    /** Revokes of this device, in order: a device let in again and revoked once more is there twice. */
    private fun revokes(): List<Pair<Long, String>> = shared[REVOKES_KEY].orEmpty().lines().mapNotNull { line ->
        val number = line.substringBefore(':').toLongOrNull()
        if (number == null) null else number to line.substringAfter(':')
    }

    fun revoked(deviceId: String) {
        val all = revokes()
        val next = (all.lastOrNull()?.first ?: 0) + 1
        val kept = (all + (next to deviceId)).takeLast(REVOKES_KEPT)
        shared[REVOKES_KEY] = kept.joinToString("\n") { (number, id) -> "$number:$id" }
    }

    fun revokesDue(): List<String> {
        val done = own[REVOKES_DONE_KEY]?.toLongOrNull() ?: 0
        return revokes().filter { it.first > done }.map { it.second }.distinct()
    }

    fun revokesDone() {
        own[REVOKES_DONE_KEY] = (revokes().lastOrNull()?.first ?: 0).toString()
    }

    private companion object {
        const val CLOUD_KEY = "cloud_on"
        const val LEDGER_KEY = "ledger_number"
        const val CURRENCY_KEY = "ledger_currency"
        const val LEAVING_KEY = "leaving_sync"
        const val REVOKES_DONE_KEY = "revokes_done"
        const val REVOKES_KEY = "revokes"
        /** A preference of the desktop holds 8192 characters. */
        const val REVOKES_KEPT = 100
    }
}

internal fun LedgerProfile.group(settings: KeptForProfile): ProfileGroup {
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
internal class OpenProfileGroups(
    private val open: LedgerProfile,
    private val profiles: () -> List<LedgerProfile>,
    private val memory: ProfileMemory,
    private val groupOf: (LedgerProfile) -> ProfileGroup,
) : ProfileGroups {
    override fun openName(): String = profiles().find { it.id == open.id }?.name ?: open.name
    override fun others(): List<ProfileGroup> = profiles().filter { it.id != open.id }.map(groupOf)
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
    private val memoryOf: (LedgerProfileId) -> ProfileMemory,
) : CloudSettingsStore by shared {
    private val memory = memoryOf(LedgerProfileId(open.id))

    override fun participates(): Boolean = memory.inCloud == true

    override fun setParticipates(participates: Boolean) {
        memory.inCloud = participates
    }

    /** One in the archive does not sync, so it does not need the sign-in. */
    override fun othersParticipate(): Boolean =
        profiles().any { it.id != open.id && !it.isArchived && memoryOf(LedgerProfileId(it.id)).inCloud == true }
}
