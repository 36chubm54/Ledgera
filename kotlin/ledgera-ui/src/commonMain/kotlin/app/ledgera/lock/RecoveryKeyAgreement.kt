package app.ledgera.lock

import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** The copies of the group keys in the cloud, which the same recovery key opens. */
interface CloudRecovery {
    /** Null while this device has nobody to ask: it is not signed in. Throws when the server does not answer. */
    suspend fun copies(): CloudCopies?
    /** What [recoveryKey] opens; empty when it is wrong or nothing is saved. */
    suspend fun openedBy(recoveryKey: String): OpenedCopies
    /** Saves the copies of [CloudCopies.mine] under [recoveryKey]. */
    suspend fun save(recoveryKey: String)
    /** What to say where the cloud account is shown. */
    fun tell(notice: String) = Unit
}

/** [keyIds]: under which recovery key each ledger of the account is saved: the same id, the same key. */
class CloudCopies(
    val keyIds: Map<String, String>,
    /** The ledgers in the cloud that are on this computer. */
    val mine: Set<String>,
    /** The open one, when it is in the cloud. */
    val open: String?,
) {
    fun idsOf(ledgers: Collection<String>): Set<String> = ledgers.mapNotNull(keyIds::get).toSet()
}

/** [current]: those of them that still bring back the group as it is now. */
class OpenedCopies(val all: Set<String>, val current: Set<String> = all)

/** Whether one recovery key opens both the encrypted ledger and its copy in the cloud. */
enum class RecoveryKeyMatch(
    /** What to tell; null: nothing. */
    val warning: String?,
) {
    /** Nobody compared them on this computer yet. */
    UNKNOWN(null),
    SAME(null),
    /** The ledger has its key, and the cloud may have an earlier one. */
    LEDGER_NEWER("The cloud copy may still open with another recovery key than the ledger. Enter the key of the ledger: then one key opens both."),
    CLOUD_NEWER("The ledger kept its old recovery key, but the cloud already has the new one. Enter the new key: then it opens both."),
    CLOUD_CHANGED("The recovery key in the cloud was saved anew on another device, so this ledger may open with another one. Enter the key you keep: then it opens both."),
    DIFFERENT("The ledger and the cloud open with different recovery keys. Enter the one you want to keep: then it opens both."),
    IN_DOUBT("The server did not answer while the recovery key was being replaced, so it is not known whether the cloud took the new one. Keep both keys: Ledgera finds out when the connection is back."),
    NEW_KEY_UNUSED("The cloud did not take the new recovery key, so the ledger kept the old one. The new key opens nothing: do not keep it."),
    ;

    /** Entering the key that is kept makes it one for both. */
    val needsKey: Boolean get() = this == LEDGER_NEWER || this == CLOUD_NEWER || this == CLOUD_CHANGED || this == DIFFERENT
}

/** What [RecoveryKeyAgreement.check] found. [cloud]: null when there is no copy to compare with, or it could not be asked. */
data class RecoveryKeyCheck(val ledger: Boolean, val cloud: Boolean?, val cloudReached: Boolean = true)

/**
 * Keeps one recovery key for the encrypted ledgers of a person and their copies in the cloud
 * (ADR 0014). It owns the order of a change, "mark, cloud, ledger", so whatever breaks on the way
 * it knows afterwards which side is behind. It keeps ids of keys, never a key.
 *
 * Its functions read files and stretch keys: call them off the UI thread.
 */
class RecoveryKeyAgreement internal constructor(
    private val marks: LedgerMarks,
    /** The open ledger is encrypted. */
    private val encrypted: () -> Boolean,
    /** Names the key the encrypted ledgers open with: a new recovery key gives another one. Null: none is encrypted. */
    private val person: () -> String?,
    /** Throws [LedgerRecoveryException] when the recovery key does not open the encrypted ledger. */
    private val openLedger: (String) -> Unit,
) {
    private var seen: CloudCopies? = null
    /** A request is on its way: what the cloud has meanwhile decides nothing. */
    @Volatile private var sending = false

    private val mutableMatch = MutableStateFlow(RecoveryKeyMatch.UNKNOWN)
    val match: StateFlow<RecoveryKeyMatch> = mutableMatch.asStateFlow()

    init {
        publish()
    }

    /** The cloud has to be asked how the last change ended. */
    val inDoubt: Boolean get() = !sending && read()?.stage?.sent == true

    /** The account was asked, or it is out of reach (null). */
    fun seen(copies: CloudCopies?) {
        if (copies != null && !sending) settle(copies)
        seen = copies
        publish()
    }

    /** What is known is about copies that are gone, or about another account. */
    fun forget() {
        write(null)
        seen = null
        publish()
    }

    /** The person has read that the new key opens nothing. */
    fun dismiss() {
        read()?.takeIf { it.stage == Stage.NOT_TAKEN }?.let { write(it.settled()) }
        publish()
    }

    /** The cloud first: when it does not answer, the ledger still opens with the old key. */
    suspend fun renew(cloud: CloudRecovery, newKey: String): ProtectionChange {
        val copies = cloud.copies() ?: return ProtectionChange.Renew(newKey, cloudHasKey = false)
        settle(copies)
        when {
            copies.keyIds.isEmpty() -> write(null)
            copies.mine.isEmpty() -> {
                write(null)
                cloud.tell(OTHER_COPIES)
            }
            else -> send(cloud, newKey, copies, Stage.SENDING_NEW)
        }
        return ProtectionChange.Renew(newKey)
    }

    /** The first encrypted ledger takes the key the cloud has. */
    suspend fun takeCloudKey(cloud: CloudRecovery, typed: String): ProtectionChange {
        val copies = cloud.copies() ?: throw SyncException(SyncErrorCode.CLOUD_STOPPED)
        val opened = cloud.openedBy(typed).all
        if (opened.isEmpty()) throw SyncException(SyncErrorCode.RECOVERY_WRONG)
        write(Mark(Stage.TAKEN, person().orEmpty(), copies.idsOf(opened)))
        return ProtectionChange.Encrypt(typed)
    }

    /** Compares only. Throws [LedgerRecoveryException] when [typed] opens neither. */
    suspend fun check(cloud: CloudRecovery, typed: String): RecoveryKeyCheck {
        val refusal = refusal(typed)
        var reached = true
        var copies: CloudCopies? = null
        var opened = emptySet<String>()
        try {
            copies = cloud.copies()
            if (copies != null && copies.keyIds.isNotEmpty()) opened = cloud.openedBy(typed).all
        } catch (_: SyncException) {
            reached = false
        }
        val saved = copies?.takeIf { reached }?.let { it.mine.intersect(it.keyIds.keys) }.orEmpty()
        val mine = opened.intersect(saved)
        if (refusal != null && mine.isEmpty()) throw refusal
        val whole = saved.isNotEmpty() && mine.size == saved.size
        if (copies != null && saved.isNotEmpty()) {
            settle(copies)
            if (refusal == null && whole) {
                agree(copies.idsOf(saved))
            } else if (read()?.stage != Stage.TAKEN) {
                write(Mark(Stage.AGREED, person().orEmpty(), if (refusal == null) copies.idsOf(mine) else emptySet()))
            }
            seen = copies
        }
        publish()
        return RecoveryKeyCheck(refusal == null, whole.takeIf { saved.isNotEmpty() }, reached)
    }

    /**
     * Makes [typed] the one key: the side it does not open gets it. Returns the change the ledger
     * needs, null when it needs none. Throws, and changes nothing, when [typed] opens neither.
     */
    suspend fun align(cloud: CloudRecovery, typed: String): ProtectionChange? {
        val refusal = refusal(typed)
        val copies = cloud.copies()
            ?: throw LedgerRecoveryException("Sign in to your account first: the key is compared with the copy in the cloud")
        settle(copies)
        val opened = if (copies.keyIds.isEmpty()) OpenedCopies(emptySet()) else cloud.openedBy(typed)
        val whole = opened.current.containsAll(copies.mine)
        if (refusal == null) {
            if (whole) agree(copies.idsOf(copies.mine)) else send(cloud, typed, copies, Stage.SENDING_SAME)
            publish()
            return null
        }
        // Copies of other computers only do not make it the key of this one.
        if (opened.all.none { copies.mine.isEmpty() || it in copies.mine }) {
            throw LedgerRecoveryException("This key opens neither the ledger nor the copy in the cloud. Nothing was changed")
        }
        if (!encrypted()) {
            throw LedgerRecoveryException("This key opens the copy in the cloud, but not your encrypted profile. Open that profile and enter the key there")
        }
        if (whole) {
            write(Mark(Stage.TAKEN, person().orEmpty(), copies.idsOf(copies.mine)))
        } else {
            send(cloud, typed, copies, Stage.SENDING_NEW)
        }
        publish()
        return ProtectionChange.Renew(typed)
    }

    /** Gives the encrypted ledger a new recovery key. [cloudHasKey]: false when nobody could ask the cloud. */
    internal fun <T> changing(cloudHasKey: Boolean, change: () -> T): T {
        val before = marks.cloudBehind()
        // Marked first: a crash in between then asks for the key once too often, not once too seldom.
        if (!cloudHasKey) marks.setCloudBehind(true)
        val result = try {
            change()
        } catch (failure: Exception) {
            marks.setCloudBehind(before)
            if (!encrypted()) write(null)
            throw failure
        }
        if (cloudHasKey) marks.setCloudBehind(false)
        val taken = read()?.takeIf { cloudHasKey && it.stage == Stage.TAKEN }
        write(agreement(taken?.agreed, taken != null))
        publish()
        return result
    }

    private fun refusal(typed: String): LedgerRecoveryException? = try {
        openLedger(typed)
        null
    } catch (refused: LedgerRecoveryException) {
        refused
    }

    /** [ids]: null when the cloud has the key, but the ids of the copies are still to be asked for. */
    private fun agree(ids: Set<String>?) {
        write(agreement(ids, true))
        marks.setCloudBehind(false)
    }

    private fun agreement(ids: Set<String>?, known: Boolean): Mark? =
        if (known && ids?.isEmpty() != true) Mark(Stage.AGREED, person().orEmpty(), ids) else null

    private suspend fun send(cloud: CloudRecovery, key: String, copies: CloudCopies, stage: Stage) {
        val before = read()
        val person = person().orEmpty()
        val agreed = before?.takeIf { it.person == person }?.settled()?.agreed
        write(Mark(stage, person, agreed, before = copies.keyIds.values.toSet()))
        sending = true
        try {
            cloud.save(key)
            val after = ask(cloud)
            seen = after ?: seen
            val ids = after?.let { it.idsOf(it.mine) }
            if (stage == Stage.SENDING_SAME) agree(ids) else write(Mark(Stage.TAKEN, person, ids))
        } catch (failure: Exception) {
            if (failure is CancellationException) throw failure
            // It may have taken the key all the same, and only the answer was lost.
            val after = ask(cloud) ?: throw LedgerRecoveryException(stage.doubt)
            seen = after
            settle(after)
            val fresh = after.idsOf(after.mine) - copies.keyIds.values.toSet()
            val all = after.mine.isNotEmpty() && after.mine.all { after.keyIds[it] in fresh }
            when {
                all -> Unit
                // Said right away, so there is nothing to tell later.
                fresh.isEmpty() -> { write(before); throw failure }
                stage == Stage.SENDING_NEW -> throw LedgerRecoveryException(checkNotNull(RecoveryKeyMatch.CLOUD_NEWER.warning))
                else -> throw failure
            }
        } finally {
            sending = false
            publish()
        }
    }

    private suspend fun ask(cloud: CloudRecovery): CloudCopies? = try {
        cloud.copies()
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        null
    }

    /** Finishes what a change left open, now that the cloud has answered. */
    private fun settle(copies: CloudCopies) {
        val mark = read() ?: return
        val fresh = copies.keyIds.values.toSet() - mark.before
        when (mark.stage) {
            Stage.SENDING_NEW -> write(
                if (fresh.isEmpty()) mark.copy(stage = Stage.NOT_TAKEN) else Mark(Stage.TAKEN, mark.person, fresh),
            )
            Stage.SENDING_SAME -> if (fresh.isEmpty()) write(mark.settled()) else agree(fresh)
            // The ledger took the key, and the program ended before this was noted.
            Stage.TAKEN -> if (person().orEmpty() != mark.person) agree(mark.agreed ?: copies.idsOf(copies.mine))
            Stage.AGREED -> if (mark.agreed == null && mark.person == person()) agree(copies.idsOf(copies.mine))
            Stage.NOT_TAKEN -> Unit
        }
    }

    private fun publish() {
        mutableMatch.value = found()
    }

    private fun found(): RecoveryKeyMatch {
        if (!encrypted()) return RecoveryKeyMatch.UNKNOWN
        val person = person().orEmpty()
        val mark = read()
        val sameLedgerKey = mark?.person == person
        when (mark?.stage) {
            Stage.SENDING_NEW -> return RecoveryKeyMatch.IN_DOUBT
            Stage.NOT_TAKEN -> return RecoveryKeyMatch.NEW_KEY_UNUSED
            Stage.TAKEN -> if (sameLedgerKey) return RecoveryKeyMatch.CLOUD_NEWER
            else -> Unit
        }
        val copy = seen?.let { it.keyIds[it.open] } ?: return RecoveryKeyMatch.UNKNOWN
        if (marks.cloudBehind() || mark?.stage == Stage.SENDING_SAME) return RecoveryKeyMatch.LEDGER_NEWER
        val agreed = mark?.agreed?.takeIf { sameLedgerKey || mark.stage == Stage.TAKEN }
        return when {
            agreed == null -> RecoveryKeyMatch.UNKNOWN
            copy in agreed -> RecoveryKeyMatch.SAME
            agreed.isEmpty() -> RecoveryKeyMatch.DIFFERENT
            else -> RecoveryKeyMatch.CLOUD_CHANGED
        }
    }

    private enum class Stage(val sent: Boolean = false, val doubt: String = "") {
        /** The ledger and the copies named by [Mark.agreed] open with one key. */
        AGREED,
        /** The cloud was asked to take a key the ledger does not have yet. */
        SENDING_NEW(sent = true, checkNotNull(RecoveryKeyMatch.IN_DOUBT.warning)),
        /** The cloud was asked to take the key of the ledger. */
        SENDING_SAME(sent = true, "The server did not answer, so it is not known whether the cloud took the key. Ledgera finds out when the connection is back"),
        /** The cloud has the new key; the ledger is next. */
        TAKEN,
        /** The new key was lost on the way. */
        NOT_TAKEN,
    }

    /**
     * [person]: whose key the ledgers had when this was written. [agreed]: ids of the copies one key
     * opens with them, null when not known. [before]: ids of all copies before the change.
     */
    private data class Mark(
        val stage: Stage,
        val person: String,
        val agreed: Set<String>?,
        val before: Set<String> = emptySet(),
    ) {
        /** As if the change had not been tried. */
        fun settled(): Mark? = when (stage) {
            Stage.AGREED -> this
            // The cloud has a key the ledger does not.
            Stage.TAKEN -> Mark(Stage.AGREED, person, emptySet())
            else -> agreed?.let { Mark(Stage.AGREED, person, it) }
        }
    }

    private fun read(): Mark? {
        val fields = marks.cloudKey()?.split(';')?.takeIf { it.size == 4 } ?: return null
        fun ids(text: String) = text.split(' ').filter { it.isNotEmpty() }.toSet()
        val stage = Stage.entries.find { it.name == fields[0] } ?: return null
        return Mark(stage, fields[1], fields[2].takeIf { it != NOT_KNOWN }?.let(::ids), ids(fields[3]))
    }

    private fun write(mark: Mark?) = marks.setCloudKey(
        mark?.let {
            listOf(it.stage.name, it.person, it.agreed?.joinToString(" ") ?: NOT_KNOWN, it.before.joinToString(" ")).joinToString(";")
        },
    )

    companion object {
        private const val NOT_KNOWN = "?"
        const val OTHER_COPIES = "Profiles that are not on this computer still open with the earlier recovery key"
    }
}
