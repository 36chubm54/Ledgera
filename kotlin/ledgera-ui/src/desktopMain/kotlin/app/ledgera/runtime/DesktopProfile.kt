package app.ledgera.runtime

import java.util.prefs.Preferences

/**
 * A separate copy of the app's data for trying things out next to the real one: with
 * `-Dledgera.profile=<name>` (Gradle property `ledgera.profile` for desktopRun) the default
 * ledger, user preferences and every stored secret live under that name, and the run does not
 * count as a second launch of the real app. So a test run never touches the user's own ledger,
 * sync group, sign-in or appearance. Unset in normal runs; `--db-path` still wins over it.
 * Not a profile of the user ([LedgerProfileId]): those lie inside it.
 */
object DesktopProfile {
    val name: String? = parse(System.getProperty("ledgera.profile"))

    /** A name that cannot be used stops the start: ignoring it would open the real ledger. */
    internal fun parse(value: String?): String? {
        val name = value?.trim()?.ifEmpty { null } ?: return null
        require(name.matches(Regex("[a-z0-9-]{1,32}"))) { "Invalid ledgera.profile: $name" }
        return name
    }

    /** The preferences node of [owner], or its copy under the profile. */
    fun preferences(owner: Class<*>): Preferences {
        val node = Preferences.userNodeForPackage(owner)
        val profile = name ?: return node
        return Preferences.userRoot().node("ledgera-profiles/" + profile + node.absolutePath())
    }

    /** A secure-storage target name, or its copy under the profile. */
    fun target(base: String): String = name?.let { "$base.$it" } ?: base
}
