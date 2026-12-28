package app.ledgera.lock

/** What a person decided about the protection of the open ledger. Not data classes: a key must never be printed. */
sealed interface ProtectionChange {
    /** [cloudHasKey]: false when the account may keep its copies under another recovery key. */
    class Encrypt(val recoveryKey: String, val cloudHasKey: Boolean = true) : ProtectionChange
    /** Another profile is encrypted already: this one opens with the same recovery key. */
    data object EncryptAsOthers : ProtectionChange
    /** New keys, for every profile: the old recovery key opens only the copies made before. */
    class Renew(val recoveryKey: String, val cloudHasKey: Boolean = true) : ProtectionChange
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
    private val marks: LedgerMarks,
    /** Deletes the copies of the ledgers kept from earlier updates. */
    private val forgetUpdateCopies: () -> Unit,
    private val nowSeconds: () -> Long,
    /** The ledgers of the other profiles: a person has one recovery key for all of them. */
    private val others: () -> List<String> = { emptyList() },
) {
    /** As the ledger is now: read once, because every change opens it anew. */
    val encrypted: Boolean

    /** The ledger opened, but the file that lets the recovery key open it is missing or damaged. */
    val keyFileLost: Boolean

    init {
        val lock = engine.lock(ledger)
        encrypted = lock.kind == LedgerFileKind.Encrypted
        keyFileLost = encrypted && lock.names.isEmpty()
    }

    fun storeAvailable(): Boolean = store.isAvailable()

    fun newRecoveryKey(): String = engine.newRecoveryKey()

    /** Throws [LedgerRecoveryException] when [recoveryKey] does not open this ledger. */
    fun checkRecoveryKey(recoveryKey: String) {
        engine.recover(ledger, recoveryKey)
        marks.setReminder(ledger, null)
    }

    /** The recovery key has not been checked since the reminder came. */
    fun reminderDue(): Boolean = encrypted && !keyFileLost && marks.reminder(ledger)?.let { it <= nowSeconds() } == true

    /** Whether to say so now; true once. */
    fun takeReminder(): Boolean {
        val due = reminderDue() && marks.reminder(ledger) != REMINDED
        if (due) marks.setReminder(ledger, REMINDED)
        return due
    }

    fun dropReminder() = marks.setReminder(ledger, null)

    /** Call when the cloud has a new recovery key and the ledger does not yet. Outlives a crash before it does. */
    fun cloudTookNewKey() = marks.setCloudAhead(ledger, marks.rememberedLedger(ledger))

    /** The recovery key of the ledger opens the cloud copies again. */
    fun cloudHasLedgerKey() {
        marks.setCloudAhead(ledger, null)
        marks.setCloudBehind(false)
    }

    /** The ledger got its recovery key while the account was out of reach: the cloud may still have another one. */
    fun cloudBehind(): Boolean = encrypted && marks.cloudBehind()

    /** What to tell while the cloud has a newer recovery key than the ledger; null: they are the same. */
    fun cloudAhead(): String? = CLOUD_AHEAD.takeIf {
        // With another key in the ledger the change went through after all.
        marks.cloudAhead(ledger)?.let { it == marks.rememberedLedger(ledger) } == true
    }

    /** Nothing may use the ledger meanwhile. After a failure it is as it was. */
    fun apply(change: ProtectionChange): ProtectionOutcome = try {
        when (change) {
            is ProtectionChange.Encrypt -> knownToCloud(change.cloudHasKey) {
                encrypt { withNewKeys(change.recoveryKey) { it.encrypt(ledger) } }
            }
            ProtectionChange.EncryptAsOthers -> encrypt {
                val new = checkNotNull(keysAsOthers())
                withKeys(new) { it.encrypt(ledger) }
            }
            is ProtectionChange.Renew -> knownToCloud(change.cloudHasKey) { renew(change.recoveryKey) }
            ProtectionChange.Decrypt -> decrypt()
        }
    } catch (_: StoreRefusal) {
        ProtectionOutcome(
            cloudAheadAfter(change) ?: "The system password store did not keep the key. The ledger was not changed",
            failed = true,
        )
    } catch (_: Exception) {
        ProtectionOutcome(
            when (change) {
                is ProtectionChange.Encrypt, ProtectionChange.EncryptAsOthers -> "The ledger could not be encrypted. It was not changed"
                is ProtectionChange.Renew ->
                    cloudAheadAfter(change) ?: "The key could not be replaced. The old recovery key still works"
                ProtectionChange.Decrypt -> "Encryption could not be turned off. The ledger is still encrypted"
            },
            failed = true,
        )
    }

    private fun cloudAheadAfter(change: ProtectionChange) = if (change is ProtectionChange.Renew) cloudAhead() else null

    /** Another profile is encrypted and its key is at hand, so this one needs no recovery key of its own. */
    fun hasSharedKey(): Boolean = encryptedOther() != null

    /**
     * Encrypts a new profile that is not in the list yet, when this ledger is encrypted. Returns
     * the names of its keys, for [forgetNew] if the profile is given up. Throws when it fails.
     */
    fun encryptLikeThis(draft: String): LedgerKeyNames? {
        if (!encrypted) return null
        val new = keysLike(ledger) ?: throw StoreRefusal()
        keep(new.keys)
        try {
            new.encrypt(draft)
        } catch (failure: Exception) {
            forgetNew(new.keys.names)
            throw failure
        }
        return new.keys.names
    }

    fun forgetNew(names: LedgerKeyNames) {
        runCatching { store.deleteLedgerKey(names.ledger) }
    }

    /**
     * After an unlock, before anything uses the ledger: finishes what a new recovery key began.
     * Closed ledgers only learn the new key; each gets a key of its own when it is opened next.
     * Whatever does not work now is tried again at the next opening.
     */
    fun catchUp() {
        followNewKey()
        runCatching {
            val lock = engine.lock(ledger)
            when {
                lock.ledgerKeyDue -> keysLike(ledger)?.let(::replaceLedgerKey)
                // Its key file is lost: the recovery key of the other profiles opens this one again.
                lock.kind == LedgerFileKind.Encrypted && lock.names.isEmpty() -> keysAsOthers()?.let(::replaceLedgerKey)
            }
        }
        if (!encrypted) return
        // The program ended, or a file was in use, right after the ledger was encrypted.
        if (marks.plainCopies(ledger)) {
            protectCopies()
        } else {
            // Ledgers encrypted by an earlier build, which did not know every copy, have no mark.
            runCatching { engine.protectBackups(ledger) }
        }
    }

    private fun replaceLedgerKey(new: LedgerNewKeys) {
        val forgetOld = oldKeys()
        withKeys(new) { it.change(ledger) }
        forgetOld()
    }

    /** Marked first: a crash in between then asks for the key once too often, not once too seldom. */
    private fun knownToCloud(hasKey: Boolean, change: () -> ProtectionOutcome): ProtectionOutcome {
        val before = marks.cloudBehind()
        if (!hasKey) marks.setCloudBehind(true)
        val outcome = try {
            change()
        } catch (failure: Exception) {
            marks.setCloudBehind(before)
            throw failure
        }
        if (hasKey) marks.setCloudBehind(false)
        return outcome
    }

    private fun followNewKey() {
        val rest = runCatching(others).getOrDefault(emptyList())
        if (rest.isEmpty()) return
        for (follower in runCatching { engine.followers(rest + ledger) }.getOrDefault(emptyList())) {
            runCatching {
                val old = store.personKey(follower.person) ?: return@runCatching
                val new = store.personKey(follower.newPerson) ?: return@runCatching
                engine.follow(follower, old, new)
                forgetPerson(follower.person)
            }
        }
    }

    /**
     * For a profile that is about to be deleted. What this returns forgets everything kept for its
     * ledger outside the folder, once that is gone; false when some of it stayed.
     */
    fun forgetDeleted(): () -> Boolean {
        val names = runCatching { engine.lock(ledger).names }.getOrDefault(emptyList())
        val keys = (names.map { it.ledger } + listOfNotNull(marks.rememberedLedger(ledger))).distinct()
        return {
            val results = keys.map { runCatching { store.deleteLedgerKey(it) } } + runCatching(forgetUpdateCopies)
            names.map { it.person }.distinct().forEach(::forgetPerson)
            marks.rememberLedger(ledger, null)
            marks.setReminder(ledger, null)
            marks.setCloudAhead(ledger, null)
            marks.setPlainCopies(ledger, false)
            results.all { it.isSuccess }
        }
    }

    private fun encryptedOther(): Pair<String, String>? = others().firstNotNullOfOrNull { other ->
        val person = runCatching { engine.lock(other).names.firstOrNull()?.person }.getOrNull()
        person?.let(store::personKey)?.let { other to it }
    }

    private fun keysAsOthers(): LedgerNewKeys? =
        encryptedOther()?.let { (other, personKey) -> engine.newKeysOfPerson(other, personKey) }

    private fun keysLike(known: String): LedgerNewKeys? {
        val person = engine.lock(known).names.firstOrNull()?.person ?: return null
        return store.personKey(person)?.let { engine.newKeysOfPerson(known, it) }
    }

    private fun encrypt(convert: () -> Unit): ProtectionOutcome {
        marks.setPlainCopies(ledger, true)
        try {
            convert()
        } catch (failure: Exception) {
            marks.setPlainCopies(ledger, false)
            throw failure
        }
        return ProtectionOutcome(
            if (protectCopies()) {
                "The ledger is encrypted"
            } else {
                "The ledger is encrypted, but some of its older automatic copies could not be protected"
            },
        )
    }

    /** False: some are still plain, and the next opening tries again. */
    private fun protectCopies(): Boolean {
        val backups = runCatching { engine.protectBackups(ledger) }.getOrDefault(1) == 0
        val updates = runCatching(forgetUpdateCopies).isSuccess
        val done = backups && updates
        marks.setPlainCopies(ledger, !done)
        return done
    }

    private fun renew(recoveryKey: String): ProtectionOutcome {
        unlock()
        val forgetOld = oldKeys()
        withNewKeys(recoveryKey) { it.change(ledger) }
        marks.setCloudAhead(ledger, null)
        // Needs the old key too, which goes once no profile is behind it any more.
        followNewKey()
        forgetOld()
        return ProtectionOutcome("The ledger has a new recovery key. The old one opens only older copies")
    }

    private fun decrypt(): ProtectionOutcome {
        unlock()
        val forgetOld = oldKeys()
        engine.decrypt(ledger)
        marks.rememberLedger(ledger, null)
        forgetOld()
        marks.setReminder(ledger, null)
        marks.setCloudAhead(ledger, null)
        marks.setPlainCopies(ledger, false)
        return ProtectionOutcome("Encryption is off")
    }

    /** Closing the ledger has locked it. */
    private fun unlock() = check(LedgerGate(ledger, engine, store, marks).open() == LedgerDoor.Open) { "locked" }

    private fun withNewKeys(recoveryKey: String, use: (LedgerNewKeys) -> Unit) {
        withKeys(engine.newKeys(recoveryKey), use)
        marks.setReminder(ledger, nowSeconds() + REMIND_AFTER_SECONDS)
    }

    private fun withKeys(new: LedgerNewKeys, use: (LedgerNewKeys) -> Unit) {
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
        marks.rememberLedger(ledger, keys.names.ledger)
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

    /** Forgets the keys the ledger has now, once it has others. */
    private fun oldKeys(): () -> Unit {
        val names = engine.lock(ledger).names
        // Without the key file only this much is known.
        val remembered = marks.rememberedLedger(ledger).takeIf { names.isEmpty() }
        return {
            forget(names)
            if (remembered != null && remembered != marks.rememberedLedger(ledger)) {
                runCatching { store.deleteLedgerKey(remembered) }
            }
        }
    }

    private fun forget(names: List<LedgerKeyNames>) {
        val current = runCatching { engine.lock(ledger).names.map { it.ledger } }.getOrNull() ?: return
        names.map { it.ledger }.filterNot { it in current }.forEach { runCatching { store.deleteLedgerKey(it) } }
        names.map { it.person }.distinct().forEach(::forgetPerson)
    }

    /** Only once no profile needs it: the person key opens all of them. */
    private fun forgetPerson(person: String) {
        runCatching {
            val needed = (others() + ledger).any { one -> engine.lock(one).names.any { it.person == person } }
            if (!needed) store.deletePersonKey(person)
        }
    }

    private class StoreRefusal : Exception()

    companion object {
        const val REMIND_AFTER_SECONDS = 30L * 24 * 60 * 60
        /** In place of the date: the reminder was shown, the check is still to do. */
        private const val REMINDED = 0L
        private const val CLOUD_AHEAD =
            "The ledger kept its old recovery key, but the cloud already has the new one. Make a new key again, so that one key opens both"
    }
}
