package app.ledgera.model

/**
 * Why local-network or cloud sync failed. The engine names the reason; the words for it are in
 * `settings/SyncErrorText.kt`. A few reasons are this app's own and never come from the engine.
 */
enum class SyncErrorCode {
    ADDRESS_REQUIRED,
    SELF_ADDRESS,
    NEEDS_CODE,
    WRONG_CODE,
    PAIRING_CLOSED,
    NOT_PAIRED,
    PEER_LEFT,
    KEY_CHANGED,
    GROUP_EXISTS,
    BASE_CURRENCY,
    UPDATE_APP,
    PEER_OUTDATED,
    CLOCK_SKEW,
    CERTIFICATE,
    INSECURE,
    UNREACHABLE,
    PEER_STOPPING,
    /** The other device has another profile open. */
    OTHER_LEDGER,
    NO_DISCOVERY,
    PORT_BUSY,
    STOPPED,
    /** [app.ledgera.bridge.LocalSyncEngine.cancelSyncLoad] was heard. */
    LOAD_CANCELLED,
    RESTORE_DELETED,
    RESTORE_EXPIRED,
    /** Pairing by one tap: the person on the other device said no, or said so before. */
    ASK_DECLINED,
    ASK_EXPIRED,
    /** Another device is asking there right now. */
    ASK_BUSY,

    SIGNED_OUT,
    SERVER_ADDRESS,
    SERVER_UNREACHABLE,
    SERVER_CERTIFICATE,
    CLOUD_STOPPED,
    /** The ledger of the group is another profile of this computer. */
    LEDGER_ELSEWHERE,
    /** Checked by the app before it asks the server. */
    EMAIL_REQUIRED,
    EMAIL_NOT_ALLOWED,
    EMAIL_INVALID,
    MAIL_FAILED,
    SIGN_IN_CODE_WRONG,
    SIGN_IN_CODE_EXPIRED,
    SIGN_IN_CODE_ATTEMPTS,
    RATE_LIMITED,
    DEVICE_LIMIT,
    QUOTA,
    GOOGLE_DISABLED,
    GOOGLE_CANCELLED,
    GOOGLE_TIMEOUT,
    GOOGLE_REFUSED,
    GOOGLE_EMAIL_UNVERIFIED,
    GOOGLE_UNAVAILABLE,
    RECOVERY_WRONG,
    RECOVERY_INVALID,
    RECOVERY_MISSING,
    LEDGER_ERASED,
    SERVER_OUTDATED,
    NO_ANSWER,
    CLOUD_PAIRING_CLOSED,
    OTHER_GROUP,
    STALE_DEVICE,

    /** The operating system did not keep the group key or the sign-in. */
    SECURE_STORAGE,
    OTHER,
}

/** [detail] is English and only for diagnostics. */
class SyncException(val code: SyncErrorCode, detail: String = code.name) : IllegalStateException(detail)
