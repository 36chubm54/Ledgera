package app.ledgera.runtime

import java.util.prefs.Preferences

/**
 * A separate set of settings for trying things out next to the real ones: with
 * `-Dledgera.profile=<name>` (Gradle property `ledgera.profile` for desktopRun) user
 * preferences and the sync and cloud secrets live under that name, so a test run never
 * touches the user's own sync group, sign-in or appearance. Unset in normal runs.
 */
object DesktopProfile {
    val name: String? = System.getProperty("ledgera.profile")
        ?.trim()
        ?.takeIf { it.matches(Regex("[a-z0-9-]{1,32}")) }

    /** The preferences node of [owner], or its copy under the profile. */
    fun preferences(owner: Class<*>): Preferences {
        val node = Preferences.userNodeForPackage(owner)
        val profile = name ?: return node
        return Preferences.userRoot().node("ledgera-profiles/" + profile + node.absolutePath())
    }

    /** A secure-storage target name, or its copy under the profile. */
    fun target(base: String): String = name?.let { "$base.$it" } ?: base
}
