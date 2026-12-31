package app.ledgera.settings

import app.ledgera.model.SyncErrorCode
import app.ledgera.model.SyncException

/**
 * The words for each reason sync gives, known to the localization catalogs. A reason without words
 * does not compile. [cloud]: said by the Account card, not the Sync card.
 */
internal fun syncErrorText(code: SyncErrorCode, cloud: Boolean = false): String = when (code) {
    SyncErrorCode.ADDRESS_REQUIRED -> "Device address is required"
    SyncErrorCode.SELF_ADDRESS -> "This address leads to this device"
    SyncErrorCode.NEEDS_CODE -> "That device is not paired yet: enter its pairing code"
    SyncErrorCode.WRONG_CODE -> "Wrong pairing code"
    SyncErrorCode.PAIRING_CLOSED -> "The other device is not showing a pairing code"
    SyncErrorCode.NOT_PAIRED -> "This device is not paired yet"
    SyncErrorCode.PEER_LEFT -> "That device is no longer in your group: pair it again with a code"
    SyncErrorCode.KEY_CHANGED -> "The other device changed the sync key: join its group again with a pairing code"
    SyncErrorCode.GROUP_EXISTS ->
        "Your account already has other devices. Enter the code of one of them in the Account card, or start a new group there"
    SyncErrorCode.BASE_CURRENCY -> "Devices use different base currencies: sync is not possible"
    SyncErrorCode.UPDATE_APP ->
        "Another device runs a newer Ledgera, so sync is paused. Update Ledgera on this device; edits wait and nothing is lost."
    SyncErrorCode.PEER_OUTDATED ->
        "The other device runs an older Ledgera, so sync is paused. Update Ledgera there; edits wait and nothing is lost."
    SyncErrorCode.CLOCK_SKEW -> "Device clocks differ: check the date and time on both devices"
    SyncErrorCode.CERTIFICATE ->
        "The device's certificate is not confirmed by your sync group: it may not be your device"
    SyncErrorCode.INSECURE -> "No secure connection to the device: update Ledgera on both devices"
    SyncErrorCode.UNREACHABLE -> "The device is not reachable"
    SyncErrorCode.OTHER_LEDGER -> "The other device has another profile open: open this one there to sync"
    SyncErrorCode.LEDGER_ELSEWHERE -> "The ledger of this group is already on this device, in another profile: open that one"
    SyncErrorCode.PEER_STOPPING -> "Sync is being turned off on the other device: try again later"
    SyncErrorCode.NO_DISCOVERY -> "Devices cannot be found automatically on this network. Connect by address"
    SyncErrorCode.PORT_BUSY -> "The sync port is busy: another copy of Ledgera may be running"
    SyncErrorCode.STOPPED -> "Sync between devices is not running"
    SyncErrorCode.LOAD_CANCELLED -> LOAD_CANCELLED_NOTICE
    SyncErrorCode.RESTORE_DELETED -> "This edit refers to an entry deleted since and cannot be restored"
    SyncErrorCode.RESTORE_EXPIRED -> "This replaced edit is no longer kept"
    SyncErrorCode.ASK_DECLINED -> "The other device declined the connection. To ask again, open the Sync page there"
    SyncErrorCode.ASK_EXPIRED -> "The connection was not confirmed in time: try again"
    SyncErrorCode.ASK_BUSY -> "The other device is answering another request: try again in a minute"

    SyncErrorCode.SIGNED_OUT -> "This device was signed out of the cloud. Sign in again to sync through it"
    SyncErrorCode.SERVER_ADDRESS -> "Enter the server address: it must start with https://"
    SyncErrorCode.SERVER_UNREACHABLE -> "The cloud server is not reachable"
    SyncErrorCode.SERVER_CERTIFICATE -> "The cloud server's certificate could not be verified"
    SyncErrorCode.CLOUD_STOPPED -> "Cloud sync is not running"
    SyncErrorCode.EMAIL_REQUIRED -> "Enter your email address"
    SyncErrorCode.EMAIL_NOT_ALLOWED -> "This server does not accept this email address"
    SyncErrorCode.EMAIL_INVALID -> "This email address is not valid: check it for typos"
    SyncErrorCode.MAIL_FAILED -> "The server could not send the email with the code: try again later"
    SyncErrorCode.SIGN_IN_CODE_WRONG -> "Wrong sign-in code"
    SyncErrorCode.SIGN_IN_CODE_EXPIRED -> "The sign-in code has expired: ask for a new one"
    SyncErrorCode.SIGN_IN_CODE_ATTEMPTS -> "Too many wrong codes: ask for a new one"
    SyncErrorCode.RATE_LIMITED -> "Too many attempts: wait a minute and try again"
    SyncErrorCode.DEVICE_LIMIT -> "This account already has the most devices it can have: revoke one first"
    SyncErrorCode.QUOTA -> "The account has run out of cloud space"
    SyncErrorCode.GOOGLE_DISABLED -> "This server does not offer signing in with Google"
    SyncErrorCode.GOOGLE_CANCELLED -> "Signing in with Google was cancelled"
    SyncErrorCode.GOOGLE_TIMEOUT -> "The browser did not come back from Google in 5 minutes: try again"
    SyncErrorCode.GOOGLE_REFUSED -> "Google did not confirm the sign-in: try again"
    SyncErrorCode.GOOGLE_EMAIL_UNVERIFIED -> "The email address of this Google account is not verified"
    SyncErrorCode.GOOGLE_UNAVAILABLE -> "Google could not be reached from the server: try again later"
    SyncErrorCode.RECOVERY_WRONG -> "Wrong recovery key. One mistyped character is enough: compare it with what you saved"
    SyncErrorCode.RECOVERY_INVALID -> "A recovery key has 24 letters and digits: check it for typos"
    SyncErrorCode.RECOVERY_MISSING -> "This account has no recovery key: join with a code from another device"
    SyncErrorCode.LEDGER_ERASED -> "This profile was erased from the cloud on another device. Its data stays here"
    SyncErrorCode.SERVER_OUTDATED -> "The cloud server does not support this yet: it needs an update"
    SyncErrorCode.NO_ANSWER -> "No device answered: check that the code is still shown on the other device"
    SyncErrorCode.CLOUD_PAIRING_CLOSED ->
        "The other device is not showing a code: press Add a device there and enter the new code"
    SyncErrorCode.OTHER_GROUP -> "Your other devices moved to a new group key: pair this device again"
    SyncErrorCode.STALE_DEVICE -> "Changes from a device with an old group key were skipped: pair that device again"

    SyncErrorCode.SECURE_STORAGE ->
        if (cloud) "The sign-in could not be saved to secure storage" else "The sync key could not be saved to secure storage"
    SyncErrorCode.OTHER -> if (cloud) "Cloud sync failed" else "Sync failed"
}

/** The reason behind a failed action. Secure storage errors come from this app and carry no code. */
internal fun syncErrorCode(error: Throwable): SyncErrorCode {
    if (error is SyncException) return error.code
    val text = error.message.orEmpty().lowercase()
    val storage = "secure storage" in text || "keychain" in text || "credential" in text
    return if (storage) SyncErrorCode.SECURE_STORAGE else SyncErrorCode.OTHER
}
