package app.ledgera.bridge

import app.ledgera.engine.SyncErrorCode as NativeSyncErrorCode
import app.ledgera.model.SyncErrorCode

/** A code the engine gained and the app does not know yet stops the build here. */
internal fun NativeSyncErrorCode.toModel(): SyncErrorCode = when (this) {
    NativeSyncErrorCode.ADDRESS_REQUIRED -> SyncErrorCode.ADDRESS_REQUIRED
    NativeSyncErrorCode.SELF_ADDRESS -> SyncErrorCode.SELF_ADDRESS
    NativeSyncErrorCode.NEEDS_CODE -> SyncErrorCode.NEEDS_CODE
    NativeSyncErrorCode.WRONG_CODE -> SyncErrorCode.WRONG_CODE
    NativeSyncErrorCode.PAIRING_CLOSED -> SyncErrorCode.PAIRING_CLOSED
    NativeSyncErrorCode.NOT_PAIRED -> SyncErrorCode.NOT_PAIRED
    NativeSyncErrorCode.PEER_LEFT -> SyncErrorCode.PEER_LEFT
    NativeSyncErrorCode.KEY_CHANGED -> SyncErrorCode.KEY_CHANGED
    NativeSyncErrorCode.GROUP_EXISTS -> SyncErrorCode.GROUP_EXISTS
    NativeSyncErrorCode.BASE_CURRENCY -> SyncErrorCode.BASE_CURRENCY
    NativeSyncErrorCode.UPDATE_APP -> SyncErrorCode.UPDATE_APP
    NativeSyncErrorCode.PEER_OUTDATED -> SyncErrorCode.PEER_OUTDATED
    NativeSyncErrorCode.CLOCK_SKEW -> SyncErrorCode.CLOCK_SKEW
    NativeSyncErrorCode.CERTIFICATE -> SyncErrorCode.CERTIFICATE
    NativeSyncErrorCode.INSECURE -> SyncErrorCode.INSECURE
    NativeSyncErrorCode.UNREACHABLE -> SyncErrorCode.UNREACHABLE
    NativeSyncErrorCode.PEER_STOPPING -> SyncErrorCode.PEER_STOPPING
    NativeSyncErrorCode.OTHER_LEDGER -> SyncErrorCode.OTHER_LEDGER
    NativeSyncErrorCode.LEDGER_ELSEWHERE -> SyncErrorCode.LEDGER_ELSEWHERE
    NativeSyncErrorCode.NO_DISCOVERY -> SyncErrorCode.NO_DISCOVERY
    NativeSyncErrorCode.PORT_BUSY -> SyncErrorCode.PORT_BUSY
    NativeSyncErrorCode.STOPPED -> SyncErrorCode.STOPPED
    NativeSyncErrorCode.LOAD_CANCELLED -> SyncErrorCode.LOAD_CANCELLED
    NativeSyncErrorCode.RESTORE_DELETED -> SyncErrorCode.RESTORE_DELETED
    NativeSyncErrorCode.RESTORE_EXPIRED -> SyncErrorCode.RESTORE_EXPIRED
    NativeSyncErrorCode.SIGNED_OUT -> SyncErrorCode.SIGNED_OUT
    NativeSyncErrorCode.SERVER_ADDRESS -> SyncErrorCode.SERVER_ADDRESS
    NativeSyncErrorCode.SERVER_UNREACHABLE -> SyncErrorCode.SERVER_UNREACHABLE
    NativeSyncErrorCode.SERVER_CERTIFICATE -> SyncErrorCode.SERVER_CERTIFICATE
    NativeSyncErrorCode.CLOUD_STOPPED -> SyncErrorCode.CLOUD_STOPPED
    NativeSyncErrorCode.EMAIL_NOT_ALLOWED -> SyncErrorCode.EMAIL_NOT_ALLOWED
    NativeSyncErrorCode.EMAIL_INVALID -> SyncErrorCode.EMAIL_INVALID
    NativeSyncErrorCode.MAIL_FAILED -> SyncErrorCode.MAIL_FAILED
    NativeSyncErrorCode.SIGN_IN_CODE_WRONG -> SyncErrorCode.SIGN_IN_CODE_WRONG
    NativeSyncErrorCode.SIGN_IN_CODE_EXPIRED -> SyncErrorCode.SIGN_IN_CODE_EXPIRED
    NativeSyncErrorCode.SIGN_IN_CODE_ATTEMPTS -> SyncErrorCode.SIGN_IN_CODE_ATTEMPTS
    NativeSyncErrorCode.RATE_LIMITED -> SyncErrorCode.RATE_LIMITED
    NativeSyncErrorCode.DEVICE_LIMIT -> SyncErrorCode.DEVICE_LIMIT
    NativeSyncErrorCode.QUOTA -> SyncErrorCode.QUOTA
    NativeSyncErrorCode.GOOGLE_DISABLED -> SyncErrorCode.GOOGLE_DISABLED
    NativeSyncErrorCode.GOOGLE_CANCELLED -> SyncErrorCode.GOOGLE_CANCELLED
    NativeSyncErrorCode.GOOGLE_TIMEOUT -> SyncErrorCode.GOOGLE_TIMEOUT
    NativeSyncErrorCode.GOOGLE_REFUSED -> SyncErrorCode.GOOGLE_REFUSED
    NativeSyncErrorCode.GOOGLE_EMAIL_UNVERIFIED -> SyncErrorCode.GOOGLE_EMAIL_UNVERIFIED
    NativeSyncErrorCode.GOOGLE_UNAVAILABLE -> SyncErrorCode.GOOGLE_UNAVAILABLE
    NativeSyncErrorCode.RECOVERY_WRONG -> SyncErrorCode.RECOVERY_WRONG
    NativeSyncErrorCode.RECOVERY_INVALID -> SyncErrorCode.RECOVERY_INVALID
    NativeSyncErrorCode.RECOVERY_MISSING -> SyncErrorCode.RECOVERY_MISSING
    NativeSyncErrorCode.LEDGER_ERASED -> SyncErrorCode.LEDGER_ERASED
    NativeSyncErrorCode.SERVER_OUTDATED -> SyncErrorCode.SERVER_OUTDATED
    NativeSyncErrorCode.NO_ANSWER -> SyncErrorCode.NO_ANSWER
    NativeSyncErrorCode.CLOUD_PAIRING_CLOSED -> SyncErrorCode.CLOUD_PAIRING_CLOSED
    NativeSyncErrorCode.OTHER_GROUP -> SyncErrorCode.OTHER_GROUP
    NativeSyncErrorCode.STALE_DEVICE -> SyncErrorCode.STALE_DEVICE
    NativeSyncErrorCode.ASK_DECLINED -> SyncErrorCode.ASK_DECLINED
    NativeSyncErrorCode.ASK_EXPIRED -> SyncErrorCode.ASK_EXPIRED
    NativeSyncErrorCode.ASK_BUSY -> SyncErrorCode.ASK_BUSY
    // Nothing to tell the person apart from "it failed".
    NativeSyncErrorCode.GROUP_CHANGED,
    NativeSyncErrorCode.PEER_BUSY,
    NativeSyncErrorCode.NOT_FOUND,
    NativeSyncErrorCode.OTHER,
    -> SyncErrorCode.OTHER
}
