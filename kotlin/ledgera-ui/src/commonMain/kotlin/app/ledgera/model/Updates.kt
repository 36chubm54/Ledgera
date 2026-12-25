package app.ledgera.model

/** The running build as shown to people and as updates compare it. */
data class AppBuild(
    /** `3.0.0-beta.1`. */
    val version: String,
    /** The third number of the installed package version; 0 when started without an installer. */
    val build: Long = 0,
    /** Whether the system asks for the administrator's password to install a version. */
    val asksForPassword: Boolean = false,
) {
    /** `Beta.1` for `3.0.0-beta.1`, otherwise the version itself. */
    val shortName: String
        get() = version.substringAfter('-', "")
            .takeIf { it.isNotEmpty() }
            ?.replaceFirstChar(Char::uppercaseChar)
            ?: version
}

enum class UpdatePhase { UpToDate, Available, Checking, Downloading, Ready }

data class UpdateOffer(
    val version: String,
    val build: Long,
    val page: String,
    val important: Boolean = false,
    /** Texts by language code. */
    val reason: Map<String, String> = emptyMap(),
    val notes: Map<String, List<String>> = emptyMap(),
    val sizeBytes: Long = 0,
    val skipped: Boolean = false,
    /** False when the app can only open the release page. */
    val installable: Boolean = true,
)

data class UpdateStatus(
    val phase: UpdatePhase = UpdatePhase.UpToDate,
    val offer: UpdateOffer? = null,
    val downloadedBytes: Long = 0,
    /** Unix time (s) of the last successful check. */
    val lastCheckSeconds: Long? = null,
    /** Check once a day and download in the background. */
    val automatic: Boolean = true,
)

enum class UpdateOutcome {
    Updated,

    /** The previous version was brought back, with the ledger as it was. */
    RolledBack,

    /** Nothing was changed. */
    NotInstalled,
}

data class UpdateResult(val outcome: UpdateOutcome, val version: String, val reason: String? = null)

/** What the installer's helper may have to say while the app is closed; already translated. */
data class UpdateMessages(
    val title: String,
    val restartNeeded: String,
    val lost: String,
    /** Said before the password is asked for a second time; empty where none is needed. */
    val passwordAgain: String = "",
)
