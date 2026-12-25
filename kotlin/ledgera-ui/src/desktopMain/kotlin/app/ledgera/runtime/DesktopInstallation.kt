package app.ledgera.runtime

import app.ledgera.model.AppBuild
import java.nio.file.Files
import java.nio.file.Path

/** How this copy of the app was started; null properties mean a Gradle or IDE run. */
internal data class DesktopInstallation(
    val launcher: Path,
    /** The folder the installer owns and empties. */
    val directory: Path,
    /** Runs outside that folder while it is being replaced. */
    val helper: Path,
    val build: Long,
    val platform: String,
    /** Packages are installed by root; on Windows the app belongs to the user. */
    val asksForPassword: Boolean = false,
) {
    /** True for a program that runs from [directory] and so keeps its files in use. */
    fun owns(program: Path): Boolean = program.normalize().startsWith(directory.normalize())

    companion object {
        const val CHANNEL = "beta"
        private const val DEFAULT_VERSION = "3.0.0-beta.1"

        val current: DesktopInstallation? by lazy { find() }

        /** The version comes from the build script; Gradle runs show the one under development. */
        val app: AppBuild by lazy {
            AppBuild(
                version = System.getProperty("ledgera.version") ?: DEFAULT_VERSION,
                build = current?.build ?: 0,
                asksForPassword = current?.asksForPassword == true,
            )
        }

        internal fun find(
            property: (String) -> String? = System::getProperty,
            exists: (Path) -> Boolean = Files::isRegularFile,
        ): DesktopInstallation? {
            val launcher = property("jpackage.app-path")?.let { Path.of(it) } ?: return null
            val build = buildNumber(property("jpackage.app-version")) ?: return null
            val folder = launcher.parent ?: return null
            fun helper(name: String) =
                property("compose.application.resources.dir")?.let { Path.of(it, name) }?.takeIf(exists)
            val system = property("os.name").orEmpty().lowercase()
            return when {
                system.contains("win") -> DesktopInstallation(
                    launcher,
                    directory = folder,
                    helper = helper("ledgera-update-helper.exe") ?: return null,
                    build = build,
                    platform = "windows-x64-msi",
                )
                system.contains("linux") && property("os.arch") == "amd64" -> {
                    // The helper refuses to run as root, and the app would close for nothing.
                    if (property("user.name") == "root") return null
                    // `/opt/<package>/bin/<launcher>`; an unpacked copy is not dpkg's to replace.
                    val directory = folder.parent ?: return null
                    val needed = listOf(
                        Path.of("/var/lib/dpkg/info", "${directory.fileName}.list"),
                        Path.of("/usr/bin/pkexec"),
                        Path.of("/usr/bin/apt-get"),
                    )
                    if (!needed.all(exists)) return null
                    DesktopInstallation(
                        launcher,
                        directory = directory,
                        helper = helper("ledgera-update-helper") ?: return null,
                        build = build,
                        platform = "linux-x64-deb",
                        asksForPassword = true,
                    )
                }
                else -> null
            }
        }

        /** `3.0.57` → 57. */
        internal fun buildNumber(packageVersion: String?): Long? =
            packageVersion?.split('.')?.takeIf { it.size == 3 }?.last()?.toLongOrNull()?.takeIf { it > 0 }
    }
}
