package app.ledgera.lock

enum class LedgerFileKind { Missing, Plain, Encrypted, Damaged }

/** What the keys of a ledger are called in the password store. */
data class LedgerKeyNames(val ledger: String, val person: String)

/**
 * [names] is empty when the key file is missing or unreadable: no recovery key helps then. After a
 * change of the keys that did not end there are more than one, and any of them may be the right one.
 */
data class LedgerLock(
    val kind: LedgerFileKind,
    val names: List<LedgerKeyNames> = emptyList(),
    /** The recovery key was replaced while this ledger was closed: it is to get a new key of its own. */
    val ledgerKeyDue: Boolean = false,
)

/** A closed ledger the new recovery key does not open yet; [newer] is one it opens. */
data class LedgerFollower(val ledger: String, val newer: String, val person: String, val newPerson: String)

/** Not a data class: its text must never show a key. */
class LedgerKeys(val names: LedgerKeyNames, val ledgerKey: String, val personKey: String)

/** [message] is a catalog text. */
class LedgerRecoveryException(message: String) : Exception(message)

/** The ledger file before it is open. After an unlock the engine opens it by its path alone. */
interface LedgerLockEngine {
    fun lock(ledger: String): LedgerLock
    /** False when [key] does not fit. */
    fun unlock(ledger: String, key: String): Boolean
    /** The keys of the ledger, or null when [personKey] does not fit. */
    fun unlockAsPerson(ledger: String, personKey: String): LedgerKeys?
    /**
     * Throws [LedgerRecoveryException] when the recovery key does not open the ledger. Slow on
     * purpose. An open ledger stays open: this checks the key too.
     */
    fun recover(ledger: String, recoveryKey: String): LedgerKeys
    /**
     * Sets the locked ledger aside for a new one, or for the one in [backup]; [secret] opens a
     * protected one, without it [BackupSecretException] is thrown. A failure changes nothing.
     */
    fun replaceLocked(ledger: String, backup: String?, secret: String?)

    /**
     * Deletes the copy, perhaps a readable one, that a change cut short by a crash left beside the
     * ledger, or finishes a [replaceLocked] that had set the locked ledger aside.
     */
    fun removeUnfinished(ledger: String)

    fun newRecoveryKey(): String
    /** Keys for a ledger that can be opened with [recoveryKey]. Slow on purpose. */
    fun newKeys(recoveryKey: String): LedgerNewKeys
    /** Keys for another ledger of the person whose encrypted ledger [known] is: the recovery key stays the same. */
    fun newKeysOfPerson(known: String, personKey: String): LedgerNewKeys
    /** Which of [ledgers] are still behind a recovery key that was replaced. */
    fun followers(ledgers: List<String>): List<LedgerFollower>
    /** Puts a closed ledger behind the new recovery key, without opening it. */
    fun follow(follower: LedgerFollower, personKey: String, newPersonKey: String)
    /** Makes an unlocked ledger that nothing uses plain. A failure leaves it encrypted. */
    fun decrypt(ledger: String)
    /** Protects the plain copies the app made next to a ledger before it was encrypted: how many it could not. */
    fun protectBackups(ledger: String): Int
}

/** Keys no ledger has yet: they go to the password store first. */
interface LedgerNewKeys {
    val keys: LedgerKeys
    /** Encrypts a plain ledger that nothing uses. A failure leaves it plain. */
    fun encrypt(ledger: String)
    /** Gives an unlocked encrypted ledger these keys instead of its own. A failure leaves the old ones. */
    fun change(ledger: String)
}

/** The backup is protected: it needs its password or its recovery key, and [wrong] is neither. */
class BackupSecretException(val wrong: Boolean) :
    Exception(if (wrong) "Wrong password or recovery key. One mistyped character is enough: compare it with what you saved" else "This backup is protected")

/** The system's password store. Reading and saving throw when it is unavailable. */
interface LedgerKeyStore {
    fun ledgerKey(id: String): String?
    fun saveLedgerKey(id: String, key: String)
    fun personKey(id: String): String?
    fun savePersonKey(id: String, key: String)
    fun deleteLedgerKey(id: String)
    fun deletePersonKey(id: String)

    /** False when this system has no password store Ledgera can use. */
    fun isAvailable(): Boolean
}

/** What this computer remembers about a ledger file, by its path. No secrets, and nothing here throws. */
interface LedgerMarks {
    /** Which ledger was last opened at this path: finds its key when the key file is lost. */
    fun rememberedLedger(ledger: String): String?
    fun rememberLedger(ledger: String, id: String?)

    /** When to remind of the recovery key of this ledger (Unix seconds); null: never. */
    fun reminder(ledger: String): Long?
    fun setReminder(ledger: String, at: Long?)

    /** The id of the ledger key at the time when the cloud got a recovery key that the ledger may not have. */
    fun cloudAhead(ledger: String): String?
    fun setCloudAhead(ledger: String, id: String?)

    /**
     * The recovery key of the encrypted ledgers was made while the account was out of reach. One
     * for all profiles, like the key itself.
     */
    fun cloudBehind(): Boolean
    fun setCloudBehind(behind: Boolean)

    /** Plain copies from before the encryption may still lie beside the ledger. */
    fun plainCopies(ledger: String): Boolean
    fun setPlainCopies(ledger: String, left: Boolean)
}

/** What [LedgerGate.open] found. */
sealed interface LedgerDoor {
    data object Open : LedgerDoor
    data object Damaged : LedgerDoor

    /** [recoverable]: a recovery key can open it. [storeFailed]: the key may be there, but the store did not answer. */
    data class Locked(val recoverable: Boolean, val storeFailed: Boolean) : LedgerDoor
}

/** Every opening of a ledger goes through here first: it finds the key of an encrypted one. */
class LedgerGate(
    private val ledger: String,
    private val engine: LedgerLockEngine,
    private val store: LedgerKeyStore,
    private val marks: LedgerMarks,
) {
    fun open(): LedgerDoor {
        val lock = engine.lock(ledger)
        when (lock.kind) {
            LedgerFileKind.Missing, LedgerFileKind.Plain -> return LedgerDoor.Open
            LedgerFileKind.Damaged -> return LedgerDoor.Damaged
            LedgerFileKind.Encrypted -> Unit
        }
        var storeFailed = false
        fun stored(read: () -> String?): String? = runCatching(read).onFailure { storeFailed = true }.getOrNull()

        for (id in lock.names.map { it.ledger }.ifEmpty { listOfNotNull(marks.rememberedLedger(ledger)) }) {
            val key = stored { store.ledgerKey(id) } ?: continue
            if (engine.unlock(ledger, key)) {
                marks.rememberLedger(ledger, id)
                return LedgerDoor.Open
            }
        }
        // A ledger that came with another profile of the same person: their key opens it.
        for (person in lock.names.map { it.person }.distinct()) {
            val found = stored { store.personKey(person) }?.let { engine.unlockAsPerson(ledger, it) } ?: continue
            runCatching { store.saveLedgerKey(found.names.ledger, found.ledgerKey) }
            marks.rememberLedger(ledger, found.names.ledger)
            return LedgerDoor.Open
        }
        return LedgerDoor.Locked(recoverable = lock.names.isNotEmpty(), storeFailed = storeFailed)
    }

    /** Opens with the recovery key. False: it is open, but the store did not take the keys and will not have them next time. */
    fun recover(recoveryKey: String): Boolean {
        val keys = engine.recover(ledger, recoveryKey)
        marks.rememberLedger(ledger, keys.names.ledger)
        return runCatching {
            store.saveLedgerKey(keys.names.ledger, keys.ledgerKey)
            store.savePersonKey(keys.names.person, keys.personKey)
        }.isSuccess
    }

    fun startNew(backup: String?, secret: String? = null) = engine.replaceLocked(ledger, backup, secret)
}
