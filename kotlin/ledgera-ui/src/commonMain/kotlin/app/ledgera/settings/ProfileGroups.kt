package app.ledgera.settings

import app.ledgera.model.ProfileGroup
import app.ledgera.model.SavedLedger

/** The sync groups of all profiles on this device, seen from the open one. The calls may read secure storage. */
interface ProfileGroups {
    /** The name of the open profile; empty when the person gave none. */
    fun openName(): String = ""

    /** The other profiles, those in the archive too. */
    fun others(): List<ProfileGroup> = emptyList()

    /** What the open ledger is, for the time when another one is open. */
    fun remember(ledger: String, baseCurrency: String?) = Unit

    /** A device was revoked here: the other profiles get a new key when they are opened. */
    fun revoked(deviceId: String) = Unit

    /** The devices revoked since the open profile last did the same. */
    fun revokesDue(): List<String> = emptyList()

    /** The open profile has a key none of them knows. */
    fun revokesDone() = Unit
}

/** A ledger outside the list of profiles. */
object NoOtherProfiles : ProfileGroups

/** Makes profiles out of ledgers a recovery key opened. */
interface ProfileRestorer {
    /** Returns the names of those that could not be made. */
    suspend fun restoreProfiles(ledgers: List<SavedLedger>): List<String>

    /** The open profile took a ledger that had a name; one it has already stays. */
    suspend fun nameOpenProfile(name: String)
}
