package app.ledgera.lock

/** What a person decided about the protection of the open ledger. Not data classes: a key must never be printed. */
sealed interface ProtectionChange {
    class Encrypt(val recoveryKey: String) : ProtectionChange
    /** New keys: the old recovery key opens only the copies made before. */
    class Renew(val recoveryKey: String) : ProtectionChange
    data object Decrypt : ProtectionChange
}

/** [message] is a catalog text for the window that opens the ledger again. */
data class ProtectionOutcome(val message: String, val failed: Boolean = false)

/**
 * Turns the encryption of a ledger on and off and gives it new keys (ADR 0013). The password store
 * has the keys before the ledger needs them, so nothing on the way can leave a ledger nobody opens.
 */
class LedgerProtection(
    private val ledger: String,
    private val engine: LedgerLockEngine,
    private val store: LedgerKeyStore,
    /** Deletes the plain copies kept from earlier updates. */
    private val forgetUpdateCopies: () -> Unit,
    private val nowSeconds: () -> Long,
) {
    /** As the ledger is now: read once, because every change opens it anew. */
    val encrypted: Boolean = engine.lock(ledger).kind == LedgerFileKind.Encrypted

    fun storeAvailable(): Boolean = store.isAvailable()

    fun newRecoveryKey(): String = engine.newRecoveryKey()

    /** Throws [LedgerRecoveryException] when [recoveryKey] does not open this ledger. */
    fun checkRecoveryKey(recoveryKey: String) {
        engine.recover(ledger, recoveryKey)
        store.setReminder(ledger, null)
    }

    /** The recovery key has not been checked since the reminder came. */
    fun reminderDue(): Boolean = encrypted && store.reminder(ledger)?.let { it <= nowSeconds() } == true

    /** Whether to say so now; true once. */
    fun takeReminder(): Boolean {
        val due = reminderDue() && store.reminder(ledger) != REMINDED
        if (due) store.setReminder(ledger, REMINDED)
        return due
    }

    fun dropReminder() = store.setReminder(ledger, null)

    /** Nothing may use the ledger meanwhile. After a failure it is as it was. */
    fun apply(change: ProtectionChange): ProtectionOutcome = try {
        when (change) {
            is ProtectionChange.Encrypt -> encrypt(change.recoveryKey)
            is ProtectionChange.Renew -> renew(change.recoveryKey)
            ProtectionChange.Decrypt -> decrypt()
        }
    } catch (_: StoreRefusal) {
        ProtectionOutcome("The system password store did not keep the key. The ledger was not changed", failed = true)
    } catch (_: Exception) {
        ProtectionOutcome(
            when (change) {
                is ProtectionChange.Encrypt -> "The ledger could not be encrypted. It was not changed"
                is ProtectionChange.Renew -> "The key could not be replaced. The old recovery key still works"
                ProtectionChange.Decrypt -> "Encryption could not be turned off. The ledger is still encrypted"
            },
            failed = true,
        )
    }

    private fun encrypt(recoveryKey: String): ProtectionOutcome {
        withNewKeys(recoveryKey) { it.encrypt(ledger) }
        val left = runCatching { engine.protectBackups(ledger) }.getOrDefault(1) > 0
        val copiesLeft = runCatching(forgetUpdateCopies).isFailure
        return ProtectionOutcome(
            if (left || copiesLeft) {
                "The ledger is encrypted, but some of its older automatic copies could not be protected"
            } else {
                "The ledger is encrypted"
            },
        )
    }

    private fun renew(recoveryKey: String): ProtectionOutcome {
        unlock()
        val old = engine.lock(ledger).names
        withNewKeys(recoveryKey) { it.change(ledger) }
        forget(old)
        return ProtectionOutcome("The ledger has a new recovery key. The old one opens only older copies")
    }

    private fun decrypt(): ProtectionOutcome {
        unlock()
        val old = engine.lock(ledger).names
        engine.decrypt(ledger)
        forget(old)
        store.rememberLedger(ledger, null)
        store.setReminder(ledger, null)
        return ProtectionOutcome("Encryption is off")
    }

    /** Closing the ledger has locked it. */
    private fun unlock() = check(LedgerGate(ledger, engine, store).open() == LedgerDoor.Open) { "locked" }

    private fun withNewKeys(recoveryKey: String, use: (LedgerNewKeys) -> Unit) {
        val new = engine.newKeys(recoveryKey)
        val keys = new.keys
        try {
            keep(keys)
            use(new)
        } catch (failure: Exception) {
            // Whatever failed, a ledger that has these keys must not lose them.
            val inUse = runCatching { keys.names in engine.lock(ledger).names }.getOrDefault(true)
            if (!inUse) forget(listOf(keys.names))
            throw failure
        }
        store.rememberLedger(ledger, keys.names.ledger)
        store.setReminder(ledger, nowSeconds() + REMIND_AFTER_SECONDS)
    }

    /** A store that takes a key and does not give it back would lock the person out at the next start. */
    private fun keep(keys: LedgerKeys) {
        val kept = runCatching {
            store.saveLedgerKey(keys.names.ledger, keys.ledgerKey)
            store.savePersonKey(keys.names.person, keys.personKey)
            store.ledgerKey(keys.names.ledger) == keys.ledgerKey && store.personKey(keys.names.person) == keys.personKey
        }.getOrDefault(false)
        if (!kept) throw StoreRefusal()
    }

    private fun forget(names: List<LedgerKeyNames>) = names.forEach {
        runCatching { store.deleteLedgerKey(it.ledger) }
        runCatching { store.deletePersonKey(it.person) }
    }

    private class StoreRefusal : Exception()

    companion object {
        const val REMIND_AFTER_SECONDS = 30L * 24 * 60 * 60
        /** In place of the date: the reminder was shown, the check is still to do. */
        private const val REMINDED = 0L
    }
}
