package app.ledgera.profiles

import app.ledgera.settings.InitialSetupInput

/** A ledger the app can open. [name] is empty when the person gave none: the first profile then has the app's own. */
data class LedgerProfile(val id: String, val name: String, val colour: String, val ledger: String) {
    /** The ledger from before profiles. The cloud works with this one only. */
    val isFirst: Boolean get() = id == FIRST_ID

    companion object {
        const val FIRST_ID = "main"
        const val NAME_LIMIT = 40
    }
}

/** [last]: the one to open at the start. */
data class ProfileList(val profiles: List<LedgerProfile>, val last: String)

data class NewProfile(val name: String, val colour: String, val setup: InitialSetupInput)

/** The list of profiles on this device. Every call reads or writes files. */
interface ProfileEngine {
    fun list(): ProfileList
    fun rename(id: String, name: String)
    fun setColour(id: String, colour: String)
    /** The ledger of the profile is open: the next start opens it. */
    fun opened(id: String)
    /** At the start: takes away profiles whose creation was cut short. */
    fun clearDrafts()
    /** Builds the ledger of an empty profile, on the same device as the open ledger [beside]. */
    fun draft(profile: NewProfile, beside: String): ProfileDraft
}

/** A profile that is not in the list yet. */
interface ProfileDraft {
    val ledger: String
    /** Puts the profile in the list. A failure leaves none. */
    fun finish(): LedgerProfile
    fun discard()
}
