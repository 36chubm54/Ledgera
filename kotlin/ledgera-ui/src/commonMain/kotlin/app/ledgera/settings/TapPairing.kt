package app.ledgera.settings

import app.ledgera.bridge.LocalSyncEngine
import app.ledgera.model.SyncAskLook
import app.ledgera.model.SyncAskProgress
import app.ledgera.model.SyncAskWant
import app.ledgera.model.SyncAsked
import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncNearbyDevice
import app.ledgera.validation.currentEpochSeconds
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

/** This device asks another one: the tap on a device found nearby. */
sealed interface OutgoingAsk {
    val name: String

    data class Connecting(override val name: String) : OutgoingAsk

    /** Both have entries, or this one leaves other devices behind: the person says first. */
    data class Choosing(val look: SyncAskLook) : OutgoingAsk {
        override val name get() = look.name
    }

    /** The question is on the other screen; both show [number]. */
    data class Waiting(
        override val name: String,
        val number: String,
        val secondsLeft: Long,
        val want: SyncAskWant,
        val leaves: List<String>,
    ) : OutgoingAsk

    /** Allowed over there. Entries of this device are about to leave it, so the number is confirmed here too. */
    data class Comparing(
        override val name: String,
        val number: String,
        val want: SyncAskWant,
        val leaves: List<String>,
    ) : OutgoingAsk

    data class Transferring(override val name: String) : OutgoingAsk

    /** [byCode]: an older Ledgera over there still pairs by code. */
    data class Failed(override val name: String, val reason: String, val byCode: SyncNearbyDevice? = null) : OutgoingAsk
}

/** Another device asks this one. */
sealed interface IncomingAsk {
    data class Question(val asked: SyncAsked, val answering: Boolean = false) : IncomingAsk

    /** Allowed here; the other device confirms the number and hands its ledger over. */
    data class Receiving(val name: String, val number: String) : IncomingAsk

    data class Failed(val name: String, val reason: String) : IncomingAsk
}

data class TapPairingState(
    val outgoing: OutgoingAsk? = null,
    val incoming: IncomingAsk? = null,
)

/** What pairing by one tap needs from the sync of this device. */
internal interface TapPairingHost {
    /** The other profiles: none of them may be in the group joined. */
    suspend fun tellOtherLedgers()

    /** This device is about to leave its devices for another group. */
    suspend fun beforeLeaving()

    /** The two are in one group now, with [groupKey]. */
    suspend fun paired(groupKey: String, notice: String)
}

/**
 * Pairing by one tap: a tap on a device found nearby, a question on its screen, the same short number
 * on both. The rules of who takes whose ledger are the engine's.
 */
internal class TapPairing(
    private val engine: LocalSyncEngine,
    private val host: TapPairingHost,
    private val launch: (suspend () -> Unit) -> Unit,
    private val now: () -> Long = ::currentEpochSeconds,
) {
    private val mutableState = MutableStateFlow(TapPairingState())
    val state: StateFlow<TapPairingState> = mutableState.asStateFlow()

    /** Counts the requests of this device: an answer to one given up meanwhile changes nothing. */
    private var round = 0

    /** Until when the ledger of a device allowed here may still arrive (Unix s); 0 = none is due. */
    private var receivingUntil = 0L

    /** Sync has to keep running for what is under way. */
    val busy: Boolean
        get() = state.value.outgoing?.let { it !is OutgoingAsk.Failed } == true ||
            state.value.incoming?.let { it !is IncomingAsk.Failed } == true || receivingUntil > 0

    fun connect(device: SyncNearbyDevice) {
        if (state.value.outgoing != null) return
        if (!device.asks) return outgoing(outdated(device))
        val own = ++round
        outgoing(OutgoingAsk.Connecting(device.name))
        attempt(own, device) {
            val look = engine.lookBeforeAsking(device.address)
            if (own != round) return@attempt
            val want = look.want
            if (want == null || (want != SyncAskWant.GIVE && look.leaves.isNotEmpty())) {
                outgoing(OutgoingAsk.Choosing(look))
            } else {
                ask(own, look, want)
            }
        }
    }

    fun choose(want: SyncAskWant) {
        val look = (state.value.outgoing as? OutgoingAsk.Choosing)?.look ?: return
        val own = round
        outgoing(OutgoingAsk.Connecting(look.name))
        attempt(own) { ask(own, look, want) }
    }

    private suspend fun ask(own: Int, look: SyncAskLook, want: SyncAskWant) {
        host.tellOtherLedgers()
        val started = engine.askToPair(want)
        // Given up while the question was on its way: it leaves the other screen again.
        if (own != round) return engine.cancelAsking()
        val leaves = if (want == SyncAskWant.GIVE) emptyList() else look.leaves
        outgoing(OutgoingAsk.Waiting(look.name, started.number, started.expiresInSeconds, want, leaves))
    }

    /** The person compared the numbers. */
    fun confirmNumber() {
        val asked = state.value.outgoing as? OutgoingAsk.Comparing ?: return
        val own = round
        outgoing(OutgoingAsk.Transferring(asked.name))
        attempt(own) { finish(asked.name, asked.leaves) }
    }

    fun cancel() {
        val asked = state.value.outgoing ?: return
        // The ledger is on its way: too late.
        if (asked is OutgoingAsk.Transferring) return
        round++
        outgoing(null)
        if (asked !is OutgoingAsk.Failed) launch { runCatching { engine.cancelAsking() } }
    }

    private suspend fun finish(name: String, leaves: List<String>) {
        if (leaves.isNotEmpty()) host.beforeLeaving()
        val result = engine.finishAsking()
        try {
            host.paired(result.groupKey, pairedNotice(name, result.backupPath))
        } finally {
            outgoing(null)
        }
    }

    /** The answer to the question on this screen. */
    fun answer(allow: Boolean) {
        val question = state.value.incoming as? IncomingAsk.Question ?: return
        if (question.answering) return
        val asked = question.asked
        incoming(question.copy(answering = true))
        if (allow) cancel()
        launch {
            try {
                val given = allow && asked.want == SyncAskWant.GIVE
                if (given) {
                    host.tellOtherLedgers()
                    if (asked.leaves.isNotEmpty()) host.beforeLeaving()
                    receivingUntil = now() + RECEIVING_SECONDS
                }
                val key = engine.answerAsked(asked.id, allow)
                if (key != null) host.paired(key, pairedNotice(asked.name, null))
                incoming(if (given) IncomingAsk.Receiving(asked.name, asked.number) else null)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Throwable) {
                receivingUntil = 0
                incoming(if (allow) IncomingAsk.Failed(asked.name, reason(error)) else null)
            }
        }
    }

    /** Closes a message, or the wait for a ledger: it still arrives. */
    fun hideIncoming() {
        if (state.value.incoming is IncomingAsk.Question) return
        incoming(null)
    }

    /** Asks the engine how both sides go; called again and again while sync runs. */
    suspend fun follow() {
        followIncoming()
        followOutgoing()
    }

    private suspend fun followIncoming() {
        if (receivingUntil > 0) return receive()
        val shown = state.value.incoming
        if (shown is IncomingAsk.Failed || (shown as? IncomingAsk.Question)?.answering == true) return
        val asked = engine.askedToPair()
        mutableState.update { current ->
            // Answered while the engine was being asked.
            if (current.incoming != shown) current else current.copy(incoming = asked?.let { IncomingAsk.Question(it) })
        }
    }

    private suspend fun receive() {
        val name = (state.value.incoming as? IncomingAsk.Receiving)?.name.orEmpty()
        try {
            val result = engine.takeGivenGroup()
            if (result != null) {
                host.paired(result.groupKey, pairedNotice(result.peerName, result.backupPath))
                receivingUntil = 0
                hideIncoming()
            } else if (now() >= receivingUntil) {
                receivingUntil = 0
                incoming(IncomingAsk.Failed(name, syncErrorText(SyncErrorCode.ASK_EXPIRED)))
            }
        } catch (error: CancellationException) {
            throw error
        } catch (error: Throwable) {
            receivingUntil = 0
            incoming(IncomingAsk.Failed(name, reason(error)))
        }
    }

    private suspend fun followOutgoing() {
        val waiting = state.value.outgoing as? OutgoingAsk.Waiting ?: return
        val own = round
        try {
            val progress = engine.askProgress()
            if (own != round) return
            when (progress) {
                is SyncAskProgress.Waiting -> outgoing(waiting.copy(secondsLeft = progress.secondsLeft))
                SyncAskProgress.Allowed ->
                    if (waiting.want == SyncAskWant.TAKE) {
                        outgoing(OutgoingAsk.Transferring(waiting.name))
                        finish(waiting.name, waiting.leaves)
                    } else {
                        outgoing(OutgoingAsk.Comparing(waiting.name, waiting.number, waiting.want, waiting.leaves))
                    }
                SyncAskProgress.Declined -> fail(waiting.name, SyncErrorCode.ASK_DECLINED)
                SyncAskProgress.Expired -> fail(waiting.name, SyncErrorCode.ASK_EXPIRED)
            }
        } catch (error: CancellationException) {
            throw error
        } catch (error: Throwable) {
            if (own == round) outgoing(OutgoingAsk.Failed(waiting.name, reason(error)))
        }
    }

    private fun attempt(own: Int, device: SyncNearbyDevice? = null, block: suspend () -> Unit) = launch {
        val name = state.value.outgoing?.name.orEmpty()
        try {
            block()
        } catch (error: CancellationException) {
            throw error
        } catch (error: Throwable) {
            if (own == round) {
                val old = device?.takeIf { syncErrorCode(error) == SyncErrorCode.PEER_OUTDATED }
                outgoing(old?.let(::outdated) ?: OutgoingAsk.Failed(name, reason(error)))
            }
        }
    }

    private fun outdated(device: SyncNearbyDevice) = OutgoingAsk.Failed(device.name, OLD_BUILD_MESSAGE, byCode = device)

    private fun fail(name: String, code: SyncErrorCode) = outgoing(OutgoingAsk.Failed(name, syncErrorText(code)))

    private fun reason(error: Throwable) = syncErrorText(syncErrorCode(error))

    private fun outgoing(value: OutgoingAsk?) = mutableState.update { it.copy(outgoing = value) }

    private fun incoming(value: IncomingAsk?) = mutableState.update { it.copy(incoming = value) }
}

private fun pairedNotice(name: String, backup: String?): String =
    if (backup != null) joinedNotice(name, backup) else "Connected to $name"

/** As long as the engine keeps an allowed request, and a little for the transfer itself. */
private const val RECEIVING_SECONDS = 180L

internal const val OLD_BUILD_MESSAGE =
    "That device runs an older Ledgera, which connects only by code. Choose Add a device there and enter the code here."
