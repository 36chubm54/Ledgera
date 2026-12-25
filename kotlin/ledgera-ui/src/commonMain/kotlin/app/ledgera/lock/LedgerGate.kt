package app.ledgera.lock

enum class LedgerFileKind { Missing, Plain, Encrypted, Damaged }

/** What the keys of a ledger are called in the password store. */
data class LedgerKeyNames(val ledger: String, val person: String)

/** [names] is null when the key file is missing or unreadable: no recovery key helps then. */
data class LedgerLock(val kind: LedgerFileKind, val names: LedgerKeyNames? = null)

/** Not a data class: its text must never show a key. */
class LedgerKeys(val names: LedgerKeyNames, val ledgerKey: String, val personKey: String)

/** [message] is a catalog text. */
class LedgerRecoveryException(message: String) : Exception(message)

/** The ledger file before it is open. After an unlock the engine opens it by its path alone. */
interface LedgerLockEngine {
    fun lock(ledger: String): LedgerLock
    /** False when [key] does not fit. */
    fun unlock(ledger: String, key: String): Boolean
    /** The key of the ledger, or null when [personKey] does not fit. */
    fun unlockAsPerson(ledger: String, personKey: String): String?
    /** Throws [LedgerRecoveryException] when the recovery key does not open the ledger. Slow on purpose. */
    fun recover(ledger: String, recoveryKey: String): LedgerKeys
    /** Sets the locked ledger aside for a new one, or for the one in [backup]. A failure changes nothing. */
    fun replaceLocked(ledger: String, backup: String?)
}

/** The system's password store. Reading and saving throw when it is unavailable. */
interface LedgerKeyStore {
    fun ledgerKey(id: String): String?
    fun saveLedgerKey(id: String, key: String)
    fun personKey(id: String): String?
    fun savePersonKey(id: String, key: String)

    /** Which ledger was last opened at this path: finds its key when the key file is lost. */
    fun rememberedLedger(ledger: String): String?
    fun rememberLedger(ledger: String, id: String)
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

        val id = lock.names?.ledger ?: store.rememberedLedger(ledger)
        val ledgerKey = id?.let { stored { store.ledgerKey(it) } }
        if (ledgerKey != null && engine.unlock(ledger, ledgerKey)) {
            store.rememberLedger(ledger, id)
            return LedgerDoor.Open
        }
        // A ledger that came with another profile of the same person: their key opens it.
        lock.names?.let { names ->
            val found = stored { store.personKey(names.person) }?.let { engine.unlockAsPerson(ledger, it) }
            if (found != null) {
                runCatching { store.saveLedgerKey(names.ledger, found) }
                store.rememberLedger(ledger, names.ledger)
                return LedgerDoor.Open
            }
        }
        return LedgerDoor.Locked(recoverable = lock.names != null, storeFailed = storeFailed)
    }

    /** Opens with the recovery key. False: it is open, but the store did not take the keys and will not have them next time. */
    fun recover(recoveryKey: String): Boolean {
        val keys = engine.recover(ledger, recoveryKey)
        store.rememberLedger(ledger, keys.names.ledger)
        return runCatching {
            store.saveLedgerKey(keys.names.ledger, keys.ledgerKey)
            store.savePersonKey(keys.names.person, keys.personKey)
        }.isSuccess
    }

    fun startNew(backup: String?) = engine.replaceLocked(ledger, backup)
}
