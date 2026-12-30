package app.ledgera.bridge

import app.ledgera.engine.BackupFailure
import app.ledgera.engine.LedgerKeysDto
import app.ledgera.engine.LedgerLockException
import app.ledgera.engine.LedgerFollowerDto
import app.ledgera.engine.ledgerDecrypt
import app.ledgera.engine.ledgerFollow
import app.ledgera.engine.ledgerFollowers
import app.ledgera.engine.ledgerLockState
import app.ledgera.engine.ledgerNewRecoveryKey
import app.ledgera.engine.ledgerProtectBackups
import app.ledgera.engine.ledgerRecover
import app.ledgera.engine.ledgerRemoveUnfinished
import app.ledgera.engine.ledgerReplaceLocked
import app.ledgera.engine.ledgerUnlock
import app.ledgera.engine.ledgerUnlockAsPerson
import app.ledgera.lock.BackupSecretException
import app.ledgera.lock.LedgerFileKind
import app.ledgera.lock.LedgerFollower
import app.ledgera.lock.LedgerKeyNames
import app.ledgera.lock.LedgerKeys
import app.ledgera.lock.LedgerLock
import app.ledgera.lock.LedgerLockEngine
import app.ledgera.lock.LedgerNewKeys
import app.ledgera.lock.LedgerRecoveryException
import app.ledgera.engine.LedgerFileKind as NativeLedgerFileKind
import app.ledgera.engine.LedgerKeyNamesDto
import app.ledgera.engine.LedgerNewKeys as NativeNewKeys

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
            names = state.names.map { it.toModel() },
            ledgerKeyDue = state.ledgerKeyDue,
        )
    }

    override fun unlock(ledger: String, key: String): Boolean = ledgerUnlock(ledger, key)

    override fun unlockAsPerson(ledger: String, personKey: String): LedgerKeys? =
        ledgerUnlockAsPerson(ledger, personKey)?.toModel()

    override fun recover(ledger: String, recoveryKey: String): LedgerKeys = try {
        ledgerRecover(ledger, recoveryKey).toModel()
    } catch (_: LedgerLockException.RecoveryInvalid) {
        throw LedgerRecoveryException("A recovery key has 24 letters and digits: check it for typos")
    } catch (_: LedgerLockException.RecoveryWrong) {
        throw LedgerRecoveryException("Wrong recovery key. One mistyped character is enough: compare it with what you saved")
    } catch (_: LedgerLockException.NoKeyFile) {
        throw LedgerRecoveryException("The key file next to the ledger is missing or belongs to another ledger")
    }

    override fun replaceLocked(ledger: String, backup: String?, secret: String?) =
        withBackupErrors { ledgerReplaceLocked(ledger, backup, secret) }

    override fun removeUnfinished(ledger: String) {
        NativeLibraryLoader.ensureAvailable()
        ledgerRemoveUnfinished(ledger)
    }

    override fun newRecoveryKey(): String = ledgerNewRecoveryKey()

    override fun newKeys(recoveryKey: String): LedgerNewKeys = RustNewKeys(NativeNewKeys(recoveryKey))

    override fun newKeysOfPerson(known: String, personKey: String): LedgerNewKeys =
        RustNewKeys(NativeNewKeys.ofPerson(known, personKey))

    override fun followers(ledgers: List<String>): List<LedgerFollower> {
        NativeLibraryLoader.ensureAvailable()
        return ledgerFollowers(ledgers).map { LedgerFollower(it.ledger, it.newer, it.personId, it.newPersonId) }
    }

    override fun follow(follower: LedgerFollower, personKey: String, newPersonKey: String) = ledgerFollow(
        with(follower) { LedgerFollowerDto(ledger, newer, personId = person, newPersonId = newPerson) },
        personKey,
        newPersonKey,
    )

    override fun decrypt(ledger: String) = ledgerDecrypt(ledger)

    override fun protectBackups(ledger: String): Int = ledgerProtectBackups(ledger).toInt()

    private class RustNewKeys(private val native: NativeNewKeys) : LedgerNewKeys {
        override val keys = native.keys().toModel()
        override fun encrypt(ledger: String) = native.encrypt(ledger)
        override fun change(ledger: String) = native.change(ledger)
    }

    private fun LedgerKeysDto.toModel() = LedgerKeys(names.toModel(), ledgerKey, personKey)

    private fun LedgerKeyNamesDto.toModel() = LedgerKeyNames(ledger = ledgerId, person = personId)
}

/**
 * Failures of a backup in the terms of the screens. The message UniFFI makes for a variant with
 * fields is "detail=…", which has no translation, so the engine's own text is taken out of it.
 */
internal fun <T> withBackupErrors(call: () -> T): T = try {
    call()
} catch (_: BackupFailure.Locked) {
    throw BackupSecretException(wrong = false)
} catch (_: BackupFailure.WrongKey) {
    throw BackupSecretException(wrong = true)
} catch (failed: BackupFailure.Failed) {
    throw IllegalStateException(failed.detail, failed)
}
