package app.ledgera.bridge

import app.ledgera.engine.LedgerLockException
import app.ledgera.engine.ledgerLockState
import app.ledgera.engine.ledgerRecover
import app.ledgera.engine.ledgerReplaceLocked
import app.ledgera.engine.ledgerUnlock
import app.ledgera.engine.ledgerUnlockAsPerson
import app.ledgera.lock.LedgerFileKind
import app.ledgera.lock.LedgerKeyNames
import app.ledgera.lock.LedgerKeys
import app.ledgera.lock.LedgerLock
import app.ledgera.lock.LedgerLockEngine
import app.ledgera.lock.LedgerRecoveryException
import app.ledgera.engine.LedgerFileKind as NativeLedgerFileKind
import app.ledgera.engine.LedgerKeyNamesDto

/** Used before [RustEngineAdapter] exists, so the first call loads the native library. */
internal object RustLedgerLock : LedgerLockEngine {
    override fun lock(ledger: String): LedgerLock {
        NativeLibraryLoader.ensureAvailable()
        val state = ledgerLockState(ledger)
        return LedgerLock(
            kind = when (state.kind) {
                NativeLedgerFileKind.MISSING -> LedgerFileKind.Missing
                NativeLedgerFileKind.PLAIN -> LedgerFileKind.Plain
                NativeLedgerFileKind.ENCRYPTED -> LedgerFileKind.Encrypted
                NativeLedgerFileKind.DAMAGED -> LedgerFileKind.Damaged
            },
            names = state.names?.toModel(),
        )
    }

    override fun unlock(ledger: String, key: String): Boolean = ledgerUnlock(ledger, key)

    override fun unlockAsPerson(ledger: String, personKey: String): String? = ledgerUnlockAsPerson(ledger, personKey)

    override fun recover(ledger: String, recoveryKey: String): LedgerKeys = try {
        val keys = ledgerRecover(ledger, recoveryKey)
        LedgerKeys(keys.names.toModel(), keys.ledgerKey, keys.personKey)
    } catch (_: LedgerLockException.RecoveryInvalid) {
        throw LedgerRecoveryException("A recovery key has 24 letters and digits: check it for typos")
    } catch (_: LedgerLockException.RecoveryWrong) {
        throw LedgerRecoveryException("Wrong recovery key")
    } catch (_: LedgerLockException.NoKeyFile) {
        throw LedgerRecoveryException("The key file next to the ledger is missing or belongs to another ledger")
    }

    override fun replaceLocked(ledger: String, backup: String?) = ledgerReplaceLocked(ledger, backup)

    private fun LedgerKeyNamesDto.toModel() = LedgerKeyNames(ledger = ledgerId, person = personId)
}
