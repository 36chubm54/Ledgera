package app.ledgera.profiles

import app.ledgera.model.CloudAccess
import app.ledgera.model.Money
import app.ledgera.model.ProfileGroup
import app.ledgera.model.SavedLedger
import app.ledgera.settings.InitialSetupInput

/** A ledger the app can open. [name] is empty when the person gave none: the first profile then has the app's own. */
data class LedgerProfile(
    val id: String,
    val name: String,
    val colour: String,
    val ledger: String,
    /** Unix time (s) of the moment it was put into the archive; null outside it. */
    val archivedAt: Long? = null,
) {
    /** It opens for viewing only. */
    val isArchived: Boolean get() = archivedAt != null

    /** The ledger from before profiles. It cannot be deleted. */
    val isFirst: Boolean get() = id == FIRST_ID

    companion object {
        const val FIRST_ID = "main"
        const val NAME_LIMIT = 40
    }
}

/** [last]: the one to open at the start. */
data class ProfileList(val profiles: List<LedgerProfile>, val last: String)

/** What a person says about any new profile, whatever it begins with. */
data class ProfileBasics(
    val name: String,
    val colour: String,
    /** It syncs through the account from the start. */
    val cloud: Boolean = false,
)

data class NewProfile(val name: String, val colour: String, val content: ProfileContent)

/** What a new profile begins with. */
sealed interface ProfileContent {
    data class Empty(val setup: InitialSetupInput) : ProfileContent

    /** Wallets of the open ledger, which does not change. The first of [wallets] becomes the system wallet. */
    data class Carried(
        val baseCurrency: String,
        val wallets: List<CarriedWallet>,
        /** What [ProfileEngine.missingRates] asks for. */
        val rates: List<CarriedRate>,
        val tags: Boolean,
    ) : ProfileContent

    /** [secret] opens a protected copy that the open ledger's key does not. */
    data class Backup(val path: String, val secret: String?) : ProfileContent
}

/** The sync group whose ledger a new profile takes. */
sealed interface JoinSource {
    /** A device on the local network that shows [code]. */
    data class Network(val address: String, val code: String) : JoinSource

    /** One of the cloud account that does. The open profile must not use the cloud meanwhile. */
    class Cloud(val access: CloudAccess, val code: String) : JoinSource

    /** What the recovery key opened. */
    class Recovery(val saved: SavedLedger) : JoinSource
}

/** The ledger of the group is the profile [profileId] already. */
class LedgerElsewhereException(val profileId: String) : Exception()

/** A draft with the key of its group. Not a data class: it holds a key. */
class JoinedDraft(val draft: ProfileDraft, val groupKey: String, val ledger: String)

/** How a new profile syncs from its first opening. */
class ProfileStart(
    /** Null when it is in no group yet. */
    val groupKey: String? = null,
    val ledger: String? = null,
    val cloud: Boolean = false,
)

/** [balance] is in the wallet's own currency, zero or more. */
data class CarriedWallet(val id: Long, val balance: String)

/** [baseUnits] of the new base currency are worth [currencyUnits] of [currency]. */
data class CarriedRate(val currency: String, val baseUnits: String, val currencyUnits: String)

/** An active wallet of the open ledger. */
data class WalletOffer(
    val id: Long,
    val name: String,
    val currency: String,
    /** Now, below zero too; null when a rate to count it is missing. */
    val balance: Money?,
    /** Counted at the current rates: the wallet has operations in other currencies. */
    val approximate: Boolean,
)

/** The list of profiles on this device. Every call reads or writes files. */
interface ProfileEngine {
    fun list(): ProfileList
    fun rename(id: String, name: String)
    fun setColour(id: String, colour: String)
    /** [at]: Unix time in seconds. One profile always stays outside the archive. */
    fun archive(id: String, at: Long)
    fun restore(id: String)
    /** Deletes the profile with everything in its folder; its ledger must be closed. */
    fun delete(id: String)
    /** The ledger of the profile is open: the next start opens it. */
    fun opened(id: String)
    /** At the start: takes away profiles whose creation was cut short. */
    fun clearDrafts()
    fun walletOffers(ledger: String): List<WalletOffer>
    /**
     * The currencies of the wallets of [ledger] without a rate in [baseCurrency], each with the currency
     * whose rate the person has to give. One rate can serve several.
     */
    fun missingRates(ledger: String, baseCurrency: String): Map<String, String>
    /**
     * The number of rows in a backup. Throws [app.ledgera.lock.BackupSecretException] when the key
     * of the open ledger [beside] does not open it and [secret] is missing or wrong.
     */
    fun checkBackup(beside: String, path: String, secret: String?): Long
    /** Builds the ledger of a new profile, on the same device as the open ledger [beside]. */
    fun draft(profile: NewProfile, beside: String): ProfileDraft
    /**
     * Builds one out of the ledger of a sync group. [others]: every profile there is. Throws
     * [LedgerElsewhereException], or [app.ledgera.model.SyncException] with the reason.
     */
    fun join(name: String, colour: String, source: JoinSource, beside: String, others: List<ProfileGroup>): JoinedDraft
}

/** A profile that is not in the list yet. */
interface ProfileDraft {
    val ledger: String
    /** Puts the profile in the list. A failure leaves none. */
    fun finish(): LedgerProfile
    fun discard()
}
